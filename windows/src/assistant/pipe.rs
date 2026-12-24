//! One helper per request. The UI owns the reply channel. Dropping it
//! delivers EOF, the helper's cancellation signal, even during a stream.
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

pub struct Pipe {
    output: Receiver<Answer<Value>>,
    input: Sender<String>,
}
impl Pipe {
    pub fn start(folder: &Path, request: &Value) -> Answer<Self> {
        let mut child = drift_kernel::start_assistant(folder)
            .map_err(|_| "Cannot open drift-chat.exe beside Drift.")?;
        let mut writer = child.stdin.take().expect("piped input");
        let reader = child.stdout.take().expect("piped output");
        let (input, rx) = mpsc::channel::<String>();
        let (tx, output) = mpsc::sync_channel(32);
        thread::spawn(move || {
            for line in rx {
                if writeln!(writer, "{line}")
                    .and_then(|()| writer.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        thread::spawn(move || {
            let mut reader = BufReader::new(reader);
            const MAX: u64 = 16 * 1024 * 1024;
            loop {
                let mut bytes = Vec::new();
                match reader.by_ref().take(MAX).read_until(b'\n', &mut bytes) {
                    Ok(0) => break,
                    Ok(_) if bytes.last() == Some(&b'\n') => {
                        let event = serde_json::from_slice(&bytes)
                            .map_err(|_| "Invalid assistant response.".to_string());
                        if tx.send(event).is_err() {
                            break;
                        }
                    }
                    _ => {
                        let _ = tx.send(Err(
                            "Assistant response was interrupted or too large.".into()
                        ));
                        break;
                    }
                }
            }
            drop(reader);
            let _ = child.wait();
        });
        let pipe = Self { output, input };
        pipe.send(request.to_string())?;
        Ok(pipe)
    }
    pub fn send(&self, line: String) -> Answer {
        self.input
            .send(line)
            .map_err(|_| "Assistant disconnected.".into())
    }
    pub fn next(&self) -> Answer<Option<Value>> {
        match self.output.try_recv() {
            Ok(value) => value.map(Some),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("Assistant closed before completing the request.".into())
            }
        }
    }
}
