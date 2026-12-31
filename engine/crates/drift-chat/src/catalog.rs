//! Explicit model discovery. Only the service and loopback port cross
//! this boundary. Never send a draft, files or a chat prompt.
use crate::{
    Failure,
    api::{self, Service},
    copilot, local, process, valid_model,
};
use drift_lsp::client::EditorService;
use serde::Deserialize;
use std::{collections::BTreeSet, num::NonZeroU16, sync::atomic::AtomicBool};

#[derive(Deserialize)]
struct Page {
    data: Vec<Model>,
    #[serde(default)]
    has_more: bool,
    last_id: Option<String>,
}

#[derive(Deserialize)]
struct Model {
    id: String,
}

fn config(service: Service, key: &str, cursor: Option<&str>) -> Result<Vec<u8>, Failure> {
    let mut url = match service {
        Service::OpenAi => "https://api.openai.com/v1/models".to_owned(),
        Service::Anthropic => "https://api.anthropic.com/v1/models?limit=100".to_owned(),
    };
    if let Some(id) = cursor {
        if !matches!(service, Service::Anthropic) || !valid_model(id) {
            return Err(Failure::Invalid);
        }
        url.push_str("&after_id=");
        url.push_str(id);
    }
    Ok(format!(
        "url = \"{url}\"\n{}header = \"Accept: application/json\"\nmax-time = 15\n",
        api::headers(service, key)?
    )
    .into_bytes())
}

#[derive(Default)]
struct Response {
    status: bool,
    body: bool,
    json: String,
}

impl Response {
    fn line(&mut self, line: &str, local: bool) -> Result<(), Failure> {
        if self.body {
            self.json.push_str(line);
            self.json.push('\n');
        } else if !self.status {
            match line.split_ascii_whitespace().nth(1) {
                Some("200") => self.status = true,
                Some("401" | "403") => {
                    return Err(if local {
                        Failure::LocalAuth
                    } else {
                        Failure::Auth
                    });
                }
                Some("429") => return Err(Failure::Rate),
                _ => {
                    return Err(if local {
                        Failure::LocalOffline
                    } else {
                        Failure::Offline
                    });
                }
            }
        } else if line.is_empty() {
            self.body = true;
        }
        Ok(())
    }
}

fn page(service: EditorService<'_>, input: Vec<u8>, cancel: &AtomicBool) -> Result<Page, Failure> {
    let local = matches!(service, EditorService::LocalModels(_));
    let mut reply = Response::default();
    let result = process::lines(
        || service.spawn().map_err(|_| Failure::Offline),
        input,
        cancel,
        |line| reply.line(line, local),
    );
    if !reply.status && matches!(result, Err(Failure::Interrupted | Failure::Offline)) {
        return Err(if local {
            Failure::LocalOffline
        } else {
            Failure::Offline
        });
    }
    result?;
    serde_json::from_str(&reply.json).map_err(|_| Failure::Invalid)
}

fn hosted(service: Service, cancel: &AtomicBool) -> Result<Vec<String>, Failure> {
    let key = api::credential(service)?;
    pages(|cursor| {
        page(
            EditorService::Stream,
            config(service, &key, cursor)?,
            cancel,
        )
    })
}

fn pages(
    mut load: impl FnMut(Option<&str>) -> Result<Page, Failure>,
) -> Result<Vec<String>, Failure> {
    let mut ids = Vec::new();
    let mut seen = BTreeSet::new();
    let mut cursor = None;
    for _ in 0..20 {
        let reply = load(cursor.as_deref())?;
        ids.extend(reply.data.into_iter().map(|m| m.id));
        if !reply.has_more {
            return Ok(ids);
        }
        let id = reply.last_id.ok_or(Failure::Invalid)?;
        if !seen.insert(id.clone()) {
            return Err(Failure::Invalid);
        }
        cursor = Some(id);
    }
    Err(Failure::Invalid)
}

// Listing APIs can include images, audio and embeddings. The service
// still decides whether a particular model supports the chat endpoint.
fn selectable(provider: &str, id: &str) -> bool {
    if !valid_model(id) || (provider == "local" && !local::local_model(id)) {
        return false;
    }
    let lower = id.to_ascii_lowercase();
    if matches!(provider, "local" | "openai") && lower.contains("embedding") {
        return false;
    }
    provider != "openai"
        || ![
            "dall-e",
            "whisper",
            "tts-",
            "sora",
            "gpt-image",
            "chatgpt-image",
            "moderation",
            "realtime",
            "transcribe",
            "-audio",
            "-tts",
            "-instruct",
            "babbage",
            "davinci",
        ]
        .iter()
        .any(|part| lower.contains(part))
}

/// Fetch a bounded set of selectable model IDs for the chosen service.
///
/// # Errors
/// Invalid service or port, missing credentials, cancellation or malformed reply.
pub fn models(
    provider: &str,
    port: Option<NonZeroU16>,
    cancel: &AtomicBool,
) -> Result<Vec<String>, Failure> {
    let ids = match (provider, port) {
        ("local", Some(port)) => page(EditorService::LocalModels(port), vec![], cancel)?
            .data
            .into_iter()
            .map(|m| m.id)
            .collect(),
        ("openai", None) => hosted(Service::OpenAi, cancel)?,
        ("anthropic", None) => hosted(Service::Anthropic, cancel)?,
        ("copilot", None) => copilot::models(cancel)?,
        _ => return Err(Failure::Invalid),
    };
    let ids: BTreeSet<_> = ids
        .into_iter()
        .filter(|id| selectable(provider, id))
        .collect();
    if ids.len() > 2048 {
        return Err(Failure::Invalid);
    }
    Ok(ids.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogs_read_opaque_ids_and_follow_only_new_cursors() {
        let first = r#"{"data":[{"id":"claude-one","display_name":"First"}],"has_more":true,"last_id":"claude-one"}"#;
        let last = r#"{"data":[{"id":"claude-two"}],"has_more":false}"#;
        let ids = pages(|cursor| {
            Ok(serde_json::from_str(match cursor {
                None => first,
                Some("claude-one") => last,
                _ => panic!(),
            })
            .unwrap())
        })
        .unwrap();
        assert_eq!(ids, ["claude-one", "claude-two"]);
        assert_eq!(
            pages(|_| Ok(serde_json::from_str(first).unwrap())),
            Err(Failure::Invalid)
        );
        let open = pages(|cursor| {
            assert!(cursor.is_none());
            Ok(serde_json::from_str(
                r#"{"object":"list","data":[{"id":"gpt-test","owned_by":"org"}]}"#,
            )
            .unwrap())
        })
        .unwrap();
        assert_eq!(open, ["gpt-test"]);
    }

    #[test]
    fn fixed_catalog_urls_and_headers_never_include_chat_data() {
        let open = String::from_utf8(config(Service::OpenAi, "test-key", None).unwrap()).unwrap();
        assert!(
            open.contains("https://api.openai.com/v1/models\"")
                && open.contains("Authorization: Bearer test-key")
        );
        let claude =
            String::from_utf8(config(Service::Anthropic, "test-key", Some("claude-test")).unwrap())
                .unwrap();
        assert!(
            claude.contains("https://api.anthropic.com/v1/models?limit=100&after_id=claude-test")
        );
        assert!(claude.contains("x-api-key: test-key") && claude.contains("anthropic-version:"));
        assert!(!open.contains("data-binary") && !claude.contains("data-binary"));
        assert!(config(Service::Anthropic, "test-key", Some("x\"\nurl = secret")).is_err());
        assert!(config(Service::OpenAi, "bad\nkey", None).is_err());
    }
    #[test]
    fn catalog_filters_non_chat_ids_and_sanitizes_errors() {
        for id in [
            "text-embedding-3-small",
            "gpt-image-1",
            "gpt-realtime",
            "whisper-1",
            "tts-1",
            "omni-moderation-latest",
        ] {
            assert!(!selectable("openai", id));
        }
        assert!(selectable("openai", "ft:gpt-test:org::xyz"));
        assert!(selectable("local", "qwen3:8b"));
        let mut r = Response::default();
        assert_eq!(r.line("HTTP/2 403 secret", false), Err(Failure::Auth));
        assert_eq!(r.line("HTTP/1.1 401 secret", true), Err(Failure::LocalAuth));
        assert_eq!(r.line("HTTP/2 429 secret", false), Err(Failure::Rate));
    }
}
