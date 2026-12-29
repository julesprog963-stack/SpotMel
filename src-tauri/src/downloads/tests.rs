use super::metadata::sanitize_audio_ext;
use super::*;
#[cfg(not(target_os = "android"))]
use crate::models::MetadataProviderId;

#[test]
fn sanitize_filename_replaces_illegal_chars_and_truncates() {
    let raw = r#"Artista / Título: "Especial"? * <test> | \ok"#;
    let clean = sanitize_filename(raw);
    assert!(!clean.contains('/'));
    assert!(!clean.contains(':'));
    assert!(!clean.contains('"'));
    assert!(!clean.contains('*'));
    assert!(!clean.contains('|'));
    assert!(!clean.contains('\\'));
    let long = "a".repeat(200);
    let _ = sanitize_filename(&long);
    assert_eq!(sanitize_filename(&long).chars().count(), 120);
}

#[cfg(not(target_os = "android"))]
#[test]
fn scan_local_audio_dirs_deduplicates_and_reads_supported_extensions() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_local_scan_test_{}_{}",
        std::process::id(),
        unix_now_ms()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let music_dir = base.join("AlbumX");
    std::fs::create_dir_all(&music_dir).unwrap();
    std::fs::write(music_dir.join("Soda - Persiana.flac"), b"not a real flac").unwrap();
    std::fs::write(music_dir.join("Track02.opus"), b"not a real opus").unwrap();
    std::fs::write(
        music_dir.join("Porter - Xoloitzcuintle Chicloso.mp4"),
        b"not a real mp4",
    )
    .unwrap();
    std::fs::write(music_dir.join("notes.txt"), b"ignore me").unwrap();

    let db = Database::open(&base.join("db"), base.join("dl")).expect("open db");
    let dir_str = music_dir.to_string_lossy().to_string();
    let tracks = scan_local_audio_dirs(&db, &[dir_str.clone(), dir_str]).expect("scan");
    assert_eq!(tracks.len(), 3);
    assert!(tracks.iter().any(|t| t.title == "Persiana"
        && t.artists[0].name == "Soda"
        && t.local_folder.as_deref() == Some("AlbumX")));
    assert!(tracks.iter().any(|t| t.title == "Track02"
        && t.provider == MetadataProviderId::Local
        && t.local_folder.as_deref() == Some("AlbumX")));
    assert!(tracks.iter().any(|t| t.title == "Xoloitzcuintle Chicloso"
        && t.artists[0].name == "Porter"
        && t.local_folder.as_deref() == Some("AlbumX")));
    assert_eq!(db.list_local_tracks().len(), 3);

    let _ = std::fs::remove_dir_all(&base);
}

#[cfg(not(target_os = "android"))]
#[test]
#[ignore]
fn bench_local_scan_3000_tracks() {
    let base = std::env::temp_dir().join(format!(
        "spotmel_bench_3k_{}_{}",
        std::process::id(),
        unix_now_ms()
    ));
    let _ = std::fs::remove_dir_all(&base);
    // 100 album folders x 30 tracks = 3,000 tracks, each folder with a distinct ~20 KB cover.jpg
    let mut dir_list = Vec::new();
    for a in 0..100 {
        let dir = base.join("music").join(format!("Album_{a:03}"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut fake_cover = vec![0xABu8; 20 * 1024];
        fake_cover[0] = a as u8;
        fake_cover[1] = (a as u8).wrapping_mul(37);
        std::fs::write(dir.join("cover.jpg"), &fake_cover).unwrap();
        for t in 0..30 {
            std::fs::write(
                dir.join(format!("Artist_{a:03} - Track_{t:02}.flac")),
                b"not a real flac payload",
            )
            .unwrap();
        }
        if a == 0 {
            dir_list.push(base.join("music").to_string_lossy().to_string());
        }
    }

    let db = Database::open(&base.join("db"), base.join("dl")).expect("open db");

    let t0 = std::time::Instant::now();
    let cold = scan_local_audio_dirs(&db, &dir_list).expect("cold scan");
    let cold_ms = t0.elapsed().as_millis();

    let t1 = std::time::Instant::now();
    let warm = scan_local_audio_dirs(&db, &dir_list).expect("warm scan");
    let warm_ms = t1.elapsed().as_millis();

    let t2 = std::time::Instant::now();
    let payload = db.list_local_library_payload();
    let list_ms = t2.elapsed().as_millis();

    let t3 = std::time::Instant::now();
    let json = serde_json::to_string(&payload).expect("serialize");
    let ser_ms = t3.elapsed().as_millis();

    let t4 = std::time::Instant::now();
    let _parsed: serde_json::Value = serde_json::from_str(&json).expect("deserialize");
    let de_ms = t4.elapsed().as_millis();

    let db_file = base.join("db").join("spotmel.db");
    let wal_file = base.join("db").join("spotmel.db-wal");
    let db_bytes = std::fs::metadata(&db_file).map(|m| m.len()).unwrap_or(0)
        + std::fs::metadata(&wal_file).map(|m| m.len()).unwrap_or(0);

    println!(
        "BENCH 3000 tracks | cold_scan={}ms ({}) | warm_scan={}ms ({}) | db_list={}ms | ipc_json_bytes={} ({:.1} MB) | covers={} | ser={}ms | de={}ms | db_bytes={} ({:.1} MB)",
        cold_ms,
        cold.len(),
        warm_ms,
        warm.len(),
        list_ms,
        json.len(),
        json.len() as f64 / (1024.0 * 1024.0),
        payload.covers.len(),
        ser_ms,
        de_ms,
        db_bytes,
        db_bytes as f64 / (1024.0 * 1024.0),
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[tokio::test]
async fn queue_notify_registered_before_lock_never_loses_wakeup() {
    let queue: Arc<Mutex<VecDeque<u32>>> = Arc::new(Mutex::new(VecDeque::new()));
    let notify = Arc::new(Notify::new());
    let processed = Arc::new(std::sync::atomic::AtomicU32::new(0));

    let q_worker = queue.clone();
    let n_worker = notify.clone();
    let p_worker = processed.clone();
    let worker = tokio::spawn(async move {
        loop {
            let notified = n_worker.notified();
            tokio::pin!(notified);
            let item = { q_worker.lock().await.pop_front() };
            let Some(_) = item else {
                notified.await;
                continue;
            };
            if p_worker.fetch_add(1, Ordering::SeqCst) + 1 >= 50 {
                break;
            }
        }
    });

    for i in 0..50u32 {
        {
            let mut q = queue.lock().await;
            q.push_back(i);
        }
        notify.notify_waiters();
        tokio::task::yield_now().await;
    }

    tokio::time::timeout(Duration::from_secs(3), worker)
        .await
        .expect("worker must not deadlock from lost notify")
        .expect("worker join");
    assert_eq!(processed.load(Ordering::SeqCst), 50);
}

#[test]
fn sanitize_audio_ext_rejects_traversal_and_unsafe_extensions() {
    assert_eq!(sanitize_audio_ext("opus"), "opus");
    assert_eq!(sanitize_audio_ext(" M4A "), "m4a");
    assert_eq!(sanitize_audio_ext("m4a/../../evil"), "m4a");
    assert_eq!(sanitize_audio_ext("sh"), "m4a");
    assert_eq!(sanitize_audio_ext("desktop"), "m4a");
    assert_eq!(sanitize_audio_ext("opus\0"), "m4a");
}
