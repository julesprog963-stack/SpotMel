use crate::audio::AudioEvent;
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jlong};
use jni::{JNIEnv, JavaVM};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex as StdMutex, OnceLock};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

struct AndroidBridgeRefs {
    vm: JavaVM,
    bridge_class: GlobalRef,
}

static BRIDGE: OnceLock<AndroidBridgeRefs> = OnceLock::new();
static EVENT_TX: StdMutex<Option<mpsc::UnboundedSender<AudioEvent>>> = StdMutex::new(None);
static APP_HANDLE: StdMutex<Option<AppHandle>> = StdMutex::new(None);
static PENDING_OAUTH_CODE: StdMutex<Option<String>> = StdMutex::new(None);
static PENDING_OAUTH_ERROR: StdMutex<Option<String>> = StdMutex::new(None);
static PENDING_SP_DC: StdMutex<Option<String>> = StdMutex::new(None);
static PENDING_YTMUSIC_COOKIE: StdMutex<Option<String>> = StdMutex::new(None);
static PENDING_EXTERNAL_URL: StdMutex<Option<String>> = StdMutex::new(None);
static PENDING_GOOGLE_TOKEN: StdMutex<Option<String>> = StdMutex::new(None);
static PENDING_GOOGLE_ERROR: StdMutex<Option<String>> = StdMutex::new(None);
static SILENT_GOOGLE_WAITER: StdMutex<Option<tokio::sync::oneshot::Sender<Result<String, String>>>> =
    StdMutex::new(None);
static LOCAL_PERM_WAITER: StdMutex<Option<tokio::sync::oneshot::Sender<bool>>> =
    StdMutex::new(None);
static LOCAL_DIR_WAITER: StdMutex<Option<tokio::sync::oneshot::Sender<Option<String>>>> =
    StdMutex::new(None);
static WEBVIEW_FOREGROUND: AtomicBool = AtomicBool::new(true);

pub fn is_foreground() -> bool {
    WEBVIEW_FOREGROUND.load(Ordering::Relaxed)
}

pub fn register_event_sender(tx: mpsc::UnboundedSender<AudioEvent>) {
    if let Ok(mut guard) = EVENT_TX.lock() {
        *guard = Some(tx);
    }
}

pub fn set_app_handle(app: &AppHandle) {
    if let Ok(mut guard) = APP_HANDLE.lock() {
        *guard = Some(app.clone());
    }
    if PENDING_OAUTH_CODE.lock().ok().and_then(|g| g.as_ref().map(|_| ())).is_some() {
        let _ = app.emit("spotify-oauth-code-ready", ());
    }
    if let Ok(mut pending_err) = PENDING_OAUTH_ERROR.lock() {
        if let Some(err) = pending_err.take() {
            let _ = app.emit("spotify-oauth-error", err);
        }
    }
    if PENDING_GOOGLE_TOKEN.lock().ok().and_then(|g| g.as_ref().map(|_| ())).is_some() {
        let _ = app.emit("google-auth-token-ready", ());
    }
    if let Ok(mut pending_gerr) = PENDING_GOOGLE_ERROR.lock() {
        if let Some(err) = pending_gerr.take() {
            let _ = app.emit("google-auth-error", err);
        }
    }
    if PENDING_SP_DC.lock().ok().and_then(|g| g.as_ref().map(|_| ())).is_some() {
        let _ = app.emit("spotify-sp-dc-ready", ());
    }
    if PENDING_YTMUSIC_COOKIE.lock().ok().and_then(|g| g.as_ref().map(|_| ())).is_some() {
        let _ = app.emit("ytmusic-cookie-ready", ());
    }
}

pub fn take_pending_spotify_oauth_code() -> Option<String> {
    PENDING_OAUTH_CODE.lock().ok().and_then(|mut g| g.take())
}

pub fn take_pending_spotify_cookie() -> Option<String> {
    PENDING_SP_DC.lock().ok().and_then(|mut g| g.take())
}

pub fn take_pending_ytmusic_cookie() -> Option<String> {
    PENDING_YTMUSIC_COOKIE.lock().ok().and_then(|mut g| g.take())
}

pub fn take_pending_google_token() -> Option<String> {
    PENDING_GOOGLE_TOKEN.lock().ok().and_then(|mut g| g.take())
}

fn with_bridge<F, R>(f: F) -> Result<R, String>
where
    F: FnOnce(&mut JNIEnv<'_>, &JClass<'_>) -> Result<R, String>,
{
    let bridge = BRIDGE
        .get()
        .ok_or_else(|| "SpotMelAudioBridge JNI aún no inicializado".to_string())?;
    let mut env = bridge
        .vm
        .attach_current_thread()
        .map_err(|e| format!("Error JNI attach_current_thread: {e}"))?;
    let cls_obj: &JObject<'_> = bridge.bridge_class.as_obj();
    let cls: &JClass<'_> = cls_obj.into();
    let res = f(&mut env, cls);
    if matches!(env.exception_check(), Ok(true)) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    res
}

fn get_jstring(env: &mut JNIEnv<'_>, s: &JString<'_>) -> String {
    env.get_string(s)
        .map(|js| js.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[no_mangle]
pub extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeInit(
    env: JNIEnv<'_>,
    class: JClass<'_>,
) {
    let Ok(vm) = env.get_java_vm() else {
        return;
    };
    let Ok(global) = env.new_global_ref(class) else {
        return;
    };
    let _ = BRIDGE.set(AndroidBridgeRefs {
        vm,
        bridge_class: global,
    });
}

#[no_mangle]
pub extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeSetForeground(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    foreground: jboolean,
) {
    WEBVIEW_FOREGROUND.store(foreground != 0, Ordering::Relaxed);
}

#[no_mangle]
pub extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnAudioEvent(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    kind: JString<'_>,
    num_value: jlong,
    text_value: JString<'_>,
) {
    let kind_str = get_jstring(&mut env, &kind);
    let text_str = get_jstring(&mut env, &text_value);

    let event = match kind_str.as_str() {
        "position" => AudioEvent::PositionMs(num_value.max(0) as u64),
        "duration" => AudioEvent::DurationMs(num_value.max(0) as u64),
        "paused" => AudioEvent::Paused(num_value != 0),
        "ended" => AudioEvent::TrackEnded,
        "error" => AudioEvent::Error(if text_str.is_empty() {
            "Error de ExoPlayer".to_string()
        } else {
            text_str
        }),
        _ => return,
    };

    if let Ok(guard) = EVENT_TX.lock() {
        if let Some(ref tx) = *guard {
            let _ = tx.send(event);
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnMediaAction(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    action: JString<'_>,
) {
    let act = get_jstring(&mut env, &action);
    let ev = match act.as_str() {
        "next" => AudioEvent::RemoteNext,
        "prev" => AudioEvent::RemotePrevious,
        "toggle_like" => AudioEvent::RemoteToggleLike,
        _ => return,
    };
    if let Ok(guard) = EVENT_TX.lock() {
        if let Some(ref tx) = *guard {
            let _ = tx.send(ev);
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnOAuthCode(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    code: JString<'_>,
) {
    let code_str = get_jstring(&mut env, &code);
    if code_str.is_empty() {
        return;
    }
    if let Ok(mut pending) = PENDING_OAUTH_CODE.lock() {
        *pending = Some(code_str);
    }
    if let Ok(guard) = APP_HANDLE.lock() {
        if let Some(ref app) = *guard {
            let _ = app.emit("spotify-oauth-code-ready", ());
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnOAuthError(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    error: JString<'_>,
) {
    let err_str = get_jstring(&mut env, &error);
    if err_str.is_empty() {
        return;
    }
    if let Ok(guard) = APP_HANDLE.lock() {
        if let Some(ref app) = *guard {
            let _ = app.emit("spotify-oauth-error", err_str);
            return;
        }
    }
    if let Ok(mut pending) = PENDING_OAUTH_ERROR.lock() {
        *pending = Some(err_str);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnSpotifyCookie(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    sp_dc: JString<'_>,
) {
    let cookie_str = get_jstring(&mut env, &sp_dc);
    if cookie_str.is_empty() {
        return;
    }
    if let Ok(mut pending) = PENDING_SP_DC.lock() {
        *pending = Some(cookie_str);
    }
    if let Ok(guard) = APP_HANDLE.lock() {
        if let Some(ref app) = *guard {
            let _ = app.emit("spotify-sp-dc-ready", ());
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnSpotifyAuthError(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    error: JString<'_>,
) {
    let err_str = get_jstring(&mut env, &error);
    if err_str.is_empty() {
        return;
    }
    if let Ok(guard) = APP_HANDLE.lock() {
        if let Some(ref app) = *guard {
            let _ = app.emit("spotify-oauth-error", err_str);
            return;
        }
    }
    if let Ok(mut pending) = PENDING_OAUTH_ERROR.lock() {
        *pending = Some(err_str);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnYtMusicCookie(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    cookie: JString<'_>,
) {
    let cookie_str = get_jstring(&mut env, &cookie);
    if cookie_str.is_empty() {
        return;
    }
    if let Ok(mut pending) = PENDING_YTMUSIC_COOKIE.lock() {
        *pending = Some(cookie_str);
    }
    if let Ok(guard) = APP_HANDLE.lock() {
        if let Some(ref app) = *guard {
            let _ = app.emit("ytmusic-cookie-ready", ());
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnYtMusicAuthError(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    error: JString<'_>,
) {
    let err_str = get_jstring(&mut env, &error);
    if err_str.is_empty() {
        return;
    }
    if let Ok(guard) = APP_HANDLE.lock() {
        if let Some(ref app) = *guard {
            let _ = app.emit("ytmusic-auth-error", err_str);
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnExternalUrl(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    url: JString<'_>,
) {
    let url_str = get_jstring(&mut env, &url).trim().to_string();
    if url_str.is_empty() {
        return;
    }
    if let Ok(mut pending) = PENDING_EXTERNAL_URL.lock() {
        *pending = Some(url_str.clone());
    }
    if let Ok(guard) = APP_HANDLE.lock() {
        if let Some(ref app) = *guard {
            let _ = app.emit("external-url", url_str);
        }
    }
}

pub fn take_pending_external_url() -> Option<String> {
    PENDING_EXTERNAL_URL
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
}

pub fn share_text(title: &str, text: &str) -> Result<bool, String> {
    with_bridge(|env, cls| {
        let j_title = env.new_string(title).map_err(|e| e.to_string())?;
        let j_text = env.new_string(text).map_err(|e| e.to_string())?;
        let res = env
            .call_static_method(
                cls,
                "shareText",
                "(Ljava/lang/String;Ljava/lang/String;)Z",
                &[JValue::Object(&j_title), JValue::Object(&j_text)],
            )
            .map_err(|e| format!("JNI shareText: {e}"))?;
        Ok(res.z().unwrap_or(false))
    })
}

pub fn share_image_base64(title: &str, text: &str, png_base64: &str) -> Result<bool, String> {
    with_bridge(|env, cls| {
        let j_title = env.new_string(title).map_err(|e| e.to_string())?;
        let j_text = env.new_string(text).map_err(|e| e.to_string())?;
        let j_png = env.new_string(png_base64).map_err(|e| e.to_string())?;
        let res = env
            .call_static_method(
                cls,
                "shareImageBase64",
                "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Z",
                &[
                    JValue::Object(&j_title),
                    JValue::Object(&j_text),
                    JValue::Object(&j_png),
                ],
            )
            .map_err(|e| format!("JNI shareImageBase64: {e}"))?;
        Ok(res.z().unwrap_or(false))
    })
}

pub fn are_spotify_links_enabled() -> Result<bool, String> {
    with_bridge(|env, cls| {
        let res = env
            .call_static_method(cls, "areSpotifyLinksEnabled", "()Z", &[])
            .map_err(|e| format!("JNI areSpotifyLinksEnabled: {e}"))?;
        Ok(res.z().unwrap_or(false))
    })
}

pub fn open_default_link_settings() -> Result<bool, String> {
    with_bridge(|env, cls| {
        let res = env
            .call_static_method(cls, "openDefaultLinkSettings", "()Z", &[])
            .map_err(|e| format!("JNI openDefaultLinkSettings: {e}"))?;
        Ok(res.z().unwrap_or(false))
    })
}

pub fn open_in_spotify(url: &str) -> Result<bool, String> {
    with_bridge(|env, cls| {
        let j_url = env.new_string(url).map_err(|e| e.to_string())?;
        let res = env
            .call_static_method(
                cls,
                "openInSpotify",
                "(Ljava/lang/String;)Z",
                &[JValue::Object(&j_url)],
            )
            .map_err(|e| format!("JNI openInSpotify: {e}"))?;
        Ok(res.z().unwrap_or(false))
    })
}

pub fn open_spotify_login() -> Result<(), String> {
    with_bridge(|env, cls| {
        env.call_static_method(cls, "openSpotifyLogin", "()V", &[])
            .map_err(|e| format!("JNI openSpotifyLogin: {e}"))?;
        Ok(())
    })
}

pub fn clear_spotify_cookies() -> Result<(), String> {
    with_bridge(|env, cls| {
        env.call_static_method(cls, "clearSpotifyCookies", "()V", &[])
            .map_err(|e| format!("JNI clearSpotifyCookies: {e}"))?;
        Ok(())
    })
}

pub fn open_ytmusic_login() -> Result<(), String> {
    with_bridge(|env, cls| {
        env.call_static_method(cls, "openYtMusicLogin", "()V", &[])
            .map_err(|e| format!("JNI openYtMusicLogin: {e}"))?;
        Ok(())
    })
}

pub fn clear_ytmusic_cookies() -> Result<(), String> {
    with_bridge(|env, cls| {
        env.call_static_method(cls, "clearYtMusicCookies", "()V", &[])
            .map_err(|e| format!("JNI clearYtMusicCookies: {e}"))?;
        Ok(())
    })
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    with_bridge(|env, cls| {
        let j_url = env.new_string(url).map_err(|e| e.to_string())?;
        env.call_static_method(
            cls,
            "openExternalUrl",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&j_url)],
        )
        .map_err(|e| format!("JNI openExternalUrl: {e}"))?;
        Ok(())
    })
}

pub fn extract_audio_url(video_id: &str, quality: &str) -> Result<String, String> {
    with_bridge(|env, cls| {
        let j_vid = env.new_string(video_id).map_err(|e| e.to_string())?;
        let j_qual = env.new_string(quality).map_err(|e| e.to_string())?;
        let result = env
            .call_static_method(
                cls,
                "extractAudioUrl",
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&j_vid), JValue::Object(&j_qual)],
            )
            .map_err(|e| format!("JNI extractAudioUrl: {e}"))?;
        let obj = result.l().map_err(|e| e.to_string())?;
        let j_str = JString::from(obj);
        let url = get_jstring(env, &j_str);
        if let Some(err) = url.strip_prefix("ERR:") {
            return Err(format!("NewPipeExtractor: {err}"));
        }
        if url.is_empty() {
            return Err("NewPipeExtractor devolvió una URL vacía".to_string());
        }
        Ok(url)
    })
}

pub fn load_track(
    url: &str,
    title: &str,
    artist: &str,
    album: &str,
    artwork_url: &str,
    start_pos_ms: u64,
) -> Result<(), String> {
    with_bridge(|env, cls| {
        let j_url = env.new_string(url).map_err(|e| e.to_string())?;
        let j_title = env.new_string(title).map_err(|e| e.to_string())?;
        let j_artist = env.new_string(artist).map_err(|e| e.to_string())?;
        let j_album = env.new_string(album).map_err(|e| e.to_string())?;
        let j_art = env.new_string(artwork_url).map_err(|e| e.to_string())?;
        env.call_static_method(
            cls,
            "loadTrack",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;J)V",
            &[
                JValue::Object(&j_url),
                JValue::Object(&j_title),
                JValue::Object(&j_artist),
                JValue::Object(&j_album),
                JValue::Object(&j_art),
                JValue::Long(start_pos_ms as jlong),
            ],
        )
        .map_err(|e| format!("JNI loadTrack: {e}"))?;
        Ok(())
    })
}

pub fn crossfade_to_track(
    url: &str,
    title: &str,
    artist: &str,
    album: &str,
    artwork_url: &str,
    fade_ms: u64,
) -> Result<(), String> {
    with_bridge(|env, cls| {
        let j_url = env.new_string(url).map_err(|e| e.to_string())?;
        let j_title = env.new_string(title).map_err(|e| e.to_string())?;
        let j_artist = env.new_string(artist).map_err(|e| e.to_string())?;
        let j_album = env.new_string(album).map_err(|e| e.to_string())?;
        let j_art = env.new_string(artwork_url).map_err(|e| e.to_string())?;
        env.call_static_method(
            cls,
            "crossfadeToTrack",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;J)V",
            &[
                JValue::Object(&j_url),
                JValue::Object(&j_title),
                JValue::Object(&j_artist),
                JValue::Object(&j_album),
                JValue::Object(&j_art),
                JValue::Long(fade_ms as jlong),
            ],
        )
        .map_err(|e| format!("JNI crossfadeToTrack: {e}"))?;
        Ok(())
    })
}

pub fn set_paused(paused: bool) -> Result<(), String> {
    with_bridge(|env, cls| {
        env.call_static_method(
            cls,
            "setPaused",
            "(Z)V",
            &[JValue::Bool(if paused { 1 } else { 0 } as jboolean)],
        )
        .map_err(|e| format!("JNI setPaused: {e}"))?;
        Ok(())
    })
}

pub fn stop() -> Result<(), String> {
    with_bridge(|env, cls| {
        env.call_static_method(cls, "stop", "()V", &[])
            .map_err(|e| format!("JNI stop: {e}"))?;
        Ok(())
    })
}

pub fn seek_ms(position_ms: u64) -> Result<(), String> {
    with_bridge(|env, cls| {
        env.call_static_method(
            cls,
            "seekMs",
            "(J)V",
            &[JValue::Long(position_ms as jlong)],
        )
        .map_err(|e| format!("JNI seekMs: {e}"))?;
        Ok(())
    })
}

pub fn set_volume(volume: u8) -> Result<(), String> {
    with_bridge(|env, cls| {
        env.call_static_method(
            cls,
            "setVolume",
            "(I)V",
            &[JValue::Int(volume as jint)],
        )
        .map_err(|e| format!("JNI setVolume: {e}"))?;
        Ok(())
    })
}

pub fn set_muted(muted: bool) -> Result<(), String> {
    with_bridge(|env, cls| {
        env.call_static_method(
            cls,
            "setMuted",
            "(Z)V",
            &[JValue::Bool(if muted { 1 } else { 0 } as jboolean)],
        )
        .map_err(|e| format!("JNI setMuted: {e}"))?;
        Ok(())
    })
}

pub fn set_transition_wakelock(active: bool) -> Result<(), String> {
    with_bridge(|env, cls| {
        env.call_static_method(
            cls,
            "setTransitionWakeLock",
            "(Z)V",
            &[JValue::Bool(if active { 1 } else { 0 } as jboolean)],
        )
        .map_err(|e| format!("JNI setTransitionWakeLock: {e}"))?;
        Ok(())
    })
}

pub fn update_download_notification(
    active: bool,
    completed: u32,
    total: u32,
    current_title: &str,
    progress_pct: u32,
) -> Result<(), String> {
    with_bridge(|env, cls| {
        let j_title = env.new_string(current_title).map_err(|e| e.to_string())?;
        env.call_static_method(
            cls,
            "updateDownloadNotification",
            "(ZIILjava/lang/String;I)V",
            &[
                JValue::Bool(if active { 1 } else { 0 } as jboolean),
                JValue::Int(completed as jint),
                JValue::Int(total as jint),
                JValue::Object(&j_title),
                JValue::Int(progress_pct as jint),
            ],
        )
        .map_err(|e| format!("JNI updateDownloadNotification: {e}"))?;
        Ok(())
    })
}

pub fn apply_audio_filters(eq_bands: &[f32], normalize: bool) -> Result<(), String> {
    with_bridge(|env, cls| {
        let arr = env
            .new_float_array(eq_bands.len() as i32)
            .map_err(|e| e.to_string())?;
        env.set_float_array_region(&arr, 0, eq_bands)
            .map_err(|e| e.to_string())?;
        env.call_static_method(
            cls,
            "applyAudioEffects",
            "([FZ)V",
            &[
                JValue::Object(&arr),
                JValue::Bool(if normalize { 1 } else { 0 } as jboolean),
            ],
        )
        .map_err(|e| format!("JNI applyAudioEffects: {e}"))?;
        Ok(())
    })
}

pub fn start_google_auth(silent_only: bool) -> Result<(), String> {
    with_bridge(|env, cls| {
        env.call_static_method(
            cls,
            "startGoogleDriveAuth",
            "(Z)V",
            &[JValue::Bool(if silent_only { 1 } else { 0 } as jboolean)],
        )
        .map_err(|e| format!("JNI startGoogleDriveAuth: {e}"))?;
        Ok(())
    })
}

pub async fn refresh_google_token_silent() -> Result<String, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    if let Ok(mut slot) = SILENT_GOOGLE_WAITER.lock() {
        *slot = Some(tx);
    }
    if let Err(e) = start_google_auth(true) {
        if let Ok(mut slot) = SILENT_GOOGLE_WAITER.lock() {
            *slot = None;
        }
        return Err(e);
    }
    match tokio::time::timeout(std::time::Duration::from_secs(12), rx).await {
        Ok(Ok(Ok(token))) => Ok(token),
        Ok(Ok(Err(err))) => {
            if err == "NEEDS_INTERACTION" {
                Err("Tu sesión de Google Drive necesita confirmarse de nuevo. Toca Conectar con Google Drive.".to_string())
            } else {
                Err(err)
            }
        }
        Ok(Err(_)) | Err(_) => {
            if let Ok(mut slot) = SILENT_GOOGLE_WAITER.lock() {
                *slot = None;
            }
            Err("No se pudo renovar el acceso silencioso a Google Drive. Toca Conectar con Google Drive.".to_string())
        }
    }
}

pub fn has_local_audio_permission() -> Result<bool, String> {
    with_bridge(|env, cls| {
        let res = env
            .call_static_method(cls, "hasLocalAudioPermission", "()Z", &[])
            .map_err(|e| format!("JNI hasLocalAudioPermission: {e}"))?
            .z()
            .map_err(|e| format!("JNI bool: {e}"))?;
        Ok(res)
    })
}

pub async fn request_local_audio_permission() -> Result<bool, String> {
    if has_local_audio_permission().unwrap_or(false) {
        return Ok(true);
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    if let Ok(mut slot) = LOCAL_PERM_WAITER.lock() {
        *slot = Some(tx);
    }
    let call_res = with_bridge(|env, cls| {
        env.call_static_method(cls, "requestLocalAudioPermission", "()V", &[])
            .map_err(|e| format!("JNI requestLocalAudioPermission: {e}"))?;
        Ok(())
    });
    if let Err(e) = call_res {
        if let Ok(mut slot) = LOCAL_PERM_WAITER.lock() {
            *slot = None;
        }
        return Err(e);
    }
    match tokio::time::timeout(std::time::Duration::from_secs(60), rx).await {
        Ok(Ok(granted)) => Ok(granted),
        _ => {
            if let Ok(mut slot) = LOCAL_PERM_WAITER.lock() {
                *slot = None;
            }
            Ok(has_local_audio_permission().unwrap_or(false))
        }
    }
}

pub async fn pick_local_music_folder() -> Result<Option<String>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    if let Ok(mut slot) = LOCAL_DIR_WAITER.lock() {
        *slot = Some(tx);
    }
    let call_res = with_bridge(|env, cls| {
        env.call_static_method(cls, "pickLocalMusicFolder", "()V", &[])
            .map_err(|e| format!("JNI pickLocalMusicFolder: {e}"))?;
        Ok(())
    });
    if let Err(e) = call_res {
        if let Ok(mut slot) = LOCAL_DIR_WAITER.lock() {
            *slot = None;
        }
        return Err(e);
    }
    match tokio::time::timeout(std::time::Duration::from_secs(120), rx).await {
        Ok(Ok(uri)) => Ok(uri),
        _ => {
            if let Ok(mut slot) = LOCAL_DIR_WAITER.lock() {
                *slot = None;
            }
            Ok(None)
        }
    }
}

pub fn scan_android_local_audio(dirs: &[String]) -> Result<Vec<crate::models::Track>, String> {
    let dirs_json = serde_json::to_string(dirs).map_err(|e| e.to_string())?;
    let raw_json = with_bridge(|env, cls| {
        let j_dirs = env.new_string(&dirs_json).map_err(|e| e.to_string())?;
        let ret = env
            .call_static_method(
                cls,
                "scanAndroidLocalAudio",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&j_dirs)],
            )
            .map_err(|e| format!("JNI scanAndroidLocalAudio: {e}"))?
            .l()
            .map_err(|e| format!("JNI scanAndroidLocalAudio object: {e}"))?;
        let jstr = JString::from(ret);
        Ok(get_jstring(env, &jstr))
    })?;
    serde_json::from_str::<Vec<crate::models::Track>>(&raw_json)
        .map_err(|e| format!("Error leyendo índice local Android: {e}"))
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnLocalAudioPermission(
    _env: JNIEnv,
    _class: JClass,
    granted: jboolean,
) {
    let ok = granted != 0;
    if let Ok(mut waiter) = LOCAL_PERM_WAITER.lock() {
        if let Some(tx) = waiter.take() {
            let _ = tx.send(ok);
        }
    }
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnLocalDirPicked(
    mut env: JNIEnv,
    _class: JClass,
    juri: JString,
) {
    let raw = env
        .get_string(&juri)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let trimmed = raw.trim().to_string();
    let picked = (!trimmed.is_empty()).then_some(trimmed);
    if let Ok(mut waiter) = LOCAL_DIR_WAITER.lock() {
        if let Some(tx) = waiter.take() {
            let _ = tx.send(picked);
        }
    }
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnGoogleToken(
    mut env: JNIEnv,
    _class: JClass,
    jtoken: JString,
) {
    let token = env
        .get_string(&jtoken)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if token.trim().is_empty() {
        return;
    }
    if let Ok(mut waiter) = SILENT_GOOGLE_WAITER.lock() {
        if let Some(tx) = waiter.take() {
            let _ = tx.send(Ok(token));
            return;
        }
    }
    if let Ok(mut pending) = PENDING_GOOGLE_TOKEN.lock() {
        *pending = Some(token);
    }
    if let Ok(guard) = APP_HANDLE.lock() {
        if let Some(ref app) = *guard {
            let _ = app.emit("google-auth-token-ready", ());
        }
    }
}

#[no_mangle]
pub unsafe extern "system" fn Java_com_spotmel_app_SpotMelAudioBridge_nativeOnGoogleError(
    mut env: JNIEnv,
    _class: JClass,
    jerr: JString,
) {
    let err = env
        .get_string(&jerr)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "Error conectando con Google".to_string());
    if let Ok(mut waiter) = SILENT_GOOGLE_WAITER.lock() {
        if let Some(tx) = waiter.take() {
            let _ = tx.send(Err(err));
            return;
        }
    }
    if let Ok(guard) = APP_HANDLE.lock() {
        if let Some(ref app) = *guard {
            let _ = app.emit("google-auth-error", err);
            return;
        }
    }
    if let Ok(mut pending) = PENDING_GOOGLE_ERROR.lock() {
        *pending = Some(err);
    }
}

pub fn is_unmetered_network() -> Result<bool, String> {
    with_bridge(|env, cls| {
        let res = env
            .call_static_method(cls, "isUnmeteredNetwork", "()Z", &[])
            .map_err(|e| format!("JNI isUnmeteredNetwork: {e}"))?;
        Ok(res.z().unwrap_or(true))
    })
}

pub fn set_widget_skin(skin: &str) -> Result<(), String> {
    with_bridge(|env, cls| {
        let value = env.new_string(skin).map_err(|e| e.to_string())?;
        env.call_static_method(cls, "setWidgetSkin", "(Ljava/lang/String;)V", &[JValue::Object(&value)])
            .map_err(|e| format!("JNI setWidgetSkin: {e}"))?;
        Ok(())
    })
}

pub fn translate_lyrics_on_device(lines_json: &str, target_lang: &str) -> Result<String, String> {
    with_bridge(|env, cls| {
        let j_lines = env.new_string(lines_json).map_err(|e| e.to_string())?;
        let j_target = env.new_string(target_lang).map_err(|e| e.to_string())?;
        let res = env
            .call_static_method(
                cls,
                "translateLyricsOnDevice",
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&j_lines), JValue::Object(&j_target)],
            )
            .map_err(|e| format!("JNI translateLyricsOnDevice: {e}"))?;
        let obj = res.l().map_err(|e| e.to_string())?;
        if obj.is_null() {
            return Err("translateLyricsOnDevice returned null".to_string());
        }
        let jstr = JString::from(obj);
        Ok(get_jstring(env, &jstr))
    })
}

pub fn update_widget(
    title: &str,
    artist: &str,
    cover_url: &str,
    is_playing: bool,
    is_liked: bool,
) -> Result<(), String> {
    with_bridge(|env, cls| {
        let j_title = env.new_string(title).map_err(|e| e.to_string())?;
        let j_artist = env.new_string(artist).map_err(|e| e.to_string())?;
        let j_cover = env.new_string(cover_url).map_err(|e| e.to_string())?;
        env.call_static_method(
            cls,
            "updateWidget",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;ZZ)V",
            &[
                JValue::Object(&j_title),
                JValue::Object(&j_artist),
                JValue::Object(&j_cover),
                JValue::Bool(if is_playing { 1 } else { 0 } as jboolean),
                JValue::Bool(if is_liked { 1 } else { 0 } as jboolean),
            ],
        )
        .map_err(|e| format!("JNI updateWidget: {e}"))?;
        Ok(())
    })
}
