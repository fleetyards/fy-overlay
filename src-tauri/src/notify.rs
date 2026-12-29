//! Desktop notifications with buttons.

use tauri::AppHandle;

/// Shows a notification. `chosen` gets the ID of the button that was clicked,
/// or something else for a click on the notification itself.
#[cfg(windows)]
pub fn show(
    app: &AppHandle,
    title: &str,
    text: &str,
    buttons: &[(&str, &str)],
    chosen: fn(&AppHandle, Option<&str>),
) -> Result<(), String> {
    let handle = app.clone();
    // The installer puts a shortcut with this ID into the start menu, which
    // gives the notification its name and icon.
    let toast = tauri_winrt_notification::Toast::new(&app.config().identifier).title(title).text1(text);
    buttons
        .iter()
        .fold(toast, |toast, (id, label)| toast.add_button(label, id))
        .on_activated(move |action| {
            chosen(&handle, action.as_deref());
            Ok(())
        })
        .show()
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
pub fn show(
    app: &AppHandle,
    title: &str,
    text: &str,
    buttons: &[(&str, &str)],
    chosen: fn(&AppHandle, Option<&str>),
) -> Result<(), String> {
    let mut note = notify_rust::Notification::new();
    note.appname("Fleetyards Overlay").summary(title).body(text).action("default", "Open");
    for (id, label) in buttons {
        note.action(id, label);
    }
    let (app, text) = (app.clone(), text.to_string());
    // The calls wait, and not for the async runtime's threads.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Other players write some of these texts. A desktop that knows no
        // markup would show the escapes instead.
        let plain = notify_rust::get_capabilities().is_ok_and(|c| !c.iter().any(|c| c == "body-markup"));
        if !plain {
            note.body(&escape(&text));
        }
        match note.show() {
            Ok(shown) => {
                let _ = tx.send(Ok(()));
                shown.wait_for_action(|action| {
                    if action != "__closed" {
                        chosen(&app, Some(action));
                    }
                });
            }
            Err(e) => {
                let _ = tx.send(Err(e.to_string()));
            }
        }
    });
    rx.recv_timeout(std::time::Duration::from_secs(10)).map_err(|e| e.to_string())?
}

/// A notification's text may be read as markup, with links.
#[cfg(any(target_os = "linux", test))]
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_text_stays_a_text() {
        assert_eq!(super::escape("<a href=\"x\">2 & 3</a>"), "&lt;a href=\"x\"&gt;2 &amp; 3&lt;/a&gt;");
    }
}
