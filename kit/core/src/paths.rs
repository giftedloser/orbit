use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

/// Where Orbit keeps its files.
///
/// * macOS / Linux: `~/.config/orbit` (dotfile friendly, easy to version)
/// * Windows: `%APPDATA%\Orbit`
///
/// `ORBIT_CONFIG_DIR` overrides it (demos and tests).
pub fn config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("ORBIT_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Orbit")
    }
    #[cfg(not(windows))]
    {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".config")
            .join("orbit")
    }
}

pub fn settings_file() -> PathBuf {
    config_dir().join("settings.toml")
}

pub fn scripts_file() -> PathBuf {
    config_dir().join("scripts.toml")
}

pub fn hosts_file() -> PathBuf {
    config_dir().join("hosts.toml")
}

pub fn themes_dir() -> PathBuf {
    config_dir().join("themes")
}

pub fn state_file() -> PathBuf {
    config_dir().join("state.toml")
}

/// Expand a leading `~` to the home directory.
pub fn expand_tilde(p: &str) -> PathBuf {
    if p == "~" {
        return dirs::home_dir().unwrap_or_default();
    }
    if let Some(rest) = p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        return dirs::home_dir().unwrap_or_default().join(rest);
    }
    PathBuf::from(p)
}

/// Write a file atomically (write to temp then rename) so a crash never
/// leaves a half-written config behind.
pub fn write_atomic(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // A name of its own: writers may overlap, and a shared one could be
    // renamed into place half written.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("{}.{id}.tmp", std::process::id()));
    let done = std::fs::write(&tmp, contents).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

#[cfg(test)]
mod write_tests {
    use super::write_atomic;

    #[test]
    fn overlapping_writes_leave_one_whole_file_and_no_scraps() {
        let dir = std::env::temp_dir().join(format!("orbit-write-{}", std::process::id()));
        let path = dir.join("session.json");
        let threads: Vec<_> = (0..8u8)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let text = char::from(b'a' + i).to_string().repeat(200_000);
                    for _ in 0..20 {
                        write_atomic(&path, &text).unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.len(), 200_000);
        assert!(text.bytes().all(|c| c == text.as_bytes()[0]));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
