import { useSpotMelStore } from "../../store/useSpotMelStore";
import { ProfileView } from "../ProfileView";
import { SettingsView } from "../SettingsView";
import { AlbumView } from "./AlbumView";
import { ArtistView } from "./ArtistView";
import { DownloadsView } from "./DownloadsView";
import { HomeView } from "./HomeView";
import { LibraryView } from "./LibraryView";
import { LikedView } from "./LikedView";
import { LocalFilesView } from "./LocalFilesView";
import { LyricsView } from "./LyricsView";
import { PlaylistView } from "./PlaylistView";
import { SearchView } from "./SearchView";

export function MainView() {
  const { history, historyIndex } = useSpotMelStore();
  const view = history[historyIndex] ?? { page: "home" };

  switch (view.page) {
    case "settings":
      return <SettingsView />;
    case "profile":
      return <ProfileView />;
    case "home":
      return <HomeView />;
    case "search":
      return <SearchView />;
    case "library":
      return <LibraryView />;
    case "downloads":
      return <DownloadsView />;
    case "liked":
      return <LikedView />;
    case "playlist":
      return <PlaylistView key={`${view.provider}:${view.id}`} />;
    case "album":
      return <AlbumView key={`${view.provider}:${view.id}`} />;
    case "artist":
      return <ArtistView key={`${view.provider}:${view.id}`} />;
    case "localFiles":
      return <LocalFilesView key={view.folder ?? "__all__"} folder={view.folder} />;
    case "lyrics":
    default:
      return <LyricsView />;
  }
}
