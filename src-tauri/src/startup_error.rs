//! What the person sees when Meetesh cannot open its data. Without this the app just closes, with the reason
//! only in the log.

use std::path::Path;

use meetesh_core::Error;

/// The text of the message: what is wrong, that nothing was changed, and what to do.
fn message(error: &Error, data_dir: &Path) -> String {
    let folder = data_dir.display();
    match error {
        Error::NewerDatabase { .. } => format!(
            "Your meetings were last opened by a newer version of Meetesh, and this older version cannot read them safely.\n\n\
             Nothing was changed or deleted. Install the newer version again to see your meetings.\n\n\
             Your data is in:\n{folder}"
        ),
        other => format!("Meetesh could not open its data.\n\n{other}\n\nYour data is in:\n{folder}"),
    }
}

/// Log the reason, show it, and end the app once the person has read it.
pub fn show_and_exit(error: &Error, data_dir: &Path) -> ! {
    log::error!("Meetesh cannot start: {error}");
    show("Meetesh cannot start", &message(error, data_dir));
    std::process::exit(1)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn show(title: &str, text: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(title)
        .set_description(text)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

#[cfg(target_os = "linux")]
fn show(title: &str, text: &str) {
    use gtk::prelude::*;
    let dialog = gtk::MessageDialog::new(
        None::<&gtk::Window>,
        gtk::DialogFlags::MODAL,
        gtk::MessageType::Error,
        gtk::ButtonsType::Ok,
        title,
    );
    dialog.set_title(title);
    dialog.set_secondary_text(Some(text));
    dialog.run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_database_says_what_to_do_and_that_nothing_is_lost() {
        let text = message(&Error::NewerDatabase { found: 27, known: 26 }, Path::new("/data/meetesh"));
        assert!(text.contains("Install the newer version"));
        assert!(text.contains("Nothing was changed"));
        assert!(text.contains("/data/meetesh"));
    }

    #[test]
    fn any_other_failure_shows_its_reason() {
        let text = message(&Error::Other("disk is full".into()), Path::new("/data/meetesh"));
        assert!(text.contains("disk is full"));
    }
}
