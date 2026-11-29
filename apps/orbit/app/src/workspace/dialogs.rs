//! Modal dialogs: run script (parameters), edit script, edit host,
//! confirmations and rename.

use super::{
    dialog_ui::{self, chip, chip_icon, code_block, head, meta, targets, CodeLine},
    OverlayClosed, Workspace,
};
use crate::{
    actions::*,
    state::AppState,
    terminal::TerminalView,
    ui::{self, icon, input::TextInput, ButtonKind, Icon},
};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, EntityId, EventEmitter, FocusHandle,
    Focusable, SharedString, WeakEntity, Window,
};
use univrs_core::{
    hosts::{Host, Protocol},
    scripts::{parse_params, render, Script},
};

pub enum DialogKind {
    RunScript(Script),
    EditScript(Option<Script>),
    EditHost(Option<Host>),
    ConfirmPaste {
        pane: WeakEntity<TerminalView>,
        text: String,
    },
    ConfirmClosePane {
        pane: EntityId,
        running: Vec<String>,
    },
    ConfirmCloseTab {
        tab_id: usize,
        running: Vec<String>,
    },
    RenameTab {
        tab_id: usize,
        current: String,
    },
}

pub struct Dialog {
    workspace: WeakEntity<Workspace>,
    kind: DialogKind,
    fields: Vec<(String, Entity<TextInput>)>,
    focus_handle: FocusHandle,
    // edit state
    protocol: Protocol,
    run_after: bool,
    confirm_flag: bool,
    error: Option<String>,
    /// The exact saved record, for Save and connect (names need not be unique).
    saved_host: Option<Host>,
    confirm_delete: bool,
    /// Host editor: remove the saved password on save.
    forget_password: bool,
    /// Host editor: show key file / jump host / extra args / notes.
    show_advanced: bool,
    /// Tallest the card may be (window height minus margins).
    max_h: f32,
}

impl EventEmitter<OverlayClosed> for Dialog {}

impl Focusable for Dialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn input(cx: &mut Context<Dialog>, placeholder: &str, text: &str) -> Entity<TextInput> {
    let text = text.to_string();
    let placeholder = placeholder.to_string();
    let e = cx.new(move |cx| TextInput::new(cx, placeholder).with_text(text).boxed());
    cx.subscribe(&e, |_, _, _: &ui::input::InputEvent, cx| cx.notify())
        .detach();
    e
}

impl Dialog {
    pub fn new(
        workspace: WeakEntity<Workspace>,
        kind: DialogKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut fields: Vec<(String, Entity<TextInput>)> = Vec::new();
        let mut protocol = Protocol::Ssh;
        let mut run_after = true;
        let mut confirm_flag = false;
        match &kind {
            DialogKind::RunScript(s) => {
                for p in parse_params(&s.body) {
                    let e = input(cx, p.default.as_deref().unwrap_or(""), "");
                    if p.secret {
                        e.update(cx, |i, _| i.secret = true);
                    }
                    e.update(cx, |i, _| i.mono = true);
                    fields.push((p.name.clone(), e));
                }
            }
            DialogKind::EditScript(s) => {
                let s = s.clone().unwrap_or_else(|| Script::new("", "", ""));
                run_after = s.run;
                confirm_flag = s.confirm;
                fields.push(("name".into(), input(cx, "Restart dev server", &s.name)));
                fields.push(("folder".into(), input(cx, "Folder (optional)", &s.folder)));
                fields.push((
                    "description".into(),
                    input(cx, "What it does (optional)", &s.description),
                ));
                let body = s.body.clone();
                let b = cx.new(move |cx| {
                    TextInput::new(cx, "ping -c {{count:5}} {{host}}")
                        .with_text(body)
                        .mono()
                        .multiline(4)
                        .boxed()
                });
                cx.subscribe(&b, |_, _, _: &ui::input::InputEvent, cx| cx.notify())
                    .detach();
                fields.push(("body".into(), b));
            }
            DialogKind::EditHost(h) => {
                let h = h.clone().unwrap_or_else(Host::new);
                protocol = h.protocol;
                let port = h.port.map(|p| p.to_string()).unwrap_or_default();
                let baud = h.baud.map(|b| b.to_string()).unwrap_or_default();
                for (k, ph, v) in [
                    ("name", "core-sw01", h.name.as_str()),
                    ("group", "Group (optional)", h.group.as_str()),
                    ("host", "10.0.4.21 or example.com", h.host.as_str()),
                    ("user", "admin", h.user.as_str()),
                    ("port", "22", port.as_str()),
                    (
                        "identity_file",
                        "~/.ssh/id_ed25519",
                        h.identity_file.as_str(),
                    ),
                    ("jump", "bastion.example.com", h.jump.as_str()),
                    (
                        "extra_args",
                        "-o ServerAliveInterval=30",
                        h.extra_args.as_str(),
                    ),
                    (
                        "serial_port",
                        if cfg!(windows) {
                            "COM3"
                        } else {
                            "/dev/cu.usbserial-0001"
                        },
                        h.serial_port.as_str(),
                    ),
                    ("baud", "9600", baud.as_str()),
                    ("command", "kubectl exec -it pod -- sh", h.command.as_str()),
                    ("on_connect", "terminal length 0", h.on_connect.as_str()),
                    ("notes", "Notes", h.notes.as_str()),
                ] {
                    let e = input(cx, ph, v);
                    if matches!(
                        k,
                        "host"
                            | "user"
                            | "port"
                            | "identity_file"
                            | "jump"
                            | "extra_args"
                            | "serial_port"
                            | "baud"
                            | "command"
                            | "on_connect"
                    ) {
                        e.update(cx, |i, _| i.mono = true);
                    }
                    fields.push((k.into(), e));
                }
                let pw = input(
                    cx,
                    if h.has_password {
                        "•••••••• saved (type to replace)"
                    } else {
                        "Optional"
                    },
                    "",
                );
                pw.update(cx, |i, _| i.secret = true);
                fields.push(("password".into(), pw));
            }
            DialogKind::RenameTab { current, .. } => {
                let e = input(cx, "Tab name", current);
                e.update(cx, |i, cx| i.select_all_text(cx));
                fields.push(("name".into(), e));
            }
            _ => {}
        }
        let focus_handle = cx.focus_handle();
        if let Some((_, f)) = fields.first() {
            window.focus(&f.focus_handle(cx));
        } else {
            window.focus(&focus_handle);
        }
        Self {
            workspace,
            kind,
            fields,
            focus_handle,
            protocol,
            run_after,
            confirm_flag,
            error: None,
            saved_host: None,
            confirm_delete: false,
            forget_password: false,
            show_advanced: false,
            max_h: 700.,
        }
    }

    fn get(&self, key: &str, cx: &App) -> String {
        self.fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, e)| e.read(cx).text().to_string())
            .unwrap_or_default()
    }

    fn field_entity(&self, key: &str) -> Option<Entity<TextInput>> {
        self.fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, e)| e.clone())
    }

    fn visible_fields(&self) -> Vec<&str> {
        match &self.kind {
            DialogKind::EditHost(_) => {
                let mut v = vec!["name", "group"];
                match self.protocol {
                    Protocol::Ssh | Protocol::Mosh => v.extend(["host", "user", "port"]),
                    Protocol::Telnet => v.extend(["host", "user", "port"]),
                    Protocol::Serial => v.extend(["serial_port", "baud"]),
                    Protocol::Command => v.push("command"),
                }
                if self.protocol != Protocol::Command {
                    v.push("password");
                }
                v.push("on_connect");
                if self.show_advanced {
                    match self.protocol {
                        Protocol::Ssh => v.extend(["identity_file", "jump", "extra_args"]),
                        Protocol::Mosh => v.push("extra_args"),
                        Protocol::Serial => v.push("user"),
                        _ => {}
                    }
                    v.push("notes");
                }
                v
            }
            _ => self.fields.iter().map(|(k, _)| k.as_str()).collect(),
        }
    }

    fn focus_field(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let visible = self.visible_fields();
        let entities: Vec<Entity<TextInput>> = visible
            .iter()
            .filter_map(|k| self.field_entity(k))
            .collect();
        if entities.is_empty() {
            return;
        }
        let cur = entities
            .iter()
            .position(|e| e.focus_handle(cx).is_focused(window))
            .unwrap_or(0);
        let n = entities.len() as isize;
        let next = ((cur as isize + delta).rem_euclid(n)) as usize;
        window.focus(&entities[next].focus_handle(cx));
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(OverlayClosed);
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.saved_host = None;
        let ws = self.workspace.clone();
        match &self.kind {
            DialogKind::RunScript(s) => {
                let values: Vec<(String, String)> = self
                    .fields
                    .iter()
                    .map(|(k, e)| (k.clone(), e.read(cx).text().to_string()))
                    .collect();
                // Required params without defaults must be filled.
                if let Some(missing) = parse_params(&s.body).into_iter().find(|p| {
                    p.default.is_none() && values.iter().any(|(k, v)| *k == p.name && v.is_empty())
                }) {
                    self.error = Some(format!("`{}` needs a value", missing.name));
                    if let Some(e) = self.field_entity(&missing.name) {
                        window.focus(&e.focus_handle(cx));
                    }
                    cx.notify();
                    return;
                }
                let text = render(&s.body, &values);
                let s = s.clone();
                self.close(cx);
                let _ = ws.update(cx, |w, cx| w.execute_script_text(&s, text, window, cx));
            }
            DialogKind::EditScript(existing) => {
                let name = self.get("name", cx).trim().to_string();
                let body = self.get("body", cx);
                if name.is_empty() {
                    self.error = Some("Give the script a name".into());
                    cx.notify();
                    return;
                }
                if body.trim().is_empty() {
                    self.error = Some("The script needs a command".into());
                    cx.notify();
                    return;
                }
                let mut s = existing.clone().unwrap_or_else(|| Script::new("", "", ""));
                s.name = name;
                s.folder = self.get("folder", cx).trim().to_string();
                s.description = self.get("description", cx).trim().to_string();
                s.body = body.trim_end().to_string();
                s.run = self.run_after;
                s.confirm = self.confirm_flag;
                let previous = cx.global::<AppState>().scripts.clone();
                cx.global_mut::<AppState>().scripts.upsert(s);
                if !AppState::save_scripts(cx) {
                    cx.global_mut::<AppState>().scripts = previous;
                    self.error = cx.global::<AppState>().problems.last().cloned();
                    cx.notify();
                    return;
                }
                self.close(cx);
            }
            DialogKind::EditHost(existing) => {
                let mut h = existing.clone().unwrap_or_else(Host::new);
                h.name = self.get("name", cx).trim().to_string();
                h.group = self.get("group", cx).trim().to_string();
                h.protocol = self.protocol;
                h.host = self.get("host", cx).trim().to_string();
                h.user = self.get("user", cx).trim().to_string();
                let port = self.get("port", cx);
                h.port = if port.trim().is_empty() {
                    None
                } else {
                    match port.trim().parse() {
                        Ok(p) if p != 0 => Some(p),
                        _ => {
                            self.error = Some("Port must be a number from 1 to 65535".into());
                            cx.notify();
                            return;
                        }
                    }
                };
                h.identity_file = self.get("identity_file", cx).trim().to_string();
                h.jump = self.get("jump", cx).trim().to_string();
                h.extra_args = self.get("extra_args", cx).trim().to_string();
                h.serial_port = self.get("serial_port", cx).trim().to_string();
                let baud = self.get("baud", cx);
                h.baud = if baud.trim().is_empty() {
                    None
                } else {
                    match baud.trim().parse::<u32>() {
                        Ok(value) if value != 0 => Some(value),
                        _ if h.protocol != Protocol::Serial => None,
                        _ => {
                            self.error = Some("Baud rate must be a positive number".into());
                            cx.notify();
                            return;
                        }
                    }
                };
                h.command = self.get("command", cx).trim().to_string();
                h.on_connect = self.get("on_connect", cx).trim().to_string();
                h.notes = self.get("notes", cx).trim().to_string();
                if h.name.is_empty() {
                    h.name = if h.host.is_empty() {
                        h.serial_port.clone()
                    } else {
                        h.host.clone()
                    };
                }
                let missing = match h.protocol {
                    Protocol::Ssh | Protocol::Mosh | Protocol::Telnet => {
                        h.host.is_empty().then_some("Enter a host name or address")
                    }
                    Protocol::Serial => h.serial_port.is_empty().then_some("Pick a serial port"),
                    Protocol::Command => h.command.is_empty().then_some("Enter the command to run"),
                };
                if let Some(m) = missing {
                    self.error = Some(m.into());
                    cx.notify();
                    return;
                }
                let password = self.get("password", cx);
                let new_password = (!password.is_empty()).then_some(password.as_str());
                let credential_changed = new_password.is_some() || self.forget_password;
                if credential_changed {
                    h.has_password = new_password.is_some();
                }
                let mut hosts = cx.global::<AppState>().hosts.clone();
                hosts.upsert(h.clone());
                let save_host = || {
                    hosts
                        .save()
                        .map_err(|e| format!("Could not save hosts: {e}"))
                };
                let result = if credential_changed {
                    crate::secrets::update(&h.id, new_password, save_host)
                } else {
                    save_host()
                };
                if let Err(e) = result {
                    self.error = Some(e);
                    cx.notify();
                    return;
                }
                cx.global_mut::<AppState>().hosts = hosts;
                cx.refresh_windows();
                self.saved_host = Some(h);
                self.close(cx);
            }
            DialogKind::ConfirmPaste { pane, text, .. } => {
                let text = text.clone();
                let pane = pane.clone();
                self.close(cx);
                let _ = pane.update(cx, |v, cx| v.paste_now(&text, cx));
            }
            DialogKind::ConfirmClosePane { pane, .. } => {
                let pane = *pane;
                self.close(cx);
                let _ = ws.update(cx, |w, cx| w.force_close_pane(pane, window, cx));
            }
            DialogKind::ConfirmCloseTab { tab_id, .. } => {
                let id = *tab_id;
                self.close(cx);
                let _ = ws.update(cx, |w, cx| w.close_tab_by_id(id, window, cx));
            }
            DialogKind::RenameTab { tab_id, .. } => {
                let name = self.get("name", cx).trim().to_string();
                let id = *tab_id;
                self.close(cx);
                let _ = ws.update(cx, |w, cx| {
                    if let Some(t) = w.tabs.iter_mut().find(|t| t.id == id) {
                        t.title = (!name.is_empty()).then_some(name);
                    }
                    cx.notify();
                });
            }
        }
    }

    /// The host as currently typed (no validation), for the live preview.
    fn draft_host(&self, cx: &App) -> Host {
        let mut h = match &self.kind {
            DialogKind::EditHost(Some(h)) => h.clone(),
            _ => Host::new(),
        };
        let g = |k: &str| self.get(k, cx).trim().to_string();
        h.name = g("name");
        h.protocol = self.protocol;
        h.host = g("host");
        h.user = g("user");
        h.port = g("port").parse().ok();
        h.identity_file = g("identity_file");
        h.jump = g("jump");
        h.extra_args = g("extra_args");
        h.serial_port = g("serial_port");
        h.baud = g("baud").parse().ok();
        h.command = g("command");
        h
    }

    fn save_and_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.submit(window, cx);
        if self.error.is_some() {
            return;
        }
        if let Some(h) = self.saved_host.take() {
            let _ = self
                .workspace
                .update(cx, |w, cx| w.open_host(h, window, cx));
        }
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        if !self.confirm_delete {
            self.confirm_delete = true;
            cx.notify();
            return;
        }
        match &self.kind {
            DialogKind::EditScript(Some(s)) => {
                let id = s.id.clone();
                let previous = cx.global::<AppState>().scripts.clone();
                cx.global_mut::<AppState>().scripts.remove(&id);
                if !AppState::save_scripts(cx) {
                    cx.global_mut::<AppState>().scripts = previous;
                    self.error = cx.global::<AppState>().problems.last().cloned();
                    cx.notify();
                    return;
                }
            }
            DialogKind::EditHost(Some(h)) => {
                let id = h.id.clone();
                let previous = cx.global::<AppState>().hosts.clone();
                cx.global_mut::<AppState>().hosts.remove(&id);
                if !AppState::save_hosts(cx) {
                    cx.global_mut::<AppState>().hosts = previous;
                    self.error = cx.global::<AppState>().problems.last().cloned();
                    cx.notify();
                    return;
                }
                crate::secrets::forget(&id);
            }
            _ => {}
        }
        self.close(cx);
    }

    // ── rendering helpers ────────────────────────────────────────────────
    fn footer(
        &self,
        buttons: Vec<AnyElement>,
        left: Option<AnyElement>,
        cx: &App,
    ) -> impl IntoElement {
        let p = ui::palette(cx);
        div()
            .px(px(14.))
            .py(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_t_1()
            .border_color(p.line)
            .bg(p.bg)
            .children(left)
            .child(div().flex_1())
            .children(buttons)
    }

    fn error_line(&self, cx: &App) -> Option<impl IntoElement> {
        let p = ui::palette(cx);
        self.error.clone().map(|e| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(p.err)
                .child(icon(Icon::Warning, 12., p.err))
                .child(e)
        })
    }

    /// Where a script or paste will land: the focused pane, or every pane
    /// of the tab when broadcasting.
    fn target_chips(&self, cx: &App) -> (Vec<(String, gpui::Hsla)>, usize) {
        let p = ui::palette(cx);
        let Some(ws) = self.workspace.upgrade() else {
            return (vec![], 0);
        };
        let ws = ws.read(cx);
        let Some(tab) = ws.active_tab() else {
            return (vec![], 0);
        };
        let label = |v: &Entity<TerminalView>| {
            let v = v.read(cx);
            let t = v.terminal.read(cx);
            let place = t
                .current_dir()
                .map(|d| crate::terminal::session::short_path(&d))
                .unwrap_or_default();
            let title = v.title(cx);
            if place.is_empty() || title == place {
                title
            } else {
                format!("{title} · {place}")
            }
        };
        let leaves = tab.root.leaves();
        if tab.broadcast && leaves.len() > 1 {
            let n = leaves.len();
            (leaves.iter().map(|l| (label(l), p.accent)).collect(), n)
        } else {
            (
                tab.focused_pane()
                    .map(|l| vec![(label(&l), p.ok)])
                    .unwrap_or_default(),
                1,
            )
        }
    }

    fn render_run_script(&mut self, s: &Script, cx: &mut Context<Self>) -> AnyElement {
        let p = ui::palette(cx);
        let params = parse_params(&s.body);
        let values: Vec<(String, String)> = self
            .fields
            .iter()
            .map(|(k, e)| (k.clone(), e.read(cx).text().to_string()))
            .collect();
        let preview = template_lines(&s.body, &params, &values, &p);
        let missing = params
            .iter()
            .filter(|prm| {
                prm.default.is_none()
                    && values
                        .iter()
                        .find(|(k, _)| k == &prm.name)
                        .is_none_or(|(_, v)| v.is_empty())
            })
            .count();
        let (target_items, n_targets) = self.target_chips(cx);
        let mut form = div().flex().flex_col().gap(px(12.));
        for prm in &params {
            if let Some(e) = self.field_entity(&prm.name) {
                let hint = match (&prm.default, prm.secret) {
                    (_, true) => {
                        Some("Masked here. Your shell may record it in history.".to_string())
                    }
                    (Some(d), _) => Some(format!("Leave empty for {d}")),
                    (None, _) => None,
                };
                let label = dialog_ui::humanize(&prm.name);
                form = form.child(ui::field(&label, prm.secret, e, hint.as_deref(), cx));
            }
        }
        let mut chips = vec![];
        if !s.folder.is_empty() {
            chips.push(chip(s.folder.clone(), p.fg_dim));
        }
        if !params.is_empty() {
            chips.push(chip(
                format!(
                    "{} input{}",
                    params.len(),
                    if params.len() == 1 { "" } else { "s" }
                ),
                p.accent,
            ));
        }
        if params.iter().any(|x| x.secret) {
            chips.push(chip_icon(Icon::Lock, "secret", p.secret));
        }
        if s.confirm {
            chips.push(chip_icon(Icon::Warning, "asks first", p.warn));
        }
        let lines = s.body.lines().count().max(1);
        let verb = if s.run { "Run" } else { "Insert" };
        let run_label = if n_targets > 1 {
            format!("{verb} in {n_targets} panes")
        } else {
            verb.to_string()
        };
        let right = (missing > 0).then(|| {
            div()
                .text_color(p.warn)
                .child(format!("{missing} to fill"))
                .into_any_element()
        });
        let max_h = self.max_h;
        ui::modal_card(500., cx)
            .max_h(px(max_h))
            .child(head(
                s.name.clone(),
                chips,
                (!s.description.is_empty()).then(|| s.description.clone()),
                cx,
            ))
            .child(
                div()
                    .id("run-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(16.))
                    .pb(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .when(!target_items.is_empty(), |d| {
                        d.child(targets(
                            if n_targets > 1 {
                                "Broadcast"
                            } else {
                                "Runs in"
                            },
                            target_items,
                            cx,
                        ))
                    })
                    .when(!params.is_empty(), |d| d.child(form))
                    .child(code_block("Will send", right, preview, 14, cx))
                    .children(self.error_line(cx)),
            )
            .child(self.footer(
                vec![
                    ui::button("cancel", "Cancel", ButtonKind::Ghost, cx)
                        .child(ui::kbd("esc", cx))
                        .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                        .into_any_element(),
                    ui::button(
                        "run",
                        run_label,
                        if s.confirm {
                            ButtonKind::Danger
                        } else {
                            ButtonKind::Primary
                        },
                        cx,
                    )
                    .child(if s.confirm {
                        ui::kbd("↵", cx)
                    } else {
                        ui::kbd_on_primary("↵", cx)
                    })
                    .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx)))
                    .into_any_element(),
                ],
                Some(meta(
                    format!(
                        "{lines} line{} · {}",
                        if lines == 1 { "" } else { "s" },
                        if s.run {
                            "runs on Enter"
                        } else {
                            "placed at the prompt"
                        }
                    ),
                    cx,
                )),
                cx,
            ))
            .into_any_element()
    }

    fn render_paste(&mut self, text: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = ui::palette(cx);
        let mut risky = 0;
        let lines: Vec<CodeLine> = text
            .lines()
            .map(|l| match dialog_ui::destructive(l) {
                Some(why) => {
                    risky += 1;
                    let text = format!("{l}   # {why}");
                    let start = l.len();
                    CodeLine {
                        spans: vec![(start..text.len(), p.err)],
                        text,
                        flag: Some(p.err),
                    }
                }
                None => CodeLine::plain(l),
            })
            .collect();
        let n = lines.len();
        let (target_items, n_targets) = self.target_chips(cx);
        let mut chips = vec![chip(format!("{n} lines"), p.fg_dim)];
        if risky > 0 {
            chips.push(chip_icon(Icon::Warning, format!("{risky} risky"), p.err));
        }
        let max_h = self.max_h;
        ui::modal_card(540., cx)
            .max_h(px(max_h))
            .child(head(
                format!("Paste {n} lines?"),
                chips,
                Some(if risky > 0 {
                    "Some of these change things for good. Each line runs the moment it lands."
                        .into()
                } else {
                    "Each line runs as a command the moment it lands.".into()
                }),
                cx,
            ))
            .child(
                div()
                    .id("paste-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(16.))
                    .pb(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .when(!target_items.is_empty(), |d| {
                        d.child(targets(
                            if n_targets > 1 { "Broadcast" } else { "Into" },
                            target_items,
                            cx,
                        ))
                    })
                    .child(code_block("Clipboard", None, lines, 12, cx)),
            )
            .child(self.footer(
                vec![
                    ui::button("cancel", "Cancel", ButtonKind::Ghost, cx)
                        .child(ui::kbd("esc", cx))
                        .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                        .into_any_element(),
                    ui::button(
                        "ok",
                        if n_targets > 1 {
                            format!("Paste in {n_targets} panes")
                        } else {
                            "Paste".into()
                        },
                        if risky > 0 {
                            ButtonKind::Danger
                        } else {
                            ButtonKind::Primary
                        },
                        cx,
                    )
                    .child(if risky > 0 {
                        ui::kbd("↵", cx)
                    } else {
                        ui::kbd_on_primary("↵", cx)
                    })
                    .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx)))
                    .into_any_element(),
                ],
                Some(meta(format!("{} characters", text.chars().count()), cx)),
                cx,
            ))
            .into_any_element()
    }

    fn toggle_row(
        &self,
        id: &'static str,
        label: &str,
        hint: &str,
        on: bool,
        cx: &mut Context<Self>,
        f: impl Fn(&mut Self) + 'static,
    ) -> impl IntoElement {
        let p = ui::palette(cx);
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                ui::switch(id, on, cx).on_click(cx.listener(move |this, _, _, cx| {
                    f(this);
                    cx.notify();
                })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(p.fg)
                            .child(label.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(p.fg_dim)
                            .child(hint.to_string()),
                    ),
            )
    }

    fn render_edit_script(&mut self, existing: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = ui::palette(cx);
        let body = self.get("body", cx);
        let params = parse_params(&body);
        let folders = cx.global::<AppState>().scripts.folders();
        let folder_input = self.field_entity("folder");
        let mut chips = div().flex().flex_wrap().gap(px(5.));
        for f in folders.into_iter().filter(|f| !f.is_empty()).take(10) {
            let fi = folder_input.clone();
            let label = f.clone();
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("folder-chip-{f}")))
                    .px(px(7.))
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(p.line)
                    .text_size(px(11.))
                    .text_color(p.fg_dim)
                    .cursor_pointer()
                    .hover(|s| s.text_color(p.fg).bg(p.hover))
                    .child(label)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(fi) = &fi {
                            let f = f.clone();
                            fi.update(cx, |i, cx| i.set_text(f, cx));
                        }
                    })),
            );
        }
        let mut param_chips = div().flex().flex_wrap().gap(px(5.));
        for prm in &params {
            param_chips = param_chips.child(
                div()
                    .px(px(7.))
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .rounded(px(4.))
                    .bg(if prm.secret { p.secret_soft } else { p.panel_2 })
                    .text_size(px(11.))
                    .font_family(ui::mono_font(cx))
                    .text_color(if prm.secret { p.secret } else { p.fg_muted })
                    .when(prm.secret, |d| d.child(icon(Icon::Lock, 12., p.secret)))
                    .child(match &prm.default {
                        Some(d) => format!("{} = {d}", prm.name),
                        None => prm.name.clone(),
                    }),
            );
        }
        let get = |k: &str| self.field_entity(k).unwrap();
        let mut left: Option<AnyElement> = None;
        if existing {
            left = Some(
                ui::button(
                    "delete",
                    if self.confirm_delete {
                        "Click again to delete"
                    } else {
                        "Delete"
                    },
                    if self.confirm_delete {
                        ButtonKind::Danger
                    } else {
                        ButtonKind::Ghost
                    },
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.delete(cx)))
                .into_any_element(),
            );
        }
        let name_now = self.get("name", cx);
        let mut head_chips = vec![];
        if !params.is_empty() {
            head_chips.push(chip(
                format!(
                    "{} input{}",
                    params.len(),
                    if params.len() == 1 { "" } else { "s" }
                ),
                p.accent,
            ));
        }
        if params.iter().any(|x| x.secret) {
            head_chips.push(chip_icon(Icon::Lock, "secret", p.secret));
        }
        let max_h = self.max_h;
        ui::modal_card(540., cx)
            .max_h(px(max_h))
            .child(head(
                if name_now.trim().is_empty() { "Untitled script".to_string() } else { name_now.trim().to_string() },
                head_chips,
                None,
                cx,
            ))
            .child(
                div()
                    .id("script-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(div().flex().gap(px(10.)).child(div().flex_1().child(ui::field("Name", false, get("name"), None, cx))).child(div().w(px(180.)).child(ui::field("Folder", false, get("folder"), None, cx))))
                    .child(chips)
                    .child(ui::field("Description", false, get("description"), None, cx))
                    .child(ui::field(
                        "Command",
                        false,
                        get("body"),
                        Some("Use {{name}} for a value, {{name:default}} for a default, {{!name}} for a secret that's never saved."),
                        cx,
                    ))
                    .when(!params.is_empty(), |d| d.child(div().flex().flex_col().gap(px(6.)).child(ui::eyebrow("Parameters", cx)).child(param_chips)))
                    .child(
                        div()
                            .flex()
                            .gap(px(24.))
                            .pt(px(2.))
                            .child(self.toggle_row("run-after", "Run immediately", "Press Enter after inserting", self.run_after, cx, |t| t.run_after = !t.run_after))
                            .child(self.toggle_row("confirm-flag", "Ask first", "For destructive commands", self.confirm_flag, cx, |t| t.confirm_flag = !t.confirm_flag)),
                    )
                    .children(self.error_line(cx))
                    .child(div().h(px(6.))),
            )
            .child(self.footer(
                vec![
                    ui::button("cancel", "Cancel", ButtonKind::Ghost, cx).on_click(cx.listener(|this, _, _, cx| this.close(cx))).into_any_element(),
                    ui::button("save", "Save", ButtonKind::Primary, cx)
                        .child(ui::kbd_on_primary(if cfg!(target_os = "macos") { "⌘↵" } else { "Ctrl+↵" }, cx))
                        .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx)))
                        .into_any_element(),
                ],
                left,
                cx,
            ))
            .into_any_element()
    }

    fn render_edit_host(&mut self, existing: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = ui::palette(cx);
        let get = |k: &str| self.field_entity(k).unwrap();
        let protocol = self.protocol;
        let this = cx.entity();
        let seg = ui::segmented(
            "proto",
            &[
                (Protocol::Ssh, "SSH"),
                (Protocol::Mosh, "Mosh"),
                (Protocol::Telnet, "Telnet"),
                (Protocol::Serial, "Serial"),
                (Protocol::Command, "Command"),
            ],
            &protocol,
            move |v, _, cx| {
                this.update(cx, |d, cx| {
                    d.protocol = v;
                    cx.notify();
                })
            },
            cx,
        );
        let mut fields = div().flex().flex_col().gap(px(12.));
        match protocol {
            Protocol::Ssh | Protocol::Mosh => {
                fields = fields.child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .child(div().flex_1().child(ui::field(
                            "Host",
                            false,
                            get("host"),
                            None,
                            cx,
                        )))
                        .child(div().w(px(130.)).child(ui::field(
                            "User",
                            false,
                            get("user"),
                            None,
                            cx,
                        )))
                        .child(div().w(px(80.)).child(ui::field(
                            "Port",
                            false,
                            get("port"),
                            None,
                            cx,
                        ))),
                );
            }
            Protocol::Telnet => {
                fields = fields.child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .child(div().flex_1().child(ui::field(
                            "Host",
                            false,
                            get("host"),
                            None,
                            cx,
                        )))
                        .child(div().w(px(130.)).child(ui::field(
                            "User",
                            false,
                            get("user"),
                            Some("Typed at login:"),
                            cx,
                        )))
                        .child(div().w(px(80.)).child(ui::field(
                            "Port",
                            false,
                            get("port"),
                            None,
                            cx,
                        ))),
                );
            }
            Protocol::Serial => {
                let ports = serial_ports();
                let sp = self.field_entity("serial_port");
                let baud_e = self.field_entity("baud");
                let mut chips = div().flex().flex_wrap().gap(px(5.));
                for port in ports {
                    let sp = sp.clone();
                    let label = port.clone();
                    chips = chips.child(
                        div()
                            .id(SharedString::from(format!("port-{port}")))
                            .px(px(7.))
                            .h(px(20.))
                            .flex()
                            .items_center()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(p.line)
                            .text_size(px(11.))
                            .font_family(ui::mono_font(cx))
                            .text_color(p.fg_dim)
                            .cursor_pointer()
                            .hover(|s| s.text_color(p.fg).bg(p.hover))
                            .child(label)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                if let Some(sp) = &sp {
                                    let port = port.clone();
                                    sp.update(cx, |i, cx| i.set_text(port, cx));
                                }
                            })),
                    );
                }
                let mut bauds = div().flex().flex_wrap().gap(px(5.));
                for b in ["9600", "19200", "38400", "57600", "115200"] {
                    let be = baud_e.clone();
                    bauds = bauds.child(
                        div()
                            .id(SharedString::from(format!("baud-{b}")))
                            .px(px(7.))
                            .h(px(20.))
                            .flex()
                            .items_center()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(p.line)
                            .text_size(px(11.))
                            .font_family(ui::mono_font(cx))
                            .text_color(p.fg_dim)
                            .cursor_pointer()
                            .hover(|s| s.text_color(p.fg).bg(p.hover))
                            .child(b)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                if let Some(be) = &be {
                                    be.update(cx, |i, cx| i.set_text(b, cx));
                                }
                            })),
                    );
                }
                fields =
                    fields
                        .child(
                            div()
                                .flex()
                                .gap(px(10.))
                                .child(div().flex_1().child(ui::field(
                                    "Serial port",
                                    false,
                                    get("serial_port"),
                                    None,
                                    cx,
                                )))
                                .child(div().w(px(110.)).child(ui::field(
                                    "Baud",
                                    false,
                                    get("baud"),
                                    None,
                                    cx,
                                ))),
                        )
                        .child(chips)
                        .child(bauds)
                        .child(div().text_size(px(11.)).text_color(p.fg_dim).child(
                            if cfg!(windows) {
                                "Uses plink (PuTTY) for serial on Windows."
                            } else {
                                "Opens with `screen`. Detach with Ctrl-A then K."
                            },
                        ));
            }
            Protocol::Command => {
                fields = fields.child(ui::field(
                    "Command",
                    false,
                    get("command"),
                    Some("Any program: kubectl exec, docker exec, aws ssm start-session…"),
                    cx,
                ));
            }
        }
        if protocol != Protocol::Command {
            let saved = match &self.kind {
                DialogKind::EditHost(Some(h)) => h.has_password && !self.forget_password,
                _ => false,
            };
            let store = if cfg!(windows) {
                "Windows Credential Manager"
            } else {
                "your Keychain"
            };
            let hint = if saved {
                format!("Saved in {store}.")
            } else {
                format!("Kept in {store}, never in Orbit's files.")
            };
            fields = fields.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(ui::field(
                        "Password",
                        true,
                        get("password"),
                        Some(&hint),
                        cx,
                    ))
                    .when(saved, |d| {
                        d.child(
                            div()
                                .id("forget-password")
                                .text_size(px(11.))
                                .text_color(p.fg_dim)
                                .cursor_pointer()
                                .hover(|s| s.text_color(p.err))
                                .child("Forget saved password")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.forget_password = true;
                                    cx.notify();
                                })),
                        )
                    }),
            );
        }
        let mut left: Option<AnyElement> = None;
        if existing {
            left = Some(
                ui::button(
                    "delete",
                    if self.confirm_delete {
                        "Click again to delete"
                    } else {
                        "Delete"
                    },
                    if self.confirm_delete {
                        ButtonKind::Danger
                    } else {
                        ButtonKind::Ghost
                    },
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.delete(cx)))
                .into_any_element(),
            );
        }
        // Advanced: rarely needed, folded away.
        let adv_open = self.show_advanced;
        let mut advanced = div().flex().flex_col().gap(px(12.));
        if protocol == Protocol::Ssh {
            advanced = advanced.child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(div().flex_1().child(ui::field(
                        "Key file",
                        false,
                        get("identity_file"),
                        None,
                        cx,
                    )))
                    .child(div().flex_1().child(ui::field(
                        "Jump host",
                        false,
                        get("jump"),
                        None,
                        cx,
                    ))),
            );
        }
        if matches!(protocol, Protocol::Ssh | Protocol::Mosh) {
            advanced = advanced.child(ui::field(
                "Extra arguments",
                false,
                get("extra_args"),
                None,
                cx,
            ));
        }
        if protocol == Protocol::Serial {
            advanced = advanced.child(ui::field(
                "Login user",
                false,
                get("user"),
                Some("Typed at a login: prompt"),
                cx,
            ));
        }
        advanced = advanced.child(ui::field("Notes", false, get("notes"), None, cx));
        let disclosure = div()
            .id("advanced")
            .flex()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .text_size(px(11.5))
            .text_color(p.fg_dim)
            .hover(|s| s.text_color(p.fg))
            .child(icon(
                if adv_open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                12.,
                p.fg_dim,
            ))
            .child("Advanced")
            .child(div().text_color(p.fg_faint).child(match protocol {
                Protocol::Ssh => "key file, jump host, extra arguments, notes",
                Protocol::Mosh => "extra arguments, notes",
                Protocol::Serial => "login user, notes",
                _ => "notes",
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_advanced = !this.show_advanced;
                cx.notify();
            }));

        // Live preview of exactly what will run.
        let draft = self.draft_host(cx);
        let (prog, args) = draft.command_line();
        let mut line = prog.clone();
        let mut spans = vec![(0..prog.len(), p.accent)];
        for a in &args {
            line.push(' ');
            let start = line.len();
            let shown = if a.contains(' ') {
                format!("'{a}'")
            } else {
                a.clone()
            };
            line.push_str(&shown);
            if a.starts_with('-') {
                spans.push((start..line.len(), p.fg_dim));
            }
        }
        let will_run = if prog.is_empty() {
            CodeLine {
                text: "Fill in the connection details".into(),
                spans: vec![(0..30, p.fg_faint)],
                flag: None,
            }
        } else {
            CodeLine {
                text: line,
                spans,
                flag: None,
            }
        };
        let mut chips = Vec::new();
        let saved_pw = matches!(&self.kind, DialogKind::EditHost(Some(h)) if h.has_password)
            && !self.forget_password;
        if saved_pw {
            chips.push(chip_icon(Icon::Lock, "password saved", p.ok));
        }
        let title = if !draft.name.trim().is_empty() {
            draft.name.trim().to_string()
        } else if !draft.host.trim().is_empty() {
            draft.host.trim().to_string()
        } else if existing {
            "Edit host".into()
        } else {
            "New host".into()
        };
        let max_h = self.max_h;
        ui::modal_card(560., cx)
            .max_h(px(max_h))
            .child(head(title, chips, None, cx))
            .child(
                div()
                    .id("host-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(16.))
                    .pb(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(seg)
                    .child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .child(div().flex_1().child(ui::field(
                                "Name",
                                false,
                                get("name"),
                                None,
                                cx,
                            )))
                            .child(div().w(px(200.)).child(ui::field(
                                "Group",
                                false,
                                get("group"),
                                None,
                                cx,
                            ))),
                    )
                    .child(fields)
                    .child(ui::field(
                        "Run after connecting",
                        false,
                        get("on_connect"),
                        None,
                        cx,
                    ))
                    .child(disclosure)
                    .when(adv_open, |d| d.child(advanced))
                    .child(code_block("Will run", None, vec![will_run], 2, cx))
                    .children(self.error_line(cx)),
            )
            .child(self.footer(
                vec![
                        ui::button("cancel", "Cancel", ButtonKind::Ghost, cx)
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                            .into_any_element(),
                        ui::button("save", "Save", ButtonKind::Normal, cx)
                            .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx)))
                            .into_any_element(),
                        ui::button("save-connect", "Save & Connect", ButtonKind::Primary, cx)
                            .on_click(cx.listener(|this, _, w, cx| this.save_and_connect(w, cx)))
                            .into_any_element(),
                    ],
                left,
                cx,
            ))
            .into_any_element()
    }

    fn render_confirm(
        &mut self,
        title: &str,
        running: &[String],
        action: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = ui::palette(cx);
        let action = action.to_string();
        ui::modal_card(420., cx)
            .child(head(title.to_string(), vec![], None, cx))
            .child(div().px(px(20.)).pb(px(18.)).child(targets(
                "Running",
                running.iter().map(|r| (r.clone(), p.warn)).collect(),
                cx,
            )))
            .child(self.footer(
                vec![
                    ui::button("cancel", "Keep running", ButtonKind::Ghost, cx)
                        .child(ui::kbd("esc", cx))
                        .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                        .into_any_element(),
                    ui::button("ok", action, ButtonKind::Danger, cx)
                        .child(ui::kbd("↵", cx))
                        .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx)))
                        .into_any_element(),
                ],
                None,
                cx,
            ))
            .into_any_element()
    }
}

/// Script body → preview lines: filled values in the accent colour,
/// secrets masked in plum, defaults dimmed, missing inputs as ‹name›.
fn template_lines(
    body: &str,
    params: &[univrs_core::scripts::Param],
    values: &[(String, String)],
    p: &crate::state::Palette,
) -> Vec<CodeLine> {
    let value_of = |name: &str| {
        values
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    };
    body.lines()
        .map(|line| {
            let mut text = String::new();
            let mut spans = Vec::new();
            let mut rest = line;
            while let Some(open) = rest.find("{{") {
                let Some(close) = rest[open + 2..].find("}}") else {
                    break;
                };
                let inner = &rest[open + 2..open + 2 + close];
                let core = inner.trim().trim_start_matches('!');
                let (name, default) = match core.split_once(':') {
                    Some((n, d)) => (n.trim(), Some(d)),
                    None => (core.trim(), None),
                };
                let param = params.iter().find(|x| x.name == name);
                text.push_str(&rest[..open]);
                if param.is_none() {
                    text.push_str(&rest[open..open + 4 + close]);
                } else {
                    let v = value_of(name);
                    let (shown, color) = if param.is_some_and(|p| p.secret) && !v.is_empty() {
                        ("••••••".to_string(), p.secret)
                    } else if !v.is_empty() {
                        (v.to_string(), p.accent)
                    } else if let Some(d) = default {
                        (d.to_string(), p.accent.opacity(0.6))
                    } else {
                        (format!("‹{name}›"), p.warn)
                    };
                    let start = text.len();
                    text.push_str(&shown);
                    spans.push((start..text.len(), color));
                }
                rest = &rest[open + 4 + close..];
            }
            text.push_str(rest);
            CodeLine {
                text,
                spans,
                flag: None,
            }
        })
        .collect()
}

/// Serial devices currently attached (USB adapters first).
fn serial_ports() -> Vec<String> {
    let mut v: Vec<String> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.port_name)
        // macOS lists both tty.* and cu.*; cu.* is the right one for outgoing.
        .filter(|n| {
            !n.starts_with("/dev/tty.") && !n.contains("Bluetooth") && !n.contains("debug-console")
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

impl Render for Dialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.max_h = (f32::from(window.viewport_size().height) - 72.0).max(300.0);
        let kind = std::mem::replace(
            &mut self.kind,
            DialogKind::RenameTab {
                tab_id: 0,
                current: String::new(),
            },
        );
        let content = match &kind {
            DialogKind::RunScript(s) => self.render_run_script(s, cx),
            DialogKind::EditScript(s) => self.render_edit_script(s.is_some(), cx),
            DialogKind::EditHost(h) => self.render_edit_host(h.is_some(), cx),
            DialogKind::ConfirmPaste { text, .. } => self.render_paste(text, cx),
            DialogKind::ConfirmClosePane { running, .. } => {
                self.render_confirm("Close this pane?", running, "Close pane", cx)
            }
            DialogKind::ConfirmCloseTab { running, .. } => {
                self.render_confirm("Close this tab?", running, "Close tab", cx)
            }
            DialogKind::RenameTab { .. } => {
                let p = ui::palette(cx);
                let name = self.field_entity("name").unwrap();
                ui::modal_card(360., cx)
                    .child(head(
                        "Name this tab",
                        vec![],
                        Some("Empty follows the running program.".into()),
                        cx,
                    ))
                    .child(
                        div()
                            .px(px(16.))
                            .pb(px(14.))
                            .child(ui::field("Name", false, name, None, cx)),
                    )
                    .child(self.footer(
                        vec![
                                ui::button("cancel", "Cancel", ButtonKind::Ghost, cx)
                                    .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                                    .into_any_element(),
                                ui::button("ok", "Rename", ButtonKind::Primary, cx)
                                    .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx)))
                                    .into_any_element(),
                            ],
                        None,
                        cx,
                    ))
                    .text_color(p.fg)
                    .into_any_element()
            }
        };
        self.kind = kind;
        let multiline_form = matches!(self.kind, DialogKind::EditScript(_));
        div()
            .track_focus(&self.focus_handle)
            .key_context("Overlay Dialog")
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.close(cx)))
            .on_action(cx.listener(move |this, _: &Confirm, w, cx| {
                if !multiline_form {
                    this.submit(w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &SubmitForm, w, cx| this.submit(w, cx)))
            .on_action(cx.listener(|this, _: &FocusNextField, w, cx| this.focus_field(1, w, cx)))
            .on_action(
                cx.listener(|this, _: &FocusPreviousField, w, cx| this.focus_field(-1, w, cx)),
            )
            .child(content)
    }
}

#[cfg(test)]
mod template_tests {
    use super::*;

    #[test]
    fn repeated_and_spaced_secret_parameters_never_appear_in_the_preview() {
        let body = "echo {{token}} {{ token }} {{ !token }}";
        let params = parse_params(body);
        let theme = univrs_core::theme::builtin().remove(0);
        let palette = crate::state::Palette::from_theme(&theme, 1.0);
        let preview = template_lines(
            body,
            &params,
            &[("token".into(), "sensitive-value".into())],
            &palette,
        );
        assert_eq!(preview[0].text, "echo •••••• •••••• ••••••");
        assert!(!preview[0].text.contains("sensitive-value"));
    }
}
