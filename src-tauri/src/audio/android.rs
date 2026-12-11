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
    if let Ok(mut pending) = PENDING_OAUTH_CODE.lock() {
        if let Some(code) = pending.take() {
            let _ = app.emit("spotify-oauth-code", code);
        }
    }
    if let Ok(mut pending_err) = PENDING_OAUTH_ERROR.lock() {
        if let Some(err) = pending_err.take() {
            let _ = app.emit("spotify-oauth-error", err);
        }
    }
    if let Ok(mut pending_cookie) = PENDING_SP_DC.lock() {
        if let Some(sp_dc) = pending_cookie.take() {
            let _ = app.emit("spotify-sp-dc", sp_dc);
        }
    }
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
    if let Ok(guard) = APP_HANDLE.lock() {
        if let Some(ref app) = *guard {
            let _ = app.emit("spotify-oauth-code", code_str);
            return;
        }
    }
    if let Ok(mut pending) = PENDING_OAUTH_CODE.lock() {
        *pending = Some(code_str);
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
    if let Ok(guard) = APP_HANDLE.lock() {
        if let Some(ref app) = *guard {
            let _ = app.emit("spotify-sp-dc", cookie_str);
            return;
        }
    }
    if let Ok(mut pending) = PENDING_SP_DC.lock() {
        *pending = Some(cookie_str);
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
