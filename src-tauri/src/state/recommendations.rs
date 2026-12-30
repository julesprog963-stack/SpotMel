use super::queue::make_queue_item;
use super::PlayerCoordinator;
use crate::discovery::{discover_recs_for_seed, track_signature};
use crate::models::{ShuffleMode, Track};
use reqwest::Client;
use std::collections::HashSet;
use std::sync::LazyLock;
use std::time::Duration;

static RECS_HTTP: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap_or_else(|_| Client::new())
});

impl PlayerCoordinator {
    pub(super) async fn inject_smart_recommendations(&self, seed_track: &Track) {
        if self.db.load_app_settings().offline_mode {
            return;
        }
        let (excluded_keys, excluded_sigs) = {
            let st = self.inner.lock().await;
            if st.shuffle_mode != ShuffleMode::SmartShuffle {
                return;
            }
            let mut keys = HashSet::new();
            let mut sigs = HashSet::new();
            for t in st
                .context_queue
                .iter()
                .filter(|q| !q.is_smart_rec)
                .map(|q| &q.track)
                .chain(st.current_track.iter())
                .chain(st.history.iter().map(|q| &q.track))
            {
                keys.insert(t.key());
                sigs.insert(track_signature(&t.title, t.primary_artist()));
            }
            (keys, sigs)
        };

        let seed_vid = self.resolve_video_id_only(seed_track).await.ok();
        let mut fresh = discover_recs_for_seed(
            &self.db,
            &RECS_HTTP,
            &self.ytmusic,
            seed_track,
            seed_vid.as_deref(),
            &excluded_keys,
            &excluded_sigs,
            10,
        )
        .await;

        // Secondary fallback if the primary seed yielded very few tracks.
        if fresh.len() < 4 {
            let known = self.db.list_known_tracks_map();
            let mut fb_keys = excluded_keys;
            let mut fb_sigs = excluded_sigs;
            for t in &fresh {
                fb_keys.insert(t.key());
                fb_sigs.insert(track_signature(&t.title, t.primary_artist()));
            }
            for (k, _, _) in self.db.list_top_played_keys(6) {
                if fresh.len() >= 10 {
                    break;
                }
                if let Some(alt_seed) = known.get(&k) {
                    let alt_vid = self.resolve_video_id_only(alt_seed).await.ok();
                    let extra = discover_recs_for_seed(
                        &self.db,
                        &RECS_HTTP,
                        &self.ytmusic,
                        alt_seed,
                        alt_vid.as_deref(),
                        &fb_keys,
                        &fb_sigs,
                        10 - fresh.len(),
                    )
                    .await;
                    for t in extra {
                        fb_keys.insert(t.key());
                        fb_sigs.insert(track_signature(&t.title, t.primary_artist()));
                        fresh.push(t);
                    }
                }
            }
        }

        if fresh.is_empty() {
            return;
        }

        let mut st = self.inner.lock().await;
        if st.shuffle_mode != ShuffleMode::SmartShuffle {
            return;
        }
        st.context_queue.retain(|q| !q.is_smart_rec);
        let mut live_keys: HashSet<String> = st
            .context_queue
            .iter()
            .map(|q| q.track.key())
            .chain(st.current_track.iter().map(|t| t.key()))
            .chain(st.history.iter().map(|q| q.track.key()))
            .collect();
        let mut live_sigs: HashSet<String> = st
            .context_queue
            .iter()
            .map(|q| track_signature(&q.track.title, q.track.primary_artist()))
            .chain(
                st.current_track
                    .iter()
                    .map(|t| track_signature(&t.title, t.primary_artist())),
            )
            .chain(
                st.history
                    .iter()
                    .map(|q| track_signature(&q.track.title, q.track.primary_artist())),
            )
            .collect();

        let filtered: Vec<Track> = fresh
            .into_iter()
            .filter(|t| {
                let k = t.key();
                let s = track_signature(&t.title, t.primary_artist());
                live_keys.insert(k) && live_sigs.insert(s)
            })
            .take(10)
            .collect();

        if filtered.is_empty() {
            return;
        }

        let mut merged = Vec::new();
        let mut rec_iter = filtered.into_iter();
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
