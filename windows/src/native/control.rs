//! An explicitly inherited channel or an authenticated per-window
//! listener. Neither transport blocks the editor on a slow reader.
mod installed;
mod pipe;
use super::*;
use drift_shell::control::Lines;
use std::{
    io::{Read, Write},
    os::windows::io::AsRawHandle,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
};
pub(super) struct Channel {
    pub local: LocalControl,
    stream: Option<(Receiver<Vec<u8>>, SyncSender<String>)>,
    listener: Option<pipe::Listener>,
    installed: installed::Installed,
}
impl Channel {
    pub fn start(e: &mut Editor) -> Answer<Self> {
        use windows::Win32::Storage::FileSystem::{FILE_TYPE_PIPE, GetFileType};
        let mut stdin = std::io::stdin();
        let mut stdout = std::io::stdout();
        // SAFETY: both borrowed handles survive the calls.
        unsafe {
            if GetFileType(HANDLE(stdin.as_raw_handle())) != FILE_TYPE_PIPE
                || GetFileType(HANDLE(stdout.as_raw_handle())) != FILE_TYPE_PIPE
            {
                return Err("Control requires redirected input and output pipes.".into());
            }
        }
        let local = LocalControl::new(e)?;
        let (sender, input) = mpsc::sync_channel(4);
        let (output, answers) = mpsc::sync_channel::<String>(16);
        std::thread::spawn(move || {
            let mut buffer = [0; 8192];
            let mut lines = Lines::default();
            while let Ok(n) = stdin.read(&mut buffer) {
                if n == 0 {
                    break;
                }
                let Some(batch) = lines.take(&buffer[..n]) else {
                    break;
                };
                for line in batch {
                    if line.len() > Lines::LONGEST || sender.send(line).is_err() {
                        return;
                    }
                }
            }
        });
        std::thread::spawn(move || {
            for answer in answers {
                if writeln!(stdout, "{answer}")
                    .and_then(|_| stdout.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        Ok(Self {
            local,
            stream: Some((input, output)),
            listener: None,
            installed: Default::default(),
        })
    }
    pub fn listen(e: &mut Editor) -> Answer<Self> {
        let mut local = LocalControl::new(e)?;
        let listener = pipe::Listener::start(&mut local)
            .map_err(|e| format!("Local control unavailable · {e}"))?;
        Ok(Self {
            local,
            listener: Some(listener),
            stream: None,
            installed: Default::default(),
        })
    }
    pub fn inherited(&self) -> bool {
        self.stream.is_some()
    }
    pub fn restart(&mut self) {
        self.installed.reset(&mut self.local);
    }
    pub fn inventory(&self) -> Vec<Row> {
        self.installed.rows()
    }
    pub fn poll(&mut self, e: &mut Editor) -> Option<bool> {
        if let Some(listener) = self.listener.as_mut() {
            let configured = self.installed.poll(e, &mut self.local, &listener.address);
            let changed = listener.poll(e, &mut self.local);
            self.local.observe(e);
            for (id, line) in self.local.server.take_outbox() {
                listener.send(id, line);
            }
            return Some(changed || configured);
        }
        let (input, output) = self.stream.as_mut()?;
        let mut changed = false;
        let mut ended = false;
        for _ in 0..8 {
            match input.try_recv() {
                Ok(line) => {
                    self.local.message(e, 1, &line);
                    changed = true;
                }
                Err(TryRecvError::Disconnected) => {
                    ended = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        self.local.observe(e);
        for (_, line) in self.local.server.take_outbox() {
            if output.try_send(line).is_err() {
                ended = true;
                break;
            }
        }
        if ended {
            self.local.close(e);
            return None;
        }
        Some(changed)
    }
}

pub(super) fn cli() {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(pipe::cli(
            std::env::args_os()
                .skip(2)
                .map(|a| a.to_string_lossy().into_owned()),
        ));
    });
    let result = rx
        .recv_timeout(std::time::Duration::from_secs(40))
        .unwrap_or_else(|_| Err("Window did not respond.".into()));
    match result {
        Ok(value) => {
            let _ = writeln!(std::io::stdout(), "{value}");
        }
        Err(why) => {
            let _ = writeln!(std::io::stderr(), "{why}");
            std::process::exit(1)
        }
    }
}
