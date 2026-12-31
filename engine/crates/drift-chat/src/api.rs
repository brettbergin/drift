//! Direct, optional text streaming using an OS credential store and
//! system curl. Secrets and the body are passed by pipe, never argv.
use crate::{Capabilities, Event, Failure, Provider, Request, process};
#[cfg(not(any(windows, target_os = "macos")))]
use drift_lsp::client::Account;
use drift_lsp::client::EditorService;
#[cfg(windows)]
mod credential;
#[cfg(target_os = "macos")]
mod keychain;
#[cfg(windows)]
pub use credential::store;
#[cfg(windows)]
pub(crate) fn credential(service: Service) -> Result<String, Failure> {
    credential::read(service)
}
#[cfg(target_os = "macos")]
pub use keychain::store;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};

/// Fixed services. Repository settings cannot specify a host.
#[derive(Clone, Copy)]
pub enum Service {
    /// Anthropic Messages.
    Anthropic,
    /// OpenAI Responses.
    OpenAi,
}

impl Service {
    /// Stable identifier for both the UI and credential store.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
        }
    }
}

/// Client for a user-selected API model.
pub struct Api {
    /// Service selected before context is attached.
    pub service: Service,
    /// Account-specific model identifier.
    pub model: String,
}

#[cfg(target_os = "macos")]
pub(crate) fn credential(service: Service) -> Result<String, Failure> {
    keychain::read(service)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn credential(service: Service) -> Result<String, Failure> {
    let account = match service {
        Service::Anthropic => Account::Anthropic,
        Service::OpenAi => Account::OpenAi,
    };
    let result = EditorService::Credential(account)
        .spawn()
        .and_then(std::process::Child::wait_with_output)
        .map_err(|_| Failure::Auth)?;
    if !result.status.success() {
        return Err(Failure::Auth);
    }
    String::from_utf8(result.stdout)
        .map(|s| s.trim_end_matches(['\n', '\r']).to_owned())
        .map_err(|_| Failure::Auth)
}

pub(crate) fn headers(service: Service, key: &str) -> Result<String, Failure> {
    if key.is_empty()
        || key.len() > 4096
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_=:".contains(&b))
    {
        return Err(Failure::Auth);
    }
    Ok(match service {
        Service::OpenAi => format!("header = \"Authorization: Bearer {key}\"\n"),
        Service::Anthropic => {
            format!("header = \"x-api-key: {key}\"\nheader = \"anthropic-version: 2023-06-01\"\n")
        }
    })
}

fn config(service: Service, key: &str, body: &Value) -> Result<Vec<u8>, Failure> {
    let url = match service {
        Service::OpenAi => "https://api.openai.com/v1/responses",
        Service::Anthropic => "https://api.anthropic.com/v1/messages",
    };
    let mut options = format!("url = \"{url}\"\n{}", headers(service, key)?);
    options.push_str(
        "header = \"Content-Type: application/json\"\nheader = \"Accept: text/event-stream\"\n",
    );
    let payload = body.to_string().replace('\\', "\\\\").replace('"', "\\\"");
    options.push_str(&format!("data-binary = \"{payload}\"\n"));
    Ok(options.into_bytes())
}

#[derive(Default)]
struct Stream {
    ok: bool,
    body: bool,
    done: bool,
    input: Option<u64>,
    output: Option<u64>,
}

impl Stream {
    fn line(
        &mut self,
        line: &str,
        send: &mut dyn FnMut(Event) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        if !self.body {
            if line.starts_with("HTTP/") {
                self.ok = match line.split_whitespace().nth(1) {
                    Some("200") => true,
                    Some("100") => false,
                    Some("401" | "403") => return Err(Failure::Auth),
                    Some("429") => return Err(Failure::Rate),
                    Some("400" | "404") => return Err(Failure::Model),
                    _ => return Err(Failure::Offline),
                };
            } else if line.is_empty() && self.ok {
                self.body = true;
            }
            return Ok(());
        }
        let Some(data) = line.strip_prefix("data:") else {
            return Ok(());
        };
        if self.done {
            return Err(Failure::Interrupted);
        }
        let item: Value = serde_json::from_str(data).map_err(|_| Failure::Interrupted)?;
        match item["type"].as_str() {
            Some("response.output_text.delta" | "response.refusal.delta") => {
                send(Event::Text(
                    item["delta"]
                        .as_str()
                        .ok_or(Failure::Interrupted)?
                        .to_owned(),
                ))?;
            }
            Some("response.output_item.added")
                if !matches!(item["item"]["type"].as_str(), Some("message" | "reasoning")) =>
            {
                return Err(Failure::Unsupported);
            }
            Some("response.completed") if item["response"]["status"] == "completed" => {
                let usage = &item["response"]["usage"];
                self.input = usage["input_tokens"].as_u64();
                self.output = usage["output_tokens"].as_u64();
                self.done = true;
            }
            Some("response.failed" | "response.incomplete") => {
                return Err(match item["response"]["error"]["code"].as_str() {
                    Some("invalid_api_key" | "authentication_error") => Failure::Auth,
                    Some("rate_limit_exceeded" | "insufficient_quota") => Failure::Rate,
                    _ => Failure::Interrupted,
                });
            }
            Some("error") => {
                return Err(
                    match item["code"]
                        .as_str()
                        .or_else(|| item["error"]["type"].as_str())
                    {
                        Some("authentication_error" | "permission_error" | "invalid_api_key") => {
                            Failure::Auth
                        }
                        Some("rate_limit_error" | "rate_limit_exceeded" | "insufficient_quota") => {
                            Failure::Rate
                        }
                        _ => Failure::Interrupted,
                    },
                );
            }
            Some("message_start") => self.input = item["message"]["usage"]["input_tokens"].as_u64(),
            Some("content_block_start") if item["content_block"]["type"] == "tool_use" => {
                return Err(Failure::Unsupported);
            }
            Some("content_block_delta") if item["delta"]["type"] == "text_delta" => {
                send(Event::Text(
                    item["delta"]["text"]
                        .as_str()
                        .ok_or(Failure::Interrupted)?
                        .to_owned(),
                ))?;
            }
            Some("message_delta") => {
                match item["delta"]["stop_reason"].as_str() {
                    Some("end_turn" | "stop_sequence") => (),
                    Some("max_tokens") => return Err(Failure::Truncated),
                    Some("refusal") => return Err(Failure::Refused),
                    _ => return Err(Failure::Interrupted),
                }
                self.output = item["usage"]["output_tokens"].as_u64();
            }
            Some("message_stop") => self.done = true,
            _ => (),
        }
        if self.done {
            if let (Some(input), Some(output)) = (self.input, self.output) {
                send(Event::Usage { input, output })?;
            }
            send(Event::Done)?;
        }
        Ok(())
    }

    fn finish(&self) -> Result<(), Failure> {
        if self.done {
            Ok(())
        } else if !self.ok {
            Err(Failure::Offline)
        } else {
            Err(Failure::Interrupted)
        }
    }
}

impl Provider for Api {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            provider: self.service.id().into(),
            models: vec![self.model.clone()],
            streaming: true,
            tools: false,
            usage: true,
        }
    }

    fn stream(
        &mut self,
        req: &Request,
        cancel: &AtomicBool,
        send: &mut dyn FnMut(Event) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let prompt = crate::prompt(req)?;
        let body = match self.service {
            Service::OpenAi => {
                json!({"model":req.model,"input":prompt,"stream":true,"store":false,"tools":[]})
            }
            Service::Anthropic => {
                json!({"model":req.model,"messages":[{"role":"user","content":prompt}],"max_tokens":if req.model.starts_with("claude-3-") && !req.model.starts_with("claude-3-5-") && !req.model.starts_with("claude-3-7-") {4096} else {8192},"stream":true})
            }
        };
        let input = config(self.service, &credential(self.service)?, &body)?;
        let mut events = Stream::default();
        process::lines(
            || EditorService::Stream.spawn().map_err(|_| Failure::Offline),
            input,
            cancel,
            |line| events.line(line, send),
        )?;
        events.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_stop_reasons_and_top_level_errors() {
        for (event, expected) in [
            (
                json!({"type":"error","code":"invalid_api_key"}),
                Failure::Auth,
            ),
            (
                json!({"type":"error","code":"insufficient_quota"}),
                Failure::Rate,
            ),
            (
                json!({"type":"error","code":"rate_limit_exceeded"}),
                Failure::Rate,
            ),
            (
                json!({"type":"message_delta","delta":{"stop_reason":"max_tokens"}}),
                Failure::Truncated,
            ),
            (
                json!({"type":"message_delta","delta":{"stop_reason":"refusal"}}),
                Failure::Refused,
            ),
        ] {
            let mut stream = Stream {
                body: true,
                ok: true,
                ..Default::default()
            };
            assert_eq!(
                stream.line(&format!("data: {event}"), &mut |_| panic!()),
                Err(expected)
            );
        }
    }

    #[test]
    fn status_errors_and_broken_streams_never_print_service_messages() {
        for (code, expected) in [
            (401, Failure::Auth),
            (403, Failure::Auth),
            (429, Failure::Rate),
            (503, Failure::Offline),
        ] {
            let mut events = Stream::default();
            let line = format!("HTTP/2 {code} sensitive");
            assert_eq!(events.line(&line, &mut |_| panic!()), Err(expected));
        }
        let mut stream = Stream::default();
        stream.line("HTTP/2 200", &mut |_| panic!()).unwrap();
        stream.line("", &mut |_| panic!()).unwrap();
        assert_eq!(stream.finish(), Err(Failure::Interrupted));
        assert_eq!(stream.line(r#"data: {"type":"error","error":{"type":"authentication_error","message":"private"}}"#,&mut |_|panic!()),Err(Failure::Auth));
    }

    #[test]
    fn message_text_counts_and_completion_use_separate_events() {
        let mut stream = Stream::default();
        let mut events = Vec::new();
        for line in [
            "HTTP/2 200",
            "content-type: text/event-stream",
            "",
            r#"data: {"type":"message_start","message":{"usage":{"input_tokens":3}}}"#,
            r#"data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"hi"}}"#,
            r#"data: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":2}}"#,
            r#"data: {"type":"message_stop"}"#,
        ] {
            stream
                .line(line, &mut |e| {
                    events.push(e);
                    Ok(())
                })
                .unwrap();
        }
        assert_eq!(stream.finish(), Ok(()));
        assert_eq!(
            events,
            vec![
                Event::Text("hi".into()),
                Event::Usage {
                    input: 3,
                    output: 2
                },
                Event::Done
            ]
        );
    }

    #[test]
    fn header_and_body_cannot_append_curl_options() {
        assert!(
            config(
                Service::Anthropic,
                "test\nurl = http://elsewhere",
                &json!({})
            )
            .is_err()
        );
        let body = json!({"system":"\"test\"\nurl = \"elsewhere\""});
        let data =
            String::from_utf8(config(Service::Anthropic, "synthetic-credential", &body).unwrap())
                .unwrap();
        assert_eq!(data.lines().filter(|s| s.starts_with("url")).count(), 1);
        assert_eq!(
            data.lines()
                .filter(|s| s.starts_with("data-binary"))
                .count(),
            1
        );
        assert!(data.contains("api.anthropic.com/v1/messages"));
    }
}

#[cfg(test)]
mod responses {
    use super::*;

    #[test]
    fn openai_needs_completed_even_after_text_is_done() {
        let mut stream = Stream::default();
        let mut events = Vec::new();
        for line in [
            "HTTP/2 200",
            "",
            r#"data: {"type":"response.output_text.delta","delta":"one"}"#,
            r#"data: {"type":"response.output_text.done","text":"one"}"#,
        ] {
            stream
                .line(line, &mut |e| {
                    events.push(e);
                    Ok(())
                })
                .unwrap();
        }
        assert_eq!(stream.finish(), Err(Failure::Interrupted));
        stream.line(r#"data: {"type":"response.completed","response":{"status":"completed","usage":{"input_tokens":6,"output_tokens":1}}}"#,
          &mut |e|{events.push(e);Ok(())}).unwrap();
        assert_eq!(stream.finish(), Ok(()));
        assert_eq!(
            events,
            vec![
                Event::Text("one".into()),
                Event::Usage {
                    input: 6,
                    output: 1
                },
                Event::Done
            ]
        );
    }

    #[test]
    fn openai_errors_and_tool_requests_are_not_assistant_text() {
        for (event, expected) in [
            (
                r#"data: {"type":"response.incomplete"}"#,
                Failure::Interrupted,
            ),
            (
                r#"data: {"type":"response.failed","response":{"error":{"code":"rate_limit_exceeded"}}}"#,
                Failure::Rate,
            ),
            (
                r#"data: {"type":"response.failed","response":{"error":{"code":"invalid_api_key"}}}"#,
                Failure::Auth,
            ),
            (
                r#"data: {"type":"response.output_item.added","item":{"type":"function_call"}}"#,
                Failure::Unsupported,
            ),
        ] {
            let mut stream = Stream::default();
            stream.line("HTTP/2 200", &mut |_| panic!()).unwrap();
            stream.line("", &mut |_| panic!()).unwrap();
            assert_eq!(stream.line(event, &mut |_| panic!()), Err(expected));
        }
    }
}
