//! A cancellable, bounded stream from a fixed child process.
use crate::Failure;
use std::{
    io::{BufRead as _, BufReader, Read as _, Write as _},
    process::Child,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

// A streaming model can take minutes to write a single response. Keep
// the stall timer separate from the budget for the entire request.
struct Deadlines {
    idle: Instant,
    end: Instant,
}

impl Deadlines {
    const QUIET: Duration = Duration::from_secs(120);

    fn new(now: Instant) -> Self {
        Self {
            idle: now + Self::QUIET,
            end: now + Duration::from_secs(30 * 60),
        }
    }

    fn progress(&mut self, line: &str, now: Instant) {
        // SSE payloads (including reasoning deltas) or Copilot JSON events.
        // Headers, blank lines and SSE keep-alive comments are not progress.
        if line.starts_with('{')
            || line
                .strip_prefix("data:")
                .is_some_and(|data| !data.trim().is_empty())
        {
            self.idle = now + Self::QUIET;
        }
    }

    fn check(&self, now: Instant) -> Result<(), Failure> {
        if now >= self.end {
            Err(Failure::TimeLimit)
        } else if now >= self.idle {
            Err(Failure::Idle)
        } else {
            Ok(())
        }
    }
}

pub(crate) fn lines(
    start: impl FnOnce() -> Result<Child, Failure>,
    input: Vec<u8>,
    cancel: &AtomicBool,
    mut receive: impl FnMut(&str) -> Result<(), Failure>,
) -> Result<(), Failure> {
    if cancel.load(Ordering::Acquire) {
        return Err(Failure::Cancelled);
    }
    let mut child = start()?;
    let mut writer = child.stdin.take().expect("pipe");
    let mut reader = BufReader::new(child.stdout.take().expect("pipe"));
    let (tx, rx) = mpsc::sync_channel(4);
    let sending = thread::spawn(move || writer.write_all(&input));
    let reading = thread::spawn(move || {
        loop {
            let mut buf = Vec::new();
            match reader.by_ref().take(262145).read_until(b'\n', &mut buf) {
                Ok(0) => return Ok(()),
                Ok(1..=262144) => {}
                _ => return Err(Failure::Interrupted),
            }
            if tx.send(buf).is_err() {
                return Ok(());
            }
        }
    });
    let mut deadlines = Deadlines::new(Instant::now());
    let result = (|| {
        let mut total = 0;
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err(Failure::Cancelled);
            }
            deadlines.check(Instant::now())?;
            match rx.recv_timeout(Duration::from_millis(25)) {
                Ok(bytes) => {
                    total += bytes.len();
                    if total > 8 * 1024 * 1024 {
                        return Err(Failure::Invalid);
                    }
                    let line = std::str::from_utf8(&bytes).map_err(|_| Failure::Interrupted)?;
                    let line = line.trim_end_matches(['\r', '\n']);
                    receive(line)?;
                    deadlines.progress(line, Instant::now());
                }
                Err(RecvTimeoutError::Timeout) => (),
                Err(RecvTimeoutError::Disconnected) => {
                    if let Some(code) = child.try_wait().map_err(|_| Failure::Interrupted)? {
                        return if code.success() {
                            Ok(())
                        } else {
                            Err(Failure::Interrupted)
                        };
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
        }
    })();
    drop(rx);
    if result.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    result?;
    sending
        .join()
        .map_err(|_| Failure::Interrupted)?
        .map_err(|_| Failure::Interrupted)?;
    reading.join().map_err(|_| Failure::Interrupted)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};
    #[test]
    fn streaming_progress_extends_only_the_idle_deadline() {
        let start = Instant::now();
        let at = |sec| start + Duration::from_secs(sec);
        let mut clock = Deadlines::new(start);
        clock.progress(r#"data: {"choices":[]}"#, at(105));
        assert_eq!(clock.check(at(125)), Ok(()));
        for line in [
            "",
            ": keep-alive",
            "data:  ",
            "event: ping",
            "HTTP/1.1 200 OK",
        ] {
            clock.progress(line, at(200));
        }
        assert_eq!(clock.check(at(225)), Err(Failure::Idle));
        let mut clock = Deadlines::new(start);
        for t in (0..1800).step_by(90) {
            assert_eq!(clock.check(at(t)), Ok(()));
            clock.progress(r#"{"text":"next"}"#, at(t));
        }
        assert_eq!(clock.check(at(1800)), Err(Failure::TimeLimit));
    }

    #[test]
    fn child_is_stopped_and_no_completion_is_invented() {
        let cancel = AtomicBool::new(false);
        #[cfg(unix)]
        let mut program = Command::new("/bin/sh");
        #[cfg(unix)]
        program.args(["-c", "printf 'one\\ntwo\\n'; exec sleep 20"]);
        #[cfg(windows)]
        let mut program = Command::new("cmd.exe");
        #[cfg(windows)]
        program.args(["/D", "/C", "echo one&echo two&ping -n 20 127.0.0.1 >nul"]);
        let start = Instant::now();
        let answer = lines(
            || {
                program
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|_| Failure::Offline)
            },
            vec![],
            &cancel,
            |line| {
                assert_eq!(line, "one");
                cancel.store(true, Ordering::Release);
                Ok(())
            },
        );
        assert_eq!(answer, Err(Failure::Cancelled));
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
