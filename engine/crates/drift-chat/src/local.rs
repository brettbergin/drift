//! Credential-free Chat Completions over an explicitly reviewed loopback port.
use crate::{Capabilities, Event, Failure, Provider, Request, process};
use drift_lsp::client::EditorService;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

/// User-selected identifier on the local server.
pub struct Local {
    /// Model ID as listed by the server.
    pub model: String,
}

// Avoid selecting an Ollama cloud model by accident. The server itself
// remains a trust boundary, since it can forward any local alias.
pub(crate) fn local_model(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    !lower.ends_with("-cloud") && !lower.contains(":cloud")
}

impl Provider for Local {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            provider: "local".into(),
            models: vec![self.model.clone()],
            streaming: true,
            tools: false,
            usage: true,
        }
    }

    fn stream(
        &mut self,
        request: &Request,
        cancel: &AtomicBool,
        send: &mut dyn FnMut(Event) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        let port = request.local_port.ok_or(Failure::Invalid)?;
        let body = json!({
            "model":request.model,
            "stream":true,
            "messages":[{"role":"user","content":crate::prompt(request)?}]
        });
        let mut reply = Reply::default();
        let result = process::lines(
            || {
                EditorService::LocalChat(port)
                    .spawn()
                    .map_err(|_| Failure::Offline)
            },
            serde_json::to_vec(&body).map_err(|_| Failure::Invalid)?,
            cancel,
            |line| reply.line(line, send),
        );
        if reply.state == State::Status
            && matches!(result, Err(Failure::Interrupted | Failure::Offline))
        {
            return Err(Failure::LocalOffline);
        }
        result?;
        if reply.state != State::Done {
            return Err(Failure::Interrupted);
        }
        send(Event::Done)
    }
}

#[derive(Default, PartialEq)]
enum State {
    #[default]
    Status,
    Headers,
    Streaming,
    Stopped,
    Done,
}

#[derive(Default)]
struct Reply {
    state: State,
    answered: bool,
}

#[derive(Deserialize)]
struct Chunk {
    choices: Vec<Choice>,
    usage: Option<Usage>,
    error: Option<Value>,
}

#[derive(Deserialize)]
struct Choice {
    delta: Delta,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct Delta {
    content: Option<String>,
    tool_calls: Option<Value>,
    function_call: Option<Value>,
}

#[derive(Deserialize)]
struct Usage {
    prompt_tokens: u64,
    completion_tokens: u64,
}

impl Reply {
    fn line(
        &mut self,
        line: &str,
        send: &mut dyn FnMut(Event) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        match self.state {
            State::Status => {
                match line.split_ascii_whitespace().nth(1) {
                    Some("200") => self.state = State::Headers,
                    Some("401" | "403") => return Err(Failure::LocalAuth),
                    Some("400" | "404") => return Err(Failure::Model),
                    Some("429") => return Err(Failure::Rate),
                    _ => return Err(Failure::LocalOffline),
                }
                return Ok(());
            }
            State::Headers => {
                if line.is_empty() {
                    self.state = State::Streaming;
                }
                return Ok(());
            }
            _ => (),
        }
        if line.is_empty() || line.starts_with(':') {
            return Ok(());
        }
        let data = line.strip_prefix("data:").ok_or(Failure::Invalid)?.trim();
        if data == "[DONE]" && self.state == State::Stopped {
            if !self.answered {
                return Err(Failure::EmptyReply);
            }
            self.state = State::Done;
            return Ok(());
        }
        let chunk: Chunk = serde_json::from_str(data).map_err(|_| Failure::Invalid)?;
        if chunk.error.is_some() || self.state == State::Done {
            return Err(Failure::Invalid);
        }
        let mut choices = chunk.choices.into_iter();
        if let Some(choice) = choices.next() {
            if choices.next().is_some() || self.state != State::Streaming {
                return Err(Failure::Invalid);
            }
            if choice.delta.function_call.is_some() || choice.delta.tool_calls.is_some() {
                return Err(Failure::Unsupported);
            }
            // Some reasoning models emit separate reasoning_content deltas.
            // Only the final answer belongs in the transcript or edit parser.
            if let Some(text) = choice.delta.content.filter(|s| !s.is_empty()) {
                self.answered |= !text.trim().is_empty();
                send(Event::Text(text))?;
            }
            match choice.finish_reason.as_deref() {
                None => (),
                Some("stop") => self.state = State::Stopped,
                Some(_) => return Err(Failure::Interrupted),
            }
        } else if chunk.usage.is_none() {
            return Err(Failure::Invalid);
        }
        if let Some(usage) = chunk.usage {
            send(Event::Usage {
                input: usage.prompt_tokens,
                output: usage.completion_tokens,
            })?;
        }
        Ok(())
    }
}
