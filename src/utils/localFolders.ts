import type { Track } from "../types";

export interface LocalFolderGroup {
  name: string;
  tracks: Track[];
  coverUrl: string | null;
}

export function formatLocalDirLabel(raw: string): string {
  if (!raw.startsWith("content://")) {
    const clean = raw.replace(/\/+$/, "");
    const parts = clean.split("/").filter(Boolean);
    return parts.length > 2 ? `…/${parts.slice(-2).join("/")}` : raw;
  }
  try {
    const decoded = decodeURIComponent(raw);
    const treeIdx = decoded.lastIndexOf("/tree/");
    if (treeIdx >= 0) {
      const tail = decoded.slice(treeIdx + 6);
      return tail.replace(/^primary:/, "Interno/");
    }
    return decoded;
  } catch {
    return raw;
  }
}

export function getLocalDirLeafName(raw: string): string {
  const trimmed = raw.trim().replace(/[\\/]+$/, "");
  if (!trimmed) return "";
  if (trimmed.startsWith("content://")) {
    try {
      const decoded = decodeURIComponent(trimmed);
      const treeIdx = decoded.lastIndexOf("/tree/");
      const tail = (treeIdx >= 0 ? decoded.slice(treeIdx + 6) : decoded)
        .replace(/^primary:/, "")
        .replace(/\/+$/, "");
      const leaf = tail.split("/").filter(Boolean).pop() ?? "";
      return leaf || tail;
    } catch {
      return trimmed;
    }
  }
  const normalized = trimmed.replace(/\\/g, "/");
  return normalized.split("/").filter(Boolean).pop() ?? normalized;
}

export function getTrackFolderName(track: Track, fallbackLabel = "Otros"): string {
  const explicit = track.localFolder?.trim();
  if (explicit) return explicit;

  const localPath = track.localPath?.trim();
  if (localPath) {
    if (localPath.startsWith("content://")) {
      try {
        const decoded = decodeURIComponent(localPath);
        const docIdx = decoded.lastIndexOf("/document/");
        if (docIdx >= 0) {
          const docPart = decoded
            .slice(docIdx + 10)
            .replace(/^primary:/, "")
            .replace(/\/+$/, "");
          const segments = docPart.split("/").filter(Boolean);
          if (segments.length >= 2) {
            return segments[segments.length - 2];
          }
        }
      } catch {
        // ignore decode error and continue to album/fallback
      }
    } else if (!localPath.startsWith("http")) {
      const normalized = localPath.replace(/\\/g, "/").replace(/\/+$/, "");
      const segments = normalized.split("/").filter(Boolean);
      if (segments.length >= 2) {
        return segments[segments.length - 2];
      }
    }
  }

  const album = track.album?.name?.trim();
  if (album && album !== "<unknown>") {
    return album;
  }
  return fallbackLabel;
}

export function groupLocalTracksByFolder(
  tracks: Track[],
  fallbackLabel = "Otros",
): LocalFolderGroup[] {
  const byKey = new Map<string, LocalFolderGroup>();
  for (const track of tracks) {
    const name = getTrackFolderName(track, fallbackLabel);
    const key = name.toLowerCase();
    const existing = byKey.get(key);
    if (existing) {
      existing.tracks.push(track);
      if (!existing.coverUrl && track.coverUrl) {
        existing.coverUrl = track.coverUrl;
      }
    } else {
      byKey.set(key, {
        name,
        tracks: [track],
        coverUrl: track.coverUrl ?? null,
      });
    }
  }
  return Array.from(byKey.values()).sort((a, b) =>
    a.name.localeCompare(b.name, undefined, { sensitivity: "base" }),
  );
}
