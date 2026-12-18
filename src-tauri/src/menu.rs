//! AppKit's built-in Quit sends terminate: directly, bypassing Tauri's
//! ExitRequested event. Route the menu and Cmd+Q through the same guard.
use crate::audio::Audio;
use tauri::{
    Emitter, Manager, Runtime,
    menu::{Menu, MenuItem, MenuItemKind},
};

const QUIT: &str = "retake-quit";

pub(crate) fn should_exit(id: &str, audio: &Audio) -> bool {
    id == QUIT && !audio.confirm_close()
}

pub fn install<R: Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder
        .menu(|app| {
            let menu = Menu::default(app)?;
            // Tauri 2 puts Quit last in the macOS application submenu.
            let items = menu.items()?;
            let application = items[0].as_submenu_unchecked();
            let entries = application.items()?;
            assert!(matches!(entries.last(), Some(MenuItemKind::Predefined(_))));
            application.remove_at(entries.len() - 1)?;
            application.append(&MenuItem::with_id(
                app,
                QUIT,
                "Quit Retake",
                true,
                Some("Cmd+Q"),
            )?)?;
            Ok(menu)
        })
        .on_menu_event(|app, event| {
            if should_exit(event.id().as_ref(), &app.state::<Audio>()) {
                app.exit(0);
            } else if event.id().as_ref() == QUIT {
                let _ = app.emit("recording-close-requested", ());
            }
        })
}
