//! System notifications, for commands that finish while you're elsewhere.
//! The text goes out of process only to the OS.

/// Show a notification. Failures are logged, never surfaced: a missed
/// notification shouldn't interrupt anything.
pub fn send(title: &str, body: &str) {
    imp::send(title, body);
}

#[cfg(target_os = "macos")]
mod imp {
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSBundle, NSError, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest,
        UNNotificationSound, UNUserNotificationCenter,
    };

    pub fn send(title: &str, body: &str) {
        // The notification center aborts the process outside an app bundle.
        if NSBundle::mainBundle().bundleIdentifier().is_none() {
            fallback(title, body);
            return;
        }
        let (title, body) = (title.to_string(), body.to_string());
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let handler = RcBlock::new(move |granted: Bool, error: *mut NSError| {
            if granted.as_bool() {
                deliver(&title, &body);
            } else if !error.is_null() {
                // Couldn't ask (an unsigned build, say). A denied request
                // has no error: that answer stands, so stay quiet.
                fallback(&title, &body);
            }
        });
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &handler,
        );
    }

    fn deliver(title: &str, body: &str) {
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        let id = NSString::from_str(&format!("orbit-{:?}", std::time::Instant::now()));
        let request =
            UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None);
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, None);
    }

    /// AppleScript's notification: works anywhere. The text travels in
    /// arguments, so nothing in it can act as script.
    fn fallback(title: &str, body: &str) {
        let spawned = std::process::Command::new("/usr/bin/osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "display notification (item 2 of argv) with title (item 1 of argv)",
                "-e",
                "end run",
                title,
                body,
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        if let Err(e) = spawned {
            log::warn!("notification: {e}");
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    /// Reads the text from the environment and escapes it for XML, so
    /// nothing in a command line can act as script or markup.
    const SCRIPT: &str = r#"
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null
$e = { param($s) [System.Security.SecurityElement]::Escape($s) }
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument
$xml.LoadXml("<toast><visual><binding template='ToastGeneric'><text>$(& $e $env:ORBIT_NOTE_TITLE)</text><text>$(& $e $env:ORBIT_NOTE_BODY)</text></binding></visual></toast>")
$toast = New-Object Windows.UI.Notifications.ToastNotification $xml
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('dev.loserlabs.Orbit').Show($toast)
"#;

    pub fn send(title: &str, body: &str) {
        let spawned = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .env("ORBIT_NOTE_TITLE", title)
            .env("ORBIT_NOTE_BODY", body)
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        if let Err(e) = spawned {
            log::warn!("notification: {e}");
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    pub fn send(title: &str, body: &str) {
        let _ = std::process::Command::new("notify-send")
            .args(["--app-name=Orbit", title, body])
            .spawn();
    }
}
