use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use std::path::Path;

const KEY_FILE_NAME: &str = ".spotmel.key";
const ENC_PREFIX: &str = "enc:v1:";

pub const SENSITIVE_SETTING_KEYS: &[&str] = &[
    "spotify_sp_dc",
    "spotify_access_token",
    "spotify_refresh_token",
    "spotify_pkce_verifier",
    "spotify_pkce_state",
    "ytmusic_cookie",
    "ytmusic_sapisid",
    "google_access_token",
    "google_refresh_token",
    "google_client_secret",
    "google_pkce_verifier",
    "google_pkce_state",
];

pub fn is_sensitive_key(key: &str) -> bool {
    SENSITIVE_SETTING_KEYS.contains(&key)
}

pub struct SecretStore {
    key: [u8; 32],
}

impl SecretStore {
    pub fn open_or_create(app_data_dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(app_data_dir).map_err(|e| e.to_string())?;
        let key_path = app_data_dir.join(KEY_FILE_NAME);
        if key_path.exists() {
            let raw = std::fs::read(&key_path)
                .map_err(|e| format!("No se pudo leer clave local de cifrado: {e}"))?;
            if raw.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&raw);
                return Ok(Self { key });
            }
            // Support hex/base64 if manually edited, otherwise reject invalid key length
            if let Ok(decoded) = STANDARD.decode(raw.trim_ascii()) {
                if decoded.len() == 32 {
                    let mut key = [0u8; 32];
                    key.copy_from_slice(&decoded);
                    return Ok(Self { key });
                }
            }
            return Err("Archivo de clave local corrupto o tamaño inválido.".to_string());
        }

        let mut key = [0u8; 32];
        getrandom::getrandom(&mut key)
            .map_err(|e| format!("No se pudo generar clave aleatoria: {e}"))?;
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&key_path)
                .map_err(|e| format!("No se pudo crear clave local de cifrado: {e}"))?;
            file.write_all(&key)
                .map_err(|e| format!("No se pudo guardar clave local de cifrado: {e}"))?;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))
                .map_err(|e| format!("No se pudo asegurar permisos de clave local: {e}"))?;
        }
        #[cfg(not(unix))]
        {
            std::fs::write(&key_path, &key)
                .map_err(|e| format!("No se pudo guardar clave local de cifrado: {e}"))?;
        }
        Ok(Self { key })
    }

    pub fn encrypt(&self, plaintext: &str) -> Result<String, String> {
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|e| format!("Error inicializando cifrado AES-256-GCM: {e}"))?;
        let mut nonce_bytes = [0u8; 12];
        getrandom::getrandom(&mut nonce_bytes)
            .map_err(|e| format!("Error generando nonce: {e}"))?;
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|e| format!("Error cifrando secreto: {e}"))?;

        let mut combined = Vec::with_capacity(12 + ciphertext.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ciphertext);
        Ok(format!("{ENC_PREFIX}{}", STANDARD.encode(combined)))
    }

    /// Decrypts a stored secret. Returns `(plaintext, is_legacy_plaintext)`.
    pub fn decrypt(&self, stored: &str) -> Result<(String, bool), String> {
        let Some(b64) = stored.strip_prefix(ENC_PREFIX) else {
            return Ok((stored.to_string(), !stored.is_empty()));
        };
        let combined = STANDARD
            .decode(b64)
            .map_err(|e| format!("Formato base64 de secreto inválido: {e}"))?;
        if combined.len() < 12 + 16 {
            return Err("Secreto cifrado truncado o corrupto.".to_string());
        }
        let (nonce_bytes, ciphertext) = combined.split_at(12);
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|e| format!("Error inicializando descifrado AES-256-GCM: {e}"))?;
        let plain_bytes = cipher
            .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
            .map_err(|_| "No se pudo descifrar el secreto almacenado.".to_string())?;
        let plaintext = String::from_utf8(plain_bytes)
            .map_err(|e| format!("Secreto descifrado no es UTF-8 válido: {e}"))?;
        Ok((plaintext, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "spotmel_test_{}_{}_{}",
            name,
            std::process::id(),
            crate::db::unix_now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn round_trip_encrypt_decrypt() {
        let dir = temp_dir("crypto_rt");
        let store = SecretStore::open_or_create(&dir).expect("create store");
        let secret = "sp_dc_example_token_value_12345";
        let enc = store.encrypt(secret).expect("encrypt");
        assert!(enc.starts_with("enc:v1:"));
        assert_ne!(enc, secret);

        let (dec, is_legacy) = store.decrypt(&enc).expect("decrypt");
        assert_eq!(dec, secret);
        assert!(!is_legacy);

        // Re-opening from the same directory keeps the same key
        let store2 = SecretStore::open_or_create(&dir).expect("reopen store");
        let (dec2, _) = store2.decrypt(&enc).expect("decrypt reopened");
        assert_eq!(dec2, secret);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_tampered_ciphertext() {
        let dir = temp_dir("crypto_tamper");
        let store = SecretStore::open_or_create(&dir).expect("create store");
        let enc = store.encrypt("secret_token").expect("encrypt");
        let mut bytes = enc.into_bytes();
        let last = bytes.len() - 2;
        bytes[last] = if bytes[last] == b'A' { b'B' } else { b'A' };
        let tampered = String::from_utf8(bytes).unwrap();
        assert!(store.decrypt(&tampered).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn handles_legacy_plaintext_for_migration() {
        let dir = temp_dir("crypto_legacy");
        let store = SecretStore::open_or_create(&dir).expect("create store");
        let (plain, is_legacy) = store.decrypt("old_unencrypted_cookie").expect("legacy");
        assert_eq!(plain, "old_unencrypted_cookie");
        assert!(is_legacy);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn creates_key_file_with_0600_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("crypto_perms");
        let _store = SecretStore::open_or_create(&dir).expect("create store");
        let meta = std::fs::metadata(dir.join(KEY_FILE_NAME)).expect("key metadata");
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
