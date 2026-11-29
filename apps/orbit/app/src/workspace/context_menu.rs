//! Right-click menus. The component is `univrs_ui::menu`, shared with the
//! rest of the family; this file says where the workspace keeps it and
//! where focus returns when it closes.

use super::Workspace;
use gpui::{Context, Focusable, Pixels, Point, Window};
use univrs_ui::menu::{self, MenuHost};

pub type Entry = menu::Entry<Workspace>;
pub type ContextMenu = menu::ContextMenu<Workspace>;

/// An item showing the current shortcut of a named binding.
pub fn item(
    label: impl Into<gpui::SharedString>,
    icon: Option<univrs_ui::Icon>,
    binding: Option<&str>,
    cx: &gpui::App,
    run: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) -> Entry {
    menu::item(label, icon, binding, cx, run)
}

impl MenuHost for Workspace {
    fn menu_slot(&mut self) -> &mut Option<ContextMenu> {
        &mut self.context_menu
    }

    fn menu_ref(&self) -> Option<&ContextMenu> {
        self.context_menu.as_ref()
    }

    fn menu_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.library_floats(cx) {
            window.focus(&self.sidebar_filter.focus_handle(cx));
        } else {
            self.focus_active_pane(window, cx);
        }
    }
}

impl Workspace {
    pub fn open_context_menu(
        &mut self,
        position: Point<Pixels>,
        entries: Vec<Entry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        menu::open(self, position, entries, window, cx);
    }

    /// Demo/test helper: highlight the first item.
    pub fn menu_select_first(&mut self, cx: &mut Context<Self>) {
        menu::select_first(self, cx);
    }

    /// Demo/test helper: activate the highlighted item.
    pub fn menu_confirm_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        menu::confirm_selected(self, window, cx);
    }

    pub fn render_context_menu(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        menu::render(self, window, cx)
    }
}
