import { useEffect, useState } from "react";
import { Moon, Sun } from "lucide-react";
import BottomNav from "./components/BottomNav";
import Onboarding from "./pages/Onboarding";
import PosPage from "./pages/PosPage";
import ProductsPage from "./pages/ProductsPage";
import PurchasesPage from "./pages/PurchasesPage";
import ReportsPage from "./pages/ReportsPage";
import SettingsPage from "./pages/SettingsPage";
import { onboardingGetStatus } from "./lib/ipc";
import type { SessionContext } from "../../../packages/shared/src/index";

export type TabId = "pos" | "products" | "purchases" | "reports" | "settings";

type Theme = "light" | "dark";
type AppPhase = "loading" | "needs-onboarding" | "ready" | "error";

function initialTheme(): Theme {
  const saved = window.localStorage.getItem("kasirhpp-theme");
  if (saved === "light" || saved === "dark") return saved;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export default function App() {
  const [theme, setTheme] = useState<Theme>(initialTheme);
  const [phase, setPhase] = useState<AppPhase>("loading");
  const [storeName, setStoreName] = useState<string | null>(null);
  const [session, setSession] = useState<SessionContext | null>(null);
  const [activeTab, setActiveTab] = useState<TabId>("pos");
  const [statusError, setStatusError] = useState<string | null>(null);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    window.localStorage.setItem("kasirhpp-theme", theme);
  }, [theme]);

  useEffect(() => {
    let cancelled = false;
    onboardingGetStatus()
      .then((status) => {
        if (cancelled) return;
        setStoreName(status.storeName);
        setPhase(status.onboardingCompleted ? "ready" : "needs-onboarding");
      })
      .catch((e: unknown) => {
        if (cancelled) return;
        setStatusError(e instanceof Error ? e.message : "Tidak dapat membaca status setup.");
        setPhase("error");
      });
    return () => {
      cancelled = true;
    };
  }, []);

  function handleOnboardingDone(newSession: SessionContext): void {
    setSession(newSession);
    setStoreName(newSession.fullName);
    setPhase("ready");
  }

  if (phase === "loading") {
    return (
      <div className="flex min-h-full items-center justify-center bg-bg-primary px-4">
        <div className="w-full max-w-[480px]">
          <div className="h-6 w-2/5 animate-pulse rounded bg-bg-subtle" />
          <div className="mt-4 h-28 animate-pulse rounded-xl bg-bg-subtle" />
          <div className="mt-3 h-11 animate-pulse rounded-xl bg-bg-subtle" />
        </div>
      </div>
    );
  }

  if (phase === "error") {
    return (
      <div className="flex min-h-full items-center justify-center bg-bg-primary px-4">
        <div className="w-full max-w-[480px] rounded-xl border border-border-subtle bg-bg-surface p-4">
          <h1 className="text-base font-bold leading-6">KasirHPP tidak dapat dibuka</h1>
          <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
            {statusError ?? "Terjadi kesalahan saat membaca status setup."} Aplikasi
            harus dijalankan di dalam Tauri; mode browser biasa tidak menyediakan
            perintah IPC.
          </p>
          <button
            type="button"
            onClick={() => window.location.reload()}
            className="mt-4 min-h-12 w-full rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary"
          >
            Coba Lagi
          </button>
        </div>
      </div>
    );
  }

  if (phase === "needs-onboarding") {
    return <Onboarding onDone={handleOnboardingDone} />;
  }

  return (
    <div className="min-h-full bg-bg-primary">
      <header className="sticky top-0 z-30 border-b border-border-subtle bg-bg-surface">
        <div className="mx-auto flex h-14 w-full max-w-[480px] items-center justify-between px-4">
          <div className="min-w-0">
            <p className="truncate text-[15px] font-bold leading-5">
              {storeName ?? "KasirHPP"}
            </p>
            <p className="text-xs leading-4 text-text-secondary">
              {session !== null ? session.fullName : "Pemilik"}
            </p>
          </div>
          <button
            type="button"
            onClick={() => setTheme((t) => (t === "light" ? "dark" : "light"))}
            aria-label={theme === "light" ? "Aktifkan mode gelap" : "Aktifkan mode terang"}
            className="flex h-12 w-12 items-center justify-center rounded-xl border border-border-subtle bg-bg-surface"
          >
            {theme === "light" ? (
              <Moon className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            ) : (
              <Sun className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            )}
          </button>
        </div>
      </header>

      <main className="mx-auto w-full max-w-[480px] pb-20">
        {activeTab === "pos" && <PosPage />}
        {activeTab === "products" && <ProductsPage />}
        {activeTab === "purchases" && <PurchasesPage />}
        {activeTab === "reports" && <ReportsPage />}
        {activeTab === "settings" && (
          <SettingsPage session={session} onSessionChange={setSession} />
        )}
      </main>

      <BottomNav activeTab={activeTab} onTabChange={setActiveTab} />
    </div>
  );
}
