import { useQuery } from "@tanstack/react-query";
import { Settings } from "lucide-react";
import { licenseGetStatus } from "../lib/ipc";

// Settings in M1 shows only what is real: the license tier from the Rust
// side. Printer pairing, backup, and staff management land in M4/M6.
export default function SettingsPage() {
  const { data: license, isPending } = useQuery({
    queryKey: ["license-status"],
    queryFn: licenseGetStatus,
  });

  return (
    <div className="flex flex-col gap-4 px-4 pt-6">
      <div>
        <h1 className="text-xl font-bold leading-7">Pengaturan</h1>
        <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
          Profil toko, printer, backup, dan lisensi.
        </p>
      </div>

      <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-subtle">
            <Settings className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
          </span>
          <div>
            <p className="text-sm font-semibold leading-5">Lisensi</p>
            <p className="text-xs leading-4 text-text-secondary">
              {isPending
                ? "Memuat status lisensi…"
                : `Paket ${license?.tier ?? "FREE"} — maks. ${license?.maxStaffAccounts ?? 1} akun pengguna.`}
            </p>
          </div>
        </div>
      </section>

      <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <p className="text-sm font-semibold leading-5">Belum tersedia di M1</p>
        <p className="mt-1 text-xs leading-4 text-text-secondary">
          Printer thermal hadir di M4. Backup &amp; restore dan aktivasi lisensi
          Pro hadir di M6.
        </p>
      </section>
    </div>
  );
}
