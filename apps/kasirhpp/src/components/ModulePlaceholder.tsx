import type { LucideIcon } from "lucide-react";

// Honest placeholder for a module whose milestone has not shipped yet.
// It names the milestone and says what is missing instead of showing
// invented products, numbers, or fake loading states.
interface ModulePlaceholderProps {
  icon: LucideIcon;
  title: string;
  description: string;
  milestone: string;
}

export default function ModulePlaceholder({
  icon: Icon,
  title,
  description,
  milestone,
}: ModulePlaceholderProps) {
  return (
    <div className="flex flex-col gap-4 px-4 pt-6">
      <div>
        <h1 className="text-xl font-bold leading-7">{title}</h1>
        <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
          {description}
        </p>
      </div>
      <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-subtle">
            <Icon className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
          </span>
          <div>
            <p className="text-sm font-semibold leading-5">Belum tersedia di M1</p>
            <p className="text-xs leading-4 text-text-secondary">
              Modul ini hadir di {milestone}.
            </p>
          </div>
        </div>
        <span className="mt-4 inline-block rounded-full bg-bg-subtle px-2.5 py-1 text-[11px] font-semibold uppercase leading-3.5 tracking-wide text-text-secondary">
          {milestone}
        </span>
      </div>
    </div>
  );
}
