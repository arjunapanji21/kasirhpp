// Shared bottom sheet (M9, Task A + Task C): one Vaul-style bottom
// sheet for every form and detail view in the app, so the cart, the
// payment sheet, and every create/edit form open the same way —
// sliding up from the bottom with the backdrop fading in (see
// index.css: .animate-sheet-in / .animate-backdrop-in). Before M9 each
// page had its own inline Sheet (PosPage) or no sheet at all (inline
// full-page forms in Products/Purchases/Settings); the shared component
// is the single place the entrance animation lives, so it cannot drift
// per page. DESIGN.md §4.2: bottom sheet, max-height 85vh, drag handle,
// radius 16px top, safe-area-aware bottom padding.
import type { ReactNode } from "react";
import { X } from "lucide-react";

export default function Sheet({
  title,
  onClose,
  children,
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
}) {
  return (
    <div
      className="animate-backdrop-in fixed inset-0 z-50 flex items-end justify-center bg-black/50"
      onClick={onClose}
      role="presentation"
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className="animate-sheet-in max-h-[85vh] w-full max-w-[480px] overflow-y-auto rounded-t-2xl bg-bg-surface p-4 pb-6 safe-area-bottom"
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="mx-auto mb-3 h-1 w-10 rounded-full bg-border-subtle"
          aria-hidden="true"
        />
        <div className="flex items-center justify-between">
          <h2 className="text-base font-semibold text-text-primary">{title}</h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Tutup"
            className="flex h-8 w-8 items-center justify-center rounded-full text-text-secondary hover:bg-bg-subtle"
          >
            <X size={18} />
          </button>
        </div>
        <div className="mt-4">{children}</div>
      </div>
    </div>
  );
}
