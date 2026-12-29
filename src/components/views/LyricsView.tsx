import { useEffect, useRef, useState } from "react";
import { ChevronLeft, Languages, Mic2, RefreshCw } from "lucide-react";
import { api, trackKey } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import type { LyricsTranslation } from "../../types";

export function LyricsView() {
  const { t, language } = useT();
  const { goBack, player, setPlayerState } = useSpotMelStore();
  const [lyrics, setLyrics] = useState<{ synced: boolean; lines: { timeMs: number | null; text: string }[]; plain: string | null } | null>(null);
  const [lyricsLoading, setLyricsLoading] = useState(false);
  const [lyricsRetryTick, setLyricsRetryTick] = useState(0);
  const [translateLyricsEnabled, setTranslateLyricsEnabled] = useState(() => {
    try {
      return localStorage.getItem("spotmel.lyricsTranslate") === "1";
    } catch {
      return false;
    }
  });
  const [lyricTranslation, setLyricTranslation] = useState<LyricsTranslation | null>(null);
  const [translationLoading, setTranslationLoading] = useState(false);
  const [translationError, setTranslationError] = useState<string | null>(null);
  const [translationRetryTick, setTranslationRetryTick] = useState(0);
  const activeLyricRef = useRef<HTMLButtonElement | null>(null);
  const lyricsFirstScrollRef = useRef(true);
  const manualLyricScrollUntilRef = useRef(0);

  const currentTrack = player?.currentTrack ?? null;
  const activeTrackKey = currentTrack ? trackKey(currentTrack) : null;


  useEffect(() => {
    if (!currentTrack) return;
    let cancelled = false;
    lyricsFirstScrollRef.current = true;
    setLyrics(null);
    setLyricTranslation(null);
    setTranslationError(null);
    setLyricsLoading(true);
    api
      .getLyrics(currentTrack)
      .then((res) => {
        if (!cancelled) {
          setLyrics(res);
          setLyricsLoading(false);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setLyrics(null);
          setLyricsLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [activeTrackKey, lyricsRetryTick]);

  const targetLyricsLang = language === "en" ? "en" : "es";
  useEffect(() => {
    if (!translateLyricsEnabled || !currentTrack || !lyrics?.lines?.length) {
      setTranslationLoading(false);
      return;
    }
    let cancelled = false;
    setTranslationLoading(true);
    setTranslationError(null);
    api
      .translateLyrics(
        currentTrack,
        targetLyricsLang,
        lyrics.lines.map((l) => l.text),
      )
      .then((res) => {
        if (!cancelled) {
          setLyricTranslation(res);
          setTranslationLoading(false);
        }
      })
      .catch((err) => {
        if (!cancelled) {
          const msg = String(err ?? "");
          if (msg.includes("OFFLINE")) {
            setTranslationError(t("lyrics.translateOffline"));
          } else if (msg.includes("QUOTA")) {
            setTranslationError(t("lyrics.translateQuota"));
          } else {
            setTranslationError(t("lyrics.translateError"));
          }
          setTranslationLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [translateLyricsEnabled, activeTrackKey, targetLyricsLang, lyrics?.lines?.length, translationRetryTick]);

  const toggleTranslateLyrics = () => {
    setTranslateLyricsEnabled((prev) => {
      const next = !prev;
      try {
        localStorage.setItem("spotmel.lyricsTranslate", next ? "1" : "0");
      } catch {
        // ignore storage errors
      }
      if (!next) {
        setTranslationError(null);
      }
      return next;
    });
  };

  const lyricsPosMs = player?.positionMs ?? 0;
  const hasTimedLyrics = Boolean(
    lyrics && (lyrics.synced || lyrics.lines.some((l) => l.timeMs !== null)),
  );
  let activeLyricIdx = -1;
  if (hasTimedLyrics && lyrics?.lines.length) {
    for (let i = 0; i < lyrics.lines.length; i++) {
      const tm = lyrics.lines[i].timeMs;
      if (tm !== null && tm <= lyricsPosMs + 220) activeLyricIdx = i;
    }
  }

  useEffect(() => {
    if (activeLyricIdx < 0) return;
    if (performance.now() < manualLyricScrollUntilRef.current) return;
    const el = activeLyricRef.current;
    if (!el) return;
    el.scrollIntoView({
      behavior: lyricsFirstScrollRef.current ? "auto" : "smooth",
      block: "center",
    });
    lyricsFirstScrollRef.current = false;
  }, [activeLyricIdx, lyrics?.lines?.length]);

const activeIdx = activeLyricIdx;
return (
  <div
    className="view-stack lyrics-cinema"
    onTouchStart={() => {
      manualLyricScrollUntilRef.current = performance.now() + 4000;
    }}
    onWheel={() => {
      manualLyricScrollUntilRef.current = performance.now() + 4000;
    }}
  >
    <div className="mobile-subpage-bar">
      <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
        <ChevronLeft size={22} />
      </button>
      <h1>{t("lyrics.title")}</h1>
    </div>
    <div className="lyrics-cinema-header">
      <Mic2 size={20} />
      <div className="lyrics-cinema-meta">
        <h2>{currentTrack?.title ?? t("lyrics.noTrack")}</h2>
        <p>{currentTrack?.artists.map((a) => a.name).join(", ") ?? t("lyrics.noTrackSub")}</p>
      </div>
      {currentTrack && lyrics?.lines?.length ? (
        <button
          type="button"
          className="lyrics-translate-btn"
          data-active={translateLyricsEnabled}
          onClick={toggleTranslateLyrics}
          disabled={translationLoading}
          aria-pressed={translateLyricsEnabled}
        >
          {translationLoading ? <div className="spinner-xs" /> : <Languages size={15} />}
          <span>
            {translationLoading
              ? t("lyrics.translating")
              : translateLyricsEnabled
                ? t("lyrics.hideTranslation")
                : t("lyrics.translate")}
          </span>
        </button>
      ) : null}
    </div>
    {translateLyricsEnabled && !translationLoading && lyricTranslation?.sameLanguage ? (
      <div className="lyrics-translate-notice">{t("lyrics.sameLang")}</div>
    ) : null}
    {translateLyricsEnabled && !translationLoading && translationError ? (
      <div className="lyrics-translate-notice is-error">
        <span>{translationError}</span>
        <button
          type="button"
          className="lyrics-translate-retry"
          onClick={() => setTranslationRetryTick((n) => n + 1)}
        >
          <RefreshCw size={13} /> {t("lyrics.retry")}
        </button>
      </div>
    ) : null}
    {!currentTrack ? (
      <p className="muted-text">{t("lyrics.noTrackHint")}</p>
    ) : lyricsLoading ? (
      <div className="loading-row">
        <div className="spinner-xs" /> {t("lyrics.loading")}
      </div>
    ) : lyrics?.lines?.length ? (
      <div className="lyrics-lines">
        {lyrics.lines.map((line, idx) => {
          const isActive = idx === activeIdx;
          const trLine =
            translateLyricsEnabled && !lyricTranslation?.sameLanguage
              ? lyricTranslation?.lines?.[idx] ?? null
              : null;
          return (
            <button
              key={idx}
              ref={isActive ? activeLyricRef : undefined}
              type="button"
              className="lyric-line"
              data-active={isActive}
              onClick={() => {
                manualLyricScrollUntilRef.current = 0;
                if (line.timeMs !== null) {
                  void api.seekTrack(line.timeMs).then(setPlayerState);
                }
              }}
            >
              <span className="lyric-original">{line.text || "♪"}</span>
              {trLine ? <span className="lyric-translation">{trLine}</span> : null}
            </button>
          );
        })}
      </div>
    ) : (
      <div className="empty-state">
        <pre className="lyrics-plain">{lyrics?.plain ?? t("lyrics.notFound")}</pre>
        <button
          type="button"
          className="secondary-btn"
          style={{ marginTop: 12 }}
          onClick={() => setLyricsRetryTick((n) => n + 1)}
        >
          <RefreshCw size={15} /> {t("lyrics.retry")}
        </button>
      </div>
    )}
  </div>
);
}
