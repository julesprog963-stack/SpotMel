import { CoverImage } from "../CoverImage";
import { useState } from "react";
import { ChevronLeft, FolderOpen, HardDrive, Play, RefreshCw, Shuffle } from "lucide-react";
import { api, stripAccentsLower } from "../../api";
import { useSpotMelStore, useT } from "../../store/useSpotMelStore";
import { groupLocalTracksByFolder } from "../../utils/localFolders";
import { LocalFoldersModal } from "../LocalFoldersModal";
import { TrackList } from "../TrackList";

export function LocalFilesView({ folder }: { folder?: string }) {
  const { t } = useT();
  const { goBack, localTracks, navigate, setPlayerState, showToast } = useSpotMelStore();
  const [filterText, setFilterText] = useState("");
  const [localFoldersOpen, setLocalFoldersOpen] = useState(false);

  const folderGroups = groupLocalTracksByFolder(localTracks, t("local.otherFolder"));
  const activeFolder = folder?.trim() || null;
  const activeGroup = activeFolder
    ? folderGroups.find((g) => g.name.toLowerCase() === activeFolder.toLowerCase()) ?? null
    : null;
  const baseTracks = activeFolder ? (activeGroup?.tracks ?? []) : localTracks;
  const contextLabel = activeFolder ? (activeGroup?.name ?? activeFolder) : t("local.title");
  const contextUri = activeFolder
    ? `localFolder:${activeGroup?.name ?? activeFolder}`
    : "localFiles";

  const q = stripAccentsLower(filterText);
  const filtered = q
    ? baseTracks.filter((tr) =>
        stripAccentsLower(
          `${tr.title} ${tr.artists.map((a) => a.name).join(" ")} ${tr.album?.name ?? ""} ${tr.localFolder ?? ""} ${tr.localPath ?? ""}`,
        ).includes(q),
      )
    : baseTracks;

  return (
    <div className="view-stack">
      <div className="mobile-subpage-bar">
        <button type="button" className="icon-btn" aria-label={t("set.back")} onClick={goBack}>
          <ChevronLeft size={22} />
        </button>
        <h1>{contextLabel}</h1>
      </div>

      <header className="collection-hero">
        {activeGroup?.coverUrl ? (
          <CoverImage size={360} src={activeGroup.coverUrl} alt="" className="collection-art hide-mobile" />
        ) : (
          <div className="collection-art fallback hide-mobile">
            {activeFolder ? <FolderOpen size={48} /> : <HardDrive size={48} />}
          </div>
        )}
        <div className="collection-meta">
          <h1>{contextLabel}</h1>
          <p>
            {activeFolder
              ? t("local.folderSubtitle", { count: baseTracks.length })
              : t("local.subtitle", { count: localTracks.length })}
          </p>
        </div>
      </header>

      <div className="collection-action-bar">
        <div className="collection-action-left">
          <button
            type="button"
            className="secondary-btn"
            onClick={() =>
              void api
                .scanLocalFiles()
                .then((tracks) => {
                  useSpotMelStore.setState({ localTracks: tracks });
                  showToast(t("local.scanDone", { count: tracks.length }));
                })
                .catch((err) => showToast(String(err)))
            }
          >
            <RefreshCw size={15} /> {t("local.rescan")}
          </button>

          <button
            type="button"
            className="secondary-btn"
            onClick={() => setLocalFoldersOpen(true)}
          >
            <FolderOpen size={15} /> {t("local.folders")}
          </button>

          <button
            type="button"
            className="icon-btn"
            title={t("local.shuffle")}
            aria-label={t("local.shuffle")}
            disabled={filtered.length === 0}
            onClick={() => {
              const startIdx = Math.floor(Math.random() * filtered.length);
              void api
                .playContext(filtered, startIdx, contextLabel, contextUri, "classic")
                .then(setPlayerState);
            }}
          >
            <Shuffle size={20} />
          </button>

          <input
            type="search"
            className="inline-filter"
            placeholder={t("local.searchPlaceholder")}
            value={filterText}
            onChange={(e) => setFilterText(e.target.value)}
          />
        </div>

        <button
          type="button"
          className="spotify-play-circle"
          aria-label={t("local.playAll")}
          disabled={filtered.length === 0}
          onClick={() =>
            void api.playContext(filtered, 0, contextLabel, contextUri).then(setPlayerState)
          }
        >
          <Play size={24} fill="currentColor" />
        </button>
      </div>

      {folderGroups.length > 0 && (
        <div className="chip-scroll-row" role="tablist" aria-label={t("local.folders")}>
          <button
            type="button"
            role="tab"
            aria-selected={!activeFolder}
            className="chip"
            onClick={() => navigate({ page: "localFiles" })}
          >
            {t("local.allFoldersChip", { count: localTracks.length })}
          </button>
          {folderGroups.map((group) => {
            const selected = activeFolder?.toLowerCase() === group.name.toLowerCase();
            return (
              <button
                key={group.name}
                type="button"
                role="tab"
                aria-selected={selected}
                className="chip"
                onClick={() => navigate({ page: "localFiles", folder: group.name })}
              >
                <FolderOpen size={13} /> {group.name} ({group.tracks.length})
              </button>
            );
          })}
        </div>
      )}

      {localTracks.length === 0 ? (
        <div className="empty-state">
          <p>
            <strong>{t("local.emptyTitle")}</strong>
          </p>
          <p className="muted-text">{t("local.emptyDesc")}</p>
          <button
            type="button"
            className="primary-btn"
            onClick={() => setLocalFoldersOpen(true)}
          >
            <FolderOpen size={16} /> {t("local.goToSettings")}
          </button>
        </div>
      ) : (
        <TrackList tracks={filtered} contextLabel={contextLabel} contextUri={contextUri} />
      )}

      <LocalFoldersModal open={localFoldersOpen} onClose={() => setLocalFoldersOpen(false)} />
    </div>
  );
}
