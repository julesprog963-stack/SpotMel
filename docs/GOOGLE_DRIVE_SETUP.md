# Configuración de Google Drive Backup (`drive.appdata`) en SpotMel

SpotMel permite respaldar y restaurar tus **Me gusta locales (y caché unificada)**, **playlists locales**, **muro y perfil local**, **estadísticas e historial de reproducción**, **coincidencias de audio fijadas** y **preferencias visuales/audio** directamente en tu carpeta oculta privada (`appDataFolder`) de Google Drive — **sin servidores intermedios** ni cuotas de base de datos.

> **Seguridad y verificación de Google:**
> SpotMel utiliza el alcance `https://www.googleapis.com/auth/drive.appdata` (junto con `userinfo.email` y `userinfo.profile`). Google clasifica `drive.appdata` como **alcance no sensible (*Non-Sensitive*)**, por lo que **no requiere auditoría CASA de pago**.
> - En modo *Testing* funciona de inmediato con los correos agregados en *Test users*.
> - Para abrirlo al público general solo se requiere la *Brand Verification* gratuita en Google Cloud Console.

---

## 1. Habilitar Google Drive API y pantalla OAuth

1. Entra en [Google Cloud Console](https://console.cloud.google.com/) y crea o selecciona tu proyecto (por ejemplo `SpotMel`).
2. Ve a **APIs & Services → Library**, busca **Google Drive API** y pulsa **Enable**.
3. Ve a **Google Auth Platform → Branding / Audience** (o **OAuth consent screen**):
   - Tipo de usuario: **External**.
   - App name: `SpotMel`.
   - Añade los alcances (*Scopes*):
     - `https://www.googleapis.com/auth/drive.appdata`
     - `https://www.googleapis.com/auth/userinfo.email`
     - `https://www.googleapis.com/auth/userinfo.profile`
   - Mientras esté en *Testing*, agrega tu correo de Google en **Test users**.

---

## 2. Credencial OAuth para Android (Google Play Services)

En Android SpotMel autentica mediante `Identity.getAuthorizationClient(...)` (`com.google.android.gms:play-services-auth`), que verifica automáticamente el `packageName` y la huella **SHA-1** de la firma del APK sin necesidad de servidor ni redirecciones de navegador.

Ve a **Clients → Create Client → Android** y registra los dos entornos usados en este repositorio:

### APK oficial de lanzamiento (`release`)
- **Package name:** `com.spotmel.app`
- **SHA-1 certificate fingerprint:**
  ```text
  16:E1:BA:9A:B9:42:40:60:F8:6F:D7:02:4D:FA:94:C4:10:66:8E:D5
  ```

### APK de desarrollo (`SpotMel Dev` / `debug`)
- **Package name:** `com.spotmel.app.dev`
- **SHA-1 certificate fingerprint:**
  ```text
  C3:F2:1A:A0:81:6C:BD:DE:5C:D3:C5:43:CE:88:D5:AF:CA:80:3C:67
  ```

*(Si compilas con otro keystore propio, consulta tu SHA-1 con `keytool -list -v -keystore ruta/a/tu.keystore` y registra ese SHA-1).*

Si falta el cliente Android o el SHA-1 no coincide con el APK instalado, Google Play Services devolverá el código `10` (`DEVELOPER_ERROR`).

---

## 3. Credencial OAuth para Linux / Escritorio (opcional)

En Linux/escritorio SpotMel utiliza el flujo nativo **OAuth 2.0 Loopback + PKCE** escuchando temporalmente en:

```text
http://127.0.0.1:43893/callback
```

1. En **Clients → Create Client**, elige **Application type: Desktop app**.
2. Copia el **Client ID** (y el **Client Secret** si Google generó uno para ese cliente Desktop).
3. Expórtalos en el entorno antes de compilar o ejecutar la versión Linux (`SPOTMEL_GOOGLE_CLIENT_ID` y `SPOTMEL_GOOGLE_CLIENT_SECRET`, ver `.env.example`).

---

## 4. Qué datos se respaldan y sincronizan automáticamente

Una vez autenticado con Google (ya sea en la pantalla inicial al abrir SpotMel o desde Ajustes si antes elegiste continuar local), el respaldo se sincroniza **automáticamente** en segundo plano en `spotmel-backup-v1.json` dentro de `spaces=appDataFolder` (solo visible para SpotMel, no ensucia tu unidad principal de Google Drive).

- **Incluido en el respaldo (`spotmel-backup-v1.json`):**
  - Perfil local (`local_user_name`, `local_user_bio`, `local_user_avatar` compacto).
  - Canciones con Me gusta (`liked_local`) y caché de Spotify conservada localmente (`cached_spotify_likes`, `cached_spotify_playlist_summaries`, `cached_spotify_playlists`).
  - Playlists locales (`local_playlists`) y colecciones marcadas para sincronizar (`synced_collections`).
  - Emparejamientos de audio fijados/alta confianza (`track_matches`).
  - Estadísticas e historial (`play_history`, `play_events`, `spotmel_usage_events`).
  - Preferencias portables (`metadata_provider`, `audio_quality`, `auto_download_liked`, `shuffle_preference`, `autoplay`, `gapless`, `crossfade_secs`, `normalize_volume`, `minimize_to_tray`, `eq_preset`, `eq_bands`, `theme_style`).
- **Excluido por seguridad y portabilidad:**
  - Cookies y tokens de Spotify (`spotify_sp_dc`, `spotify_access_token`, `spotify_refresh_token`).
  - Tokens o secretos de Google Drive.
  - Rutas locales del disco y binarios MP3/M4A descargados.
