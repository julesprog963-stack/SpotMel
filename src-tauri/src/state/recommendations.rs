use super::queue::make_queue_item;
use super::PlayerCoordinator;
use crate::models::{ShuffleMode, Track};
use std::collections::HashSet;

impl PlayerCoordinator {
    pub(super) async fn inject_smart_recommendations(&self, seed_track: &Track) {
        if self.db.load_app_settings().offline_mode {
            return;
        }
        let mut recs: Vec<Track> = Vec::new();
        if let Ok(vid) = self.resolve_video_id_only(seed_track).await {
            if let Ok(radio) = self.ytmusic.get_up_next_radio(&vid).await {
                recs.extend(radio);
            }
        }
        if recs.len() < 4 {
            let q = format!("{} {}", seed_track.primary_artist(), seed_track.title);
            if let Ok(found) = self.ytmusic.search_songs(&q).await {
                recs.extend(found);
            }
        }
        if recs.len() < 4 {
            let known = self.db.list_known_tracks_map();
            for (k, _, _) in self.db.list_top_played_keys(6) {
                if let Some(t) = known.get(&k) {
                    if let Ok(vid) = self.resolve_video_id_only(t).await {
                        if let Ok(radio) = self.ytmusic.get_up_next_radio(&vid).await {
                            recs.extend(radio);
                            if recs.len() >= 8 {
                                break;
                            }
                        }
                    }
                }
            }
        }
        if recs.is_empty() {
            return;
        }
        let recency = self.db.get_play_recency_map();
        let now = crate::db::unix_now();
        let mut st = self.inner.lock().await;
        if st.shuffle_mode != ShuffleMode::SmartShuffle {
            return;
        }
        st.context_queue.retain(|q| !q.is_smart_rec);
        let mut seen_keys: HashSet<String> = st
            .context_queue
            .iter()
            .map(|q| q.track.key())
            .chain(st.current_track.iter().map(|t| t.key()))
            .chain(st.history.iter().map(|q| q.track.key()))
            .collect();
        let mut candidates: Vec<Track> = Vec::new();
        for t in recs {
            let k = t.key();
            if seen_keys.insert(k) {
                candidates.push(t);
            }
        }
        // Prefer tracks not played recently so recommendations stay fresh
        candidates.sort_by_key(|t| {
            let played_at = recency.get(&t.key()).copied().unwrap_or(0);
            i64::from(now - played_at < 21_600)
        });
        let fresh: Vec<Track> = candidates.into_iter().take(6).collect();

        let mut merged = Vec::new();
        let mut rec_iter = fresh.into_iter();
        for (i, item) in st.context_queue.drain(..).enumerate() {
            merged.push(item);
            if (i + 1) % 3 == 0 {
                if let Some(rec) = rec_iter.next() {
                    merged.push(make_queue_item(rec, None, true));
                }
            }
        }
        for rec in rec_iter {
            merged.push(make_queue_item(rec, None, true));
        }
        st.context_queue = merged;
        self.persist_queue(&st);
        drop(st);
        self.emit_state().await;
    }
}
