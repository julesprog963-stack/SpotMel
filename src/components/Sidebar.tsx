import { useState, type DragEvent } from "react";
import {
  ArrowDown,
  FolderOpen,
  HardDrive,
  Heart,
  Library,
  ListMusic,
  PanelLeftClose,
  PanelLeftOpen,
  Plus,
  Search,
} from "lucide-react";
import { api } from "../api";
import { useSpotMelStore, useT, type LibraryFilter } from "../store/useSpotMelStore";
import type { PlaylistSummary, Track } from "../types";
import { groupLocalTracksByFolder } from "../utils/localFolders";

export function Sidebar() {
  const { t } = useT();
  const {
    history,
    historyIndex,
    navigate,
    sidebarCompact,
    setSidebarCompact,
    libraryFilter,
    setLibraryFilter,
    librarySearch,
    setLibrarySearch,
    playlists,
    likedTracks,
    downloads,
    syncedCollections,
    localTracks,
    openCreatePlaylist,
    dragPayload,
    setDragPayload,
    toggleLike,
    showToast,
  } = useSpotMelStore();

  const [dropTargetId, setDropTargetId] = useState<string | null>(null);
  const current = history[historyIndex];

  const extractDroppedTracks = (e: DragEvent): Track[] => {
    if (dragPayload?.tracks?.length) return dragPayload.tracks;
    try {
      const raw = e.dataTransfer.getData("application/x-spotmel-tracks");
      if (raw) return JSON.parse(raw) as Track[];
    } catch {
      // ignore
    }
    return [];
  };

  const handleDropOnCreate = (e: DragEvent) => {
    e.preventDefault();
    setDropTargetId(null);
    const tracks = extractDroppedTracks(e);
    setDragPayload(null);
    if (tracks.length > 0) {
      openCreatePlaylist(tracks);
    }
  };

  const handleDropOnLiked = async (e: DragEvent) => {
    e.preventDefault();
    setDropTargetId(null);
    const tracks = extractDroppedTracks(e);
    setDragPayload(null);
    for (const t of tracks) {
      await toggleLike(t);
    }
  };

  const handleDropOnPlaylist = async (e: DragEvent, pl: PlaylistSummary) => {
    e.preventDefault();
    setDropTargetId(null);
    const tracks = extractDroppedTracks(e);
    setDragPayload(null);
    if (!tracks.length) return;
    try {
      await api.addTracksToPlaylist(pl.provider, pl.id, tracks);
      showToast(t("side.addedToPlaylist", { count: tracks.length, name: pl.name }));
      void useSpotMelStore.getState().refreshLibrary();
    } catch (err) {
      showToast(String(err));
    }
  };

  const completedDownloads = downloads.filter((d) => d.status === "completed").length;
  const searchLower = librarySearch.trim().toLowerCase();
  const localFolderGroups = groupLocalTracksByFolder(localTracks, t("local.otherFolder")).filter(
    (g) => !searchLower || g.name.toLowerCase().includes(searchLower),
  );
  const filteredPlaylists = playlists.filter((pl) => {
    if (
      libraryFilter === "offline" &&
      !syncedCollections.includes(`playlist:${pl.provider}:${pl.id}`)
    ) {
      return false;
    }
    if (searchLower) {
      return pl.name.toLowerCase().includes(searchLower);
    }
    return true;
  });

  const filters: { id: LibraryFilter; label: string }[] = [
    { id: "all", label: t("side.all") },
    { id: "playlists", label: t("side.playlists") },
    { id: "offline", label: t("side.downloads") },
  ];

  return (
    <aside
      className="sidebar"
      data-compact={sidebarCompact}
      aria-label={t("side.library")}
    >
      <div className="sidebar-header">
        <button
          type="button"
          className="sidebar-collapse-btn"
          onClick={() => setSidebarCompact(!sidebarCompact)}
          title={sidebarCompact ? t("side.expandLibrary") : t("side.collapseLibrary")}
        >
          {sidebarCompact ? <PanelLeftOpen size={18} /> : <PanelLeftClose size={18} />}
          {!sidebarCompact && (
            <>
              <Library size={18} />
              <span>{t("side.library")}</span>
            </>
          )}
        </button>

        {!sidebarCompact && (
          <button
            type="button"
            className="icon-btn drop-target"
            data-drop-active={dropTargetId === "create"}
            title={t("side.createPlaylistTitle")}
            onClick={() => openCreatePlaylist([])}
            onDragOver={(e) => {
              e.preventDefault();
              setDropTargetId("create");
            }}
            onDragLeave={() => setDropTargetId(null)}
            onDrop={handleDropOnCreate}
          >
            <Plus size={18} />
          </button>
        )}
      </div>

      {!sidebarCompact && (
        <>
          <div className="chip-row" role="tablist" aria-label={t("side.filterLibrary")}>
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

          <div className="sidebar-search">
            <Search size={14} aria-hidden="true" />
            <input
              type="search"
              value={librarySearch}
              onChange={(e) => setLibrarySearch(e.target.value)}
              placeholder={t("side.filterPlaceholder")}
              aria-label={t("side.filterLibrary")}
            />
          </div>
        </>
      )}

      <nav className="library-list" aria-label={t("side.collections")}>
        {libraryFilter !== "offline" && (
          <button
            type="button"
            className="library-row drop-target"
            aria-current={current?.page === "liked" ? "page" : undefined}
            data-drop-active={dropTargetId === "liked"}
            onClick={() => navigate({ page: "liked" })}
            onDragOver={(e) => {
              e.preventDefault();
              setDropTargetId("liked");
            }}
            onDragLeave={() => setDropTargetId(null)}
            onDrop={(e) => void handleDropOnLiked(e)}
            title={t("side.likedTitle")}
          >
            <span className="cover-badge liked-badge">
              <Heart size={16} fill="currentColor" />
            </span>
            {!sidebarCompact && (
              <span className="library-row-meta">
                <strong>{t("side.likedSongs")}</strong>
                <span>
                  {t("side.playlistTracks", { count: likedTracks.length })}
                  {completedDownloads > 0 ? t("side.offlineCount", { count: completedDownloads }) : ""}
                </span>
              </span>
            )}
          </button>
        )}

        {libraryFilter === "offline" && completedDownloads + localTracks.length > 0 && (
          <button
            type="button"
            className="library-row"
            aria-current={current?.page === "downloads" ? "page" : undefined}
            onClick={() => navigate({ page: "downloads" })}
            title={t("lib.downloadedTracksTitle")}
          >
            <span className="cover-badge">
              <ArrowDown size={16} />
            </span>
            {!sidebarCompact && (
              <span className="library-row-meta">
                <strong>{t("lib.downloadedTracksTitle")}</strong>
                <span>{t("lib.downloadedTracksSub", { count: completedDownloads + localTracks.length })}</span>
              </span>
            )}
          </button>
        )}

        {(libraryFilter === "all" ||
          (libraryFilter === "offline" && localTracks.length > 0)) && (
          <>
            <button
              type="button"
              className="library-row"
              aria-current={current?.page === "localFiles" && !current.folder ? "page" : undefined}
              onClick={() => navigate({ page: "localFiles" })}
              title={t("side.localFiles")}
            >
              <span className="cover-badge">
                <HardDrive size={16} />
              </span>
              {!sidebarCompact && (
                <span className="library-row-meta">
                  <strong>{t("side.localFiles")}</strong>
                  <span>{t("side.localFilesSub", { count: localTracks.length })}</span>
                </span>
              )}
            </button>

            {localFolderGroups.map((group) => {
              const isFolderActive =
                current?.page === "localFiles" &&
                current.folder?.toLowerCase() === group.name.toLowerCase();
              return (
                <button
                  key={`local-folder:${group.name}`}
                  type="button"
                  className="library-row"
                  aria-current={isFolderActive ? "page" : undefined}
                  onClick={() => navigate({ page: "localFiles", folder: group.name })}
                  title={group.name}
                >
                  {group.coverUrl ? (
                    <img src={group.coverUrl} alt="" className="library-thumb" />
                  ) : (
                    <span className="cover-badge">
                      <FolderOpen size={16} />
                    </span>
                  )}
                  {!sidebarCompact && (
                    <span className="library-row-meta">
                      <strong>{group.name}</strong>
                      <span>{t("local.folderPlaylistSub", { count: group.tracks.length })}</span>
                    </span>
                  )}
                </button>
              );
            })}
          </>
        )}

        {filteredPlaylists.map((pl) => {
          const isActive =
            current?.page === "playlist" &&
            current.id === pl.id &&
            current.provider === pl.provider;
          const rowKey = `${pl.provider}:${pl.id}`;
          return (
            <button
              key={rowKey}
              type="button"
              className="library-row drop-target"
              aria-current={isActive ? "page" : undefined}
              data-drop-active={dropTargetId === rowKey}
              onClick={() =>
                navigate({ page: "playlist", provider: pl.provider, id: pl.id })
              }
              onDragOver={(e) => {
                e.preventDefault();
                setDropTargetId(rowKey);
              }}
              onDragLeave={() => setDropTargetId(null)}
              onDrop={(e) => void handleDropOnPlaylist(e, pl)}
              title={t("side.dragHint", { name: pl.name })}
            >
              {pl.coverUrl ? (
                <img src={pl.coverUrl} alt="" className="library-thumb" />
              ) : (
                <span className="cover-badge">
                  <ListMusic size={16} />
                </span>
              )}
              {!sidebarCompact && (
                <span className="library-row-meta">
                  <strong>{pl.name}</strong>
                  <span>
                    {pl.isLocal ? "Local" : pl.provider === "spotify" ? "Spotify" : "YTM"}
                    {pl.trackCount != null ? ` · ${t("side.tracksCount", { count: pl.trackCount })}` : ""}
                  </span>
                </span>
              )}
            </button>
          );
        })}
      </nav>
    </aside>
  );
}
