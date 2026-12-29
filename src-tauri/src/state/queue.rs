use super::{InnerState, PlayerCoordinator};
use crate::db::unix_now_ms;
use crate::jam::JamActionRequest;
use crate::models::{PlayerStateSnapshot, QueueItem, RepeatMode, ShuffleMode, Track};
use std::collections::HashMap;

impl PlayerCoordinator {
    pub async fn play_context(
        &self,
        tracks: Vec<Track>,
        start_index: usize,
        context_label: Option<String>,
        context_uri: Option<String>,
        force_shuffle: Option<ShuffleMode>,
    ) -> Result<PlayerStateSnapshot, String> {
        if tracks.is_empty() {
            return Err("No hay canciones para reproducir.".to_string());
        }
        let idx = start_index.min(tracks.len() - 1);
        let chosen = tracks[idx].clone();

        {
            let mut st = self.inner.lock().await;
            if let Some(prev) = st.current_track.take() {
                push_history(&mut st.history, prev);
            }
            if let Some(mode) = force_shuffle {
                st.shuffle_mode = mode;
                st.shuffle_seed = fresh_shuffle_seed();
            } else if st.shuffle_mode != ShuffleMode::Off {
                st.shuffle_seed = fresh_shuffle_seed();
            }
            st.original_context = tracks;
            st.context_label = context_label;
            st.context_uri = context_uri;
            st.prefetched = None;
            st.prefetching_key = None;
            st.error = None;

            let mode = st.shuffle_mode;
            let seed = st.shuffle_seed;
            let chosen_key = chosen.key();
            st.context_queue = self.build_context_from_current(
                &st.original_context,
                Some(chosen_key.as_str()),
                mode,
                seed,
            );
            st.current_track = Some(chosen.clone());
            self.persist_queue(&st);
        }

        self.start_track_playback(chosen.clone()).await?;
        if self.inner.lock().await.shuffle_mode == ShuffleMode::SmartShuffle
            && !self.db.load_app_settings().offline_mode
        {
            let coord = self.clone();
            tauri::async_runtime::spawn(async move {
                coord.inject_smart_recommendations(&chosen).await;
                coord.emit_state().await;
            });
        }
        Ok(self.snapshot().await)
    }

    pub async fn add_to_queue(&self, tracks: Vec<Track>, queued_by: Option<String>) -> PlayerStateSnapshot {
        let jam = self.jam.snapshot().await;
        if jam.active && !jam.is_host {
            let _ = self
                .jam
                .send_guest_action(JamActionRequest::Suggest {
                    tracks,
                    added_by: jam.display_name,
                })
                .await;
            return self.snapshot().await;
        }

        {
            let mut st = self.inner.lock().await;
            for t in tracks {
                st.next_in_queue.push(make_queue_item(t, queued_by.clone(), false));
            }
            self.persist_queue(&st);
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn play_next(&self, tracks: Vec<Track>, queued_by: Option<String>) -> PlayerStateSnapshot {
        {
            let mut st = self.inner.lock().await;
            for t in tracks.into_iter().rev() {
                st.next_in_queue
                    .insert(0, make_queue_item(t, queued_by.clone(), false));
            }
            self.persist_queue(&st);
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn insert_into_queue(
        &self,
        tracks: Vec<Track>,
        target_uid: Option<String>,
        after: bool,
    ) -> PlayerStateSnapshot {
        {
            let mut st = self.inner.lock().await;
            let items: Vec<QueueItem> = tracks
                .into_iter()
                .map(|t| make_queue_item(t, None, false))
                .collect();

            if let Some(ref uid) = target_uid {
                if let Some(pos) = st.next_in_queue.iter().position(|x| x.uid == *uid) {
                    let insert_idx = if after { pos + 1 } else { pos };
                    for (offset, it) in items.into_iter().enumerate() {
                        st.next_in_queue.insert(insert_idx + offset, it);
                    }
                    self.persist_queue(&st);
                    drop(st);
                    self.emit_state().await;
                    return self.snapshot().await;
                }
            }
            st.next_in_queue.extend(items);
            self.persist_queue(&st);
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn reorder_queue(
        &self,
        from_uid: &str,
        target_uid: &str,
        after: bool,
    ) -> PlayerStateSnapshot {
        if from_uid == target_uid {
            return self.snapshot().await;
        }
        {
            let mut st = self.inner.lock().await;
            if let Some(from_idx) = st.next_in_queue.iter().position(|x| x.uid == from_uid) {
                let item = st.next_in_queue.remove(from_idx);
                if let Some(target_idx) = st.next_in_queue.iter().position(|x| x.uid == target_uid) {
                    let idx = if after { target_idx + 1 } else { target_idx };
                    let clamped = idx.min(st.next_in_queue.len());
                    st.next_in_queue.insert(clamped, item);
                } else {
                    st.next_in_queue.push(item);
                }
                self.persist_queue(&st);
            } else if let Some(from_idx) = st.context_queue.iter().position(|x| x.uid == from_uid) {
                let item = st.context_queue.remove(from_idx);
                if let Some(target_idx) = st.context_queue.iter().position(|x| x.uid == target_uid) {
                    let idx = if after { target_idx + 1 } else { target_idx };
                    let clamped = idx.min(st.context_queue.len());
                    st.context_queue.insert(clamped, item);
                } else {
                    st.context_queue.push(item);
                }
                self.persist_queue(&st);
            }
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn remove_from_queue(&self, uid: &str) -> PlayerStateSnapshot {
        {
            let mut st = self.inner.lock().await;
            st.next_in_queue.retain(|x| x.uid != uid);
            if let Some(pos) = st.context_queue.iter().position(|x| x.uid == uid) {
                let removed = st.context_queue.remove(pos);
                if removed.is_smart_rec {
                    st.last_removed_rec = Some((pos, removed));
                }
            }
            self.persist_queue(&st);
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn undo_remove_recommendation(&self) -> PlayerStateSnapshot {
        {
            let mut st = self.inner.lock().await;
            if let Some((pos, item)) = st.last_removed_rec.take() {
                let idx = pos.min(st.context_queue.len());
                st.context_queue.insert(idx, item);
                self.persist_queue(&st);
            }
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn clear_next_in_queue(&self) -> PlayerStateSnapshot {
        {
            let mut st = self.inner.lock().await;
            st.next_in_queue.clear();
            self.persist_queue(&st);
        }
        self.emit_state().await;
        self.snapshot().await
    }

    pub async fn jump_to_queue_item(&self, uid: &str) -> Result<PlayerStateSnapshot, String> {
        let chosen = {
            let mut st = self.inner.lock().await;
            if let Some(pos) = st.next_in_queue.iter().position(|x| x.uid == uid) {
                if let Some(cur) = st.current_track.take() {
                    push_history(&mut st.history, cur);
                }
                let item = st.next_in_queue.remove(pos);
                st.next_in_queue.drain(0..pos);
                st.current_track = Some(item.track.clone());
                self.persist_queue(&st);
                Some(item.track)
            } else if let Some(pos) = st.context_queue.iter().position(|x| x.uid == uid) {
                if let Some(cur) = st.current_track.take() {
                    push_history(&mut st.history, cur);
                }
                let item = st.context_queue.remove(pos);
                st.context_queue.drain(0..pos);
                st.current_track = Some(item.track.clone());
                self.persist_queue(&st);
                Some(item.track)
            } else {
                None
            }
        };
        if let Some(track) = chosen {
            self.start_track_playback(track).await?;
        }
        Ok(self.snapshot().await)
    }


    pub(super) fn pop_next_track_locked(&self, st: &mut InnerState, repeat_mode: RepeatMode) -> Option<Track> {
        if let Some(item) = (!st.next_in_queue.is_empty()).then(|| st.next_in_queue.remove(0)) {
            if let Some(cur) = st.current_track.take() {
                push_history(&mut st.history, cur);
            }
            st.current_track = Some(item.track.clone());
            self.persist_queue(st);
            Some(item.track)
        } else if let Some(item) =
            (!st.context_queue.is_empty()).then(|| st.context_queue.remove(0))
        {
            if let Some(cur) = st.current_track.take() {
                push_history(&mut st.history, cur);
            }
            st.current_track = Some(item.track.clone());
            self.persist_queue(st);
            Some(item.track)
        } else if repeat_mode == RepeatMode::Context && !st.original_context.is_empty() {
            if let Some(cur) = st.current_track.take() {
                push_history(&mut st.history, cur);
            }
            let base = st.original_context.clone();
            let mode = st.shuffle_mode;
            let seed = fresh_shuffle_seed();
            st.shuffle_seed = seed;
            st.context_queue = self.build_context_queue(base, mode, seed);
            if let Some(first) = (!st.context_queue.is_empty()).then(|| st.context_queue.remove(0)) {
                st.current_track = Some(first.track.clone());
                self.persist_queue(st);
                Some(first.track)
            } else {
                None
            }
        } else {
            None
        }
    }


    pub(super) fn build_context_from_current(
        &self,
        original_context: &[Track],
        current_key: Option<&str>,
        mode: ShuffleMode,
        seed: u64,
    ) -> Vec<QueueItem> {
        let recency = if mode == ShuffleMode::FewerRepeats {
            Some(self.db.get_play_recency_map())
        } else {
            None
        };
        compute_context_queue_tracks(original_context, current_key, mode, seed, recency.as_ref())
            .into_iter()
            .map(|t| make_queue_item(t, None, false))
            .collect()
    }

    pub(super) fn build_context_queue(
        &self,
        tracks: Vec<Track>,
        mode: ShuffleMode,
        seed: u64,
    ) -> Vec<QueueItem> {
        self.build_context_from_current(&tracks, None, mode, seed)
    }

}

pub(super) fn make_queue_item(track: Track, queued_by: Option<String>, is_smart_rec: bool) -> QueueItem {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    QueueItem {
        uid: format!("q_{}_{n}", unix_now_ms()),
        track,
        queued_by,
        is_smart_rec,
    }
}

pub(super) fn push_history(history: &mut Vec<QueueItem>, track: Track) {
    history.push(make_queue_item(track, None, false));
    if history.len() > 80 {
        let excess = history.len() - 80;
        history.drain(0..excess);
    }
}

pub(super) fn fresh_shuffle_seed() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    static SEED_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = SEED_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut h = RandomState::new().build_hasher();
    h.write_u64(unix_now_ms());
    h.write_u64(n);
    h.finish().max(1)
}

fn seeded_shuffle<T>(items: &mut [T], mut seed: u64) {
    if items.len() <= 1 {
        return;
    }
    for i in (1..items.len()).rev() {
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let j = (z as usize) % (i + 1);
        items.swap(i, j);
    }
}

pub fn compute_context_queue_tracks(
    original_context: &[Track],
    current_key: Option<&str>,
    mode: ShuffleMode,
    seed: u64,
    recency: Option<&HashMap<String, i64>>,
) -> Vec<Track> {
    if mode == ShuffleMode::Off {
        if let Some(cur) = current_key {
            if let Some(pos) = original_context.iter().position(|t| t.key() == cur) {
                return original_context[pos + 1..].to_vec();
            }
        }
        return original_context.to_vec();
    }

    let mut tracks: Vec<Track> = original_context
        .iter()
        .filter(|t| current_key.map(|k| t.key() != k).unwrap_or(true))
        .cloned()
        .collect();
    seeded_shuffle(&mut tracks, seed);
    if mode == ShuffleMode::FewerRepeats {
        if let Some(rec) = recency {
            // Partition into 3 shuffled buckets so order stays fresh on every run
            // while still strongly prioritizing unplayed and older tracks.
            let now_s = crate::db::unix_now();
            let day_ago = now_s - 86_400;
            let mut never_played = Vec::new();
            let mut older = Vec::new();
            let mut recent = Vec::new();
            for t in tracks {
                match rec.get(&t.key()).copied().unwrap_or(0) {
                    0 => never_played.push(t),
                    ts if ts < day_ago => older.push(t),
                    _ => recent.push(t),
                }
            }
            let mut out = Vec::with_capacity(never_played.len() + older.len() + recent.len());
            out.extend(never_played);
            out.extend(older);
            out.extend(recent);
            tracks = out;
        }
    }
    tracks
}
