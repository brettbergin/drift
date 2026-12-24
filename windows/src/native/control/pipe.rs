//! A private, nonblocking pipe for this process. Each window has a
//! separate engine, so the client selects the target before sending edits.
use super::*;
use drift_kernel::win_file::private;
use serde_json::Value;
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{self, File},
    io::{self, BufRead, BufReader},
    time::{Duration, Instant},
};
use windows::Win32::System::Pipes::*;

pub(super) fn data() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("Drift"))
        .ok_or_else(|| io::Error::other("Local app data is unavailable"))
}
fn directory() -> io::Result<PathBuf> {
    let dir = data()?.join("control");
    private::directory(&dir, true)?;
    Ok(dir)
}
fn handle(file: &File) -> HANDLE {
    HANDLE(file.as_raw_handle())
}
struct Peer {
    stream: File,
    lines: Lines,
    incoming: VecDeque<Vec<u8>>,
    outgoing: VecDeque<u8>,
    opened: Instant,
    identified: bool,
    failed: bool,
}
impl Peer {
    fn new(stream: File) -> Self {
        Self {
            stream,
            lines: Lines::default(),
            incoming: VecDeque::new(),
            outgoing: VecDeque::new(),
            opened: Instant::now(),
            identified: false,
            failed: false,
        }
    }
    fn poll(&mut self, e: &mut Editor, control: &mut LocalControl, id: u64) -> Option<bool> {
        if self.failed || (!self.identified && self.opened.elapsed().as_secs() > 15) {
            return None;
        }
        if self.incoming.is_empty() {
            let mut available = 0;
            // SAFETY: the stream owns this nonblocking handle throughout the call.
            unsafe {
                PeekNamedPipe(
                    handle(&self.stream),
                    None,
                    0,
                    None,
                    Some(&mut available),
                    None,
                )
                .ok()?;
            }
            if available > 0 {
                let mut buf = [0u8; 8192];
                let n = self.stream.read(&mut buf).ok()?;
                if n == 0 {
                    return None;
                }
                self.incoming.extend(self.lines.take(&buf[..n])?);
            }
        }
        let mut changed = false;
        for line in self.incoming.drain(..self.incoming.len().min(8)) {
            if line.len() > Lines::LONGEST {
                return None;
            }
            control.message(e, id, &line);
            changed = true;
        }
        if !self.outgoing.is_empty() {
            let data = self.outgoing.as_slices().0;
            let sent = self.stream.write(&data[..data.len().min(32768)]).ok()?;
            self.outgoing.drain(..sent);
        }
        Some(changed)
    }
}

pub(super) struct Listener {
    suffix: String,
    pub address: String,
    file: PathBuf,
    next: File,
    serial: u64,
    peers: BTreeMap<u64, Peer>,
}
impl Listener {
    pub fn start(local: &mut LocalControl) -> io::Result<Self> {
        let dir = directory()?;
        let pid = std::process::id();
        let suffix = format!("{pid}-{}", drift_shell::control::new_token());
        let address = format!(r"\\.\pipe\drift-{suffix}");
        let next = private::control_pipe(&suffix, true)?;
        local.server.requires_token = true;
        let file = dir.join(format!("{suffix}.json"));
        let entry = json!({"window":pid,"pipe":address,"token":local.server.user_token()});
        let mut out = private::create_file(&file)?;
        if let Err(error) = writeln!(out, "{entry}") {
            let _ = fs::remove_file(&file);
            return Err(error);
        }
        Ok(Self {
            suffix,
            address,
            file,
            next,
            serial: 0,
            peers: BTreeMap::new(),
        })
    }
    fn accept(&mut self) -> io::Result<()> {
        if self.peers.len() >= 30 {
            return Ok(());
        }
        // SAFETY: the server instance is PIPE_NOWAIT and stays open.
        match unsafe { ConnectNamedPipe(handle(&self.next), None) } {
            Err(err) if err.code() == ERROR_PIPE_LISTENING.to_hresult() => return Ok(()),
            Err(err) if err.code() == ERROR_NO_DATA.to_hresult() => {
                self.next = private::control_pipe(&self.suffix, false)?;
                return Ok(());
            }
            Err(err) if err.code() != ERROR_PIPE_CONNECTED.to_hresult() => {
                return Err(io::Error::other(err));
            }
            _ => (),
        }
        let peer = std::mem::replace(&mut self.next, private::control_pipe(&self.suffix, false)?);
        self.serial += 1;
        self.peers.insert(self.serial, Peer::new(peer));
        Ok(())
    }
    pub fn poll(&mut self, e: &mut Editor, control: &mut LocalControl) -> bool {
        let mut dirty = false;
        if let Err(why) = self.accept() {
            e.notice = format!("Local connection · {why}");
        }
        self.peers.retain(|&id, peer| {
            if let Some(changed) = peer.poll(e, control, id) {
                dirty |= changed;
                true
            } else {
                control.drop_peer(e, id);
                dirty = true;
                false
            }
        });
        dirty
    }
    pub fn send(&mut self, id: u64, line: String) {
        if let Some(peer) = self.peers.get_mut(&id) {
            if peer.outgoing.len() + line.len() > 2 * Lines::LONGEST {
                peer.failed = true;
                return;
            }
            if !peer.identified
                && let Ok(answer) = serde_json::from_str::<Value>(&line)
                && answer["ok"] == true
            {
                peer.identified = true;
            }
            peer.outgoing.extend(line.into_bytes());
            peer.outgoing.push_back(b'\n');
        }
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.file);
    }
}

// Keep the token in memory. Never put it on a command line or in the
// result of app.windows. Ignore stale files left by interrupted editors.
fn connect(entry: &Value) -> io::Result<File> {
    let id = entry["window"].as_u64().ok_or(io::ErrorKind::InvalidData)?;
    let name = entry["pipe"].as_str().ok_or(io::ErrorKind::InvalidData)?;
    let rest = name
        .strip_prefix(&format!(r"\\.\pipe\drift-{id}-"))
        .ok_or(io::ErrorKind::InvalidData)?;
    if rest.len() != 48 || !rest.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let start = Instant::now();
    let file = loop {
        match fs::OpenOptions::new().read(true).write(true).open(name) {
            Err(e)
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32)
                    && start.elapsed() < Duration::from_secs(2) =>
            {
                std::thread::sleep(Duration::from_millis(35))
            }
            result => break result?,
        }
    };
    let mut pid = 0;
    // SAFETY: file is a live pipe and pid is writable.
    unsafe {
        GetNamedPipeServerProcessId(handle(&file), &mut pid).map_err(io::Error::other)?;
    }
    if u64::from(pid) != id {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(file)
}
fn ask(reader: &mut BufReader<File>, id: u64, cmd: &str, args: &Value) -> Answer<Value> {
    let request = json!({"id":id,"cmd":cmd,"args":args});
    writeln!(reader.get_mut(), "{request}").map_err(|e| e.to_string())?;
    loop {
        let mut line = String::new();
        reader
            .by_ref()
            .take((Lines::LONGEST + 1) as u64)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        if !line.ends_with('\n') {
            return Err("Window disconnected.".into());
        }
        let reply: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if reply["id"] == id {
            if reply["ok"] == true {
                return Ok(reply["result"].clone());
            }
            return Err(reply["error"].to_string());
        }
    }
}
pub(super) fn cli(mut args: impl Iterator<Item = String>) -> Answer<Value> {
    let mut cmd = args.next().unwrap_or_else(|| "app.windows".into());
    let target = if cmd == "--window" {
        let id = args
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or("Use --window with a process number.")?;
        cmd = args.next().unwrap_or_else(|| "app.windows".into());
        Some(id)
    } else {
        None
    };
    let params: Value = serde_json::from_str(&args.next().unwrap_or_else(|| "{}".into()))
        .map_err(|e| e.to_string())?;
    if !params.is_object() || args.next().is_some() {
        return Err("Use ctl [--window PID] command [JSON object]".into());
    }
    let mut list = vec![];
    let mut peers = vec![];
    for entry in fs::read_dir(directory().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let file = entry.path();
        if file.extension().is_none_or(|ext| ext != "json")
            || private::file(&file).is_err()
            || !file.metadata().is_ok_and(|m| m.len() < 2048)
        {
            continue;
        }
        let Some(info) = fs::read(&file)
            .ok()
            .and_then(|d| serde_json::from_slice::<Value>(&d).ok())
        else {
            continue;
        };
        if target.is_some_and(|id| info["window"] != id) {
            continue;
        }
        let f = match connect(&info) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let _ = fs::remove_file(file);
                continue;
            }
            Err(e) => return Err(format!("Could not connect to editor · {e}")),
        };
        peers.push((info, BufReader::new(f)));
    }
    if peers.is_empty() {
        return Err("No matching Drift window with local control enabled.".into());
    }
    if cmd != "app.windows" && peers.len() > 1 {
        return Err("Select a window with --window PID. Use ctl app.windows to list them.".into());
    }
    for (info, mut reader) in peers {
        ask(
            &mut reader,
            0,
            "connection.identify",
            &json!({"token":info["token"]}),
        )?;
        let result = ask(&mut reader, 1, &cmd, &params)?;
        if cmd != "app.windows" {
            return Ok(result);
        }
        for mut row in result["windows"].as_array().cloned().unwrap_or_default() {
            row["window"] = info["window"].clone();
            list.push(row);
        }
    }
    list.sort_by_key(|r| r["window"].as_u64());
    Ok(json!({"windows":list}))
}
