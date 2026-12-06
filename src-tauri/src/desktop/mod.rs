#[cfg(target_os = "linux")]
pub mod mpris;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod tray;
