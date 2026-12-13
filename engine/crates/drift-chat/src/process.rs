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

pub(crate) fn lines(
    start: impl FnOnce() -> std::io::Result<Child>,
    input: Vec<u8>,
    cancel: &AtomicBool,
    mut receive: impl FnMut(&str) -> Result<(), Failure>,
) -> Result<(), Failure> {
    if cancel.load(Ordering::Acquire) {
        return Err(Failure::Cancelled);
    }
    let mut child = start().map_err(|_| Failure::Offline)?;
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
    let deadline = Instant::now() + Duration::from_secs(120);
    let result = (|| {
        let mut total = 0;
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err(Failure::Cancelled);
            }
            if Instant::now() >= deadline {
                return Err(Failure::Interrupted);
            }
            match rx.recv_timeout(Duration::from_millis(25)) {
                Ok(bytes) => {
                    total += bytes.len();
                    if total > 8 * 1024 * 1024 {
                        return Err(Failure::Invalid);
                    }
                    let line = std::str::from_utf8(&bytes).map_err(|_| Failure::Interrupted)?;
                    receive(line.trim_end_matches(['\r', '\n']))?;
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
    fn child_is_stopped_and_no_completion_is_invented() {
        let cancel = AtomicBool::new(false);
        let mut program = Command::new("/bin/sh");
        program.args(["-c", "printf 'one\\ntwo\\n'; exec sleep 20"]);
        let start = Instant::now();
        let answer = lines(
            || {
                program
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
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
