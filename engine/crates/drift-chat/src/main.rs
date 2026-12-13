//! A single disposable, interactive session for both desktop shells.
//! The UI writes a draft, presents the preview, then sends a separate
//! confirmation. Closing the pipe or sending stop cancels the stream.
use drift_chat::{
    Context, Mode, Provider, Request,
    api::{Api, Service},
    copilot::Copilot,
};
use drift_gate::{
    git::Repo,
    permissions::{self, Action, Operation},
    sha256,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead as _, Read as _, Write as _},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    provider: String,
    model: String,
    mode: Mode,
    path: String,
    prompt: String,
    include_source: bool,
}

const INVALID: &str = "Check provider, model, file and prompt.";
const STALE: &str = "Context changed. Preview again.";
const ACCESS: &str = "External access is not permitted here.";
const NO_FILE: &str = "Choose a tracked text file under 64 KiB.";

fn emit(value: &Value) {
    println!("{value}");
    let _ = io::stdout().flush();
}

fn line() -> Result<String, &'static str> {
    let mut text = String::new();
    io::stdin()
        .lock()
        .take(262145)
        .read_line(&mut text)
        .map_err(|_| INVALID)?;
    if text.len() > 262144 {
        return Err(INVALID);
    }
    Ok(text)
}

fn session() -> Result<(), &'static str> {
    let input: Draft = serde_json::from_str(&line()?).map_err(|_| INVALID)?;
    if input.mode != Mode::Ask {
        return Err(INVALID);
    }
    let repo = Repo::discover(Path::new(".")).ok_or("Open a Git repository first.")?;
    let root = repo.root();
    let revision = repo
        .commit_of("HEAD")
        .map_err(|_| "Make a first commit before starting.")?;
    let path = input.path.trim();
    let mut files = Vec::new();
    let mut reference = String::new();
    if !path.is_empty() {
        let evidence = drift_gate::agent::inspect(&repo, &revision, path).map_err(|_| NO_FILE)?;
        let spec = format!("{revision}:{path}");
        let size = repo
            .git(&["--no-replace-objects", "cat-file", "-s", &spec])
            .map_err(|_| NO_FILE)?;
        if size.parse::<usize>().map_err(|_| NO_FILE)? > 65536 {
            return Err(NO_FILE);
        }
        reference = repo
            .git_raw(&["--no-replace-objects", "cat-file", "blob", &spec])
            .map_err(|_| NO_FILE)?;
        if reference.contains(['\0', '�']) {
            return Err(NO_FILE);
        }
        let mut selected = serde_json::to_string_pretty(&evidence).map_err(|_| INVALID)?;
        if input.include_source {
            selected.push_str("\nSource\n");
            selected.push_str(&reference);
        }
        files.push(Context {
            path: path.to_owned(),
            text: selected,
        });
    }
    let mut provider: Box<dyn Provider> = match input.provider.as_str() {
        "copilot" => Box::new(Copilot {
            model: input.model.clone(),
        }),
        "openai" => Box::new(Api {
            service: Service::OpenAi,
            model: input.model.clone(),
        }),
        "anthropic" => Box::new(Api {
            service: Service::Anthropic,
            model: input.model.clone(),
        }),
        _ => return Err(INVALID),
    };
    let request = Request {
        provider: input.provider,
        model: input.model,
        mode: input.mode,
        revision: revision.clone(),
        prompt: input.prompt,
        files,
    };
    let preview =
        drift_chat::review(&provider.capabilities(), &request).map_err(|e| e.message())?;
    let data = serde_json::to_vec(&request).map_err(|_| INVALID)?;
    let operation = Operation {
        action: Action::External,
        revision: &revision,
        path: if path.is_empty() { "@prompt" } else { path },
        proposed: &data,
    };
    let profile = permissions::personal().map_err(|_| ACCESS)?;
    let permission = permissions::review(root, &profile, &operation).map_err(|_| ACCESS)?;
    if permission.decision() != permissions::Decision::Ask {
        return Err(ACCESS);
    }
    let text = format!(
        "{}\n{}\n\n{}",
        root.display(),
        preview.summary(),
        drift_chat::prompt(&request).map_err(|e| e.message())?
    );
    emit(
        &json!({"preview":text,"revision":revision,"reference":reference,"path":path,"id":sha256::hex(&data)}),
    );
    if line()?.trim() != "send" {
        return Err("Request stopped.");
    }
    if repo.commit_of("HEAD").as_ref() != Ok(&revision) {
        return Err(STALE);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    thread::spawn(move || {
        let _ = line();
        flag.store(true, Ordering::Release);
    });
    permissions::execute(root, &profile, &operation, permission.confirm(), || {
        drift_chat::run(
            provider.as_mut(),
            &request,
            Some(preview.confirm()),
            &stop,
            |event| emit(&json!({"event":event})),
        )
    })
    .map_err(|_| ACCESS)?
    .map_err(|e| e.message())
}

fn main() {
    if let Err(error) = session() {
        emit(&json!({"error":error}));
        std::process::exit(2);
    }
}
