use crate::state::PlayerCoordinator;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};

pub fn setup_tray(app: &AppHandle, coordinator: PlayerCoordinator) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Mostrar SpotMel", true, None::<&str>)?;
    let play_pause = MenuItem::with_id(app, "play_pause", "Reproducir / Pausar", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", "Siguiente", true, None::<&str>)?;
    let prev = MenuItem::with_id(app, "prev", "Anterior", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Salir", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&show, &play_pause, &next, &prev, &quit])?;
    let icon = app.default_window_icon().cloned();

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("SpotMel")
        .show_menu_on_left_click(false);
    if let Some(ic) = icon {
        builder = builder.icon(ic);
    }

    let coord_menu = coordinator.clone();
    builder
        .on_menu_event(move |app, event| {
            let c = coord_menu.clone();
            match event.id.as_ref() {
                "show" => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
                "play_pause" => {
                    tauri::async_runtime::spawn(async move {
                        let _ = c.toggle_play_pause().await;
                    });
                }
                "next" => {
                    tauri::async_runtime::spawn(async move {
                        let _ = c.next().await;
                    });
                }
                "prev" => {
                    tauri::async_runtime::spawn(async move {
                        let _ = c.previous().await;
                    });
                }
                "quit" => {
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        })
        .build(app)?;

    Ok(())
}
