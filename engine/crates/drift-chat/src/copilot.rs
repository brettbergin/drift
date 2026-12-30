//! GitHub Copilot via an optional, user-installed official Node SDK.
//! Only the SDK sees the logged-in user's credentials.
use crate::{Capabilities, Event, Failure, Provider, Request, process};
use drift_lsp::client::EditorService;
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;

/// One selected model. The SDK checks account availability before sending.
pub struct Copilot {
    /// A model ID chosen by the person in the provider selector.
    pub model: String,
}

fn accept(line: &str, send: &mut dyn FnMut(Event) -> Result<(), Failure>) -> Result<(), Failure> {
    let val: Value = serde_json::from_str(line).map_err(|_| Failure::Interrupted)?;
    if let Some(kind) = val["failure"].as_str() {
        return Err(match kind {
            "sdk_missing" => Failure::CopilotSdkMissing,
            "sdk_version" => Failure::CopilotSdkVersion,
            "sdk_load" => Failure::CopilotSdkLoad,
            "auth" => Failure::Auth,
            "rate" => Failure::Rate,
            "model" => Failure::Model,
            "offline" => Failure::Offline,
            _ => Failure::Interrupted,
        });
    }
    if let Some(text) = val["text"].as_str() {
        return send(Event::Text(text.into()));
    }
    if val["done"] == true {
        return send(Event::Done);
    }
    if let (Some(input), Some(output)) = (
        val["usage"]["input"].as_u64(),
        val["usage"]["output"].as_u64(),
    ) {
        return send(Event::Usage { input, output });
    }
    Err(Failure::Interrupted)
}

impl Provider for Copilot {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            provider: "copilot".into(),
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
        let input = json!({"model":request.model,"prompt":crate::prompt(request)?});
        call(input, cancel, |line| accept(line, send))
    }
}

fn call(
    input: Value,
    cancel: &AtomicBool,
    receive: impl FnMut(&str) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|s| std::path::Path::new(s).is_absolute())
        .ok_or(Failure::Auth)?;
    let scratch = drift_gate::seal::Private::new().map_err(|_| Failure::Offline)?;
    let marker = scratch.file("session", b"").map_err(|_| Failure::Offline)?;
    let service = EditorService::Copilot {
        home: &home,
        scratch: marker.parent().ok_or(Failure::Offline)?,
        adapter: include_str!("copilot.mjs"),
    };
    process::lines(
        || service.spawn().map_err(|_| Failure::CopilotNode),
        input.to_string().into_bytes(),
        cancel,
        receive,
    )
}

/// Check the adapter and signed-in user only, without a model list or a session.
///
/// # Errors
/// Returns a sanitized setup, account or transport failure.
pub fn check_sign_in(cancel: &AtomicBool) -> Result<(), Failure> {
    let mut signed_in = false;
    call(json!({"check_auth":true}), cancel, |line| {
        let reply: Value = serde_json::from_str(line).map_err(|_| Failure::Interrupted)?;
        if reply.get("failure").is_some() {
            return accept(line, &mut |_| Err(Failure::Invalid));
        }
        if signed_in || reply != json!({"signed_in":true}) {
            return Err(Failure::Invalid);
        }
        signed_in = true;
        Ok(())
    })?;
    signed_in.then_some(()).ok_or(Failure::Interrupted)
}

pub(crate) fn models(cancel: &AtomicBool) -> Result<Vec<String>, Failure> {
    let mut models = None;
    call(json!({"list_models":true}), cancel, |line| {
        let mut val: Value = serde_json::from_str(line).map_err(|_| Failure::Interrupted)?;
        if val.get("failure").is_some() {
            return accept(line, &mut |_| Err(Failure::Invalid));
        }
        models = Some(serde_json::from_value(val["models"].take()).map_err(|_| Failure::Invalid)?);
        Ok(())
    })?;
    models.ok_or(Failure::Interrupted)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sdk_events_have_no_credentials_or_raw_errors() {
        let mut events = Vec::new();
        let mut receive = |event| {
            events.push(event);
            Ok(())
        };
        for line in [
            r#"{"text":"hello"}"#,
            r#"{"usage":{"input":4,"output":2}}"#,
            r#"{"done":true}"#,
        ] {
            accept(line, &mut receive).unwrap();
        }
        assert_eq!(
            events,
            vec![
                Event::Text("hello".to_owned()),
                Event::Usage {
                    input: 4,
                    output: 2
                },
                Event::Done
            ]
        );
        for (kind, expected) in [
            ("auth", Failure::Auth),
            ("rate", Failure::Rate),
            ("offline", Failure::Offline),
            ("broken", Failure::Interrupted),
            ("model", Failure::Model),
        ] {
            let raw = json!({"failure":kind,"token":"secret"}).to_string();
            assert_eq!(accept(&raw, &mut |_| panic!()), Err(expected));
            assert!(!expected.message().contains("secret"));
        }
        assert_eq!(
            accept("not json", &mut |_| panic!()),
            Err(Failure::Interrupted)
        );
    }
}
