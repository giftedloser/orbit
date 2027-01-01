//! Tab titles that say what's there: the folder (and git branch) for an
//! idle shell, the command you typed (condensed) while something runs.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleKind {
    /// An idle shell: primary is the folder.
    Folder,
    /// Something running: primary is the condensed command.
    Command,
    /// A saved host, a program-set title, or the user's own name.
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TitleParts {
    pub primary: String,
    /// Shown dimmed beside the primary: the git branch, or the folder.
    pub secondary: Option<String>,
    pub kind: TitleKind,
    pub dir: Option<PathBuf>,
}

/// Qualify folders only when the same name refers to different directories.
/// Repeated tabs in one directory and explicit user titles stay untouched.
pub fn disambiguate(labels: &mut [TitleParts]) {
    if labels.len() < 2 {
        return;
    }
    let mut dirs = HashMap::new();
    let mut conflicts = std::collections::HashSet::new();
    for part in labels.iter().filter(|p| p.kind == TitleKind::Folder) {
        if let Some(dir) = &part.dir {
            let first = dirs.entry(&part.primary).or_insert(dir);
            if *first != dir {
                conflicts.insert(part.primary.clone());
            }
        }
    }
    for part in labels {
        if part.kind == TitleKind::Folder && conflicts.contains(&part.primary) {
            if let Some(dir) = &part.dir {
                part.primary = folder_with_parent(dir);
            }
        }
    }
}

impl TitleParts {
    pub fn plain(s: impl Into<String>) -> Self {
        TitleParts {
            primary: s.into(),
            secondary: None,
            kind: TitleKind::Other,
            dir: None,
        }
    }

    /// One line, for the window title and lists.
    pub fn joined(&self) -> String {
        match &self.secondary {
            Some(s) => format!("{} · {s}", self.primary),
            None => self.primary.clone(),
        }
    }
}

/// "orbit" for ~/src/orbit, "~" for home, "/" for the root.
pub fn folder_name(dir: &Path) -> String {
    if dirs::home_dir().as_deref() == Some(dir) {
        return "~".into();
    }
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| dir.to_string_lossy().into_owned())
}

/// "api/src": the folder with its parent, to tell same-named folders apart.
pub fn folder_with_parent(dir: &Path) -> String {
    match dir.parent().map(folder_name) {
        Some(parent) if parent != "/" => format!("{parent}/{}", folder_name(dir)),
        _ => folder_name(dir),
    }
}

const SSH_LIKE: &[&str] = &["ssh", "mosh", "telnet", "et", "autossh"];
/// ssh options that take a value (so the value isn't the host).
const SSH_ARG_FLAGS: &str = "BbcDEeFIiJLlmOoPpQRSWw";
const PREFIXES: &[&str] = &[
    "sudo",
    "doas",
    "time",
    "nice",
    "exec",
    "command",
    "env",
    "noglob",
    "nohup",
    "caffeinate",
];
const MAX: usize = 32;

/// The command as a short tab title: `RUST_LOG=debug cargo run --release
/// -p api` → `cargo run`; `ssh -p 2222 deploy@edge-1` → `ssh edge-1`;
/// `nvim src/main.rs` → `nvim main.rs`.
pub fn condense(command: &str) -> String {
    let tokens: Vec<String> = command
        .split_whitespace()
        .take_while(|t| !matches!(*t, "|" | "||" | "&&" | ";" | ">" | ">>" | "<" | "&"))
        .map(|t| t.trim_matches(|c| c == '"' || c == '\'').to_string())
        .filter(|t| !t.is_empty())
        .collect();
    let mut i = 0;
    let mut after_prefix = false;
    while i < tokens.len() {
        let t = &tokens[i];
        let assignment = t.contains('=') && !t.starts_with('-') && !t.contains('/');
        let prefix_flag = after_prefix && t.starts_with('-');
        if assignment || prefix_flag || PREFIXES.contains(&t.as_str()) {
            after_prefix |= PREFIXES.contains(&t.as_str());
            i += 1;
        } else {
            break;
        }
    }
    let Some(first) = tokens.get(i) else {
        return String::new();
    };
    let program = base(first);
    let rest = &tokens[i + 1..];

    let out = if SSH_LIKE.contains(&program.as_str()) {
        let mut host = None;
        let mut j = 0;
        while j < rest.len() {
            let t = &rest[j];
            if let Some(flags) = t.strip_prefix('-') {
                // "-p 2222" takes the next token; "-p2222" doesn't.
                if flags.len() == 1 && SSH_ARG_FLAGS.contains(flags) {
                    j += 1;
                }
            } else {
                host = Some(t.rsplit('@').next().unwrap_or(t).to_string());
                break;
            }
            j += 1;
        }
        match host {
            Some(h) => format!("{program} {h}"),
            None => program,
        }
    } else {
        let mut words = vec![program];
        for t in rest {
            if words.len() >= 3 {
                break;
            }
            if t.starts_with('-') {
                continue;
            }
            words.push(if t.contains('/') { base(t) } else { t.clone() });
        }
        words.join(" ")
    };
    if out.chars().count() > MAX {
        let s: String = out.chars().take(MAX - 1).collect();
        format!("{}…", s.trim_end())
    } else {
        out
    }
}

/// What sort of thing a command is, as a small icon for its tab.
pub fn glyph_for(command: &str) -> Option<crate::ui::Icon> {
    use crate::ui::Icon;
    let program = condense(command);
    let program = program.split(' ').next().unwrap_or("");
    Some(match program {
        "git" | "gh" | "lazygit" | "tig" | "gitui" => Icon::Branch,
        "ssh" | "mosh" | "telnet" | "et" | "autossh" => Icon::Plug,
        "vim" | "nvim" | "vi" | "hx" | "nano" | "emacs" | "micro" | "kak" => Icon::Edit,
        "top" | "htop" | "btop" | "btm" | "glances" | "watch" | "tail" => Icon::Pulse,
        "psql" | "mysql" | "sqlite3" | "redis-cli" | "mongosh" | "pgcli" => Icon::Database,
        "python" | "python3" | "ipython" | "node" | "irb" | "ghci" | "iex" | "lua" | "deno" => {
            Icon::Code
        }
        "cargo" | "npm" | "pnpm" | "yarn" | "bun" | "pip" | "pip3" | "uv" | "brew" | "make"
        | "docker" | "podman" | "kubectl" | "go" | "gradle" | "mvn" => Icon::Package,
        _ => return None,
    })
}

fn base(t: &str) -> String {
    let t = t.trim_end_matches('/');
    t.rsplit('/').next().unwrap_or(t).to_string()
}

/// The checked-out branch for a folder (or short commit when detached),
/// read straight from .git/HEAD; cached for a few seconds.
type BranchCache = Mutex<HashMap<PathBuf, (Instant, Option<String>)>>;

pub fn git_branch(dir: &Path) -> Option<String> {
    static CACHE: OnceLock<BranchCache> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Ok(c) = cache.lock() {
        if let Some((at, v)) = c.get(dir) {
            if at.elapsed() < Duration::from_secs(3) {
                return v.clone();
            }
        }
    }
    let v = read_branch(dir);
    if let Ok(mut c) = cache.lock() {
        if c.len() > 256 {
            c.clear();
        }
        c.insert(dir.to_path_buf(), (Instant::now(), v.clone()));
    }
    v
}

fn read_branch(dir: &Path) -> Option<String> {
    let (_, git_dir) = find_repo(dir)?;
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    parse_head(&head)
}

/// The repository around a folder: (work tree, git directory).
pub fn find_repo(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut d = Some(dir);
    while let Some(here) = d {
        let git = here.join(".git");
        let git_dir = if git.is_dir() {
            Some(git)
        } else if git.is_file() {
            // Worktrees and submodules: "gitdir: <path>".
            std::fs::read_to_string(&git).ok().and_then(|s| {
                let p = PathBuf::from(s.trim().strip_prefix("gitdir:")?.trim());
                Some(if p.is_absolute() { p } else { here.join(p) })
            })
        } else {
            None
        };
        if let Some(g) = git_dir {
            return Some((here.to_path_buf(), g));
        }
        d = here.parent();
    }
    None
}

fn parse_head(head: &str) -> Option<String> {
    let head = head.trim();
    if let Some(r) = head.strip_prefix("ref:") {
        let r = r.trim();
        return Some(r.strip_prefix("refs/heads/").unwrap_or(r).to_string());
    }
    (head.len() >= 7).then(|| head[..7].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn condenses_commands() {
        assert_eq!(condense("cargo build --release"), "cargo build");
        assert_eq!(
            condense("RUST_LOG=debug cargo run --release -p api"),
            "cargo run api"
        );
        assert_eq!(condense("npm run dev"), "npm run dev");
        assert_eq!(condense("sudo -E htop"), "htop");
        assert_eq!(condense("nvim src/main.rs"), "nvim main.rs");
        assert_eq!(
            condense("./scripts/deploy.sh production"),
            "deploy.sh production"
        );
        assert_eq!(
            condense("tail -f /var/log/system.log | grep err"),
            "tail system.log"
        );
        assert_eq!(
            condense("python3 -m http.server 8000"),
            "python3 http.server 8000"
        );
    }

    #[test]
    fn ssh_shows_the_host() {
        assert_eq!(condense("ssh deploy@192.0.2.21"), "ssh 192.0.2.21");
        assert_eq!(condense("ssh -p 2222 -i ~/.ssh/k edge-1"), "ssh edge-1");
        assert_eq!(condense("mosh core-switch"), "mosh core-switch");
        assert_eq!(condense("ssh"), "ssh");
    }

    #[test]
    fn long_commands_are_cut() {
        let c = condense("some-really-long-program-name another-very-long-argument");
        assert!(c.chars().count() <= MAX && c.ends_with('…'), "{c}");
    }

    #[test]
    fn heads() {
        assert_eq!(
            parse_head("ref: refs/heads/main\n").as_deref(),
            Some("main")
        );
        assert_eq!(
            parse_head("ref: refs/heads/feature/tabs").as_deref(),
            Some("feature/tabs")
        );
        assert_eq!(
            parse_head("1dab0ff3c2a9e8f7b6d5c4b3a2918273645f5e6d").as_deref(),
            Some("1dab0ff")
        );
    }

    #[test]
    fn commands_get_glyphs() {
        use crate::ui::Icon;
        assert_eq!(glyph_for("sudo -E htop"), Some(Icon::Pulse));
        assert_eq!(glyph_for("ssh -p 22 box"), Some(Icon::Plug));
        assert_eq!(glyph_for("RUST_LOG=x cargo run"), Some(Icon::Package));
        assert_eq!(glyph_for("/usr/bin/git status"), Some(Icon::Branch));
        assert_eq!(glyph_for("mystery"), None);
    }

    #[test]
    fn folder_names() {
        assert_eq!(folder_name(Path::new("/Users/x/src/orbit")), "orbit");
        assert_eq!(folder_name(Path::new("/")), "/");
        assert_eq!(folder_with_parent(Path::new("/Users/x/api/src")), "api/src");
        assert_eq!(folder_with_parent(Path::new("/src")), "src");
    }
}

#[test]
fn only_ambiguous_folders_get_qualified() {
    let folder = |dir: &str| TitleParts {
        primary: "src".into(),
        secondary: Some("main".into()),
        kind: TitleKind::Folder,
        dir: Some(dir.into()),
    };
    let mut labels = [
        folder("api/src"),
        folder("api/src"),
        TitleParts::plain("src"),
        folder("web/src"),
    ];
    disambiguate(&mut labels[..3]);
    assert_eq!(labels[0].primary, "src");
    disambiguate(&mut labels);
    assert_eq!(labels[0].primary, folder_with_parent(Path::new("api/src")));
    assert_ne!(labels[1].primary, labels[3].primary);
    assert_eq!(labels[2].primary, "src");
}
