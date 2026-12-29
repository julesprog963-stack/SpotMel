import { CoverImage } from "../CoverImage";
import { useState } from "react";
import { ArrowDown, FolderOpen, HardDrive, Heart, LayoutGrid, List, ListMusic, Pin, Plus, Search } from "lucide-react";
import { stripAccentsLower } from "../../api";
import { useSpotMelStore, useT, type LibraryFilter } from "../../store/useSpotMelStore";
import { groupLocalTracksByFolder } from "../../utils/localFolders";
import { MobileAvatarButton } from "./shared";

export function LibraryView() {
  const { t } = useT();
  const { playlists, likedTracks, downloads, syncedCollections, localTracks, navigate, libraryFilter, setLibraryFilter, librarySearch, setLibrarySearch, libraryViewMode, setLibraryViewMode, openCreatePlaylist } = useSpotMelStore();
  const [libSearchOpen, setLibSearchOpen] = useState(false);

  const completedCount = downloads.filter((d) => d.status === "completed").length;
  const searchLower = stripAccentsLower(librarySearch);
  const localFolderGroups = groupLocalTracksByFolder(localTracks, t("local.otherFolder")).filter(
    (g) => !searchLower || stripAccentsLower(g.name).includes(searchLower),
  );
  const filteredPlaylists = playlists.filter((pl) => {
    if (
      libraryFilter === "offline" &&
      !syncedCollections.includes(`playlist:${pl.provider}:${pl.id}`)
    ) {
      return false;
    }
    if (searchLower) {
      return stripAccentsLower(pl.name).includes(searchLower);
    }
    return true;
  });
  const filters: { id: LibraryFilter; label: string }[] = [
    { id: "all", label: t("side.all") },
    { id: "playlists", label: t("side.playlists") },
    { id: "offline", label: t("side.downloads") },
  ];

  return (
    <div className="view-stack">
      <header className="mobile-section-header">
        <div className="mobile-header-left">
          <MobileAvatarButton />
          <h1>{t("lib.title")}</h1>
        </div>
        <div className="mobile-header-actions">
          <button
            type="button"
            className="icon-btn"
            aria-label={t("lib.filterBtn")}
            onClick={() => setLibSearchOpen((v) => !v)}
          >
            <Search size={20} />
          </button>
          <button
            type="button"
            className="icon-btn"
            aria-label={t("lib.createBtn")}
            onClick={() => openCreatePlaylist([])}
          >
            <Plus size={22} />
          </button>
        </div>
      </header>

      {libSearchOpen && (
        <input
          type="search"
          className="inline-filter full-width"
          value={librarySearch}
          onChange={(e) => setLibrarySearch(e.target.value)}
          placeholder={t("lib.filterPlaceholder")}
          autoFocus
        />
      )}

      <div className="chip-scroll-row" role="tablist">
        {filters.map((f) => (
          <button
            key={f.id}
            type="button"
            role="tab"
            aria-selected={libraryFilter === f.id}
            className="chip"
            onClick={() => setLibraryFilter(f.id)}
          >
            {f.label}
          </button>
        ))}
      </div>

      <div className="library-sort-bar">
        <span className="muted-label">{t("lib.recents")}</span>
        <button
          type="button"
          className="icon-btn-sm"
          aria-label={t("lib.toggleViewAria")}
          onClick={() => setLibraryViewMode(libraryViewMode === "list" ? "grid" : "list")}
        >
          {libraryViewMode === "list" ? <LayoutGrid size={17} /> : <List size={17} />}
        </button>
      </div>

      <div className={libraryViewMode === "grid" ? "library-grid-view" : "library-flat-list"}>
        {libraryFilter !== "offline" && (
          <button
            type="button"
            className="spotify-lib-item"
            onClick={() => navigate({ page: "liked" })}
          >
            <span className="spotify-lib-art liked-badge">
              <Heart size={24} fill="currentColor" />
            </span>
            <span className="spotify-lib-meta">
              <strong>{t("lib.likedTitle")}</strong>
              <span>
                <Pin size={12} className="pin-accent" />
                {completedCount > 0 && (
                  <span className="downloaded-badge-circle xs" aria-hidden="true">
                    <ArrowDown size={9} strokeWidth={3} />
                  </span>
                )}
                {t("lib.likedSubtitle", { count: likedTracks.length })}
                {completedCount > 0 ? t("lib.downloadedSuffix", { count: completedCount }) : ""}
              </span>
            </span>
          </button>
        )}

        {libraryFilter === "offline" && completedCount + localTracks.length > 0 && (
          <button
            type="button"
            className="spotify-lib-item"
            onClick={() => navigate({ page: "downloads" })}
          >
            <span className="spotify-lib-art fallback">
              <ArrowDown size={22} />
            </span>
            <span className="spotify-lib-meta">
              <strong>{t("lib.downloadedTracksTitle")}</strong>
              <span>{t("lib.downloadedTracksSub", { count: completedCount + localTracks.length })}</span>
            </span>
          </button>
        )}

        {libraryFilter === "offline" &&
          completedCount === 0 &&
          localTracks.length === 0 &&
          filteredPlaylists.length === 0 && (
            <p className="muted-text" style={{ padding: "12px 4px" }}>
              {t("lib.noDownloadsYet")}
            </p>
          )}

        {(libraryFilter === "all" ||
          (libraryFilter === "offline" && localTracks.length > 0)) && (
          <>
            <button
              type="button"
              className="spotify-lib-item"
              onClick={() => navigate({ page: "localFiles" })}
            >
              <span className="spotify-lib-art fallback">
                <HardDrive size={22} />
              </span>
              <span className="spotify-lib-meta">
                <strong>{t("side.localFiles")}</strong>
                <span>{t("side.localFilesSub", { count: localTracks.length })}</span>
              </span>
            </button>

            {localFolderGroups.map((group) => (
              <button
                key={`local-folder:${group.name}`}
                type="button"
                className="spotify-lib-item"
                onClick={() => navigate({ page: "localFiles", folder: group.name })}
              >
                {group.coverUrl ? (
                  <CoverImage size={160} src={group.coverUrl} alt="" className="spotify-lib-art" />
                ) : (
                  <span className="spotify-lib-art fallback">
                    <FolderOpen size={22} />
                  </span>
                )}
                <span className="spotify-lib-meta">
                  <strong>{group.name}</strong>
                  <span>{t("local.folderPlaylistSub", { count: group.tracks.length })}</span>
                </span>
              </button>
            ))}
          </>
        )}

        {filteredPlaylists.map((pl) => (
          <button
            key={`${pl.provider}:${pl.id}`}
            type="button"
            className="spotify-lib-item"
            onClick={() => navigate({ page: "playlist", provider: pl.provider, id: pl.id })}
          >
            {pl.coverUrl ? (
              <CoverImage size={160} src={pl.coverUrl} alt="" className="spotify-lib-art" />
            ) : (
              <span className="spotify-lib-art fallback">
                <ListMusic size={22} />
              </span>
            )}
            <span className="spotify-lib-meta">
              <strong>{pl.name}</strong>
              <span>
                Playlist
                {pl.isLocal
                  ? " · Local"
                  : pl.provider === "ytmusic"
                    ? " · YouTube Music"
                    : " · Spotify"}
                {pl.trackCount != null ? t("lib.playlistCountSuffix", { count: pl.trackCount }) : ""}
              </span>
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}
