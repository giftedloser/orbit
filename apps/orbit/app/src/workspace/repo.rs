//! The status bar's breadcrumb and repository chip, and the menus behind
//! them. The chip follows the focused pane: it rescans when the folder
//! changes, a command ends or git's own files change, and otherwise rarely.

use super::{
    context_menu::{item, Entry},
    Workspace,
};
use crate::{
    git::{self, Checks, GitHub, PullRequest, Status},
    state::AppState,
    terminal::SessionKind,
    ui::{self, icon, Icon},
};
use gpui::{
    div, prelude::*, px, App, ClipboardItem, Context, Entity, MouseButton, MouseDownEvent, Pixels,
    Point, SharedString, Window,
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

const RESCAN: Duration = Duration::from_secs(20);
const PR_RESCAN: Duration = Duration::from_secs(60);
/// While checks run the answer changes by the minute.
const PR_RESCAN_PENDING: Duration = Duration::from_secs(20);

#[derive(Clone, PartialEq)]
pub struct Repo {
    pub root: PathBuf,
    pub status: Status,
    pub github: Option<GitHub>,
    pub pr: Option<PullRequest>,
}

/// When and why the repository was last looked at.
#[derive(Default)]
pub struct RepoScan {
    key: Option<(PathBuf, u64, Option<SystemTime>)>,
    at: Option<Instant>,
    running: bool,
    pr_key: Option<(PathBuf, String)>,
    pr_at: Option<Instant>,
    pr_running: bool,
}

fn git_mtime(dir: &Path) -> Option<SystemTime> {
    let (_, git_dir) = crate::terminal::title::find_repo(dir)?;
    ["index", "HEAD"]
        .iter()
        .filter_map(|f| {
            std::fs::metadata(git_dir.join(f))
                .and_then(|m| m.modified())
                .ok()
        })
        .max()
}

impl Workspace {
    /// Look at the focused pane's repository, if anything suggests it changed.
    pub fn refresh_repo(&mut self, cx: &mut Context<Self>) {
        let local = self.focused_pane().and_then(|p| {
            let t = p.read(cx).terminal.read(cx);
            let finished = t.shell.lock().map(|s| s.finished).unwrap_or(0);
            matches!(t.kind, SessionKind::Local)
                .then(|| t.current_dir().map(|d| (d, finished)))
                .flatten()
        });
        let Some((dir, finished)) = local else {
            if self.repo.take().is_some() {
                cx.notify();
            }
            return;
        };
        if self.repo_scan.running {
            return;
        }
        self.repo_scan.running = true;
        let seen = self.repo_scan.key.clone();
        let due = self.repo_scan.at.is_none_or(|a| a.elapsed() > RESCAN);
        cx.spawn(async move |this, cx| {
            // All of this touches the disk, which may be a slow one.
            let scan = cx
                .background_executor()
                .spawn(async move {
                    let key = (dir.clone(), finished, git_mtime(&dir));
                    if seen.as_ref() == Some(&key) && !due {
                        return None;
                    }
                    let found = git::read_status(&dir);
                    let github = found.as_ref().and_then(|_| git::github_of(&dir));
                    Some((key, found, github))
                })
                .await;
            let _ = this.update(cx, |w, cx| {
                w.repo_scan.running = false;
                let Some((key, found, github)) = scan else {
                    return;
                };
                w.repo_scan.key = Some(key);
                w.repo_scan.at = Some(Instant::now());
                let next = found.map(|(root, status)| Repo {
                    pr: w
                        .repo
                        .as_ref()
                        .filter(|r| r.root == root && r.status.branch == status.branch)
                        .and_then(|r| r.pr.clone()),
                    root,
                    status,
                    github,
                });
                if next != w.repo {
                    w.repo = next;
                    cx.notify();
                }
                w.refresh_pr(cx);
            });
        })
        .detach();
    }

    fn refresh_pr(&mut self, cx: &mut Context<Self>) {
        if !cx.global::<AppState>().settings.terminal.github_status {
            return;
        }
        let Some(repo) = self.repo.as_ref().filter(|r| r.github.is_some()) else {
            return;
        };
        let key = (repo.root.clone(), repo.status.branch.clone());
        let pending = matches!(repo.pr.as_ref().map(|p| p.checks), Some(Checks::Pending(_)));
        let every = if pending {
            PR_RESCAN_PENDING
        } else {
            PR_RESCAN
        };
        let due = self.repo_scan.pr_at.is_none_or(|a| a.elapsed() > every);
        if self.repo_scan.pr_running || (self.repo_scan.pr_key.as_ref() == Some(&key) && !due) {
            return;
        }
        self.repo_scan.pr_running = true;
        self.repo_scan.pr_key = Some(key.clone());
        self.repo_scan.pr_at = Some(Instant::now());
        let root = key.0.clone();
        cx.spawn(async move |this, cx| {
            let pr = cx
                .background_executor()
                .spawn(async move { git::read_pr(&root) })
                .await;
            let _ = this.update(cx, |w, cx| {
                w.repo_scan.pr_running = false;
                if let Some(repo) = w.repo.as_mut() {
                    if (&repo.root, &repo.status.branch) == (&key.0, &key.1) && repo.pr != pr {
                        repo.pr = pr;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// A path printed in `pane`, as its page on GitHub, at its line.
    pub fn file_on_github(
        &self,
        target: &str,
        pane: &Entity<crate::terminal::TerminalView>,
        cx: &App,
    ) -> Option<String> {
        let v = pane.read(cx);
        let dir = v.terminal.read(cx).current_dir()?;
        let gh = git::github_of(&dir)?;
        let (root, _) = crate::terminal::title::find_repo(&dir)?;
        let branch = crate::terminal::title::git_branch(&dir)?;
        let (path, line) = git::split_line(target);
        let full = v.resolve_path(path, cx)?;
        let rel = full.strip_prefix(&root).ok()?;
        Some(gh.blob(&branch, &rel.to_string_lossy().replace('\\', "/"), line))
    }

    /// Type `cd` into the focused pane: only at a prompt, over anything
    /// half-typed.
    fn cd_to(&mut self, dir: &Path, cx: &mut Context<Self>) {
        let Some(pane) = self.focused_pane() else {
            return;
        };
        let program = pane.read(cx).terminal.read(cx).program.clone();
        let line = git::cd_line(dir, &program);
        pane.update(cx, |v, cx| v.send_input(line.into_bytes(), cx));
    }

    fn at_prompt(pane: &Entity<crate::terminal::TerminalView>, cx: &App) -> bool {
        let t = pane.read(cx).terminal.read(cx);
        matches!(t.kind, SessionKind::Local)
            && !t.exited
            && t.shell.lock().is_ok_and(|s| s.running_since.is_none())
            && !t.has_running_process()
    }

    pub fn crumb_menu(
        &mut self,
        dir: PathBuf,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let idle = self.focused_pane().is_some_and(|p| Self::at_prompt(&p, cx));
        let name = crate::terminal::title::folder_name(&dir);
        let mut e = vec![Entry::Header {
            title: name.into(),
            chip: None,
        }];
        let (cd, reveal, copy) = (dir.clone(), dir.clone(), dir.clone());
        e.push(
            item(
                "cd here",
                Some(Icon::Terminal),
                None,
                cx,
                move |w, _, cx| w.cd_to(&cd, cx),
            )
            .enabled(idle),
        );
        e.push(item(
            super::menus::REVEAL,
            Some(Icon::Folder),
            None,
            cx,
            move |_, _, cx| cx.reveal_path(&reveal),
        ));
        e.push(item(
            "Copy path",
            Some(Icon::Copy),
            None,
            cx,
            move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(
                    copy.to_string_lossy().into_owned(),
                ))
            },
        ));
        let mut folders: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|r| {
                r.flatten()
                    .filter(|d| d.file_type().is_ok_and(|t| t.is_dir()))
                    .filter(|d| !d.file_name().to_string_lossy().starts_with('.'))
                    .map(|d| d.path())
                    .take(200)
                    .collect()
            })
            .unwrap_or_default();
        folders.sort_by_key(|d| d.file_name().map(|n| n.to_ascii_lowercase()));
        if !folders.is_empty() {
            e.push(Entry::Separator);
        }
        for sub in folders.into_iter().take(10) {
            let label = format!("{}/", crate::terminal::title::folder_name(&sub));
            e.push(
                item(label, Some(Icon::Folder), None, cx, move |w, _, cx| {
                    w.cd_to(&sub, cx)
                })
                .enabled(idle),
            );
        }
        self.open_context_menu(position, e, window, cx);
    }

    pub fn repo_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.repo.clone() else {
            return;
        };
        let p = ui::palette(cx);
        let s = &repo.status;
        let chip = match (s.ahead, s.behind) {
            (0, 0) if s.upstream.is_some() => Some(("up to date".into(), p.fg_dim)),
            (0, 0) => Some(("no upstream".into(), p.fg_dim)),
            (a, 0) => Some((format!("↑{a}").into(), p.accent)),
            (0, b) => Some((format!("↓{b}").into(), p.warn)),
            (a, b) => Some((format!("↑{a} ↓{b}").into(), p.warn)),
        };
        let mut e = vec![Entry::Header {
            title: s.branch.clone().into(),
            chip,
        }];
        let open = |label: String, ic: Icon, url: String, cx: &App| {
            item(label, Some(ic), None, cx, move |_, _, cx| cx.open_url(&url))
        };
        if let Some(gh) = &repo.github {
            match &repo.pr {
                Some(pr) => {
                    let title: String = pr.title.chars().take(38).collect();
                    let dots = if pr.title.chars().count() > 38 {
                        "…"
                    } else {
                        ""
                    };
                    e.push(open(
                        format!("#{} {title}{dots}", pr.number),
                        Icon::PullRequest,
                        pr.url.clone(),
                        cx,
                    ));
                }
                None if !s.detached => {
                    e.push(open(
                        "Open a pull request".into(),
                        Icon::PullRequest,
                        gh.compare(&s.branch),
                        cx,
                    ));
                }
                None => {}
            }
            if !s.detached {
                e.push(open(
                    "Branch on GitHub".into(),
                    Icon::External,
                    gh.tree(&s.branch),
                    cx,
                ));
            }
            e.push(open(
                "Repository on GitHub".into(),
                Icon::External,
                gh.url(),
                cx,
            ));
            e.push(open("Actions".into(), Icon::Pulse, gh.actions(), cx));
            e.push(Entry::Separator);
        }
        let branch = s.branch.clone();
        e.push(item(
            "Copy branch name",
            Some(Icon::Copy),
            None,
            cx,
            move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(branch.clone())),
        ));
        if !s.files.is_empty() {
            e.push(Entry::Separator);
            let more = (s.dirty() as usize).saturating_sub(s.files.len());
            e.push(Entry::Header {
                title: "Changes".into(),
                chip: Some((s.dirty().to_string().into(), p.fg_dim)),
            });
            for f in &s.files {
                let path = repo.root.join(&f.path);
                e.push(item(
                    format!("{}  {}", f.code, f.path),
                    None,
                    None,
                    cx,
                    move |_, _, cx| cx.open_with_system(&path),
                ));
            }
            if more > 0 {
                e.push(Entry::Header {
                    title: format!("and {more} more").into(),
                    chip: None,
                });
            }
        }
        self.open_context_menu(position, e, window, cx);
    }
}

fn count(n: u32, glyph: &'static str, color: gpui::Hsla) -> Option<gpui::Div> {
    (n > 0).then(|| {
        div()
            .flex()
            .items_center()
            .gap(px(1.))
            .text_color(color)
            .child(glyph)
            .child(n.to_string())
    })
}

/// `~ › src › orbit`: every folder a click away.
pub fn breadcrumb(dir: &Path, cx: &mut Context<Workspace>) -> impl IntoElement {
    let p = ui::palette(cx);
    let parts = git::crumbs(dir, dirs::home_dir().as_deref(), 4);
    let last = parts.len().saturating_sub(1);
    let mut row = div().flex().items_center().min_w_0().overflow_hidden();
    for (i, (name, path)) in parts.into_iter().enumerate() {
        if i > 0 {
            row = row.child(
                div()
                    .flex_none()
                    .px(px(3.))
                    .text_color(p.fg_faint)
                    .child("›"),
            );
        }
        row = row.child(
            div()
                .id(SharedString::from(format!("crumb-{i}")))
                .flex_shrink()
                .truncate()
                .px(px(3.))
                .rounded(px(3.))
                .cursor_pointer()
                .text_color(if i == last { p.fg } else { p.fg_dim })
                .hover(|s| s.bg(p.hover).text_color(p.fg))
                .child(name)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |w, ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        w.crumb_menu(path.clone(), ev.position, window, cx);
                    }),
                ),
        );
    }
    row
}

/// `⎇ main ↑2 ↓1 ●3 #128 ✓`
pub fn chip(repo: &Repo, cx: &mut Context<Workspace>) -> impl IntoElement {
    let p = ui::palette(cx);
    let s = &repo.status;
    let pr = repo.pr.as_ref().filter(|r| !r.merged && !r.closed);
    let branch_color = if s.conflicts > 0 { p.err } else { p.fg_muted };
    let checks = pr.map(|r| match r.checks {
        Checks::Passing => Some(ui::icon(Icon::Check, 11., p.ok).into_any_element()),
        Checks::Failing(_) => Some(ui::icon(Icon::Close, 11., p.err).into_any_element()),
        Checks::Pending(_) => Some(
            ui::dot_matrix("repo-checks", ui::DotPattern::Orbit, 3, 10., p.warn).into_any_element(),
        ),
        Checks::None => None,
    });
    div()
        .id("repo-chip")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .px(px(4.))
        .rounded(px(3.))
        .cursor_pointer()
        .hover(|d| d.bg(p.hover))
        .child(icon(Icon::Branch, 12., branch_color))
        .child(
            div()
                .max_w(px(180.))
                .truncate()
                .text_color(branch_color)
                .child(s.branch.clone()),
        )
        .children(count(s.ahead, "↑", p.accent))
        .children(count(s.behind, "↓", p.warn))
        .children(count(s.conflicts, "!", p.err))
        .children(count(s.staged, "+", p.ok))
        .children(count(s.modified + s.untracked, "●", p.warn))
        .when_some(pr, |d, r| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .child(icon(Icon::PullRequest, 12., p.fg_dim))
                    .child(
                        div()
                            .text_color(if r.approved { p.ok } else { p.fg_muted })
                            .child(format!("#{}", r.number)),
                    ),
            )
        })
        .children(checks.flatten())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|w, ev: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                w.repo_menu(ev.position, window, cx);
            }),
        )
}
