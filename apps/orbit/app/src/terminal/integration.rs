//! Automatic shell integration: installs the hook scripts and sets up the
//! environment / arguments so zsh, bash, fish and PowerShell load them
//! after the user's own startup files. Nothing in the user's dotfiles is
//! touched.

use std::{collections::HashMap, path::PathBuf, sync::OnceLock};

const FILES: &[(&str, &str)] = &[
    ("zsh/.zshenv", include_str!("../../shell/zshenv.zsh")),
    ("zsh/.zprofile", include_str!("../../shell/zprofile.zsh")),
    ("zsh/.zshrc", include_str!("../../shell/zshrc.zsh")),
    ("zsh/.zlogin", include_str!("../../shell/zlogin.zsh")),
    ("orbit.zsh", include_str!("../../shell/orbit.zsh")),
    ("orbit.bash", include_str!("../../shell/orbit.bash")),
    (
        "data/fish/vendor_conf.d/orbit.fish",
        include_str!("../../shell/orbit.fish"),
    ),
    ("orbit.ps1", include_str!("../../shell/orbit.ps1")),
];

/// Write the scripts (once per run, only when changed). `None` if the
/// directory can't be written; integration is then skipped.
pub fn dir() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = dirs::data_local_dir()?
            .join("Orbit")
            .join("shell-integration");
        for (rel, body) in FILES {
            let path = dir.join(rel);
            if std::fs::read_to_string(&path).ok().as_deref() == Some(*body) {
                continue;
            }
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).ok()?;
            }
            if let Err(e) = univrs_core::paths::write_atomic(&path, body) {
                log::warn!("shell integration: {e}");
                return None;
            }
        }
        Some(dir)
    })
    .as_ref()
}

/// Prepare a local shell launch: set environment variables and return any
/// extra arguments for the shell. `program` is the shell that will run
/// (empty = the login shell).
pub fn apply(env: &mut HashMap<String, String>, program: &str) -> Vec<String> {
    let Some(dir) = dir() else { return vec![] };
    let name = if program.trim().is_empty() {
        std::env::var("SHELL").unwrap_or_default()
    } else {
        program.to_string()
    };
    let name = std::path::Path::new(name.trim())
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    env.insert(
        "ORBIT_SHELL_INTEGRATION_DIR".into(),
        dir.to_string_lossy().into_owned(),
    );
    match name.as_str() {
        "zsh" => {
            if let Ok(z) = std::env::var("ZDOTDIR") {
                env.insert("ORBIT_ZDOTDIR".into(), z);
            }
            env.insert(
                "ZDOTDIR".into(),
                dir.join("zsh").to_string_lossy().into_owned(),
            );
        }
        "bash" => {
            env.insert(
                "PROMPT_COMMAND".into(),
                r#" . "$ORBIT_SHELL_INTEGRATION_DIR/orbit.bash""#.into(),
            );
        }
        "fish" => {
            let base = std::env::var("XDG_DATA_DIRS")
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
            env.insert(
                "XDG_DATA_DIRS".into(),
                format!("{}:{base}", dir.join("data").to_string_lossy()),
            );
        }
        "pwsh" | "powershell" => {
            let script = dir.join("orbit.ps1");
            return vec![
                "-NoExit".into(),
                "-Command".into(),
                format!(". '{}'", script.to_string_lossy().replace('\'', "''")),
            ];
        }
        _ => {}
    }
    vec![]
}
