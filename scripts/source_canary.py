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

CANARY_TRACKS = [
    ("ABBA", "Dancing Queen", "0GjEhVFGZW8afUYGChu3Rr"),
    ("José José", "Almohada", "69cgiu9Ifd9Sh0FMWZsASJ"),
    ("The Beatles", "Getting Better", "3LtOmWpTXLhilL5odoKysR"),
    ("Luis Miguel", "La Media Vuelta", "1lKI9y1DL6QnYTZguVmACX"),
    ("David Bowie", "Modern Love", "3gxEZXUjrNbl3TlSrTGbR5"),
]


def strip_accents(text: str) -> str:
    return "".join(
        ch for ch in unicodedata.normalize("NFKD", text) if not unicodedata.combining(ch)
    ).lower()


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
    want_a = strip_accents(artist)
    want_t = strip_accents(title)
    for it in items:
        cols = it.get("flexColumns", [])
        c0 = "".join(r.get("text", "") for r in (cols[0].get("musicResponsiveListItemFlexColumnRenderer", {}).get("text", {}).get("runs", []) if len(cols) > 0 else []))
        c1 = "".join(r.get("text", "") for r in (cols[1].get("musicResponsiveListItemFlexColumnRenderer", {}).get("text", {}).get("runs", []) if len(cols) > 1 else []))
        if want_t in strip_accents(c0) and want_a in strip_accents(c1):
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
    want_t = strip_accents(title)
    want_a = strip_accents(artist)
    for v in vids[:10]:
        vt = "".join(r.get("text", "") for r in v.get("title", {}).get("runs", []))
        owner = "".join(r.get("text", "") for r in v.get("ownerText", {}).get("runs", []))
        if want_t in strip_accents(vt) and (want_a in strip_accents(owner) or want_a in strip_accents(vt)):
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

    for label, fn in [
        ("Spotify oEmbed", lambda: check_spotify_oembed(CANARY_TRACKS[0][2])),
        ("LRCLIB", lambda: check_lrclib(CANARY_TRACKS[0][0], CANARY_TRACKS[0][1])),
    ]:
        try:
            ok, detail = fn()
        except Exception as exc:  # noqa: BLE001
            ok, detail = False, f"{type(exc).__name__}: {exc}"
        status = "PASS" if ok else "FAIL"
        print(f"[{status}] {label:14s} | {detail}")
        if not ok:
            failures.append(f"{label} failed: {detail}")

    if failures:
        print("\nCanary failures detected:")
        for line in failures:
            print(f" - {line}")
        return 1
    print("\nAll source canary checks passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
