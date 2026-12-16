// App shell (M7). Phases: loading -> needs-onboarding -> login -> main.
// The login gate is new in M7: after onboarding, every launch asks who
// is using the device (Owner or an active Cashier) and checks the PIN
// before any tab is shown. The session lives only in memory — closing
// the app means logging in again. Owner gets 5 tabs (Dashboard first,
// POS raised in the center, Laporan inside Pengaturan); Cashier gets POS
// + Shift & Printer (DESIGN.md §4.5). The header reserves the real top
// safe-area inset so it never sits under the phone status bar (M7 fix 1).
import { useEffect, useState } from "react";
import { Moon, Sun } from "lucide-react";
import BottomNav from "./components/BottomNav";
import DashboardPage from "./pages/DashboardPage";
import LoginPage from "./pages/LoginPage";
import Onboarding from "./pages/Onboarding";
import PosPage from "./pages/PosPage";
import ProductsPage from "./pages/ProductsPage";
import PurchasesPage from "./pages/PurchasesPage";
import SettingsPage, { type MenuId } from "./pages/SettingsPage";
import ShiftPage from "./pages/ShiftPage";
import { onboardingGetStatus } from "./lib/ipc";
import type { SessionContext } from "../../../packages/shared/src/index";

export type TabId =
  | "dashboard"
  | "products"
  | "pos"
  | "purchases"
  | "settings"
  | "shift";

type Theme = "light" | "dark";
type AppPhase = "loading" | "needs-onboarding" | "login" | "ready" | "error";

const TAB_TITLES: Record<TabId, string> = {
  dashboard: "Dashboard",
  products: "Produk & HPP",
  pos: "Kasir (POS)",
  purchases: "Belanja & Biaya",
  settings: "Pengaturan",
  shift: "Shift & Printer",
};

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
  const [loginAt, setLoginAt] = useState<Date | null>(null);
  const [activeTab, setActiveTab] = useState<TabId>("dashboard");
  // Which Settings menu detail is open (M8); null shows the menu list.
  // Owned here so the Dashboard can deep-link to Pengaturan > Laporan.
  const [settingsMenu, setSettingsMenu] = useState<MenuId | null>(null);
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
        setPhase(status.onboardingCompleted ? "login" : "needs-onboarding");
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

  // After onboarding the wizard only hands back the session — the store
  // name comes from a fresh status read, not from the owner's name (the
  // M6 shell showed the owner name as the store name in the header).
  function handleOnboardingDone(newSession: SessionContext): void {
    setSession(newSession);
    setLoginAt(new Date());
    setActiveTab(newSession.role === "OWNER" ? "dashboard" : "pos");
    onboardingGetStatus()
      .then((status) => setStoreName(status.storeName))
      .catch(() => undefined);
    setPhase("ready");
  }

  function handleLoggedIn(newSession: SessionContext): void {
    setSession(newSession);
    setLoginAt(new Date());
    setActiveTab(newSession.role === "OWNER" ? "dashboard" : "pos");
    setPhase("ready");
  }

  function handleLogout(): void {
    setSession(null);
    setLoginAt(null);
    setPhase("login");
  }

  function handleSessionChange(next: SessionContext | null): void {
    setSession(next);
    if (next === null) {
      setLoginAt(null);
      setPhase("login");
    }
  }

  // Tab switches from the bottom nav always reset the Settings menu to
  // its list; deep links set the menu explicitly instead.
  function handleTabChange(tab: TabId): void {
    setActiveTab(tab);
    if (tab === "settings") setSettingsMenu(null);
  }

  // Dashboard "Lihat Laporan" (M8): Laporan is no longer a tab, it
  // lives in Pengaturan — open Pengaturan straight into its detail view.
  function handleOpenReports(): void {
    setActiveTab("settings");
    setSettingsMenu("laporan");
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

  if (phase === "login") {
    return (
      <LoginPage
        storeName={storeName}
        onLoggedIn={handleLoggedIn}
        onNeedsOnboarding={() => setPhase("needs-onboarding")}
      />
    );
  }

  const isOwner = session?.role === "OWNER";
  const roleLabel = isOwner ? "Pemilik" : "Kasir";

  return (
    <div className="min-h-full bg-bg-primary">
      <header className="safe-area-top sticky top-0 z-30 border-b border-border-subtle bg-bg-surface">
        <div className="mx-auto flex h-14 w-full max-w-[480px] items-center justify-between px-4">
          <div className="min-w-0">
            <p className="truncate text-[15px] font-bold leading-5">
              {storeName ?? "KasirHPP"}
            </p>
            <p className="truncate text-xs leading-4 text-text-secondary">
              {session !== null ? `${session.fullName} · ${roleLabel}` : roleLabel} ·{" "}
              {TAB_TITLES[activeTab]}
            </p>
          </div>
          <button
            type="button"
            onClick={() => setTheme((t) => (t === "light" ? "dark" : "light"))}
            aria-label={theme === "light" ? "Aktifkan mode gelap" : "Aktifkan mode terang"}
            className="flex h-12 w-12 shrink-0 items-center justify-center rounded-xl border border-border-subtle bg-bg-surface"
          >
            {theme === "light" ? (
              <Moon className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            ) : (
              <Sun className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            )}
          </button>
        </div>
      </header>

      <main className="mx-auto w-full max-w-[480px] pb-24">
        {isOwner ? (
          <>
            {activeTab === "dashboard" && (
              <DashboardPage onNavigate={handleTabChange} onOpenReports={handleOpenReports} />
            )}
            {activeTab === "products" && <ProductsPage />}
            {activeTab === "pos" && <PosPage showManageHint isOwner />}
            {activeTab === "purchases" && <PurchasesPage />}
            {activeTab === "settings" && (
              <SettingsPage
                session={session}
                onSessionChange={handleSessionChange}
                activeMenu={settingsMenu}
                onMenuChange={setSettingsMenu}
              />
            )}
          </>
        ) : (
          <>
            {activeTab === "pos" && <PosPage />}
            {activeTab === "shift" && session && (
              <ShiftPage session={session} loginAt={loginAt} onLogout={handleLogout} />
            )}
          </>
        )}
      </main>

      <BottomNav
        activeTab={activeTab}
        onTabChange={handleTabChange}
        role={isOwner ? "OWNER" : "CASHIER"}
      />
    </div>
  );
}
