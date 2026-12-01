//! Saved hosts. A host opens in a new tab running the system's own client
//! (OpenSSH etc.) inside Orbit's PTY, so agent forwarding, ProxyJump,
//! known_hosts, certificates and `~/.ssh/config` all behave exactly as in
//! any other terminal. Hosts from `~/.ssh/config` are listed automatically.

use crate::paths;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    #[default]
    Ssh,
    Mosh,
    Telnet,
    Serial,
    Command,
}

impl Protocol {
    pub fn label(self) -> &'static str {
        match self {
            Protocol::Ssh => "ssh",
            Protocol::Mosh => "mosh",
            Protocol::Telnet => "tel",
            Protocol::Serial => "ser",
            Protocol::Command => "cmd",
        }
    }
    pub const ALL: [Protocol; 5] = [
        Protocol::Ssh,
        Protocol::Mosh,
        Protocol::Telnet,
        Protocol::Serial,
        Protocol::Command,
    ];
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Host {
    pub id: String,
    pub name: String,
    pub group: String,
    pub protocol: Protocol,
    pub host: String,
    pub user: String,
    pub port: Option<u16>,
    /// SSH private key path.
    pub identity_file: String,
    /// SSH ProxyJump (`-J`).
    pub jump: String,
    /// Extra arguments appended to the client command.
    pub extra_args: String,
    /// Serial device (`/dev/cu.usbserial-…`, `COM3`).
    pub serial_port: String,
    pub baud: Option<u32>,
    /// For `command` hosts: the full command line to run.
    pub command: String,
    pub notes: String,
    /// Snippet run right after connecting (e.g. `terminal length 0`).
    pub on_connect: String,
    /// A password for this host is saved in the OS credential store and
    /// typed at the login prompt.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_password: bool,
    /// Read from `~/.ssh/config` (not editable here).
    #[serde(skip)]
    pub from_ssh_config: bool,
}

impl Host {
    pub fn new() -> Self {
        Self {
            id: crate::scripts::new_id(),
            ..Default::default()
        }
    }

    pub fn subtitle(&self) -> String {
        match self.protocol {
            Protocol::Serial => format!("{} @ {}", self.serial_port, self.baud.unwrap_or(9600)),
            Protocol::Command => self.command.clone(),
            _ => {
                let mut s = String::new();
                if !self.user.is_empty() {
                    s.push_str(&self.user);
                    s.push('@');
                }
                s.push_str(if self.host.is_empty() {
                    &self.name
                } else {
                    &self.host
                });
                if let Some(p) = self.port {
                    s.push_str(&format!(":{p}"));
                }
                s
            }
        }
    }

    /// The host name the client is given: `host`, or `name` when there is
    /// none (or when the entry comes from `~/.ssh/config`).
    fn destination(&self) -> &str {
        if self.host.is_empty() || (self.from_ssh_config && self.protocol == Protocol::Ssh) {
            &self.name
        } else {
            &self.host
        }
    }

    /// Refuse a host the client would misread: a host or user starting
    /// with `-` reaches ssh, mosh or telnet as an option
    /// (`ssh://-oProxyCommand=…`, `telnet://-n/path`).
    pub fn validate(&self) -> Result<(), String> {
        if !matches!(
            self.protocol,
            Protocol::Ssh | Protocol::Mosh | Protocol::Telnet
        ) {
            return Ok(());
        }
        let host = self.destination().trim();
        if host.is_empty() {
            return Err("This host has no address".into());
        }
        if host.starts_with('-') {
            return Err(format!("“{host}” isn't a host name: it starts with “-”"));
        }
        if self.user.trim().starts_with('-') {
            return Err(format!(
                "“{}” isn't a user name: it starts with “-”",
                self.user
            ));
        }
        Ok(())
    }

    /// The program + args to spawn for this host. ssh and mosh get `--`
    /// before the destination, so it is never read as an option.
    pub fn command_line(&self) -> (String, Vec<String>) {
        let target = || {
            let h = if self.host.is_empty() {
                &self.name
            } else {
                &self.host
            };
            if self.user.is_empty() {
                h.clone()
            } else {
                format!("{}@{}", self.user, h)
            }
        };
        let extra = || split_args(&self.extra_args);
        match self.protocol {
            Protocol::Ssh => {
                let mut a = Vec::new();
                if let Some(p) = self.port {
                    a.extend(["-p".into(), p.to_string()]);
                }
                if !self.identity_file.is_empty() {
                    a.extend([
                        "-i".into(),
                        paths::expand_tilde(&self.identity_file)
                            .to_string_lossy()
                            .into_owned(),
                    ]);
                }
                if !self.jump.is_empty() {
                    a.extend(["-J".into(), self.jump.clone()]);
                }
                a.extend(extra());
                a.push("--".into());
                a.push(if self.from_ssh_config {
                    self.name.clone()
                } else {
                    target()
                });
                ("ssh".into(), a)
            }
            Protocol::Mosh => {
                let mut a = Vec::new();
                if let Some(p) = self.port {
                    a.push(format!("--ssh=ssh -p {p}"));
                }
                a.extend(extra());
                a.push("--".into());
                a.push(target());
                ("mosh".into(), a)
            }
            Protocol::Telnet => {
                let mut a = extra();
                a.push(if self.host.is_empty() {
                    self.name.clone()
                } else {
                    self.host.clone()
                });
                if let Some(p) = self.port {
                    a.push(p.to_string());
                }
                ("telnet".into(), a)
            }
            Protocol::Serial => {
                let baud = self.baud.unwrap_or(9600).to_string();
                #[cfg(windows)]
                {
                    let mut a = vec![
                        "-serial".into(),
                        self.serial_port.clone(),
                        "-sercfg".into(),
                        format!("{baud},8,n,1,N"),
                    ];
                    a.extend(extra());
                    ("plink".into(), a)
                }
                #[cfg(not(windows))]
                {
                    let mut a = extra();
                    a.extend([self.serial_port.clone(), baud]);
                    ("screen".into(), a)
                }
            }
            Protocol::Command => {
                let mut parts = split_args(&self.command);
                if parts.is_empty() {
                    return ("".into(), vec![]);
                }
                let prog = parts.remove(0);
                (prog, parts)
            }
        }
    }
}

/// `[user@]host[:port]`, typed in the palette or from an `ssh://` or
/// `telnet://` link, as an SSH host. Refused when the client would read the
/// host or user as an option (see [`Host::validate`]).
pub fn parse_target(q: &str) -> Result<Host, String> {
    let (user, rest) = match q.rsplit_once('@') {
        Some((u, r)) => (u.to_string(), r),
        None => (String::new(), q),
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse().ok()),
        _ => (rest.to_string(), None),
    };
    let host = Host {
        name: if user.is_empty() {
            host.clone()
        } else {
            format!("{user}@{host}")
        },
        host,
        user,
        port,
        protocol: Protocol::Ssh,
        ..Host::new()
    };
    host.validate()?;
    Ok(host)
}

/// Minimal shell-like splitting with single/double quotes.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has = false;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                has = true
            }
            (None, c) if c.is_whitespace() => {
                if has || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if has || !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HostBook {
    #[serde(default, rename = "host")]
    pub hosts: Vec<Host>,
    #[serde(skip)]
    load_error: Option<String>,
}

impl HostBook {
    pub fn load() -> (Self, Option<String>) {
        Self::load_from(&paths::hosts_file())
    }

    fn load_from(path: &std::path::Path) -> (Self, Option<String>) {
        let (mut book, err) = match std::fs::read_to_string(path) {
            Ok(text) => {
                // Saved before Orbit kept it private: tighten it now.
                let _ = paths::make_private(path);
                match toml::from_str::<HostBook>(&text) {
                    Ok(b) => (b, None),
                    Err(e) => (
                        Self::default(),
                        Some(format!("hosts.toml: {}", e.message())),
                    ),
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Self::default(), None),
            Err(e) => (Self::default(), Some(format!("hosts.toml: {e}"))),
        };
        book.load_error = err.clone();
        for h in &mut book.hosts {
            if h.id.is_empty() {
                h.id = crate::scripts::new_id();
            }
        }
        (book, err)
    }

    pub fn save(&self) -> anyhow::Result<()> {
        self.save_to(&paths::hosts_file())
    }

    fn save_to(&self, path: &std::path::Path) -> anyhow::Result<()> {
        if let Some(error) = &self.load_error {
            anyhow::bail!("{error}. Fix the file and restart Orbit before saving hosts");
        }
        let text = format!("# Orbit saved hosts.\n\n{}", toml::to_string_pretty(self)?);
        paths::write_private(path, &text)?;
        Ok(())
    }

    pub fn upsert(&mut self, host: Host) {
        match self.hosts.iter_mut().find(|h| h.id == host.id) {
            Some(e) => *e = host,
            None => self.hosts.push(host),
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.hosts.retain(|h| h.id != id);
    }
}

/// Concrete (non-wildcard) `Host` entries from `~/.ssh/config`, including
/// one level of `Include`.
pub fn ssh_config_hosts() -> Vec<Host> {
    let Some(home) = dirs::home_dir() else {
        return vec![];
    };
    let mut out = Vec::new();
    parse_ssh_config(&home.join(".ssh").join("config"), &mut out, 0);
    out.sort_by_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| a.name == b.name);
    out
}

fn parse_ssh_config(path: &std::path::Path, out: &mut Vec<Host>, depth: u8) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let mut current: Vec<usize> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, val) = match line.split_once(|c: char| c.is_whitespace() || c == '=') {
            Some((k, v)) => (
                k.to_ascii_lowercase(),
                v.trim().trim_start_matches('=').trim(),
            ),
            None => continue,
        };
        match key.as_str() {
            "host" => {
                current.clear();
                for name in val.split_whitespace() {
                    if name.contains(['*', '?', '!']) {
                        continue;
                    }
                    out.push(Host {
                        id: format!("ssh-config:{name}"),
                        name: name.to_string(),
                        group: "~/.ssh/config".into(),
                        protocol: Protocol::Ssh,
                        from_ssh_config: true,
                        ..Default::default()
                    });
                    current.push(out.len() - 1);
                }
            }
            "match" => current.clear(),
            "hostname" => current.iter().for_each(|&i| out[i].host = val.to_string()),
            "user" => current.iter().for_each(|&i| out[i].user = val.to_string()),
            "port" => current.iter().for_each(|&i| out[i].port = val.parse().ok()),
            "include" if depth < 2 => {
                for pattern in val.split_whitespace() {
                    let p = if pattern.starts_with('/') || pattern.starts_with('~') {
                        paths::expand_tilde(pattern)
                    } else {
                        dirs::home_dir()
                            .unwrap_or_default()
                            .join(".ssh")
                            .join(pattern)
                    };
                    for file in expand_simple_glob(&p) {
                        parse_ssh_config(&file, out, depth + 1);
                    }
                }
            }
            _ => {}
        }
    }
}

fn expand_simple_glob(p: &std::path::Path) -> Vec<std::path::PathBuf> {
    let s = p.to_string_lossy();
    if !s.contains('*') {
        return vec![p.to_path_buf()];
    }
    let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else {
        return vec![];
    };
    let name = name.to_string_lossy();
    let (pre, post) = name.split_once('*').unwrap_or((&name, ""));
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|f| {
            let n = f
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            n.starts_with(pre) && n.ends_with(post)
        })
        .collect();
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_load_never_overwrites_an_existing_book() {
        let dir =
            std::env::temp_dir().join(format!("orbit-host-load-{}", crate::scripts::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hosts.toml");
        for original in [b"\xff\xfe".as_slice(), b"[[host]\ninvalid"] {
            std::fs::write(&path, original).unwrap();
            let (mut book, error) = HostBook::load_from(&path);
            assert!(error.is_some());
            book.upsert(Host::new());
            assert!(book.save_to(&path).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), original);
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn missing_book_is_empty_without_an_error() {
        let path =
            std::env::temp_dir().join(format!("orbit-host-missing-{}", crate::scripts::new_id()));
        let (book, error) = HostBook::load_from(&path);
        assert!(book.hosts.is_empty());
        assert!(error.is_none());
    }
    #[test]
    fn split_quotes() {
        assert_eq!(split_args("a 'b c' \"d\" ''"), vec!["a", "b c", "d", ""]);
    }
    #[test]
    fn ssh_command() {
        let h = Host {
            name: "core".into(),
            host: "10.0.0.1".into(),
            user: "admin".into(),
            port: Some(2222),
            jump: "bastion".into(),
            ..Host::new()
        };
        let (p, a) = h.command_line();
        assert_eq!(p, "ssh");
        assert_eq!(
            a,
            vec!["-p", "2222", "-J", "bastion", "--", "admin@10.0.0.1"]
        );
    }

    #[test]
    fn links_cannot_smuggle_options() {
        // ssh://-oProxyCommand=x and telnet://-n/tmp/x, as the app strips
        // the scheme and a trailing slash before parsing.
        for target in [
            "-oProxyCommand=x",
            "-n/tmp/x",
            "-oProxyCommand=x:22",
            "-oProxyCommand=x@host",
            "admin@-oProxyCommand=x",
            "",
        ] {
            assert!(parse_target(target).is_err(), "{target:?} was accepted");
        }
        let mut telnet = Host {
            protocol: Protocol::Telnet,
            host: "-n/tmp/x".into(),
            ..Host::new()
        };
        assert!(telnet.validate().is_err());
        telnet.host = "router.lan".into();
        assert!(telnet.validate().is_ok());
        let named = Host {
            name: "-oProxyCommand=x".into(),
            ..Host::new()
        };
        assert!(named.validate().is_err());

        let ok = parse_target("admin@core:2222").unwrap();
        assert_eq!((ok.user.as_str(), ok.host.as_str()), ("admin", "core"));
        assert_eq!(ok.port, Some(2222));
        // Inner dashes are fine.
        assert!(parse_target("my-user@my-host.example").is_ok());
    }

    #[test]
    fn the_destination_comes_after_double_dash() {
        let mosh = Host {
            protocol: Protocol::Mosh,
            host: "box".into(),
            user: "me".into(),
            port: Some(2200),
            ..Host::new()
        };
        assert_eq!(
            mosh.command_line(),
            (
                "mosh".into(),
                vec!["--ssh=ssh -p 2200".into(), "--".into(), "me@box".into()]
            )
        );
        let from_config = Host {
            name: "work".into(),
            from_ssh_config: true,
            ..Host::new()
        };
        assert_eq!(from_config.command_line().1, vec!["--", "work"]);
    }
}
