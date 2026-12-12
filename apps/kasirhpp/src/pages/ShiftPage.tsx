// Shift & Printer (DESIGN.md §4.5, tab Kasir): the cashier's second tab.
// It shows who is logged in and since when (the login time is kept in
// the App state — the backend has no shift clock, so nothing is
// invented), the honest printer status, and the lock/switch-user action.
// Sales totals for the shift live on the Dashboard (Owner) and in
// Laporan; this page does not invent a shift summary.
import { Clock, LogOut, Printer } from "lucide-react";
import type { SessionContext } from "../../../../packages/shared/src/index";

interface ShiftPageProps {
  session: SessionContext;
  loginAt: Date | null;
  onLogout: () => void;
}

function formatTime(date: Date): string {
  return date.toLocaleTimeString("id-ID", { hour: "2-digit", minute: "2-digit" });
}

export default function ShiftPage({ session, loginAt, onLogout }: ShiftPageProps) {
  return (
    <div className="flex flex-col gap-4 px-4 pt-6">
      <div>
        <h1 className="text-xl font-bold leading-7">Shift &amp; Printer</h1>
        <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
          Shift kasir yang sedang berjalan dan status printer.
        </p>
      </div>

      <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-subtle">
            <Clock className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
          </span>
          <div>
            <p className="text-sm font-semibold leading-5">Shift berjalan</p>
            <p className="text-xs leading-4 text-text-secondary">
              {session.fullName} (Kasir)
              {loginAt ? (
                <> · masuk pukul <span className="numeric">{formatTime(loginAt)}</span></>
              ) : (
                ""
              )}
            </p>
          </div>
        </div>
        <p className="mt-3 text-sm font-medium leading-5 text-text-secondary">
          Penjualan shift ini tercatat di POS dan dapat dilihat Kasir di
          Riwayat. Rekap shift lengkap ada di Laporan (Pemilik).
        </p>
        <button
          type="button"
          onClick={onLogout}
          className="mt-4 flex min-h-12 w-full items-center justify-center gap-2 rounded-xl border border-border-subtle bg-bg-surface text-sm font-semibold text-text-primary"
        >
          <LogOut className="h-5 w-5" strokeWidth={1.75} aria-hidden />
          Kunci &amp; Ganti Pengguna
        </button>
      </section>

      <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-subtle">
            <Printer className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
          </span>
          <div>
            <p className="text-sm font-semibold leading-5">Printer thermal</p>
            <p className="text-xs leading-4 text-text-secondary">
              Cetak dan bagikan struk tersedia dari tab POS setelah transaksi
              berhasil, atau dari detail transaksi di Riwayat. Pengaturan
              pasangan Bluetooth belum tersedia di build ini — bila belum
              ada printer terpasang, tombol Cetak akan memberi tahu dan
              Bagikan bisa dipakai sebagai gantinya.
            </p>
          </div>
        </div>
      </section>
    </div>
  );
}
