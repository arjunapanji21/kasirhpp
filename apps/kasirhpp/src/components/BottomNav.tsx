import { BarChart3, Layers, Receipt, Settings, ShoppingBag } from "lucide-react";
import type { TabId } from "../App";

const TABS: Array<{ id: TabId; label: string; icon: typeof ShoppingBag }> = [
  { id: "pos", label: "POS", icon: ShoppingBag },
  { id: "products", label: "Produk & HPP", icon: Layers },
  { id: "purchases", label: "Belanja & Biaya", icon: Receipt },
  { id: "reports", label: "Laporan", icon: BarChart3 },
  { id: "settings", label: "Pengaturan", icon: Settings },
];

interface BottomNavProps {
  activeTab: TabId;
  onTabChange: (tab: TabId) => void;
}

export default function BottomNav({ activeTab, onTabChange }: BottomNavProps) {
  return (
    <nav
      className="fixed bottom-0 left-1/2 z-40 flex h-16 w-full max-w-[480px] -translate-x-1/2 border-t border-border-subtle bg-bg-surface"
      aria-label="Navigasi utama"
    >
      {TABS.map(({ id, label, icon: Icon }) => {
        const active = id === activeTab;
        return (
          <button
            key={id}
            type="button"
            onClick={() => onTabChange(id)}
            aria-current={active ? "page" : undefined}
            className={`flex min-h-12 flex-1 flex-col items-center justify-center gap-0.5 text-[11px] font-semibold ${
              active ? "text-brand-primary" : "text-text-secondary"
            }`}
          >
            <Icon className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            <span className="leading-none">{label}</span>
          </button>
        );
      })}
    </nav>
  );
}
