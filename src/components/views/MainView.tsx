import { lazy, Suspense } from "react";
import { useSpotMelStore } from "../../store/useSpotMelStore";
import { HomeView } from "./HomeView";
import { LibraryView } from "./LibraryView";
import { LikedView } from "./LikedView";
import { SearchView } from "./SearchView";

const ProfileView = lazy(() =>
  import("../ProfileView").then((m) => ({ default: m.ProfileView })),
);
const SettingsView = lazy(() =>
  import("../SettingsView").then((m) => ({ default: m.SettingsView })),
);
const AlbumView = lazy(() => import("./AlbumView").then((m) => ({ default: m.AlbumView })));
const ArtistView = lazy(() => import("./ArtistView").then((m) => ({ default: m.ArtistView })));
const DownloadsView = lazy(() =>
  import("./DownloadsView").then((m) => ({ default: m.DownloadsView })),
);
const LocalFilesView = lazy(() =>
  import("./LocalFilesView").then((m) => ({ default: m.LocalFilesView })),
);
const LyricsView = lazy(() => import("./LyricsView").then((m) => ({ default: m.LyricsView })));
const PlaylistView = lazy(() =>
  import("./PlaylistView").then((m) => ({ default: m.PlaylistView })),
);
const RadioMataloView = lazy(() =>
  import("./RadioMataloView").then((m) => ({ default: m.RadioMataloView })),
);

function renderRouteView(view: ReturnType<typeof useSpotMelStore.getState>["history"][number]) {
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
    case "radioMatalo":
      return <RadioMataloView />;
    case "lyrics":
    default:
      return <LyricsView />;
  }
}

export function MainView() {
  const { history, historyIndex } = useSpotMelStore();
  const view = history[historyIndex] ?? { page: "home" };

  return <Suspense fallback={<div className="view-stack" />}>{renderRouteView(view)}</Suspense>;
}
