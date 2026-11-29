//! The saved scripts library.
//!
//! A script is a command (or several lines) you run often. Bodies can contain
//! parameters that are asked for at run time:
//!
//! * `{{name}}`            — required value
//! * `{{name:default}}`    — value with a default
//! * `{{!name}}`           — secret value: masked here, not stored by Orbit
//!
//! Stored in `~/.config/orbit/scripts.toml`.

use crate::paths;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Script {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub description: String,
    pub body: String,
    /// Press Enter after inserting (run it). When false the text is placed at
    /// the prompt for you to review.
    #[serde(default = "yes")]
    pub run: bool,
    /// Ask for confirmation before running (for anything destructive).
    #[serde(default)]
    pub confirm: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub uses: u32,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub default: Option<String>,
    pub secret: bool,
}

impl Script {
    pub fn new(
        name: impl Into<String>,
        folder: impl Into<String>,
        body: impl Into<String>,
    ) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            folder: folder.into(),
            description: String::new(),
            body: body.into(),
            run: true,
            confirm: false,
            tags: vec![],
            uses: 0,
        }
    }

    pub fn params(&self) -> Vec<Param> {
        parse_params(&self.body)
    }

    pub fn has_secret(&self) -> bool {
        self.params().iter().any(|p| p.secret)
    }

    /// Substitute parameter values. Missing values fall back to their default
    /// (or an empty string).
    pub fn render(&self, values: &[(String, String)]) -> String {
        render(&self.body, values)
    }
}

pub fn parse_params(body: &str) -> Vec<Param> {
    let mut out: Vec<Param> = Vec::new();
    for (inner, _) in placeholders(body) {
        let Some(p) = parse_placeholder(inner) else {
            continue;
        };
        if let Some(existing) = out.iter_mut().find(|q| q.name == p.name) {
            // A parameter has one field even when it appears several times.
            // Any secret occurrence must mask that field and every preview.
            existing.secret |= p.secret;
        } else {
            out.push(p);
        }
    }
    out
}

pub fn render(body: &str, values: &[(String, String)]) -> String {
    let mut result = String::with_capacity(body.len());
    let mut last = 0;
    for (inner, range) in placeholders(body) {
        result.push_str(&body[last..range.start]);
        let Some(p) = parse_placeholder(inner) else {
            // Not one of ours (e.g. docker's `{{.Names}}`): keep it verbatim.
            result.push_str(&body[range.clone()]);
            last = range.end;
            continue;
        };
        let v = values
            .iter()
            .find(|(k, _)| *k == p.name)
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
            .or(p.default)
            .unwrap_or_default();
        result.push_str(&v);
        last = range.end;
    }
    result.push_str(&body[last..]);
    result
}

/// Only `{{name}}`, `{{name:default}}` and `{{!name}}` where `name` is an
/// identifier count as parameters, so Go/Jinja templates pass through.
fn parse_placeholder(inner: &str) -> Option<Param> {
    let inner = inner.trim();
    let (secret, inner) = match inner.strip_prefix('!') {
        Some(rest) => (true, rest),
        None => (false, inner),
    };
    let (name, default) = match inner.split_once(':') {
        Some((n, d)) => (n.trim(), Some(d.to_string())),
        None => (inner, None),
    };
    let mut chars = name.chars();
    let valid = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    valid.then(|| Param {
        name: name.to_string(),
        default,
        secret,
    })
}

/// Yields `(inner, full_range)` for each `{{ … }}`.
fn placeholders(body: &str) -> Vec<(&str, std::ops::Range<usize>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(start) = body[i..].find("{{") {
        let s = i + start;
        match body[s + 2..].find("}}") {
            Some(end) => {
                let e = s + 2 + end;
                out.push((&body[s + 2..e], s..e + 2));
                i = e + 2;
            }
            None => break,
        }
    }
    out
}

pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0);
    format!(
        "{:x}{:04x}",
        t,
        COUNTER.fetch_add(1, Ordering::Relaxed) & 0xffff
    )
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScriptLibrary {
    #[serde(default, rename = "script")]
    pub scripts: Vec<Script>,
    /// A failed load must never turn an edit into an overwrite of the source.
    #[serde(skip)]
    load_error: Option<String>,
}

impl ScriptLibrary {
    pub fn load() -> (Self, Option<String>) {
        Self::load_from(&paths::scripts_file())
    }

    fn load_from(path: &std::path::Path) -> (Self, Option<String>) {
        let result = match std::fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<ScriptLibrary>(&text) {
                Ok(lib) => return (lib, None),
                Err(e) => format!("scripts.toml: {}", e.message()),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let lib = Self::starter();
                let error = lib
                    .save_to(path)
                    .err()
                    .map(|e| format!("scripts.toml: {e}"));
                return (lib, error);
            }
            Err(e) => format!("scripts.toml: {e}"),
        };
        (
            Self {
                load_error: Some(result.clone()),
                ..Self::default()
            },
            Some(result),
        )
    }

    pub fn save(&self) -> anyhow::Result<()> {
        self.save_to(&paths::scripts_file())
    }

    fn save_to(&self, path: &std::path::Path) -> anyhow::Result<()> {
        if let Some(error) = &self.load_error {
            anyhow::bail!("{error}. Fix the file and restart Orbit before saving scripts");
        }
        let text = format!(
            "# Orbit scripts library. Parameters: {{{{name}}}}, {{{{name:default}}}}, {{{{!secret}}}}\n\n{}",
            toml::to_string_pretty(self)?
        );
        paths::write_atomic(path, &text)?;
        Ok(())
    }

    pub fn folders(&self) -> Vec<String> {
        let mut f: Vec<String> = self.scripts.iter().map(|s| s.folder.clone()).collect();
        f.sort_by_key(|a| a.to_lowercase());
        f.dedup();
        f
    }

    pub fn get(&self, id: &str) -> Option<&Script> {
        self.scripts.iter().find(|s| s.id == id)
    }

    pub fn upsert(&mut self, script: Script) {
        match self.scripts.iter_mut().find(|s| s.id == script.id) {
            Some(existing) => *existing = script,
            None => self.scripts.push(script),
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.scripts.retain(|s| s.id != id);
    }

    pub fn bump(&mut self, id: &str) {
        if let Some(s) = self.scripts.iter_mut().find(|s| s.id == id) {
            s.uses = s.uses.saturating_add(1);
        }
    }

    /// A useful starting library so the panel is never an empty promise.
    pub fn starter() -> Self {
        let mut v = Vec::new();
        let mut add =
            |name: &str, folder: &str, desc: &str, body: &str, run: bool, confirm: bool| {
                let mut s = Script::new(name, folder, body);
                s.description = desc.into();
                s.run = run;
                s.confirm = confirm;
                v.push(s);
            };
        #[cfg(not(windows))]
        {
            add(
                "Listening ports",
                "System",
                "Which process owns which port",
                "lsof -nP -iTCP -sTCP:LISTEN",
                true,
                false,
            );
            add(
                "Kill port",
                "System",
                "Free up a port",
                "lsof -ti tcp:{{port:3000}} | xargs kill -9",
                true,
                true,
            );
            add(
                "Disk usage here",
                "System",
                "Largest items in the current directory",
                "du -sh * .[!.]* 2>/dev/null | sort -h | tail -20",
                true,
                false,
            );
            add(
                "Top by CPU",
                "System",
                "",
                "ps -Ao pid,pcpu,pmem,comm -r | head -15",
                true,
                false,
            );
            add(
                "Find file",
                "System",
                "Find files by name below here",
                "find . -iname '*{{name}}*' -not -path '*/node_modules/*' 2>/dev/null | head -50",
                true,
                false,
            );
            add(
                "Public IP",
                "Network",
                "",
                "curl -s https://ifconfig.me; echo",
                true,
                false,
            );
            add(
                "Ping sweep",
                "Network",
                "Ping a host N times",
                "ping -c {{count:5}} {{host}}",
                true,
                false,
            );
            add(
                "Trace route",
                "Network",
                "",
                "traceroute -n {{host}}",
                true,
                false,
            );
            add(
                "DNS lookup",
                "Network",
                "",
                "dig +short {{name}} {{type:A}}",
                true,
                false,
            );
            add(
                "HTTP headers",
                "Network",
                "",
                "curl -sSIL {{url}}",
                true,
                false,
            );
            add(
                "Copy SSH key to host",
                "SSH",
                "Install your public key on a server",
                "ssh-copy-id -i ~/.ssh/id_ed25519.pub {{user}}@{{host}}",
                true,
                false,
            );
            add(
                "New SSH key",
                "SSH",
                "",
                "ssh-keygen -t ed25519 -C \"{{comment}}\"",
                true,
                false,
            );
            add(
                "Port forward",
                "SSH",
                "Local port forward through a host",
                "ssh -N -L {{local:8080}}:{{target:localhost}}:{{remote:80}} {{host}}",
                true,
                false,
            );
            add(
                "Docker: running",
                "Docker",
                "",
                "docker ps --format 'table {{.Names}}\\t{{.Status}}\\t{{.Ports}}'",
                true,
                false,
            );
            add(
                "Docker: prune",
                "Docker",
                "Remove stopped containers, dangling images, unused networks",
                "docker system prune -f",
                true,
                true,
            );
            add(
                "Docker: shell into",
                "Docker",
                "",
                "docker exec -it {{container}} sh",
                true,
                false,
            );
        }
        #[cfg(windows)]
        {
            add(
                "Listening ports",
                "System",
                "",
                "Get-NetTCPConnection -State Listen | Sort-Object LocalPort | Format-Table LocalAddress,LocalPort,OwningProcess",
                true,
                false,
            );
            add(
                "Kill port",
                "System",
                "Free up a port",
                "Get-NetTCPConnection -LocalPort {{port:3000}} | ForEach-Object { Stop-Process -Id $_.OwningProcess -Force }",
                true,
                true,
            );
            add(
                "Top by CPU",
                "System",
                "",
                "Get-Process | Sort-Object CPU -Descending | Select-Object -First 15",
                true,
                false,
            );
            add(
                "Find file",
                "System",
                "",
                "Get-ChildItem -Recurse -Filter '*{{name}}*' -ErrorAction SilentlyContinue | Select-Object -First 50 FullName",
                true,
                false,
            );
            add(
                "Public IP",
                "Network",
                "",
                "(Invoke-RestMethod https://ifconfig.me/ip)",
                true,
                false,
            );
            add(
                "Ping",
                "Network",
                "",
                "Test-Connection {{host}} -Count {{count:5}}",
                true,
                false,
            );
            add(
                "Trace route",
                "Network",
                "",
                "tracert -d {{host}}",
                true,
                false,
            );
            add(
                "DNS lookup",
                "Network",
                "",
                "Resolve-DnsName {{name}} -Type {{type:A}}",
                true,
                false,
            );
            add(
                "Flush DNS",
                "Network",
                "",
                "ipconfig /flushdns",
                true,
                false,
            );
            add(
                "New SSH key",
                "SSH",
                "",
                "ssh-keygen -t ed25519 -C \"{{comment}}\"",
                true,
                false,
            );
            add(
                "Port forward",
                "SSH",
                "",
                "ssh -N -L {{local:8080}}:{{target:localhost}}:{{remote:80}} {{host}}",
                true,
                false,
            );
        }
        add(
            "Status + log",
            "Git",
            "Where am I?",
            "git status -sb && git log --oneline -n 8 --decorate",
            true,
            false,
        );
        add(
            "Undo last commit",
            "Git",
            "Keep the changes, drop the commit",
            "git reset --soft HEAD~1",
            true,
            true,
        );
        add(
            "New branch",
            "Git",
            "",
            "git switch -c {{branch}}",
            true,
            false,
        );
        add(
            "Amend no-edit",
            "Git",
            "",
            "git commit --amend --no-edit",
            true,
            false,
        );
        #[cfg(not(windows))]
        add(
            "Clean merged branches",
            "Git",
            "Delete local branches already merged into main",
            "git branch --merged {{base:main}} | grep -vE '^\\*|{{base:main}}' | xargs -n 1 git branch -d",
            true,
            true,
        );
        #[cfg(windows)]
        add(
            "Clean merged branches",
            "Git",
            "Delete local branches already merged into main",
            "git for-each-ref --format='%(refname:short)' --merged {{base:main}} refs/heads/ | Where-Object { $_ -ne '{{base:main}}' } | ForEach-Object { git branch -d -- $_ }",
            true,
            true,
        );
        #[cfg(not(windows))]
        add(
            "Export token",
            "Secrets",
            "Set a secret env var for this shell only (shell history may record it)",
            "export {{name:API_TOKEN}}={{!value}}",
            true,
            false,
        );
        #[cfg(windows)]
        add(
            "Export token",
            "Secrets",
            "Set a secret env var for this shell only (shell history may record it)",
            "${env:{{name:API_TOKEN}}}='{{!value}}'",
            true,
            false,
        );
        Self {
            scripts: v,
            load_error: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_load_never_overwrites_an_existing_library() {
        let dir = std::env::temp_dir().join(format!("orbit-script-load-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scripts.toml");
        for original in [b"\xff\xfe".as_slice(), b"[[script]\ninvalid"] {
            std::fs::write(&path, original).unwrap();
            let (mut lib, error) = ScriptLibrary::load_from(&path);
            assert!(error.is_some());
            lib.upsert(Script::new("test", "", "echo test"));
            assert!(lib.save_to(&path).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), original);
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn a_missing_library_gets_a_persisted_starter() {
        let dir = std::env::temp_dir().join(format!("orbit-script-new-{}", new_id()));
        let path = dir.join("scripts.toml");
        let (lib, error) = ScriptLibrary::load_from(&path);
        assert!(error.is_none());
        assert!(!lib.scripts.is_empty());
        let (loaded, error) = ScriptLibrary::load_from(&path);
        assert!(error.is_none());
        assert_eq!(lib.scripts, loaded.scripts);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn secret_occurrences_mask_the_shared_parameter() {
        let params = parse_params("echo {{token}} {{ token }} {{ !token }}");
        assert_eq!(params.len(), 1);
        assert!(params[0].secret);
    }

    #[cfg(windows)]
    #[test]
    fn windows_token_template_preserves_environment_variable_braces() {
        let library = ScriptLibrary::starter();
        let script = library
            .scripts
            .iter()
            .find(|s| s.name == "Export token")
            .unwrap();
        assert_eq!(script.params().len(), 2);
        assert_eq!(
            script.render(&[("value".into(), "sample-token".into())]),
            "${env:API_TOKEN}='sample-token'"
        );
    }

    #[test]
    fn parses_params_in_order_without_dupes() {
        let p = parse_params("ping -c {{count:5}} {{host}} && echo {{host}} {{!pw}}");
        assert_eq!(p.len(), 3);
        assert_eq!(
            p[0],
            Param {
                name: "count".into(),
                default: Some("5".into()),
                secret: false
            }
        );
        assert_eq!(p[1].name, "host");
        assert!(p[2].secret);
    }

    #[test]
    fn renders_with_defaults() {
        let out = render(
            "ping -c {{count:5}} {{host}}",
            &[("host".into(), "1.1.1.1".into())],
        );
        assert_eq!(out, "ping -c 5 1.1.1.1");
    }

    #[test]
    fn go_templates_pass_through() {
        let body = "docker ps --format '{{.Names}} {{ .Status }}' {{x:1}}";
        assert_eq!(parse_params(body).len(), 1);
        assert_eq!(
            render(body, &[]),
            "docker ps --format '{{.Names}} {{ .Status }}' 1"
        );
    }

    #[test]
    fn library_roundtrip() {
        let lib = ScriptLibrary::starter();
        let text = toml::to_string_pretty(&lib).unwrap();
        let back: ScriptLibrary = toml::from_str(&text).unwrap();
        assert_eq!(lib.scripts, back.scripts);
    }
}
