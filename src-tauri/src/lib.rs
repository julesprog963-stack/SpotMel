mod audio;
mod commands;
mod crypto;
mod db;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;
mod diagnostics;
mod discovery;
mod downloads;
mod jam;
mod local_enrich;
mod lyrics;
mod models;
mod providers;
mod resolver;
mod state;
mod updater;

use commands::AppServices;
use db::Database;
use downloads::DownloadManager;
use jam::JamCoordinator;
use providers::registry::ProviderRegistry;
use providers::spotify::SpotifyClient;
use providers::ytmusic::YtMusicClient;
use reqwest::Client;
use resolver::AudioResolver;
use state::PlayerCoordinator;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_os::init())
        .setup(|app| {
            #[cfg(target_os = "android")]
            audio::android::set_app_handle(app.handle());

            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("No se pudo obtener app_data_dir: {e}"))?;
            let default_dl_dir = app
                .path()
                .audio_dir()
                .unwrap_or_else(|_| app_data_dir.clone())
                .join("SpotMel");

            let db = Database::open(&app_data_dir, default_dl_dir)?;
            let http = Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .map_err(|e| e.to_string())?;
            let spotify = SpotifyClient::new(db.clone(), http.clone());
            let ytmusic = YtMusicClient::new(db.clone(), http.clone());
            let providers = ProviderRegistry::with_defaults(db.clone(), spotify.clone(), ytmusic.clone());
            let google_drive = crate::providers::google_drive::GoogleDriveClient::new(db.clone(), http.clone());
            let resolver = AudioResolver::new(db.clone(), ytmusic.clone());
            let downloads = DownloadManager::new(db.clone(), resolver.clone(), http.clone());
            let jam = JamCoordinator::new(http.clone());
            let player = PlayerCoordinator::init(
                app.handle().clone(),
                db.clone(),
                resolver.clone(),
                ytmusic.clone(),
                jam.clone(),
            )?;

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                let _ = desktop::tray::setup_tray(app.handle(), player.clone());
                let db_close = db.clone();
                if let Some(win) = app.get_webview_window("main") {
                    let win_clone = win.clone();
                    win.on_window_event(move |event| {
                        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                            let settings = db_close.load_app_settings();
                            if settings.minimize_to_tray {
                                api.prevent_close();
                                let _ = win_clone.hide();
                            }
                        }
                    });
                }
            }

            let downloads_resume = downloads.clone();
            let app_handle_resume = app.handle().clone();
            let db_enrich = db.clone();
            let http_enrich = http.clone();
            let ytmusic_enrich = ytmusic.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                downloads_resume.resume_interrupted(app_handle_resume.clone()).await;
                local_enrich::spawn_local_enrichment(
                    app_handle_resume,
                    db_enrich,
                    http_enrich,
                    ytmusic_enrich,
                );
            });

            app.manage(AppServices {
                db,
                http,
                providers,
                spotify,
                google_drive,
                ytmusic,
                resolver,
                downloads,
                jam,
                player,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            diagnostics::check_environment,
            commands::get_settings,
            commands::update_settings,
            commands::update_local_profile,
            commands::get_profile_stats,
            commands::record_usage_event,
            commands::start_spotify_login,
            commands::complete_spotify_cookie,
            commands::complete_spotify_callback,
            commands::logout_spotify,
            commands::start_ytmusic_login,
            commands::complete_ytmusic_cookie,
            commands::logout_ytmusic,
            commands::get_home_feed,
            commands::get_radio_matalo,
            commands::dismiss_radio_track,
            commands::search_music,
            commands::list_recent_searches,
            commands::clear_recent_searches,
            commands::get_library_playlists,
            commands::get_playlist_detail,
            commands::create_playlist,
            commands::add_tracks_to_playlist,
            commands::delete_local_playlist,
            commands::get_liked_songs,
            commands::toggle_like_track,
            commands::add_tracks_to_liked,
            commands::check_local_likes,
            commands::get_album_detail,
            commands::get_artist_detail,
            commands::get_player_state,
            commands::play_context,
            commands::add_to_queue,
            commands::play_next,
            commands::insert_into_queue,
            commands::reorder_queue,
            commands::remove_from_queue,
            commands::undo_remove_recommendation,
            commands::clear_next_in_queue,
            commands::jump_to_queue_item,
            commands::toggle_play_pause,
            commands::next_track,
            commands::previous_track,
            commands::seek_track,
            commands::set_volume,
            commands::set_volume_fast,
            commands::save_playback_position,
            commands::toggle_mute,
            commands::cycle_shuffle,
            commands::set_shuffle_mode,
            commands::cycle_repeat,
            commands::set_sleep_timer,
            commands::search_audio_alternatives,
            commands::pin_audio_source,
            commands::get_lyrics,
            commands::translate_lyrics,
            commands::download_tracks,
            commands::list_downloads,
            commands::delete_download,
            commands::toggle_collection_sync,
            commands::list_synced_collections,
            commands::scan_local_files,
            commands::list_local_files,
            commands::request_local_audio_permission,
            commands::pick_local_music_dir,
            commands::update_yt_dlp,
            commands::start_jam_host,
            commands::join_jam_room,
            commands::kick_jam_participant,
            commands::leave_jam,
            commands::check_app_update,
            commands::open_release_url,
            commands::take_pending_external_url,
            commands::open_external_url,
            commands::share_track_native,
            commands::resolve_spotify_share_url,
            commands::open_track_in_spotify,
            commands::are_spotify_links_enabled,
            commands::open_android_link_settings,
            commands::get_google_sync_status,
            commands::start_google_login,
            commands::complete_google_token,
            commands::logout_google,
            commands::backup_to_google_drive,
            commands::restore_from_google_drive,
        ])
        .build(tauri::generate_context!())
        .expect("error while building SpotMel")
        .run(|app, event| {
            #[cfg(target_os = "android")]
            match event {
                tauri::RunEvent::ExitRequested { code: None, api, .. } => {
                    // Keep Rust runtime and foreground playback/download services alive
                    // when Android reclaims or recreates MainActivity in background.
                    api.prevent_exit();
                }
                tauri::RunEvent::ActivityRequested { activity_id, .. } => {
                    if app.get_webview_window("main").is_none() {
                        if let Some(win_cfg) = app.config().app.windows.first().cloned() {
                            if let Ok(builder) = tauri::WebviewWindowBuilder::from_config(app, &win_cfg) {
                                if let Err(err) = builder.activity_id(activity_id).build() {
                                    eprintln!("SpotMel: failed to reattach window on ActivityRequested: {err}");
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, event);
        });
}
