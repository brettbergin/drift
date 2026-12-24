//! Provision outside the message pump. Resume only the original command
//! in the same file and project, with the same caret and document revision.
use super::*;
use drift_shell::server_supply::{self, Provide};
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(crate) struct Pending {
    binding: workflows::Binding,
    path: Option<PathBuf>,
    workspace: Option<u64>,
    language: String,
    name: String,
    request: &'static str,
    args: Value,
    result: Receiver<Answer<Vec<String>>>,
}

impl Editor {
    pub(super) fn fetch_server(
        &mut self,
        missing: &Value,
        provide: Provide,
        request: &'static str,
        args: Value,
    ) -> Answer {
        if self.supply.is_some() {
            return Err("A language server is already being installed.".into());
        }
        let root = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or("No local application data folder.")?
            .join("Drift/servers");
        let program = word(&missing["program"]).to_string();
        let name = word(&missing["name"]).to_string();
        let (tx, result) = mpsc::channel();
        let install = missing["install"].as_str().map(str::to_string);
        std::thread::Builder::new()
            .name("language-server-setup".into())
            .spawn(move || {
                let outcome = drift_kernel::win_file::private::directory(&root, true)
                    .map_err(|err| format!("Cannot prepare the language server folder. {err}"))
                    .and_then(|()| {
                        server_supply::windows::get(&root, &provide, &program).map_err(|why| {
                            server_supply::notice(&program, install.as_deref(), &why)
                        })
                    });
                let _ = tx.send(outcome);
            })
            .map_err(|err| err.to_string())?;
        self.notice = format!("Getting {name} for this user…");
        self.supply = Some(Pending {
            binding: self.binding(),
            path: self.tab().path.clone(),
            workspace: self.workspace,
            language: self.tab().language.clone(),
            name,
            request,
            args,
            result,
        });
        Ok(())
    }
    pub(super) fn poll_supply(&mut self) -> Answer<bool> {
        let Some(pending) = &self.supply else {
            return Ok(false);
        };
        let result = match pending.result.try_recv() {
            Err(TryRecvError::Empty) => return Ok(false),
            Err(TryRecvError::Disconnected) => Err("Server setup stopped.".into()),
            Ok(got) => got,
        };
        let pending = self.supply.take().unwrap();
        let command = result?;
        self.engine.supply_language_server(&pending.name, command);
        if self.language_servers
            && self.options.get_servers
            && pending.binding == self.binding()
            && pending.workspace == self.workspace
            && pending.path == self.tab().path
            && pending.language == self.tab().language
            && self.job.is_none()
        {
            self.language_ready(pending.request, pending.args, false)?;
        } else {
            self.notice = format!(
                "{} is ready. Request again in the original file.",
                pending.name
            );
        }
        Ok(true)
    }
}
