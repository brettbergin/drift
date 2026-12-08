//! Where drift's files are on Linux: the language packs, their built
//! grammars, the icons, and the settings folder.

use std::path::{Path, PathBuf};

/// Where the packs and grammars are, and how that was decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resources {
    /// The language packs (`packs/` in the repository).
    pub packs: PathBuf,
    /// Their built grammars (`build/grammars` after `make grammars`).
    pub grammars: PathBuf,
    /// The file icons (`icons/` in the repository).
    pub icons: PathBuf,
    /// What drift gets language servers from (`servers/` in the
    /// repository, holding `npm`, drift's own lockfile).
    pub servers: PathBuf,
    /// The licenses of what drift is built from (`THIRD_PARTY_NOTICES.txt`
    /// at the top of the repository, `share/drift` installed).
    pub notices: PathBuf,
}

/// Finds drift's resources. In order: `DRIFT_RESOURCES` naming a folder
/// that holds `packs`, `grammars` and `icons`; an installed layout,
/// `../share/drift` beside the executable (what a Flatpak or an AppImage
/// has); and a checkout of the repository, `source_root`, for builds run
/// from it. `env` reads an environment variable.
#[must_use]
pub fn find_resources(
    env: impl Fn(&str) -> Option<String>,
    executable: Option<&Path>,
    source_root: &Path,
) -> Resources {
    let laid_out = |root: &Path| Resources {
        packs: root.join("packs"),
        grammars: root.join("grammars"),
        icons: root.join("icons"),
        servers: root.join("servers"),
        notices: root.join("THIRD_PARTY_NOTICES.txt"),
    };
    if let Some(root) = env("DRIFT_RESOURCES").filter(|value| !value.is_empty()) {
        return laid_out(Path::new(&root));
    }
    if let Some(share) = executable
        .and_then(Path::parent)
        .and_then(Path::parent)
        .map(|prefix| prefix.join("share/drift"))
        .filter(|share| share.join("packs").is_dir())
    {
        return laid_out(&share);
    }
    Resources {
        packs: source_root.join("packs"),
        grammars: source_root.join("build/grammars"),
        icons: source_root.join("icons"),
        servers: source_root.join("servers"),
        notices: source_root.join("THIRD_PARTY_NOTICES.txt"),
    }
}

/// The folder drift keeps what it gets for itself in (the language
/// servers of `server_supply`): `DRIFT_DATA_DIR`, or
/// `$XDG_DATA_HOME/drift`, or `~/.local/share/drift`. The Mac's is
/// `~/Library/Application Support/drift`.
#[must_use]
pub fn data_dir(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name: &str| env(name).filter(|value| !value.is_empty());
    if let Some(dir) = set("DRIFT_DATA_DIR") {
        return Some(PathBuf::from(dir));
    }
    if let Some(dir) = set("XDG_DATA_HOME") {
        return Some(Path::new(&dir).join("drift"));
    }
    set("HOME").map(|home| Path::new(&home).join(".local/share/drift"))
}

/// The folder drift's settings files are in: `DRIFT_CONFIG_DIR`, or
/// `$XDG_CONFIG_HOME/drift`, or `~/.config/drift` (docs/config.md).
#[must_use]
pub fn config_dir(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name: &str| env(name).filter(|value| !value.is_empty());
    if let Some(dir) = set("DRIFT_CONFIG_DIR") {
        return Some(PathBuf::from(dir));
    }
    if let Some(dir) = set("XDG_CONFIG_HOME") {
        return Some(Path::new(&dir).join("drift"));
    }
    set("HOME").map(|home| Path::new(&home).join(".config/drift"))
}

/// The folder drift keeps what it remembers between runs in (the
/// recents, the session): the folder of `DRIFT_SESSION_FILE` when that
/// is set (as on the Mac, so that a test keeps to a folder of its own),
/// or `$XDG_STATE_HOME/drift`, or `~/.local/state/drift`.
#[must_use]
pub fn state_dir(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name: &str| env(name).filter(|value| !value.is_empty());
    if let Some(file) = set("DRIFT_SESSION_FILE") {
        return Path::new(&file).parent().map(Path::to_path_buf);
    }
    if let Some(dir) = set("XDG_STATE_HOME") {
        return Some(Path::new(&dir).join("drift"));
    }
    set("HOME").map(|home| Path::new(&home).join(".local/state/drift"))
}

/// The folder a file's project is: the nearest folder above it that is
/// a git repository's (has `.git`), or else the folder the file is in.
/// What the file finder looks through for a window on no folder.
#[must_use]
pub fn project_folder(file: &Path) -> Option<PathBuf> {
    let folder = file.parent()?;
    folder
        .ancestors()
        .find(|above| above.join(".git").exists())
        .unwrap_or(folder)
        .to_path_buf()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn what_drift_gets_is_kept_in_xdg_data() {
        let env = |name: &str| match name {
            "XDG_DATA_HOME" => Some("/x".to_owned()),
            "HOME" => Some("/h".to_owned()),
            _ => None,
        };
        assert_eq!(data_dir(env), Some(PathBuf::from("/x/drift")));
        let home = |name: &str| (name == "HOME").then(|| "/h".to_owned());
        assert_eq!(data_dir(home), Some(PathBuf::from("/h/.local/share/drift")));
        let own = |name: &str| (name == "DRIFT_DATA_DIR").then(|| "/d".to_owned());
        assert_eq!(data_dir(own), Some(PathBuf::from("/d")));
        assert_eq!(
            find_resources(no_env, None, Path::new("/src/drift")).servers,
            Path::new("/src/drift/servers")
        );
    }

    #[test]
    fn a_checkout_is_the_fallback() {
        let found = find_resources(no_env, None, Path::new("/src/drift"));
        assert_eq!(found.packs, Path::new("/src/drift/packs"));
        assert_eq!(found.grammars, Path::new("/src/drift/build/grammars"));
        assert_eq!(found.icons, Path::new("/src/drift/icons"));
        assert_eq!(
            found.notices,
            Path::new("/src/drift/THIRD_PARTY_NOTICES.txt")
        );
    }

    #[test]
    fn state_is_kept_beside_the_session_or_in_xdg_state() {
        let env = |name: &str| match name {
            "XDG_STATE_HOME" => Some("/s".to_owned()),
            "HOME" => Some("/h".to_owned()),
            _ => None,
        };
        assert_eq!(state_dir(env), Some(PathBuf::from("/s/drift")));
        let home = |name: &str| (name == "HOME").then(|| "/h".to_owned());
        assert_eq!(
            state_dir(home),
            Some(PathBuf::from("/h/.local/state/drift"))
        );
        let session =
            |name: &str| (name == "DRIFT_SESSION_FILE").then(|| "/t/session.json".to_owned());
        assert_eq!(state_dir(session), Some(PathBuf::from("/t")));
    }

    #[test]
    fn the_environment_wins() {
        let env = |name: &str| (name == "DRIFT_RESOURCES").then(|| "/opt/drift".to_owned());
        let found = find_resources(env, None, Path::new("/src/drift"));
        assert_eq!(found.grammars, Path::new("/opt/drift/grammars"));
        assert_eq!(
            found.notices,
            Path::new("/opt/drift/THIRD_PARTY_NOTICES.txt")
        );
    }

    #[test]
    fn an_installed_layout_is_beside_the_executable() {
        let prefix = std::env::temp_dir().join(format!("drift-places-{}", std::process::id()));
        std::fs::create_dir_all(prefix.join("share/drift/packs")).expect("folders");
        let found = find_resources(no_env, Some(&prefix.join("bin/drift")), Path::new("/src"));
        assert_eq!(found.packs, prefix.join("share/drift/packs"));
        std::fs::remove_dir_all(&prefix).expect("clean up");
    }

    #[test]
    fn settings_follow_xdg() {
        let env = |name: &str| match name {
            "XDG_CONFIG_HOME" => Some("/x".to_owned()),
            "HOME" => Some("/home/a".to_owned()),
            _ => None,
        };
        assert_eq!(config_dir(env), Some(PathBuf::from("/x/drift")));
        let env = |name: &str| (name == "HOME").then(|| "/home/a".to_owned());
        assert_eq!(
            config_dir(env),
            Some(PathBuf::from("/home/a/.config/drift"))
        );
    }

    #[test]
    fn a_file_s_project_is_its_repository_or_its_folder() {
        let root = std::env::temp_dir().join(format!("drift-project-{}", std::process::id()));
        std::fs::create_dir_all(root.join("repo/.git")).expect("folders");
        std::fs::create_dir_all(root.join("repo/src/deep")).expect("folders");
        std::fs::create_dir_all(root.join("loose")).expect("folders");
        assert_eq!(
            project_folder(&root.join("repo/src/deep/a.rs")),
            Some(root.join("repo"))
        );
        assert_eq!(
            project_folder(&root.join("loose/a.txt")),
            Some(root.join("loose"))
        );
        std::fs::remove_dir_all(&root).expect("clean up");
    }
}
