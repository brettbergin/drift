//! GitHub Copilot via the bundled native SDK. Only the SDK handles tokens.
//! Model lookup and chat use the same explicitly selected session account.
mod runtime;

use crate::{Capabilities, Event, Failure, Provider, Request};
use runtime::Runtime;
use serde_json::{Value, json};
use std::{fs, io::Write as _, sync::atomic::AtomicBool};

/// One selected model. The SDK checks account availability before sending.
pub struct Copilot {
    /// A model ID chosen by the person in the provider selector.
    pub model: String,
}

// Only the SDK's GitHub web flow may leave the helper. No arbitrary redirects,
// off-host URLs, device codes, login tokens or plaintext fallbacks.
fn authorization_url(url: &str) -> bool {
    if url.len() > 8192
        || !url
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'#' | b'\\' | b'"'))
    {
        return false;
    }
    let Some(query) = url.strip_prefix("https://github.com/login/oauth/authorize?") else {
        return false;
    };
    let field = |key: &str| {
        let mut values = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .filter(|(k, _)| *k == key);
        let (_, value) = values.next()?;
        (!value.is_empty() && values.next().is_none()).then_some(value)
    };
    field("state").is_some()
        && field("client_id").is_some()
        && field("code_challenge").is_some()
        && field("code_challenge_method") == Some("S256")
        && field("redirect_uri")
            .and_then(|s| s.strip_prefix("http%3A%2F%2F127.0.0.1%3A"))
            .and_then(|s| s.strip_suffix("%2Fcallback"))
            .and_then(|s| s.parse::<std::num::NonZeroU16>().ok())
            .is_some()
}

fn identity(account: &Value) -> Result<(&str, &str), Failure> {
    let id = account["accountId"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 2048)
        .ok_or(Failure::Auth)?;
    let login = account["login"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 128 && !s.contains(char::is_control))
        .ok_or(Failure::Auth)?;
    if account["kind"] != "gitHub"
        || account["health"] == "unavailable"
        || account["health"] == "error"
    {
        return Err(Failure::Auth);
    }
    Ok((id, login))
}

impl Runtime<'_> {
    fn login(&mut self, open: impl FnOnce(&str)) -> Result<String, Failure> {
        let flow = self.call(
            "account.authenticate.begin",
            json!({"kind":"gitHub","method":"web"}),
        )?;
        let flow = json!({"flowId":flow["flowId"].as_str().ok_or(Failure::CopilotLogin)?});
        let step = self.call("account.authenticate.advance", flow.clone())?;
        let url = step["url"]
            .as_str()
            .filter(|s| authorization_url(s))
            .ok_or(Failure::CopilotLogin)?;
        if step["kind"] != "open-url" {
            return Err(Failure::CopilotLogin);
        }
        open(url);
        let done = self.call("account.authenticate.advance", flow)?;
        match done["kind"].as_str() {
            Some("completed") => {}
            Some("plaintext-consent-required") => return Err(Failure::CopilotStorage),
            _ => return Err(Failure::CopilotLogin),
        }
        let (id, name) = identity(&done["account"])?;
        // authenticate saves the credential but does not set the user's CLI
        // default. Remember only its opaque account ID, by atomic replacement.
        let path = &self.selection;
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(path.parent().unwrap())?;
            let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
            let mut opts = fs::OpenOptions::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                opts.mode(0o600);
            }
            let mut file = opts.write(true).create_new(true).open(&tmp)?;
            let result = file
                .write_all(id.as_bytes())
                .and_then(|()| fs::rename(&tmp, path));
            if result.is_err() {
                let _ = fs::remove_file(tmp);
            }
            result
        };
        write().map_err(|_| Failure::CopilotStorage)?;
        Ok(name.to_owned())
    }

    fn account(&mut self) -> Result<(Option<String>, String), Failure> {
        match fs::read_to_string(&self.selection) {
            Ok(id) => {
                let accounts = self.call("account.list", json!({}))?;
                let (_, login) = accounts
                    .as_array()
                    .ok_or(Failure::Auth)?
                    .iter()
                    .filter_map(|v| identity(v).ok())
                    .find(|(key, _)| *key == id)
                    .ok_or(Failure::Auth)?;
                Ok((Some(id), login.to_owned()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Existing Copilot users keep their signed-in account until
                // they explicitly select another identity in Drift.
                let status = self.call("auth.getStatus", json!({}))?;
                if status["isAuthenticated"] != true
                    || !matches!(status["authType"].as_str(), None | Some("user"))
                {
                    return Err(Failure::Auth);
                }
                Ok((
                    None,
                    status["login"].as_str().unwrap_or_default().to_owned(),
                ))
            }
            Err(_) => Err(Failure::CopilotStorage),
        }
    }

    fn catalog(&mut self) -> Result<(String, Vec<String>), Failure> {
        let (account, _) = self.account()?;
        let dir = self.dir();
        let created = self.call(
            "session.create",
            json!({
                "workingDirectory":dir,"configDirectory":dir,"enableConfigDiscovery":false,
                "tools":{"availableTools":[],"excludedTools":["builtin:*","custom:*","mcp:*"]},
                "permissions":{"request":true},"events":{"streaming":true},
                "hooks":{"enableRepositoryHooks":false},"extensions":{"enabled":false},
                "mcp":{"servers":{},"enableApps":false},
                "state":{"enableCrossSessionStore":false,"infiniteSessions":{"enabled":false}}
            }),
        )?;
        let session = created["sessionId"].as_str().ok_or(Failure::Interrupted)?;
        if let Some(id) = account {
            self.call(
                "session.account.setActive",
                json!({"sessionId":session,"accountId":id}),
            )?;
        }
        let response = self.call("session.model.list", json!({"sessionId":session}))?;
        let models = response["list"]
            .as_array()
            .ok_or(Failure::Interrupted)?
            .iter()
            .filter(|m| m["policy"]["state"] != "disabled" && m["utility"] != true)
            .filter_map(|m| m["id"].as_str().map(str::to_owned))
            .collect();
        Ok((session.to_owned(), models))
    }
}

/// Perform an explicit browser login or a read-only status check. No session,
/// prompt, project context or model request is needed for either action.
///
/// # Errors
/// Returns a sanitized setup, account or transport failure.
pub fn setup(login: bool, cancel: &AtomicBool, open: impl FnOnce(&str)) -> Result<String, Failure> {
    let mut runtime = Runtime::start(login, cancel)?;
    if login {
        runtime.login(open)
    } else {
        runtime.account().map(|(_, name)| name)
    }
}

pub(crate) fn models(cancel: &AtomicBool) -> Result<Vec<String>, Failure> {
    Runtime::start(false, cancel)?
        .catalog()
        .map(|(_, models)| models)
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
        let mut runtime = Runtime::start(false, cancel)?;
        let (session, models) = runtime.catalog()?;
        if !models.contains(&request.model) {
            return Err(Failure::Model);
        }
        let switched = runtime.call(
            "session.model.switchTo",
            json!({"sessionId":session,"modelId":request.model,"requireAvailable":true}),
        )?;
        if switched["modelId"] != request.model || switched["deferred"] == true {
            return Err(Failure::Model);
        }
        let mut received = false;
        let result = runtime.listen(
            "session.sendAndWait",
            json!({"sessionId":session,"prompt":crate::prompt(request)?}),
            |params| {
                if params["sessionId"] != session {
                    return Ok(());
                }
                let event = &params["event"];
                let data = &event["data"];
                match event["type"].as_str() {
                    Some("assistant.message_delta") => {
                        let text = data["deltaContent"].as_str().ok_or(Failure::Interrupted)?;
                        if !text.is_empty() {
                            received = true;
                            send(Event::Text(text.to_owned()))?;
                        }
                    }
                    Some("assistant.usage") => {
                        if let (Some(input), Some(output)) =
                            (data["inputTokens"].as_u64(), data["outputTokens"].as_u64())
                        {
                            send(Event::Usage { input, output })?;
                        }
                    }
                    Some("session.error") => return Err(runtime::classify(data)),
                    Some(
                        "permission.requested" | "tool.execution_start" | "external_tool.requested",
                    ) => return Err(Failure::Unsupported),
                    _ => {}
                }
                Ok(())
            },
        )?;
        if result["aborted"] != false || result["response"]["type"] != "assistant.message" {
            return Err(Failure::Interrupted);
        }
        if !received {
            send(Event::Text(
                result["response"]["data"]["content"]
                    .as_str()
                    .ok_or(Failure::Interrupted)?
                    .to_owned(),
            ))?;
        }
        send(Event::Done)
    }
}
