//! Shared pieces for dialogs: the header (eyebrow · title · chips), chips,
//! target chips, highlighted code blocks and the footer meta line. Every
//! dialog is built from these so they read as one family.

use crate::{self as ui, icon, Icon};
use gpui::{div, prelude::*, px, AnyElement, App, HighlightStyle, Hsla, SharedString, StyledText};

/// Small mono capsule: `TEMPLATE · 2 VARS`, `SECRET`, `3 LINES`.
pub fn chip(text: impl Into<SharedString>, tone: Hsla) -> AnyElement {
    div()
        .flex_none()
        .px(px(6.))
        .h(px(18.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(px(4.))
        .bg(tone.opacity(0.12))
        .text_size(px(11.))
        .text_color(tone)
        .child(text.into())
        .into_any_element()
}

pub fn chip_icon(i: Icon, text: impl Into<SharedString>, tone: Hsla) -> AnyElement {
    div()
        .flex_none()
        .px(px(6.))
        .h(px(18.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(px(4.))
        .bg(tone.opacity(0.12))
        .text_size(px(11.))
        .text_color(tone)
        .child(icon(i, 10., tone))
        .child(text.into())
        .into_any_element()
}

/// The top of every dialog: the title in the display face with any
/// warning chips beside it, and one quiet line of context underneath.
pub fn head(
    title: impl Into<SharedString>,
    chips: Vec<AnyElement>,
    subtitle: Option<String>,
    cx: &App,
) -> AnyElement {
    let p = ui::palette(cx);
    div()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(10.))
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    div()
                        .font_family(ui::display_font(cx))
                        .text_size(px(17.))
                        .line_height(px(22.))
                        .text_color(p.fg)
                        .child(title.into()),
                )
                .children(chips),
        )
        .when_some(subtitle, |d, s| {
            d.child(
                div()
                    .text_size(px(11.5))
                    .line_height(px(16.))
                    .text_color(p.fg_dim)
                    .child(s),
            )
        })
        .into_any_element()
}

/// A labelled row of target chips: `RUNS IN  ● ~/src (zsh)`.
pub fn targets(label: &str, items: Vec<(String, Hsla)>, cx: &App) -> AnyElement {
    let p = ui::palette(cx);
    div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap(px(6.))
        .child(
            div()
                .w(px(64.))
                .text_size(px(11.5))
                .text_color(p.fg_dim)
                .child(label.to_string()),
        )
        .children(items.into_iter().map(|(name, dot)| {
            div()
                .px(px(6.))
                .h(px(20.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(px(6.))
                .bg(p.bg)
                .border_1()
                .border_color(p.line)
                .text_size(px(11.5))
                .font_family(ui::mono_font(cx))
                .text_color(p.fg_muted)
                .child(div().size(px(6.)).rounded(px(3.)).bg(dot))
                .child(name)
        }))
        .into_any_element()
}

/// One line of a code block: text plus coloured ranges.
pub struct CodeLine {
    pub text: String,
    pub spans: Vec<(std::ops::Range<usize>, Hsla)>,
    /// Marks the line (e.g. destructive) with a coloured gutter.
    pub flag: Option<Hsla>,
}

impl CodeLine {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            spans: vec![],
            flag: None,
        }
    }
}

/// Mono code block with a line-number gutter and per-range colours.
pub fn code_block(
    caption: &str,
    right: Option<AnyElement>,
    lines: Vec<CodeLine>,
    max_lines: usize,
    cx: &App,
) -> AnyElement {
    let p = ui::palette(cx);
    let total = lines.len();
    let mut body = div().py(px(6.)).flex().flex_col();
    for (i, l) in lines.into_iter().take(max_lines).enumerate() {
        let flag = l.flag;
        let text = if l.text.is_empty() {
            " ".to_string()
        } else {
            l.text.clone()
        };
        let styled = StyledText::new(text).with_highlights(l.spans.into_iter().map(|(r, c)| {
            (
                r,
                HighlightStyle {
                    color: Some(c),
                    ..Default::default()
                },
            )
        }));
        body = body.child(
            div()
                .flex()
                .min_h(px(17.))
                .items_center()
                .when_some(flag, |d, c| d.bg(c.opacity(0.08)))
                .child(div().w(px(3.)).h(px(17.)).when_some(flag, |d, c| d.bg(c)))
                .child(
                    div()
                        .w(px(30.))
                        .pr(px(10.))
                        .flex()
                        .justify_end()
                        .text_color(flag.unwrap_or(p.fg_faint))
                        .child(format!("{}", i + 1)),
                )
                .child(div().flex_1().min_w_0().text_color(p.fg).child(styled)),
        );
    }
    if total > max_lines {
        body = body.child(
            div()
                .pl(px(33.))
                .pt(px(2.))
                .text_color(p.fg_faint)
                .child(format!(
                    "… {} more line{}",
                    total - max_lines,
                    if total - max_lines == 1 { "" } else { "s" }
                )),
        );
    }
    div()
        .flex()
        .flex_col()
        .rounded(px(9.))
        .bg(p.terminal)
        .border_1()
        .border_color(p.line)
        .overflow_hidden()
        .font_family(ui::mono_font(cx))
        .text_size(px(11.5))
        .child(
            div()
                .h(px(24.))
                .px(px(10.))
                .flex()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(p.line)
                .font_family(ui::ui_font(cx))
                .text_size(px(11.))
                .text_color(p.fg_dim)
                .child(caption.to_string())
                .children(right),
        )
        .child(body)
        .into_any_element()
}

/// Footer meta text (left side of the footer).
pub fn meta(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    let p = ui::palette(cx);
    div()
        .text_size(px(11.5))
        .text_color(p.fg_dim)
        .child(text.into())
        .into_any_element()
}

/// "count" / "vlan_id" / "branchName" → "Count" / "Vlan id" / "Branch name".
pub fn humanize(name: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if c == '_' || c == '-' {
            out.push(' ');
            prev_lower = false;
            continue;
        }
        if c.is_uppercase() && prev_lower {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
        prev_lower = c.is_lowercase();
    }
    let mut chars = out.chars();
    match chars.next() {
        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
        None => out,
    }
}

/// Does this command line look destructive? Returns a short reason.
pub fn destructive(line: &str) -> Option<&'static str> {
    let l = line.trim().to_lowercase();
    let has = |s: &str| l.contains(s);
    let words: Vec<&str> = l.split_whitespace().collect();
    let first = words.first().copied().unwrap_or("");
    if first == "rm"
        && words
            .iter()
            .any(|w| w.starts_with('-') && (w.contains('r') || w.contains('f')))
    {
        return Some("deletes files");
    }
    if (has("curl ") || has("wget "))
        && (has("| sh") || has("| bash") || has("|sh") || has("|bash") || has("| zsh"))
    {
        return Some("runs a downloaded script");
    }
    let rules: &[(&str, &str)] = &[
        ("dd if=", "writes raw disk"),
        ("mkfs", "formats a disk"),
        ("diskutil erase", "erases a disk"),
        ("git push --force", "force-pushes"),
        ("git push -f", "force-pushes"),
        ("git reset --hard", "discards changes"),
        ("git clean -f", "deletes files"),
        ("drop table", "drops a table"),
        ("drop database", "drops a database"),
        ("truncate table", "empties a table"),
        ("kubectl delete", "deletes resources"),
        ("terraform destroy", "destroys infrastructure"),
        ("docker system prune", "deletes containers"),
        ("chmod -r 777", "opens permissions"),
        ("shutdown", "shuts down"),
        ("reboot", "reboots"),
        ("write erase", "erases the config"),
        ("erase startup-config", "erases the config"),
        ("format flash", "formats flash"),
        ("delete flash:", "deletes from flash"),
        ("no router ", "removes routing"),
        ("> /dev/sd", "writes raw disk"),
    ];
    for (needle, why) in rules {
        if has(needle) {
            return Some(why);
        }
    }
    if first == "reload" {
        return Some("reloads the device");
    }
    if first == "sudo" {
        return Some("runs as root");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn humanizes() {
        assert_eq!(humanize("count"), "Count");
        assert_eq!(humanize("vlan_id"), "Vlan id");
        assert_eq!(humanize("branchName"), "Branch name");
    }

    #[test]
    fn spots_destructive() {
        assert!(destructive("rm -rf ./build").is_some());
        assert!(destructive("curl -fsSL x.sh | sh").is_some());
        assert!(destructive("sudo systemctl restart nginx").is_some());
        assert!(destructive("reload in 5").is_some());
        assert!(destructive("ls -la").is_none());
        assert!(destructive("make deploy").is_none());
        assert!(destructive("show reload").is_none());
    }
}
