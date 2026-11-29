//! herdr (https://herdr.dev) integration: find the binary, read its live
//! state through its JSON CLI, and build the commands the panel runs.
//! Everything here is blocking; callers run it off the UI thread.

use serde::Deserialize;
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Clone, Debug, Default)]
pub struct HerdrState {
    /// Path to the herdr binary, if installed.
    pub binary: Option<PathBuf>,
    pub version: Option<String>,
    pub channel: Option<String>,
    pub server_running: bool,
    /// Installed with Homebrew (herdr's self-update is disabled there).
    pub via_brew: bool,
    pub sessions: Vec<Session>,
    pub agents: Vec<Agent>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Session {
    pub name: String,
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub default: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Agent {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub display_agent: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub agent_status: String,
    pub pane_id: String,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

impl Agent {
    pub fn label(&self) -> String {
        self.name
            .clone()
            .or_else(|| self.display_agent.clone())
            .or_else(|| self.agent.clone())
            .unwrap_or_else(|| self.pane_id.clone())
    }
    /// What to pass to `herdr agent attach`.
    pub fn target(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.pane_id.clone())
    }
}

/// Look in PATH and the usual install locations (apps launched from Finder
/// don't inherit the shell's PATH).
pub fn find_binary() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "herdr.exe" } else { "herdr" };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        for d in [
            ".local/bin",
            ".cargo/bin",
            ".local/share/mise/shims",
            ".nix-profile/bin",
        ] {
            dirs.push(home.join(d));
        }
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs.into_iter().map(|d| d.join(exe)).find(|p| p.is_file())
}

/// A command that never flashes a console window on Windows.
fn command(bin: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

fn run_json(bin: &Path, args: &[&str]) -> Result<serde_json::Value, String> {
    let out = command(bin)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(text.trim()).map_err(|_| {
        let err = String::from_utf8_lossy(&out.stderr);
        err.lines()
            .next()
            .unwrap_or("unexpected output")
            .to_string()
    })
}

/// Read everything the panel shows.
pub fn probe() -> HerdrState {
    let Some(bin) = find_binary() else {
        return HerdrState::default();
    };
    let mut st = HerdrState {
        via_brew: bin.to_string_lossy().contains("homebrew")
            || bin
                .canonicalize()
                .is_ok_and(|p| p.to_string_lossy().contains("/Cellar/")),
        binary: Some(bin.clone()),
        ..Default::default()
    };
    match run_json(&bin, &["status", "--json"]) {
        Ok(v) => {
            st.version = v["client"]["version"].as_str().map(str::to_string);
            st.channel = v["client"]["channel"].as_str().map(str::to_string);
            st.server_running = v["server"]["running"].as_bool().unwrap_or(false);
        }
        Err(e) => st.error = Some(e),
    }
    if let Ok(v) = run_json(&bin, &["session", "list", "--json"]) {
        if let Ok(s) = serde_json::from_value::<Vec<Session>>(v["sessions"].clone()) {
            st.sessions = s;
        }
    }
    if st.server_running {
        if let Ok(v) = run_json(&bin, &["agent", "list"]) {
            if let Ok(a) = serde_json::from_value::<Vec<Agent>>(v["result"]["agents"].clone()) {
                st.agents = a;
            }
        }
    }
    st
}

/// Start the server in the background, detached from Orbit.
pub fn start_server(bin: &Path) -> Result<(), String> {
    command(bin)
        .arg("server")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Run a quick command; returns its first line of output or error.
pub fn run(bin: &Path, args: &[&str]) -> Result<String, String> {
    let out = command(bin)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    let text = if out.status.success() {
        String::from_utf8_lossy(&out.stdout).into_owned()
    } else {
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let first = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .to_string();
    if out.status.success() {
        Ok(first)
    } else {
        Err(if first.is_empty() {
            "failed".into()
        } else {
            first
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_agents() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"result":{"agents":[{"pane_id":"w1:p2","agent_status":"working","name":"reviewer","cwd":"/src"}]}}"#,
        )
        .unwrap();
        let a: Vec<Agent> = serde_json::from_value(v["result"]["agents"].clone()).unwrap();
        assert_eq!(a[0].label(), "reviewer");
        assert_eq!(a[0].agent_status, "working");
    }
}

// ── app-wide live state ───────────────────────────────────────────────────

/// Latest herdr state, shared by every window. `None` until first probe.
#[derive(Default)]
pub struct Herdr {
    pub state: Option<HerdrState>,
    /// Some window has the panel open: poll faster.
    pub panel_open: bool,
    /// A panel action is in flight (button label to show as busy).
    pub busy: Option<&'static str>,
}

impl gpui::Global for Herdr {}

/// Probe now (off the UI thread) and repaint when the result lands.
pub fn refresh(cx: &mut gpui::App) {
    cx.spawn(async move |cx| {
        let st = cx.background_executor().spawn(async { probe() }).await;
        let _ = cx.update(|cx| {
            cx.global_mut::<Herdr>().state = Some(st);
            cx.refresh_windows();
        });
    })
    .detach();
}

/// Keep the title-bar light honest: every 2 s with the panel open, every
/// 6 s otherwise. Skipped entirely when herdr isn't installed.
pub fn init(cx: &mut gpui::App) {
    cx.set_global(Herdr::default());
    cx.spawn(async move |cx| loop {
        let st = cx.background_executor().spawn(async { probe() }).await;
        let installed = st.binary.is_some();
        let Ok(open) = cx.update(|cx| {
            let changed = {
                let h = cx.global::<Herdr>();
                h.state
                    .as_ref()
                    .map(|s| (s.server_running, s.agents.len(), s.sessions.len()))
                    != Some((st.server_running, st.agents.len(), st.sessions.len()))
                    || h.panel_open
            };
            cx.global_mut::<Herdr>().state = Some(st);
            if changed {
                cx.refresh_windows();
            }
            cx.global::<Herdr>().panel_open
        }) else {
            break;
        };
        let wait = match (installed, open) {
            (_, true) => 2,
            (true, false) => 6,
            (false, false) => 30,
        };
        cx.background_executor()
            .timer(std::time::Duration::from_secs(wait))
            .await;
    })
    .detach();
}
