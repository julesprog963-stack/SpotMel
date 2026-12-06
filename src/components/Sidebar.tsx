import { useState, type DragEvent } from "react";
import {
  Download,
  FileMusic,
  Heart,
  Library,
  ListMusic,
  PanelLeftClose,
  PanelLeftOpen,
  Plus,
  Search,
} from "lucide-react";
import { api } from "../api";
import { useSpotMelStore, type LibraryFilter } from "../store/useSpotMelStore";
import type { PlaylistSummary, Track } from "../types";

export function Sidebar() {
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
      showToast(`Añadidas ${tracks.length} canción(es) a "${pl.name}"`);
      void useSpotMelStore.getState().refreshLibrary();
    } catch (err) {
      showToast(String(err));
    }
  };

  const completedDownloads = downloads.filter((d) => d.status === "completed").length;
  const filteredPlaylists = playlists.filter((pl) => {
    if (libraryFilter === "local" && !pl.isLocal) return false;
    if (libraryFilter === "offline") return false;
    if (librarySearch.trim()) {
      return pl.name.toLowerCase().includes(librarySearch.trim().toLowerCase());
    }
    return true;
  });

  const filters: { id: LibraryFilter; label: string }[] = [
    { id: "all", label: "Todo" },
    { id: "playlists", label: "Playlists" },
    { id: "offline", label: "Offline" },
    { id: "local", label: "Locales" },
  ];

  return (
    <aside
      className="sidebar"
      data-compact={sidebarCompact}
      aria-label="Tu Biblioteca"
    >
      <div className="sidebar-header">
        <button
          type="button"
          className="sidebar-collapse-btn"
          onClick={() => setSidebarCompact(!sidebarCompact)}
          title={sidebarCompact ? "Expandir Tu Biblioteca" : "Compactar Tu Biblioteca"}
        >
          {sidebarCompact ? <PanelLeftOpen size={18} /> : <PanelLeftClose size={18} />}
          {!sidebarCompact && (
            <>
              <Library size={18} />
              <span>Tu Biblioteca</span>
            </>
          )}
        </button>

        {!sidebarCompact && (
          <button
            type="button"
            className="icon-btn drop-target"
            data-drop-active={dropTargetId === "create"}
            title="Crear playlist (también puedes arrastrar canciones aquí)"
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
          <div className="chip-row" role="tablist" aria-label="Filtrar biblioteca">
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
              placeholder="Filtrar en biblioteca"
              aria-label="Filtrar biblioteca"
            />
          </div>
        </>
      )}

      <nav className="library-list" aria-label="Colecciones">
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
          title="Canciones que te gustan (suelta canciones aquí para dar Me gusta)"
        >
          <span className="cover-badge liked-badge">
            <Heart size={16} fill="currentColor" />
          </span>
          {!sidebarCompact && (
            <span className="library-row-meta">
              <strong>Tus me gusta</strong>
              <span>Playlist · {likedTracks.length} canciones</span>
            </span>
          )}
        </button>

        <button
          type="button"
          className="library-row"
          aria-current={current?.page === "downloads" ? "page" : undefined}
          onClick={() => navigate({ page: "downloads" })}
          title="Descargas offline"
        >
          <span className="cover-badge offline-badge">
            <Download size={16} />
          </span>
          {!sidebarCompact && (
            <span className="library-row-meta">
              <strong>Descargas offline</strong>
              <span>{completedDownloads} listas sin conexión</span>
            </span>
          )}
        </button>

        <button
          type="button"
          className="library-row"
          aria-current={current?.page === "localFiles" ? "page" : undefined}
          onClick={() => navigate({ page: "localFiles" })}
          title="Archivos locales"
        >
          <span className="cover-badge local-badge">
            <FileMusic size={16} />
          </span>
          {!sidebarCompact && (
            <span className="library-row-meta">
              <strong>Archivos locales</strong>
              <span>{localTracks.length} pistas en disco</span>
            </span>
          )}
        </button>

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
              title={`${pl.name} (arrastra canciones aquí para añadir)`}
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
                    {pl.trackCount != null ? ` · ${pl.trackCount} pistas` : ""}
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
