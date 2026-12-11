//! Which title-bar buttons are hidden, as each app's settings keep them: a
//! list of button names. The app menu (☰) and the Settings button are the
//! two ways in with the mouse, so one of them is always there.

pub const MENU: &str = "menu";
pub const SETTINGS: &str = "settings";

pub fn shown(hidden: &[String], id: &str) -> bool {
    !hidden.iter().any(|h| h == id)
}

/// Show or hide a button. Hiding the last way in brings the other back.
pub fn toggle(hidden: &mut Vec<String>, id: &str) {
    if shown(hidden, id) {
        hidden.push(id.to_string());
        let other = match id {
            MENU => SETTINGS,
            SETTINGS => MENU,
            _ => return,
        };
        hidden.retain(|h| h != other);
    } else {
        hidden.retain(|h| h != id);
    }
}

/// For a settings file edited by hand: both hidden shows the menu.
pub fn keep_a_way_in(hidden: &mut Vec<String>) {
    if !shown(hidden, MENU) && !shown(hidden, SETTINGS) {
        hidden.retain(|h| h != MENU);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_and_settings_are_never_both_hidden() {
        let mut h = Vec::new();
        toggle(&mut h, SETTINGS);
        assert!(!shown(&h, SETTINGS) && shown(&h, MENU));
        toggle(&mut h, MENU);
        assert!(shown(&h, SETTINGS) && !shown(&h, MENU));
        toggle(&mut h, MENU);
        assert!(h.is_empty());

        let mut by_hand = vec![MENU.into(), "split".into(), SETTINGS.into()];
        keep_a_way_in(&mut by_hand);
        assert_eq!(by_hand, ["split", SETTINGS]);
    }

    #[test]
    fn other_buttons_come_and_go_on_their_own() {
        let mut h = vec![SETTINGS.to_string()];
        toggle(&mut h, "split");
        assert_eq!(h, [SETTINGS, "split"]);
        toggle(&mut h, "split");
        assert_eq!(h, [SETTINGS]);
    }
}
