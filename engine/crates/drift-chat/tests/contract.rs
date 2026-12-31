//! Synthetic transports only. A provider cannot execute a tool request.
use drift_chat::*;
use std::sync::atomic::{AtomicBool, Ordering};

struct Fake {
    calls: usize,
    name: &'static str,
    online: bool,
    tools: bool,
}

impl Provider for Fake {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            provider: self.name.into(),
            models: vec!["local".into()],
            streaming: true,
            tools: self.tools,
            usage: true,
        }
    }
    fn stream(
        &mut self,
        _: &Request,
        _: &AtomicBool,
        send: &mut dyn FnMut(Event) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        self.calls += 1;
        if !self.online {
            return Err(Failure::Offline);
        }
        send(Event::Text(
            if self.name == "blank" { " \n" } else { "hello" }.into(),
        ))?;
        if self.tools {
            send(Event::Tool {
                name: "inspect".into(),
                input: serde_json::json!({}),
            })?;
        }
        send(Event::Usage {
            input: 10,
            output: 2,
        })?;
        send(Event::Done)
    }
}

fn request() -> Request {
    Request {
        provider: "scripted".into(),
        local_port: None,
        model: "local".into(),
        mode: Mode::Ask,
        revision: "abc".into(),
        prompt: "what is this?".into(),
        project: vec![],
        files: vec![Context {
            path: "lib.py".into(),
            text: "example".into(),
        }],
    }
}

#[test]
fn cancellation_missing_consent_changed_payload_and_unavailable_model_never_send() {
    let mut p = Fake {
        calls: 0,
        name: "scripted",
        online: true,
        tools: false,
    };
    let mut req = request();
    let cancel = AtomicBool::new(false);
    let caps = p.capabilities();
    let preview = review(&caps, &req).unwrap();
    assert!(preview.summary().contains("scripted") && preview.summary().contains("lib.py"));
    assert_eq!(
        run(&mut p, &req, None, &cancel, |_| {}),
        Err(Failure::Consent)
    );
    let yes = preview.confirm();
    req.files[0].text.push('X');
    assert_eq!(
        run(&mut p, &req, Some(yes), &cancel, |_| {}),
        Err(Failure::Consent)
    );
    let yes = review(&caps, &req).unwrap().confirm();
    cancel.store(true, Ordering::Release);
    assert_eq!(
        run(&mut p, &req, Some(yes), &cancel, |_| {}),
        Err(Failure::Cancelled)
    );
    req.model = "other".into();
    assert!(matches!(review(&caps, &req), Err(Failure::Model)));
    assert_eq!(p.calls, 0);
}

#[test]
fn approval_covers_read_only_project_excerpts_too() {
    let mut provider = Fake {
        calls: 0,
        name: "scripted",
        online: true,
        tools: false,
    };
    let mut req = request();
    req.project.push(Context {
        path: "README.md".into(),
        text: "Introduction".into(),
    });
    let approval = review(&provider.capabilities(), &req).unwrap().confirm();
    req.project[0].text.push('!');
    assert_eq!(
        run(
            &mut provider,
            &req,
            Some(approval),
            &AtomicBool::new(false),
            |_| {}
        ),
        Err(Failure::Consent)
    );
    req.project[0].path = ".env".into();
    assert!(matches!(
        review(&provider.capabilities(), &req),
        Err(Failure::Invalid)
    ));
    assert_eq!(provider.calls, 0);
}

#[test]
fn text_and_usage_stream_but_tools_cannot_run_in_ask() {
    let mut p = Fake {
        calls: 0,
        name: "scripted",
        online: true,
        tools: false,
    };
    let req = request();
    let cancel = AtomicBool::new(false);
    let mut events = Vec::new();
    let yes = review(&p.capabilities(), &req).unwrap().confirm();
    run(&mut p, &req, Some(yes), &cancel, |e| events.push(e)).unwrap();
    assert_eq!(
        events,
        vec![
            Event::Text("hello".into()),
            Event::Usage {
                input: 10,
                output: 2
            },
            Event::Done
        ]
    );
    p.tools = true;
    let yes = review(&p.capabilities(), &req).unwrap().confirm();
    assert_eq!(
        run(&mut p, &req, Some(yes), &cancel, |e| assert!(!matches!(
            e,
            Event::Tool { .. }
        ))),
        Err(Failure::Unsupported)
    );
}

#[test]
fn offline_and_cancelled_streams_do_not_report_completion() {
    let mut p = Fake {
        calls: 0,
        name: "scripted",
        online: false,
        tools: false,
    };
    let req = request();
    let cancel = AtomicBool::new(false);
    let yes = review(&p.capabilities(), &req).unwrap().confirm();
    assert_eq!(
        run(&mut p, &req, Some(yes), &cancel, |_| panic!()),
        Err(Failure::Offline)
    );
    p.online = true;
    let yes = review(&p.capabilities(), &req).unwrap().confirm();
    let mut events = Vec::new();
    assert_eq!(
        run(&mut p, &req, Some(yes), &cancel, |e| {
            events.push(e);
            cancel.store(true, Ordering::Release);
        }),
        Err(Failure::Cancelled)
    );
    assert_eq!(events.len(), 1);
    assert_ne!(Failure::Auth.message(), Failure::Rate.message());
}

#[test]
fn provider_by_mode_matrix_has_no_implicit_or_reusable_approval() {
    let stop = AtomicBool::new(false);
    for name in ["copilot", "openai", "anthropic", "local"] {
        for mode in [Mode::Plan, Mode::Ask, Mode::Edit, Mode::Agent] {
            let mut fake = Fake {
                calls: 0,
                name,
                online: true,
                tools: false,
            };
            let mut req = request();
            req.mode = mode;
            req.provider = name.into();
            if name == "local" {
                req.local_port = std::num::NonZeroU16::new(1234);
            }
            let preview = review(&fake.capabilities(), &req);
            if mode == Mode::Plan {
                assert!(
                    preview.is_err(),
                    "Local plan cannot be dispatched to {name}"
                );
                continue;
            }
            let approval = preview.unwrap().confirm();
            req.files.clear();
            assert_eq!(
                run(&mut fake, &req, Some(approval), &stop, |_| panic!()),
                Err(Failure::Consent)
            );
            let approval = review(&fake.capabilities(), &req).unwrap().confirm();
            let mut events = vec![];
            run(&mut fake, &req, Some(approval), &stop, |e| events.push(e)).unwrap();
            assert_eq!(events.last(), Some(&Event::Done));
            assert_eq!(fake.calls, 1);
        }
    }
}

#[test]
fn changing_loopback_destination_invalidates_consent() {
    let mut fake = Fake {
        calls: 0,
        name: "local",
        online: true,
        tools: false,
    };
    let mut req = request();
    req.provider = "local".into();
    req.local_port = std::num::NonZeroU16::new(1234);
    let approved = review(&fake.capabilities(), &req).unwrap().confirm();
    req.local_port = std::num::NonZeroU16::new(11434);
    assert_eq!(
        run(
            &mut fake,
            &req,
            Some(approved),
            &AtomicBool::new(false),
            |_| panic!()
        ),
        Err(Failure::Consent)
    );
    assert_eq!(fake.calls, 0);
}

#[test]
fn an_empty_ask_never_reports_success_or_creates_a_turn() {
    let mut p = Fake {
        calls: 0,
        name: "blank",
        online: true,
        tools: false,
    };
    let mut req = request();
    req.provider = "blank".into();
    let yes = review(&p.capabilities(), &req).unwrap().confirm();
    let mut events = Vec::new();
    let result = run(&mut p, &req, Some(yes), &AtomicBool::new(false), |e| {
        events.push(e)
    });
    assert!(result.unwrap_err().message().contains("no text"));
    assert!(!events.contains(&Event::Done));
}

#[test]
fn provider_errors_point_to_the_right_settings() {
    assert!(!Failure::Offline.provider_message("copilot").contains("SDK"));
    assert!(
        Failure::CopilotSdkMissing
            .provider_message("copilot")
            .contains("Reinstall Drift")
    );
    assert!(
        Failure::Auth
            .provider_message("copilot")
            .contains("Sign in with GitHub")
    );
    for api in ["anthropic", "openai"] {
        let message = Failure::Auth.provider_message(api);
        assert!(message.contains("API key"));
        assert!(message.contains(if cfg!(target_os = "macos") {
            "Keychain"
        } else {
            "keyring"
        }));
    }
    assert!(Failure::LocalOffline.message().contains("Settings > AI"));
}
