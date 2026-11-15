import { useEffect } from "react";
import { AlertOctagon, Loader2 } from "lucide-react";
import { Sidebar, StatusBar, Toasts } from "./components/layout";
import { initApp, useApp } from "./lib/store";
import Dashboard from "./pages/Dashboard";
import Soundboard from "./pages/Soundboard";
import Mixer from "./pages/Mixer";
import Microphone from "./pages/Microphone";
import Profiles from "./pages/Profiles";
import Settings from "./pages/Settings";

export default function App() {
  const ready = useApp((s) => s.ready);
  const fatal = useApp((s) => s.fatal);
  const page = useApp((s) => s.page);
  const theme = useApp((s) => s.settings?.theme ?? "graphite");

  useEffect(() => {
    let cleanup: (() => void) | undefined;
    initApp()
      .then((c) => (cleanup = c))
      .catch((e) => useApp.setState({ fatal: String(e) }));
    return () => cleanup?.();
  }, []);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  if (fatal) {
    return (
      <div className="grid h-full place-items-center p-8">
        <div className="vf-card max-w-md p-6 text-center">
          <AlertOctagon className="mx-auto mb-3 text-bad" />
          <h1 className="font-semibold">VOXFORGE no pudo iniciarse</h1>
          <p className="mt-2 text-sm text-muted">{fatal}</p>
        </div>
      </div>
    );
  }
  if (!ready) {
    return (
      <div className="grid h-full place-items-center text-muted">
        <Loader2 className="animate-spin" />
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col">
      <div className="flex min-h-0 flex-1">
        <Sidebar />
        <main className="vf-grid-bg min-w-0 flex-1 overflow-y-auto">
          <div key={page} className="mx-auto max-w-[1400px] px-8 py-7 animate-fade-in">
            {page === "dashboard" && <Dashboard />}
            {page === "soundboard" && <Soundboard />}
            {page === "mixer" && <Mixer />}
            {page === "microphone" && <Microphone />}
            {page === "profiles" && <Profiles />}
            {page === "settings" && <Settings />}
          </div>
        </main>
      </div>
      <StatusBar />
      <Toasts />
    </div>
  );
}
