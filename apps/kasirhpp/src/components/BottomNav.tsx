// Bottom navigation (M8). Owner gets 5 slots: Dashboard first, POS
// raised in the center as the primary action, then Produk, Belanja,
// Pengaturan (M7 had 6 slots with Laporan as a tab; M8 moves Laporan
// into Pengaturan > Laporan, Owner-only). Cashier gets 2 slots: POS +
// Shift & Printer (DESIGN.md §4.5). Labels are short on purpose — at
// 360px wide each owner slot is only 72px, so "Dashboard" would
// truncate; "Dasbor" and "Pengaturan" at 10px fit without cutting off
// (verified against the M6 screenshot where "Penga..." was cut). The
// nav also reserves the bottom safe-area inset so the home indicator
// never covers it.
import {
  Clock,
  Layers,
  LayoutDashboard,
  Receipt,
  Settings,
  ShoppingBag,
} from "lucide-react";
import type { TabId } from "../App";

type Role = "OWNER" | "CASHIER";

interface NavTab {
  id: TabId;
  label: string;
  icon: typeof ShoppingBag;
}

const OWNER_TABS: NavTab[] = [
  { id: "dashboard", label: "Dasbor", icon: LayoutDashboard },
  { id: "products", label: "Produk", icon: Layers },
  { id: "pos", label: "POS", icon: ShoppingBag },
  { id: "purchases", label: "Belanja", icon: Receipt },
  { id: "settings", label: "Pengaturan", icon: Settings },
];

const CASHIER_TABS: NavTab[] = [
  { id: "pos", label: "POS", icon: ShoppingBag },
  { id: "shift", label: "Shift & Printer", icon: Clock },
];

interface BottomNavProps {
  activeTab: TabId;
  onTabChange: (tab: TabId) => void;
  role: Role;
}

function PlainTab({
  tab,
  active,
  onTabChange,
}: {
  tab: NavTab;
  active: boolean;
  onTabChange: (tab: TabId) => void;
}) {
  const Icon = tab.icon;
  return (
    <button
      type="button"
      onClick={() => onTabChange(tab.id)}
      aria-current={active ? "page" : undefined}
      className={`flex min-h-12 min-w-0 flex-1 flex-col items-center justify-center gap-0.5 px-0.5 text-[10px] font-semibold leading-none ${
        active ? "text-brand-primary" : "text-text-secondary"
      }`}
    >
      <Icon className="h-5 w-5 shrink-0" strokeWidth={1.75} aria-hidden />
      <span className="whitespace-nowrap">{tab.label}</span>
    </button>
  );
}

// The POS slot is a raised circular button (FAB style) so the primary
// action stands out from the other tabs. The circle is absolutely
// positioned 24px above the nav bar; the label stays in the bar, roughly
// level with the other labels. The circle is always the brand color;
// the label underneath follows the active state.
function PosFab({
  active,
  onTabChange,
}: {
  active: boolean;
  onTabChange: (tab: TabId) => void;
}) {
  return (
    <button
      type="button"
      onClick={() => onTabChange("pos")}
      aria-current={active ? "page" : undefined}
      aria-label="POS"
      className="relative flex min-h-12 min-w-0 flex-1 flex-col items-center justify-end pb-3"
    >
      <span
        className={`absolute -top-6 left-1/2 flex h-14 w-14 -translate-x-1/2 items-center justify-center rounded-full border-4 border-bg-primary bg-brand-primary text-brand-on-primary shadow-lg ${
          active ? "ring-2 ring-brand-primary/40" : ""
        }`}
      >
        <ShoppingBag className="h-6 w-6" strokeWidth={1.75} aria-hidden />
      </span>
      <span
        className={`text-[10px] font-semibold leading-none ${
          active ? "text-brand-primary" : "text-text-secondary"
        }`}
      >
        POS
      </span>
    </button>
  );
}

export default function BottomNav({ activeTab, onTabChange, role }: BottomNavProps) {
  if (role === "CASHIER") {
    return (
      <nav
        className="safe-area-bottom fixed bottom-0 left-1/2 z-40 flex h-16 w-full max-w-[480px] -translate-x-1/2 border-t border-border-subtle bg-bg-surface"
        aria-label="Navigasi utama"
      >
        {CASHIER_TABS.map((tab) => (
          <PlainTab
            key={tab.id}
            tab={tab}
            active={activeTab === tab.id}
            onTabChange={onTabChange}
          />
        ))}
      </nav>
    );
  }

  return (
    <nav
      className="safe-area-bottom fixed bottom-0 left-1/2 z-40 flex h-16 w-full max-w-[480px] -translate-x-1/2 border-t border-border-subtle bg-bg-surface"
      aria-label="Navigasi utama"
    >
      {OWNER_TABS.map((tab) =>
        tab.id === "pos" ? (
          <PosFab
            key={tab.id}
            active={activeTab === "pos"}
            onTabChange={onTabChange}
          />
        ) : (
          <PlainTab
            key={tab.id}
            tab={tab}
            active={activeTab === tab.id}
            onTabChange={onTabChange}
          />
        ),
      )}
    </nav>
  );
}
