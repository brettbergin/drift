//! Only the opt-in recovery command writes unsaved named buffers. A
//! live window holds an exclusive file lock. After an interruption the
//! OS releases it and another window can open copies as untitled tabs.
use super::*;
use std::{
    fs::{self, File},
    io::{Read, Write},
};

#[derive(Default)]
pub struct Recovery {
    files: Vec<(PathBuf, File)>,
    versions: Vec<(u64, u64)>,
}
const LIMIT: u64 = 32 * 1024 * 1024;
fn folder(base: &Path) -> Answer<PathBuf> {
    let root = base.with_file_name("recovery");
    #[cfg(windows)]
    drift_kernel::win_file::private::directory(&root, true).map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    Ok(root)
}

impl Recovery {
    pub fn clear(&mut self) -> Answer {
        self.versions.clear();
        while let Some((path, _)) = self.files.last() {
            fs::remove_file(path).map_err(|e| e.to_string())?;
            self.files.pop();
        }
        Ok(())
    }

    pub fn checkpoint(&mut self, base: &Path, e: &mut Editor) -> Answer {
        let versions: Vec<_> = e
            .tabs
            .iter()
            .filter(|t| t.dirty && !t.binary && !t.loading)
            .map(|t| (t.view, t.revision))
            .collect();
        if versions.is_empty() {
            return self.clear();
        }
        if self.versions == versions {
            return Ok(());
        }
        let too_large = "Recovery limit reached. Save your changes to a file.";
        if versions.len() > 128 {
            return Err(too_large.into());
        }
        let mut buffers = Vec::new();
        let mut size = 0;
        for &(view, _) in &versions {
            let text = e.run(
                "doc.text",
                serde_json::json!({"view":view,"start":0,"end":DRAFT_LIMIT+1}),
            )?;
            let text = text
                .as_str()
                .filter(|s| s.len() <= DRAFT_LIMIT as usize)
                .ok_or(too_large)?;
            size += text.len();
            if size > LIMIT as usize {
                return Err(too_large.into());
            }
            buffers.push(text.to_owned());
        }
        let bytes = serde_json::to_vec(&buffers).map_err(|e| e.to_string())?;
        if bytes.len() > LIMIT as usize {
            return Err(too_large.into());
        }
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = folder(base)?.join(drift_shell::session::new_draft_name(
            (id << 32) ^ u128::from(std::process::id()),
        ));
        let temp = path.with_extension("tmp");
        #[cfg(windows)]
        let mut file =
            drift_kernel::win_file::private::create_file(&temp).map_err(|e| e.to_string())?;
        #[cfg(not(windows))]
        let mut file = File::create_new(&temp).map_err(|e| e.to_string())?;
        let mut commit = || -> std::io::Result<()> {
            file.lock()?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&temp, &path)
        };
        if let Err(error) = commit() {
            let _ = fs::remove_file(temp);
            return Err(error.to_string());
        }
        let cleanup = self.clear();
        self.files.push((path, file));
        self.versions = versions;
        cleanup
    }
    pub fn restore(&mut self, base: &Path, e: &mut Editor) -> Answer<usize> {
        let mut count = 0;
        let mut total = 0;
        for entry in fs::read_dir(folder(base)?)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            let path = entry.path();
            if !drift_shell::session::is_draft_name(&entry.file_name().to_string_lossy())
                || !entry.file_type().is_ok_and(|t| t.is_file())
                || self.files.iter().any(|f| f.0 == path)
            {
                continue;
            }
            #[cfg(windows)]
            if drift_kernel::win_file::private::file(&path).is_err() {
                continue;
            }
            let Ok(mut file) = File::options().read(true).write(true).open(&path) else {
                continue;
            };
            if file.try_lock().is_err() {
                continue;
            }
            let mut data = Vec::new();
            if Read::by_ref(&mut file)
                .take(LIMIT + 1)
                .read_to_end(&mut data)
                .is_err()
                || data.len() > LIMIT as usize
            {
                continue;
            }
            let Ok(buffers) = serde_json::from_slice::<Vec<String>>(&data) else {
                continue;
            };
            if count + buffers.len() > 128
                || total + data.len() > LIMIT as usize
                || buffers.iter().any(|t| t.len() > DRAFT_LIMIT as usize)
            {
                continue;
            }
            for text in buffers {
                e.blank()?;
                e.insert(&text)?;
                count += 1;
            }
            total += data.len();
            self.files.push((path, file));
            self.versions.clear();
        }
        Ok(count)
    }
}
