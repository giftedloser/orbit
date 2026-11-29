//! What the shell's folder is in git, and on GitHub. Everything that runs a
//! process runs off the UI thread and is called rarely; the remote comes
//! straight from `.git/config`. GitHub answers come through the `gh` CLI,
//! so Orbit never holds a token of its own.

use crate::{studio::find_program, terminal::title};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

/// A changed file: the status letter it shows with, and its path.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub code: char,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub branch: String,
    pub detached: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: u32,
    pub modified: u32,
    pub untracked: u32,
    pub conflicts: u32,
    /// The first few changes, for the menu.
    pub files: Vec<Change>,
}

impl Status {
    pub fn dirty(&self) -> u32 {
        self.staged + self.modified + self.untracked + self.conflicts
    }
}

const MAX_FILES: usize = 12;

/// `git status --porcelain=v2 --branch`.
pub fn parse_status(out: &str) -> Status {
    let mut s = Status::default();
    let mut oid = "";
    let push = |s: &mut Status, code: char, path: &str| {
        if s.files.len() < MAX_FILES {
            s.files.push(Change {
                code,
                path: path.to_string(),
            });
        }
    };
    for line in out.lines() {
        if let Some(rest) = line.strip_prefix("# branch.") {
            let (key, value) = rest.split_once(' ').unwrap_or((rest, ""));
            match key {
                "oid" => oid = value,
                "head" if value == "(detached)" => s.detached = true,
                "head" => s.branch = value.to_string(),
                "upstream" => s.upstream = Some(value.to_string()),
                "ab" => {
                    let mut it = value.split(' ');
                    let mut num = |p: char| {
                        it.next()
                            .and_then(|v| v.strip_prefix(p))
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0)
                    };
                    s.ahead = num('+');
                    s.behind = num('-');
                }
                _ => {}
            }
            continue;
        }
        let mut fields = line.splitn(2, ' ');
        let kind = fields.next().unwrap_or("");
        let rest = fields.next().unwrap_or("");
        match kind {
            "1" | "2" => {
                let xy: Vec<char> = rest.chars().take(2).collect();
                let (x, y) = (
                    xy.first().copied().unwrap_or('.'),
                    xy.get(1).copied().unwrap_or('.'),
                );
                s.staged += (x != '.') as u32;
                s.modified += (y != '.') as u32;
                // Past the status and six hashes/modes (plus a score for renames).
                let skip = if kind == "1" { 7 } else { 8 };
                let path = rest.splitn(skip + 1, ' ').nth(skip).unwrap_or("");
                let path = path.split('\t').next().unwrap_or(path);
                push(&mut s, if y != '.' { y } else { x }, path);
            }
            "u" => {
                s.conflicts += 1;
                let path = rest.splitn(10, ' ').nth(9).unwrap_or("");
                push(&mut s, 'U', path);
            }
            "?" => {
                s.untracked += 1;
                push(&mut s, '?', rest);
            }
            _ => {}
        }
    }
    if s.detached {
        s.branch = oid.chars().take(7).collect();
    }
    s
}

/// A repository on GitHub, and the links into it.
#[derive(Clone, Debug, PartialEq)]
pub struct GitHub {
    pub owner: String,
    pub name: String,
}

/// Escape for a URL path; slashes stay.
fn path_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl GitHub {
    /// From a remote URL. Other hosts aren't GitHub, and aren't guessed at.
    pub fn from_remote(url: &str) -> Option<GitHub> {
        let url = url.trim();
        let rest = url
            .strip_prefix("git@github.com:")
            .or_else(|| url.strip_prefix("ssh://git@github.com/"))
            .or_else(|| url.strip_prefix("https://github.com/"))
            .or_else(|| url.strip_prefix("http://github.com/"))
            .or_else(|| url.strip_prefix("git://github.com/"))
            .or_else(|| {
                // https://user:token@github.com/o/r
                let after = url.strip_prefix("https://")?;
                let (auth, path) = after.split_once('/')?;
                auth.ends_with("@github.com").then_some(path)
            })?;
        let rest = rest.trim_end_matches('/');
        let rest = rest.strip_suffix(".git").unwrap_or(rest);
        let (owner, name) = rest.split_once('/')?;
        let ok = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        (ok(owner) && ok(name)).then(|| GitHub {
            owner: owner.to_string(),
            name: name.to_string(),
        })
    }

    pub fn url(&self) -> String {
        format!("https://github.com/{}/{}", self.owner, self.name)
    }
    pub fn issue(&self, n: u32) -> String {
        // GitHub redirects /issues/N to /pull/N when that's what it is.
        format!("{}/issues/{n}", self.url())
    }
    pub fn commit(&self, sha: &str) -> String {
        format!("{}/commit/{}", self.url(), path_escape(sha))
    }
    pub fn tree(&self, branch: &str) -> String {
        format!("{}/tree/{}", self.url(), path_escape(branch))
    }
    pub fn blob(&self, branch: &str, rel: &str, line: Option<u32>) -> String {
        let anchor = line.map(|l| format!("#L{l}")).unwrap_or_default();
        format!(
            "{}/blob/{}/{}{anchor}",
            self.url(),
            path_escape(branch),
            path_escape(rel)
        )
    }
    pub fn compare(&self, branch: &str) -> String {
        format!("{}/compare/{}?expand=1", self.url(), path_escape(branch))
    }
    pub fn actions(&self) -> String {
        format!("{}/actions", self.url())
    }
}

/// `origin`'s URL (or else the first remote's) from a git config file.
pub fn remote_url(config: &str) -> Option<String> {
    let mut section: Option<String> = None;
    let mut first = None;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            section = line
                .strip_prefix("[remote \"")
                .and_then(|l| l.strip_suffix("\"]"))
                .map(str::to_string);
        } else if let (Some(name), Some((key, value))) = (&section, line.split_once('=')) {
            if key.trim() == "url" {
                let value = value.trim().to_string();
                if name == "origin" {
                    return Some(value);
                }
                first.get_or_insert(value);
            }
        }
    }
    first
}

/// The GitHub repository `dir` belongs to. Reads one small file.
pub fn github_of(dir: &Path) -> Option<GitHub> {
    let (_, git_dir) = title::find_repo(dir)?;
    // A linked worktree keeps its config in the main repository.
    let common = std::fs::read_to_string(git_dir.join("commondir"))
        .ok()
        .map(|c| git_dir.join(c.trim()))
        .unwrap_or(git_dir);
    let config = std::fs::read_to_string(common.join("config")).ok()?;
    GitHub::from_remote(&remote_url(&config)?)
}

/// `src/main.rs:12:5` → (`src/main.rs`, 12).
pub fn split_line(target: &str) -> (&str, Option<u32>) {
    // From the right: a Windows path has a colon of its own.
    let number = |t: &str| -> Option<(usize, u32)> {
        let (head, tail) = t.rsplit_once(':')?;
        Some((head.len(), tail.parse().ok()?))
    };
    let Some((end, last)) = number(target) else {
        return (target, None);
    };
    match number(&target[..end]) {
        Some((path_end, line)) => (&target[..path_end], Some(line)),
        None => (&target[..end], Some(last)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Checks {
    None,
    Passing,
    Pending(u32),
    Failing(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PullRequest {
    pub number: u32,
    pub title: String,
    pub url: String,
    pub draft: bool,
    pub merged: bool,
    pub closed: bool,
    pub checks: Checks,
    pub approved: bool,
}

/// `gh pr view --json number,title,url,isDraft,state,statusCheckRollup,reviewDecision`.
pub fn parse_pr(json: &str) -> Option<PullRequest> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let text = |k: &str| v.get(k).and_then(|t| t.as_str()).unwrap_or("");
    let (mut failing, mut pending, mut seen) = (0, 0, 0);
    for c in v
        .get("statusCheckRollup")
        .and_then(|c| c.as_array())
        .into_iter()
        .flatten()
    {
        seen += 1;
        let field = |k: &str| c.get(k).and_then(|f| f.as_str()).unwrap_or("");
        // Check runs have status + conclusion; old commit statuses have state.
        let verdict = match field("conclusion") {
            "" => field("state"),
            other => other,
        };
        match verdict {
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => {}
            "FAILURE" | "ERROR" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED"
            | "STARTUP_FAILURE" => failing += 1,
            _ => pending += 1,
        }
    }
    let checks = match (failing, pending, seen) {
        (0, 0, 0) => Checks::None,
        (0, 0, _) => Checks::Passing,
        (0, p, _) => Checks::Pending(p),
        (f, ..) => Checks::Failing(f),
    };
    Some(PullRequest {
        number: v.get("number")?.as_u64()? as u32,
        title: text("title").to_string(),
        url: text("url").to_string(),
        draft: v.get("isDraft").and_then(|d| d.as_bool()).unwrap_or(false),
        merged: text("state") == "MERGED",
        closed: text("state") == "CLOSED",
        checks,
        approved: text("reviewDecision") == "APPROVED",
    })
}

/// More than any status or pull request prints; past it the run counts as failed.
const MAX_OUTPUT: u64 = 16 << 20;

/// Run with a deadline: a stuck network mustn't hold anything up, and a
/// stuck process mustn't outlive it.
fn run(mut c: Command, wait: Duration) -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c.stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    let mut child = c.spawn().ok()?;
    let stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let read = stdout.take(MAX_OUTPUT).read_to_end(&mut out);
        let _ = tx.send(read.map(|_| out));
    });
    let deadline = Instant::now() + wait;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    // A helper the process left behind can hold the pipe open.
    let out = rx.recv_timeout(Duration::from_millis(200)).ok()?.ok()?;
    status
        .success()
        .then(|| String::from_utf8_lossy(&out).into_owned())
}

/// The repository around `dir`, right now. Blocks; call off the UI thread.
pub fn read_status(dir: &Path) -> Option<(PathBuf, Status)> {
    let (root, _) = title::find_repo(dir)?;
    let mut c = Command::new(find_program("git")?);
    // Status runs by itself, so it mustn't take the index lock from a
    // command you run, and a repository you've only cd'd into mustn't get
    // to run anything through its own config.
    c.env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["-c", "core.fsmonitor=false", "-C"])
        .arg(&root)
        .args(["status", "--porcelain=v2", "--branch"]);
    let out = run(c, Duration::from_secs(5))?;
    Some((root, parse_status(&out)))
}

/// The pull request for the checked-out branch. Blocks on the network.
pub fn read_pr(root: &Path) -> Option<PullRequest> {
    let mut c = Command::new(find_program("gh")?);
    c.current_dir(root)
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .args([
            "pr",
            "view",
            "--json",
            "number,title,url,isDraft,state,statusCheckRollup,reviewDecision",
        ]);
    parse_pr(&run(c, Duration::from_secs(10))?)
}

/// A folder as breadcrumbs: `~`, `src`, `orbit`, each with its own path.
/// Only the last `keep` show; a leading `…` stands for the rest.
pub fn crumbs(dir: &Path, home: Option<&Path>, keep: usize) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    let mut at = Some(dir);
    while let Some(d) = at {
        if home == Some(d) {
            out.push(("~".into(), d.to_path_buf()));
            break;
        }
        match d.file_name() {
            Some(n) => out.push((n.to_string_lossy().into_owned(), d.to_path_buf())),
            None => out.push((d.to_string_lossy().into_owned(), d.to_path_buf())),
        }
        at = d.parent();
    }
    out.reverse();
    if out.len() > keep + 1 {
        let start = out.len() - keep;
        let hidden = out[start - 1].1.clone();
        let mut short = vec![("…".to_string(), hidden)];
        short.extend(out.drain(start..));
        return short;
    }
    out
}

/// Quote a path for a POSIX shell line.
pub fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

/// What to type to `cd` into `dir` at an idle prompt of `program` ("" is
/// the login shell): clear the line, change directory, press Enter. Each
/// shell quotes differently, and clears its line with a different key.
pub fn cd_line(dir: &Path, program: &str) -> String {
    // Split on both separators, whatever the OS: settings may hold either.
    let file = program.rsplit(['/', '\\']).next().unwrap_or("");
    let name = file
        .strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"))
        .unwrap_or(file)
        .to_ascii_lowercase();
    let s = dir.to_string_lossy();
    match name.as_str() {
        // cmd: double quotes (a path can't contain one); Esc clears the line.
        "cmd" => format!("\x1b cd /d \"{s}\"\r"),
        // PowerShell doubles single quotes. On Windows its line editor
        // clears on Esc; elsewhere it's in Emacs mode, where Ctrl+U does.
        "pwsh" | "powershell" => {
            let clear = if cfg!(windows) { "\x1b" } else { "\x15" };
            format!(
                "{clear} Set-Location -LiteralPath '{}'\r",
                s.replace('\'', "''")
            )
        }
        _ => format!("\x15 cd {}\r", shell_quote(dir)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "\
# branch.oid 1dab0ff3c2a9e8f7b6d5c4b3a2918273645f5e6d
# branch.head feature/tabs
# branch.upstream origin/feature/tabs
# branch.ab +2 -1
1 .M N... 100644 100644 100644 aaa bbb src/main.rs
1 M. N... 100644 100644 100644 aaa bbb src/two words.rs
2 R. N... 100644 100644 100644 aaa bbb R100 src/new.rs\tsrc/old.rs
u UU N... 100644 100644 100644 100644 aaa bbb ccc src/conflict.rs
? notes.txt
";

    #[test]
    fn reads_status() {
        let s = parse_status(STATUS);
        assert_eq!(s.branch, "feature/tabs");
        assert_eq!(s.upstream.as_deref(), Some("origin/feature/tabs"));
        assert_eq!((s.ahead, s.behind), (2, 1));
        assert_eq!((s.staged, s.modified), (2, 1));
        assert_eq!((s.untracked, s.conflicts), (1, 1));
        assert_eq!(s.dirty(), 5);
        let paths: Vec<_> = s.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "src/main.rs",
                "src/two words.rs",
                "src/new.rs",
                "src/conflict.rs",
                "notes.txt"
            ]
        );
        assert_eq!(s.files[0].code, 'M');
        assert_eq!(s.files[3].code, 'U');
        assert_eq!(s.files[4].code, '?');
    }

    #[test]
    fn detached_head_shows_the_commit() {
        let s = parse_status("# branch.oid 1dab0ff3c2a9\n# branch.head (detached)\n");
        assert!(s.detached);
        assert_eq!(s.branch, "1dab0ff");
    }

    #[test]
    fn file_list_is_capped_but_counts_are_not() {
        let many: String = (0..40).map(|i| format!("? f{i}\n")).collect();
        let s = parse_status(&many);
        assert_eq!(s.untracked, 40);
        assert_eq!(s.files.len(), MAX_FILES);
    }

    #[test]
    fn github_remotes() {
        let want = Some(GitHub {
            owner: "giftedloser".into(),
            name: "univrs".into(),
        });
        for url in [
            "git@github.com:giftedloser/univrs.git",
            "git@github.com:giftedloser/univrs",
            "https://github.com/giftedloser/univrs.git",
            "https://github.com/giftedloser/univrs/",
            "ssh://git@github.com/giftedloser/univrs.git",
            "https://x-access-token:abc@github.com/giftedloser/univrs.git",
        ] {
            assert_eq!(GitHub::from_remote(url), want, "{url}");
        }
        assert_eq!(GitHub::from_remote("git@gitlab.com:a/b.git"), None);
        assert_eq!(GitHub::from_remote("https://github.com.evil.com/a/b"), None);
        assert_eq!(GitHub::from_remote("https://evil.com/github.com/a/b"), None);
        assert_eq!(GitHub::from_remote("https://github.com/a"), None);
    }

    #[test]
    fn links() {
        let g = GitHub::from_remote("git@github.com:o/r.git").unwrap();
        assert_eq!(g.issue(12), "https://github.com/o/r/issues/12");
        assert_eq!(g.commit("1dab0ff"), "https://github.com/o/r/commit/1dab0ff");
        assert_eq!(
            g.blob("feature/x", "src/two words.rs", Some(12)),
            "https://github.com/o/r/blob/feature/x/src/two%20words.rs#L12"
        );
        assert_eq!(
            g.compare("fix#1"),
            "https://github.com/o/r/compare/fix%231?expand=1"
        );
    }

    #[test]
    fn config_prefers_origin() {
        let c = "[core]\n\tbare = false\n[remote \"fork\"]\n\turl = git@github.com:me/r.git\n\
                 [remote \"origin\"]\n\turl = git@github.com:o/r.git\n\tfetch = x\n";
        assert_eq!(remote_url(c).as_deref(), Some("git@github.com:o/r.git"));
        let only = "[remote \"fork\"]\n\turl = git@github.com:me/r.git\n";
        assert_eq!(remote_url(only).as_deref(), Some("git@github.com:me/r.git"));
        assert_eq!(remote_url("[branch \"a\"]\n\turl = nope\n"), None);
    }

    #[test]
    fn pr_checks() {
        let json = |rollup: &str| {
            format!(
                r#"{{"number":128,"title":"T","url":"u","isDraft":false,"state":"OPEN","reviewDecision":"APPROVED","statusCheckRollup":[{rollup}]}}"#
            )
        };
        let ok = r#"{"status":"COMPLETED","conclusion":"SUCCESS"}"#;
        let run = r#"{"status":"IN_PROGRESS","conclusion":""}"#;
        let bad = r#"{"status":"COMPLETED","conclusion":"FAILURE"}"#;
        let old = r#"{"state":"PENDING"}"#;
        let check = |r: &str| parse_pr(&json(r)).unwrap().checks;
        assert_eq!(check(""), Checks::None);
        assert_eq!(check(ok), Checks::Passing);
        assert_eq!(check(&format!("{ok},{run}")), Checks::Pending(1));
        assert_eq!(check(&format!("{ok},{old}")), Checks::Pending(1));
        assert_eq!(check(&format!("{run},{bad}")), Checks::Failing(1));
        let pr = parse_pr(&json(ok)).unwrap();
        assert_eq!(pr.number, 128);
        assert!(pr.approved && !pr.draft && !pr.merged);
        assert_eq!(parse_pr("not json"), None);
    }

    #[test]
    fn line_numbers_come_off_paths() {
        assert_eq!(split_line("src/main.rs:12:5"), ("src/main.rs", Some(12)));
        assert_eq!(split_line("src/main.rs:12"), ("src/main.rs", Some(12)));
        assert_eq!(split_line("src/main.rs"), ("src/main.rs", None));
        assert_eq!(
            split_line(r"C:\src\main.rs:12:5"),
            (r"C:\src\main.rs", Some(12))
        );
        assert_eq!(split_line(r"C:\src\main.rs"), (r"C:\src\main.rs", None));
    }

    #[test]
    fn crumbs_from_home() {
        let c = crumbs(
            Path::new("/Users/x/src/orbit"),
            Some(Path::new("/Users/x")),
            4,
        );
        let names: Vec<_> = c.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["~", "src", "orbit"]);
        assert_eq!(c[1].1, Path::new("/Users/x/src"));
    }

    #[test]
    fn crumbs_outside_home_and_long() {
        let c = crumbs(Path::new("/var/log"), Some(Path::new("/Users/x")), 4);
        let names: Vec<_> = c.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["/", "var", "log"]);
        let c = crumbs(Path::new("/a/b/c/d/e/f"), None, 3);
        let names: Vec<_> = c.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["…", "d", "e", "f"]);
        assert_eq!(c[0].1, Path::new("/a/b/c"));
    }

    #[test]
    fn quoting_survives_quotes() {
        assert_eq!(shell_quote(Path::new("/a b/it's")), r"'/a b/it'\''s'");
    }

    #[test]
    fn cd_line_suits_each_shell() {
        let dir = Path::new(r"C:\Users\me\it's here Ω");
        assert_eq!(
            cd_line(dir, r"C:\Windows\System32\cmd.exe"),
            "\x1b cd /d \"C:\\Users\\me\\it's here Ω\"\r"
        );
        assert!(cd_line(dir, "pwsh.exe")
            .ends_with(" Set-Location -LiteralPath 'C:\\Users\\me\\it''s here Ω'\r"));
        assert_eq!(
            cd_line(Path::new("/a b/it's"), ""),
            "\x15 cd '/a b/it'\\''s'\r"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_stuck_process_is_stopped_at_the_deadline() {
        let mark = format!("{}", 7000 + std::process::id() % 1000);
        let mut c = Command::new("sleep");
        c.arg(&mark);
        let start = Instant::now();
        assert_eq!(run(c, Duration::from_millis(50)), None);
        assert!(start.elapsed() < Duration::from_secs(2));
        let left = Command::new("pgrep")
            .args(["-f", &format!("^sleep {mark}$")])
            .output()
            .unwrap();
        assert!(left.stdout.is_empty(), "the process should be gone");
    }

    #[cfg(unix)]
    #[test]
    fn output_comes_back_and_failure_is_none() {
        let mut ok = Command::new("printf");
        ok.arg("hello");
        assert_eq!(run(ok, Duration::from_secs(5)).as_deref(), Some("hello"));
        assert_eq!(run(Command::new("false"), Duration::from_secs(5)), None);
    }
}
