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
    write_with(path, contents, false)
}

/// `write_atomic` for a file only you should read (saved scrollback, the
/// host list, shell startup files): mode 0600 on macOS and Linux from the
/// first byte. Windows keeps per-user app data owner-only already.
pub fn write_private(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    write_with(path, contents, true)
}

/// Make an existing file readable only by you (0600) on macOS and Linux,
/// for one written before Orbit did that. Nothing on Windows.
pub fn make_private(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path)?.permissions().mode() & 0o777;
        if mode != 0o600 {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn write_with(path: &std::path::Path, contents: &str, private: bool) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // A name of its own: writers may overlap, and a shared one could be
    // renamed into place half written.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("{}.{id}.tmp", std::process::id()));
    let done = write_new(&tmp, contents, private).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// Create `path` (it must not exist) holding `contents`; 0600 from the
/// start when `private` on Unix.
fn write_new(path: &std::path::Path, contents: &str, private: bool) -> std::io::Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    opts.open(path)?.write_all(contents.as_bytes())
}

#[cfg(test)]
mod write_tests {
    use super::write_atomic;

    #[test]
    fn private_files_are_owner_only() {
        let dir = std::env::temp_dir().join(format!("orbit-private-{}", std::process::id()));
        let path = dir.join("session.json");
        super::write_private(&path, "{}").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode =
                |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&path), 0o600);
            // A file written the old way is tightened, and stays so when
            // written again.
            let old = dir.join("hosts.toml");
            write_atomic(&old, "x").unwrap();
            std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o644)).unwrap();
            super::make_private(&old).unwrap();
            assert_eq!(mode(&old), 0o600);
            super::write_private(&old, "y").unwrap();
            assert_eq!(mode(&old), 0o600);
        }
        super::make_private(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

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
