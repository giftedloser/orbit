//! Session restore: windows, tabs, split layout, working folders and
//! scrollback, saved to `session.json` in the config folder every few
//! seconds and on quit, and reopened on launch.

use super::{panes::Axis, panes::PaneNode, Tab, Workspace};
use crate::terminal::SessionKind;
use gpui::{Context, Window};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, rc::Rc};

/// Lines of scrollback kept per pane.
const KEEP_LINES: usize = 2000;

#[derive(Serialize, Deserialize, Default, PartialEq)]
pub struct SavedSession {
    pub version: u32,
    pub windows: Vec<SavedWindow>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct SavedWindow {
    pub tabs: Vec<SavedTab>,
    pub active: usize,
    /// x, y, width, height in points.
    pub bounds: Option<[f32; 4]>,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct SavedTab {
    pub title: Option<String>,
    pub root: SavedNode,
    /// Index of the focused pane among the tab's leaves.
    pub focused: usize,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SavedNode {
    Pane(SavedPane),
    Split {
        /// Children stacked top to bottom (otherwise side by side).
        stacked: bool,
        ratios: Vec<f32>,
        children: Vec<SavedNode>,
    },
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct SavedPane {
    pub cwd: Option<PathBuf>,
    pub title: Option<String>,
    /// The host this pane was connected to (shown in the restored text;
    /// hosts are not reconnected automatically).
    pub host: Option<String>,
    pub scrollback: String,
}

pub fn path() -> PathBuf {
    univrs_core::paths::config_dir().join("session.json")
}

pub fn load() -> Option<SavedSession> {
    load_from(&path())
}

/// Read a saved session. It holds recent scrollback from every pane, so a
/// file from before sessions were written owner-only (0600 on Unix) is
/// tightened here, when it is read, not only at the next save.
fn load_from(path: &std::path::Path) -> Option<SavedSession> {
    if let Err(e) = univrs_core::paths::make_private(path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            log::warn!("making session.json private: {e}");
        }
    }
    let text = std::fs::read_to_string(path).ok()?;
    let s: SavedSession = serde_json::from_str(&text).ok()?;
    (s.version == 1).then_some(s)
}

impl Workspace {
    pub fn snapshot(&self, window: &Window, cx: &gpui::App) -> SavedWindow {
        let tabs = self
            .tabs
            .iter()
            .map(|t| {
                let leaves = t.root.leaves();
                SavedTab {
                    title: t.title.clone(),
                    root: save_node(&t.root, cx),
                    focused: leaves
                        .iter()
                        .position(|l| l.entity_id() == t.focused)
                        .unwrap_or(0),
                }
            })
            .collect();
        // The restored place, not the maximized one, so restoring after the
        // next launch goes back to a normal window.
        let state = window.window_bounds();
        let b = state.get_bounds();
        SavedWindow {
            tabs,
            active: self.active,
            bounds: Some([
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            ]),
            maximized: matches!(state, gpui::WindowBounds::Maximized(_)),
        }
    }

    /// Rebuild tabs from a saved window. Returns false if nothing could be
    /// restored (the caller then opens a fresh tab).
    pub fn restore(
        &mut self,
        saved: &SavedWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        for st in &saved.tabs {
            let Some(root) = self.restore_node(&st.root, window, cx) else {
                continue;
            };
            let leaves = root.leaves();
            let Some(focused) = leaves
                .get(st.focused)
                .or(leaves.first())
                .map(|l| l.entity_id())
            else {
                continue;
            };
            let id = self.next_tab_id;
            self.next_tab_id += 1;
            self.tabs.push(Tab {
                id,
                root,
                focused,
                zoomed: None,
                broadcast: false,
                title: st.title.clone(),
                activity: false,
                bell: false,
                done: None,
            });
            if let Some(t) = self.tabs.last() {
                t.sync_split_flags(cx);
            }
        }
        if self.tabs.is_empty() {
            return false;
        }
        let active = saved.active.min(self.tabs.len() - 1);
        self.activate_tab(active, window, cx);
        true
    }

    fn restore_node(
        &mut self,
        node: &SavedNode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<PaneNode> {
        match node {
            SavedNode::Pane(p) => {
                let cwd = p.cwd.clone().filter(|d| d.is_dir());
                let mut text = p.scrollback.clone();
                if let Some(h) = &p.host {
                    text.push_str(&format!(
                        "\x1b[0;90m(was connected to {h}; reconnect from Hosts)\x1b[0m\r\n"
                    ));
                }
                let pane =
                    self.spawn_pane_with(SessionKind::Local, cwd, Some(&text), window, cx)?;
                if let Some(t) = &p.title {
                    pane.update(cx, |v, _| v.custom_title = Some(t.clone()));
                }
                Some(PaneNode::Leaf(pane))
            }
            SavedNode::Split {
                stacked,
                ratios,
                children,
            } => {
                let mut kids = Vec::new();
                let mut rs = Vec::new();
                for (i, c) in children.iter().enumerate() {
                    if let Some(n) = self.restore_node(c, window, cx) {
                        kids.push(n);
                        rs.push(ratios.get(i).copied().unwrap_or(1.0).max(0.05));
                    }
                }
                match kids.len() {
                    0 => None,
                    1 => kids.pop(),
                    _ => {
                        let sum: f32 = rs.iter().sum();
                        Some(PaneNode::Split {
                            axis: if *stacked {
                                Axis::Vertical
                            } else {
                                Axis::Horizontal
                            },
                            children: kids,
                            ratios: rs.iter().map(|r| r / sum).collect(),
                            bounds: Rc::new(std::cell::Cell::new(Default::default())),
                        })
                    }
                }
            }
        }
    }
}

fn save_node(node: &PaneNode, cx: &gpui::App) -> SavedNode {
    match node {
        PaneNode::Leaf(view) => {
            let v = view.read(cx);
            let t = v.terminal.read(cx);
            let scrollback = v.saved_scrollback(KEEP_LINES, cx);
            SavedNode::Pane(SavedPane {
                cwd: t.current_dir().or_else(|| t.cwd_hint.clone()),
                title: v.custom_title.clone(),
                host: match &t.kind {
                    SessionKind::Host(h) => Some(h.name.clone()),
                    SessionKind::Local => None,
                },
                scrollback,
            })
        }
        PaneNode::Split {
            axis,
            children,
            ratios,
            ..
        } => SavedNode::Split {
            stacked: *axis == Axis::Vertical,
            ratios: ratios.clone(),
            children: children.iter().map(|c| save_node(c, cx)).collect(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_file_is_made_private_when_read() {
        let dir = std::env::temp_dir().join(format!("orbit-session-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.json");
        let empty = SavedSession {
            version: 1,
            windows: Vec::new(),
        };
        // Written the old way: whatever the umask gave it.
        std::fs::write(&path, serde_json::to_string(&empty).unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        assert!(load_from(&path) == Some(empty));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        // No file: nothing to load, nothing created.
        let missing = dir.join("missing.json");
        assert!(load_from(&missing).is_none());
        assert!(!missing.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
