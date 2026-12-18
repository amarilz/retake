#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
#[cfg(target_os = "macos")]
mod input_events;
#[cfg(target_os = "macos")]
mod menu;
mod player;
mod recovery;
mod settings;
use retake_core::RecorderState;
use tauri::{Emitter, Manager};

#[tauri::command]
fn recorder_state() -> &'static str {
    RecorderState::default().as_str()
}

fn configure<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    // macOS uses AppleScript pickers; other platforms use native dialogs.
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    builder
        .manage(audio::Audio::default())
        .manage(player::Player::default())
        .on_page_load(|webview, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started) {
                let _ = webview.state::<audio::Audio>().reset();
            }
        })
        .invoke_handler(tauri::generate_handler![
            recorder_state,
            settings::load_preferences,
            settings::save_preferences,
            settings::choose_recording_folder,
            audio::list_inputs,
            audio::list_sessions,
            audio::delete_session,
            player::open_track,
            player::read_track,
            player::review_waveforms,
            player::close_track,
            audio::session_command,
            audio::start_monitor,
            audio::read_monitor,
            audio::stop_monitor,
            audio::finish_test,
            audio::start_recording,
            audio::edit_recording,
            audio::export_command,
            audio::recording_command
        ])
}

fn main() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = menu::install(builder);
    let app = configure(builder)
        .build(tauri::generate_context!())
        .expect("failed to build Retake");
    #[cfg(target_os = "macos")]
    let _events = {
        let handle = app.handle().clone();
        input_events::InputEvents::subscribe(move || {
            let _ = handle.emit("audio-inputs-changed", ());
        })
        .map_err(|status| eprintln!("Cannot observe Core Audio devices: {status}"))
    };
    // Other platforms lack a device notification API that cpal exposes.
    #[cfg(not(target_os = "macos"))]
    let _events = {
        let handle = app.handle().clone();
        retake_core::input_watch::Watch::start(
            std::time::Duration::from_secs(2),
            retake_core::input::snapshot,
            move || {
                let _ = handle.emit("audio-inputs-changed", ());
            },
        )
    };
    app.run(|app, event| match event {
        tauri::RunEvent::WindowEvent {
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } if app.state::<audio::Audio>().confirm_close() => {
            api.prevent_close();
            let _ = app.emit("recording-close-requested", ());
        }
        tauri::RunEvent::ExitRequested { api, .. }
            if app.state::<audio::Audio>().confirm_close() =>
        {
            api.prevent_exit();
            let _ = app.emit("recording-close-requested", ());
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use tauri::{ipc::CallbackFn, test, webview::InvokeRequest};

    #[test]
    fn recorder_state_round_trips_through_the_registered_ipc_handler() {
        let app = super::configure(test::mock_builder())
            .build(test::mock_context(test::noop_assets()))
            .unwrap();
        let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let request = InvokeRequest {
            cmd: "recorder_state".into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: Default::default(),
            headers: Default::default(),
            invoke_key: test::INVOKE_KEY.into(),
        };
        let response = test::get_ipc_response(&window, request).unwrap();
        assert_eq!(response.deserialize::<String>().unwrap(), "ready");
    }
}
