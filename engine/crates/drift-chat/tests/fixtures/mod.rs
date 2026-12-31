use std::{
    fs,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
};

pub fn install(root: &Path) -> (PathBuf, PathBuf) {
    let helper = root.join("bin/drift-chat");
    fs::create_dir_all(helper.parent().unwrap()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_drift-chat"), &helper).unwrap();
    let runtime = if cfg!(target_os = "linux") {
        root.join("libexec/drift/copilot-runtime")
    } else {
        root.join("bin/copilot-runtime")
    };
    (helper, runtime)
}

pub fn install_runtime(runtime: &Path) {
    fs::create_dir_all(runtime.parent().unwrap()).unwrap();
    fs::write(runtime, include_str!("copilot-runtime.py")).unwrap();
    fs::set_permissions(runtime, fs::Permissions::from_mode(0o755)).unwrap();
}
