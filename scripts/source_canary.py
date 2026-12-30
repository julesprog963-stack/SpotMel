#!/usr/bin/env python3
"""Canary check for external music/metadata providers used by SpotMel.

Uses only Python stdlib so it runs cleanly in CI without extra dependencies.
Exits non-zero if any critical provider stops returning expected results.
"""

from __future__ import annotations

import json
import sys
import unicodedata
import urllib.parse
import urllib.request

UA = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
SONGS_PARAMS = "EgWKAQIIAWoMEAMQBBAJEAoQBRAV"

# Keep in sync with src-tauri/src/providers/piped.rs
PIPED_INSTANCES = [
    "https://pipedapi.kavin.rocks",
    "https://pipedapi.adminforge.de",
    "https://api.piped.private.coffee",
]
INVIDIOUS_INSTANCES = [
    "https://inv.nadeko.net",
    "https://invidious.nerdvpn.de",
    "https://yewtu.be",
]

CANARY_TRACKS = [
    ("ABBA", "Dancing Queen", "0GjEhVFGZW8afUYGChu3Rr"),
    ("José José", "Almohada", "69cgiu9Ifd9Sh0FMWZsASJ"),
    ("The Beatles", "Getting Better", "3LtOmWpTXLhilL5odoKysR"),
    ("Luis Miguel", "La Media Vuelta", "1lKI9y1DL6QnYTZguVmACX"),
    ("David Bowie", "Modern Love", "3gxEZXUjrNbl3TlSrTGbR5"),
    ("The Cranberries", "When You're Gone", "2Qdnk7tbc4onLOIPd1eSNE"),
    ("José Luis Perales", "¿Y Cómo Es Él?", "7aSxNjoVoAwNL7HDAKwGtC"),
    ("Queen", "Bohemian Rhapsody", "4u7EnebtmKWzUH433cf5Qv"),
    ("Pink Floyd", "Wish You Were Here", "6mFkJmJqdDVQ1REhVfGgd1"),
    ("Radiohead", "Creep", "70LcF31zb1H0PyJoS1Sx1r"),
    ("Daft Punk", "Instant Crush", "2cGxRwrMyEAp8dEbuZaVv6"),
    ("Juan Gabriel", "Querida", "5ySxlyvySBhIEvoO2xx7uT"),
    ("Caifanes", "Afuera", "3pJfnBjO3kjudEchcPEDxS"),
    ("Juanes", "La Camisa Negra", "2EM9zpAc7PVeoAydmbfVIL"),
    ("Molotov", "Hit Me", "5oYQ84f7jWY90pblm2XJAO"),
]

METADATA_SAMPLE_INDICES = (0, 1, 6, 7, 12)


def strip_accents(text: str) -> str:
    return "".join(
        ch for ch in unicodedata.normalize("NFKD", text) if not unicodedata.combining(ch)
    ).lower()


def norm_match(text: str) -> str:
    folded = strip_accents(text)
    cleaned = "".join(ch if ch.isalnum() else " " for ch in folded)
    return " ".join(cleaned.split())


def collect(node: object, key: str, out: list[dict]) -> None:
    if isinstance(node, dict):
        if key in node and isinstance(node[key], dict):
            out.append(node[key])
        for val in node.values():
            collect(val, key, out)
    elif isinstance(node, list):
        for item in node:
            collect(item, key, out)


def post_json(url: str, payload: dict, origin: str) -> dict:
    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode("utf-8"),
        headers={
            "User-Agent": UA,
            "Origin": origin,
            "Referer": f"{origin}/",
            "Content-Type": "application/json",
        },
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=20) as resp:
        return json.loads(resp.read().decode("utf-8"))


def get_json(url: str) -> object:
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    with urllib.request.urlopen(req, timeout=20) as resp:
        return json.loads(resp.read().decode("utf-8"))


def check_ytm_us_en(artist: str, title: str) -> tuple[bool, str]:
    q = strip_accents(f"{artist} {title}")
    data = post_json(
        "https://music.youtube.com/youtubei/v1/search?prettyPrint=false",
        {
            "query": q,
            "params": SONGS_PARAMS,
            "context": {
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": "1.20250101.01.00",
                    "hl": "en",
                    "gl": "US",
                }
            },
        },
        "https://music.youtube.com",
    )
    items: list[dict] = []
    collect(data, "musicResponsiveListItemRenderer", items)
    want_a = norm_match(artist)
    want_t = norm_match(title)
    for it in items:
        cols = it.get("flexColumns", [])
        c0 = "".join(r.get("text", "") for r in (cols[0].get("musicResponsiveListItemFlexColumnRenderer", {}).get("text", {}).get("runs", []) if len(cols) > 0 else []))
        c1 = "".join(r.get("text", "") for r in (cols[1].get("musicResponsiveListItemFlexColumnRenderer", {}).get("text", {}).get("runs", []) if len(cols) > 1 else []))
        if want_t in norm_match(c0) and want_a in norm_match(c1):
            return True, f"{c0} — {c1.split('•')[0].strip()}"
    return False, f"no matching official track in {len(items)} items"


def check_yt_web(artist: str, title: str) -> tuple[bool, str]:
    data = post_json(
        "https://www.youtube.com/youtubei/v1/search?prettyPrint=false",
        {
            "query": f"{artist} {title}",
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20250101.00.00",
                    "hl": "es",
                    "gl": "MX",
                }
            },
        },
        "https://www.youtube.com",
    )
    vids: list[dict] = []
    collect(data, "videoRenderer", vids)
    want_t = norm_match(title)
    want_a = norm_match(artist)
    for v in vids[:10]:
        vt = "".join(r.get("text", "") for r in v.get("title", {}).get("runs", []))
        owner = "".join(r.get("text", "") for r in v.get("ownerText", {}).get("runs", []))
        if want_t in norm_match(vt) and (want_a in norm_match(owner) or want_a in norm_match(vt)):
            return True, f"{v.get('videoId')}: {vt}"
    return False, f"no matching video in {len(vids)} items"


def check_spotify_oembed(spotify_id: str) -> tuple[bool, str]:
    url = f"https://open.spotify.com/oembed?url=https://open.spotify.com/track/{spotify_id}"
    data = get_json(url)
    if isinstance(data, dict) and data.get("title"):
        return True, str(data["title"])
    return False, "missing title in oEmbed response"


def check_lrclib(artist: str, title: str) -> tuple[bool, str]:
    params = urllib.parse.urlencode({"artist_name": artist, "track_name": title})
    data = get_json(f"https://lrclib.net/api/search?{params}")
    if isinstance(data, list) and len(data) > 0:
        return True, f"{len(data)} results"
    return False, "empty lyrics search response"


def check_piped_invidious(artist: str, title: str) -> tuple[bool, str]:
    q = strip_accents(f"{artist} {title}")
    want_t = norm_match(title)
    want_a = norm_match(artist)
    errors: list[str] = []

    for base in PIPED_INSTANCES:
        params = urllib.parse.urlencode({"q": q, "filter": "music_songs"})
        try:
            req = urllib.request.Request(
                f"{base}/search?{params}",
                headers={"User-Agent": "SpotMel/1.0", "Accept": "application/json"},
            )
            with urllib.request.urlopen(req, timeout=8) as resp:
                data = json.loads(resp.read().decode("utf-8"))
            items = data.get("items", []) if isinstance(data, dict) else []
            for it in items[:10]:
                if not isinstance(it, dict):
                    continue
                it_title = str(it.get("title", ""))
                uploader = str(it.get("uploaderName", ""))
                if want_t in norm_match(it_title) and (
                    want_a in norm_match(uploader) or want_a in norm_match(it_title)
                ):
                    return True, f"Piped ({base}): {it_title}"
            errors.append(f"{base}: no match in {len(items)} items")
        except Exception as exc:  # noqa: BLE001
            errors.append(f"{base}: {type(exc).__name__}")

    for base in INVIDIOUS_INSTANCES:
        params = urllib.parse.urlencode({"q": q, "type": "video"})
        try:
            req = urllib.request.Request(
                f"{base}/api/v1/search?{params}",
                headers={"User-Agent": "SpotMel/1.0", "Accept": "application/json"},
            )
            with urllib.request.urlopen(req, timeout=8) as resp:
                data = json.loads(resp.read().decode("utf-8"))
            items = data if isinstance(data, list) else []
            for it in items[:10]:
                if not isinstance(it, dict):
                    continue
                it_title = str(it.get("title", ""))
                author = str(it.get("author", ""))
                if want_t in norm_match(it_title) and (
                    want_a in norm_match(author) or want_a in norm_match(it_title)
                ):
                    return True, f"Invidious ({base}): {it.get('videoId')}: {it_title}"
            errors.append(f"{base}: no match in {len(items)} items")
        except Exception as exc:  # noqa: BLE001
            errors.append(f"{base}: {type(exc).__name__}")

    return False, "; ".join(errors[:4])


def main() -> int:
    failures: list[str] = []

    for artist, title, spotify_id in CANARY_TRACKS:
        for label, fn in [
            ("YTM US/en", lambda a=artist, t=title: check_ytm_us_en(a, t)),
            ("YT WEB", lambda a=artist, t=title: check_yt_web(a, t)),
        ]:
            try:
                ok, detail = fn()
            except Exception as exc:  # noqa: BLE001
                ok, detail = False, f"{type(exc).__name__}: {exc}"
            status = "PASS" if ok else "FAIL"
            print(f"[{status}] {label:9s} | {artist} — {title}: {detail}")
            if not ok:
                failures.append(f"{label} failed for {artist} — {title}: {detail}")

    for idx in METADATA_SAMPLE_INDICES:
        artist, title, spotify_id = CANARY_TRACKS[idx]
        for label, fn in [
            ("Spotify oEmbed", lambda sid=spotify_id: check_spotify_oembed(sid)),
            ("LRCLIB", lambda a=artist, t=title: check_lrclib(a, t)),
        ]:
            try:
                ok, detail = fn()
            except Exception as exc:  # noqa: BLE001
                ok, detail = False, f"{type(exc).__name__}: {exc}"
            status = "PASS" if ok else "FAIL"
            print(f"[{status}] {label:14s} | {artist} — {title}: {detail}")
            if not ok:
                failures.append(f"{label} failed for {artist} — {title}: {detail}")

    # Check independent federated fallback mirrors (Piped / Invidious) on 2 representative tracks
    fallback_samples = (0, 4)
    for idx in fallback_samples:
        artist, title, _ = CANARY_TRACKS[idx]
        try:
            ok, detail = check_piped_invidious(artist, title)
        except Exception as exc:  # noqa: BLE001
            ok, detail = False, f"{type(exc).__name__}: {exc}"
        status = "PASS" if ok else "FAIL"
        print(f"[{status}] {'Piped/Invid':14s} | {artist} — {title}: {detail}")
        if not ok:
            failures.append(f"Piped/Invidious fallback failed for {artist} — {title}: {detail}")

    total = len(CANARY_TRACKS) * 2 + len(METADATA_SAMPLE_INDICES) * 2 + len(fallback_samples)
    if failures:
        print(f"\nCanary failures detected ({len(failures)}/{total}):")
        for line in failures:
            print(f" - {line}")
        return 1
    print(f"\nAll {total}/{total} source canary checks passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
