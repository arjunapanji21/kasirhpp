import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  DatabaseBackup,
  KeyRound,
  LogOut,
  Settings,
  ShieldCheck,
  Users,
} from "lucide-react";
import {
  authLoginPin,
  authLogout,
  backupExportArchive,
  backupGetStatus,
  backupInspectArchive,
  backupRestoreArchive,
  licenseActivateKey,
  licenseGetStatus,
  staffChangeCashierPin,
  staffCreateCashier,
  staffListCashiers,
  staffListStaff,
  staffSetCashierActive,
} from "../lib/ipc";
import type {
  BackupManifestInfo,
  SessionContext,
} from "../../../../packages/shared/src/index";

// Settings (M6): license, staff, backup & restore, and session are all
// real now. Nothing here is a placeholder. Cashier PINs are 6 digits;
// a wrong PIN 5 times in a row locks the keypad for 30 seconds
// (DESIGN.md §5.1). Backup files are written to a plain folder path
// the Owner types in — there is no system file picker in this build.

function errorMessage(e: unknown): string {
  if (
    e &&
    typeof e === "object" &&
    "message" in e &&
    typeof (e as { message: unknown }).message === "string"
  ) {
    return (e as { message: string }).message;
  }
  if (e instanceof Error) return e.message;
  return "Terjadi kesalahan. Coba lagi.";
}

function formatDateTime(iso: string | null): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString("id-ID", {
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function totalRows(counts: Record<string, number>): number {
  return Object.values(counts).reduce((sum, n) => sum + n, 0);
}

const inputClass =
  "h-12 w-full rounded-xl border border-border-subtle bg-bg-surface px-3 text-sm leading-5 text-text-primary outline-none placeholder:text-text-secondary focus:border-brand-primary";
const buttonClass =
  "flex h-12 items-center justify-center rounded-xl bg-brand-primary px-4 text-sm font-semibold leading-5 text-brand-on-primary disabled:opacity-50";
const secondaryButtonClass =
  "flex h-12 items-center justify-center rounded-xl border border-border-subtle bg-bg-surface px-4 text-sm font-semibold leading-5 text-text-primary disabled:opacity-50";

interface SettingsPageProps {
  session: SessionContext | null;
  onSessionChange: (session: SessionContext | null) => void;
}

export default function SettingsPage({ session, onSessionChange }: SettingsPageProps) {
  const queryClient = useQueryClient();

  const { data: license, isPending: licensePending } = useQuery({
    queryKey: ["license-status"],
    queryFn: licenseGetStatus,
  });
  const { data: backupStatus, isPending: backupPending } = useQuery({
    queryKey: ["backup-status"],
    queryFn: backupGetStatus,
  });
  const { data: cashiers } = useQuery({
    queryKey: ["staff-cashiers"],
    queryFn: staffListCashiers,
    enabled: license?.tier === "PRO",
  });
  // The user list for the login form. Listing staff is Owner-only, but
  // the RBAC guard allows it while no session exists (M1 single-owner
  // flow), which is exactly when the form is shown.
  const { data: staffList } = useQuery({
    queryKey: ["staff-list"],
    queryFn: staffListStaff,
    enabled: session === null || session.role === "OWNER",
  });

  // License activation
  const [licenseKey, setLicenseKey] = useState("");
  const [licenseBusy, setLicenseBusy] = useState(false);
  const [licenseError, setLicenseError] = useState<string | null>(null);
  const [licenseDone, setLicenseDone] = useState<string | null>(null);

  // Login / logout
  const [loginUserId, setLoginUserId] = useState("");
  const [loginPin, setLoginPin] = useState("");
  const [loginBusy, setLoginBusy] = useState(false);
  const [loginError, setLoginError] = useState<string | null>(null);

  // Staff
  const [newCashierName, setNewCashierName] = useState("");
  const [newCashierPin, setNewCashierPin] = useState("");
  const [staffBusy, setStaffBusy] = useState(false);
  const [staffError, setStaffError] = useState<string | null>(null);
  const [resetPinFor, setResetPinFor] = useState<string | null>(null);
  const [resetPin, setResetPin] = useState("");
  const [resetPinBusy, setResetPinBusy] = useState(false);

  // Backup export
  const [exportDir, setExportDir] = useState("");
  const [exportPassword, setExportPassword] = useState("");
  const [exportPortable, setExportPortable] = useState(false);
  const [exportBusy, setExportBusy] = useState(false);
  const [exportError, setExportError] = useState<string | null>(null);
  const [exportDone, setExportDone] = useState<string | null>(null);

  // Backup restore
  const [restoreSource, setRestoreSource] = useState("");
  const [restorePassword, setRestorePassword] = useState("");
  const [inspected, setInspected] = useState<BackupManifestInfo | null>(null);
  const [inspectBusy, setInspectBusy] = useState(false);
  const [restoreBusy, setRestoreBusy] = useState(false);
  const [restoreError, setRestoreError] = useState<string | null>(null);
  const [restoreDone, setRestoreDone] = useState<string | null>(null);
  const [restoreArmed, setRestoreArmed] = useState(false);

  const isPro = license?.tier === "PRO";
  const cashierCount = cashiers?.length ?? 0;
  const atCashierCap = isPro && cashierCount >= (license?.maxStaffAccounts ?? 10);

  async function handleActivateLicense() {
    setLicenseError(null);
    setLicenseDone(null);
    if (!licenseKey.trim()) {
      setLicenseError("Masukkan kunci lisensi Pro.");
      return;
    }
    setLicenseBusy(true);
    try {
      const status = await licenseActivateKey(licenseKey.trim());
      await queryClient.invalidateQueries({ queryKey: ["license-status"] });
      await queryClient.invalidateQueries({ queryKey: ["staff-cashiers"] });
      setLicenseDone(
        `Lisensi Pro aktif untuk ${status.holderName ?? "pemilik lisensi"} (${status.licenseId ?? ""}).`,
      );
      setLicenseKey("");
    } catch (e) {
      setLicenseError(errorMessage(e));
    } finally {
      setLicenseBusy(false);
    }
  }

  async function handleLogin() {
    setLoginError(null);
    if (!loginUserId) {
      setLoginError("Pilih pengguna terlebih dahulu.");
      return;
    }
    if (!/^\d{6}$/.test(loginPin)) {
      setLoginError("PIN harus 6 digit angka.");
      return;
    }
    setLoginBusy(true);
    try {
      const ctx = await authLoginPin(loginUserId, loginPin);
      setLoginPin("");
      onSessionChange(ctx);
    } catch (e) {
      setLoginError(errorMessage(e));
    } finally {
      setLoginBusy(false);
    }
  }

  async function handleLogout() {
    try {
      await authLogout();
    } catch {
      // Logout clears the in-memory session locally even if the call fails.
    }
    onSessionChange(null);
  }

  async function handleCreateCashier() {
    setStaffError(null);
    if (!newCashierName.trim()) {
      setStaffError("Nama kasir wajib diisi.");
      return;
    }
    if (!/^\d{6}$/.test(newCashierPin)) {
      setStaffError("PIN kasir harus 6 digit angka.");
      return;
    }
    setStaffBusy(true);
    try {
      await staffCreateCashier({ fullName: newCashierName.trim(), pin: newCashierPin });
      setNewCashierName("");
      setNewCashierPin("");
      await queryClient.invalidateQueries({ queryKey: ["staff-cashiers"] });
      await queryClient.invalidateQueries({ queryKey: ["staff-list"] });
    } catch (e) {
      setStaffError(errorMessage(e));
    } finally {
      setStaffBusy(false);
    }
  }

  async function handleToggleCashier(userId: string, isActive: boolean) {
    setStaffError(null);
    setStaffBusy(true);
    try {
      await staffSetCashierActive({ userId, isActive });
      await queryClient.invalidateQueries({ queryKey: ["staff-cashiers"] });
      await queryClient.invalidateQueries({ queryKey: ["staff-list"] });
    } catch (e) {
      setStaffError(errorMessage(e));
    } finally {
      setStaffBusy(false);
    }
  }

  async function handleResetPin(userId: string) {
    setStaffError(null);
    if (!/^\d{6}$/.test(resetPin)) {
      setStaffError("PIN baru harus 6 digit angka.");
      return;
    }
    setResetPinBusy(true);
    try {
      await staffChangeCashierPin({ userId, newPin: resetPin });
      setResetPin("");
      setResetPinFor(null);
    } catch (e) {
      setStaffError(errorMessage(e));
    } finally {
      setResetPinBusy(false);
    }
  }

  async function handleExport() {
    setExportError(null);
    setExportDone(null);
    if (!exportDir.trim()) {
      setExportError("Isi folder tujuan untuk file backup.");
      return;
    }
    if (!exportPortable && !exportPassword) {
      setExportError("Masukkan kata sandi backup, atau centang ekspor portabel.");
      return;
    }
    setExportBusy(true);
    try {
      const result = await backupExportArchive({
        destinationUri: exportDir.trim(),
        customPassword: exportPortable ? null : exportPassword,
        isPortable: exportPortable,
      });
      setExportDone(
        `Backup tersimpan: ${result.fileName} (${totalRows(result.recordCounts)} baris data, SHA-256 ${result.sha256.slice(0, 12)}…).`,
      );
      setExportPassword("");
      await queryClient.invalidateQueries({ queryKey: ["backup-status"] });
    } catch (e) {
      setExportError(errorMessage(e));
    } finally {
      setExportBusy(false);
    }
  }

  async function handleInspect() {
    setRestoreError(null);
    setRestoreDone(null);
    setInspected(null);
    setRestoreArmed(false);
    if (!restoreSource.trim()) {
      setRestoreError("Isi lokasi file backup (.khpp.bak).");
      return;
    }
    setInspectBusy(true);
    try {
      const manifest = await backupInspectArchive({
        sourceUri: restoreSource.trim(),
        customPassword: restorePassword || null,
      });
      setInspected(manifest);
    } catch (e) {
      setRestoreError(errorMessage(e));
    } finally {
      setInspectBusy(false);
    }
  }

  async function handleRestore() {
    if (!inspected) return;
    if (!restoreArmed) {
      setRestoreArmed(true);
      return;
    }
    setRestoreError(null);
    setRestoreDone(null);
    setRestoreBusy(true);
    try {
      const result = await backupRestoreArchive({
        sourceUri: restoreSource.trim(),
        customPassword: restorePassword || null,
      });
      setRestoreDone(
        `Backup ${result.storeName} dipulihkan (${totalRows(result.recordCounts)} baris data). ` +
          `Salinan database sebelumnya tersimpan sebagai ${result.rollbackFile ?? "kasirhpp_pre_restore.db"}. ` +
          `Mulai ulang aplikasi untuk memuat nama toko yang dipulihkan.`,
      );
      setInspected(null);
      setRestoreArmed(false);
      setRestorePassword("");
      onSessionChange(null);
      await queryClient.invalidateQueries();
    } catch (e) {
      setRestoreError(errorMessage(e));
      setRestoreArmed(false);
    } finally {
      setRestoreBusy(false);
    }
  }

  const activeStaff = (staffList ?? []).filter((user) => user.isActive);

  return (
    <div className="flex flex-col gap-4 px-4 pt-6 pb-8">
      <div>
        <h1 className="text-xl font-bold leading-7">Pengaturan</h1>
        <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
          Profil toko, printer, backup, dan lisensi.
        </p>
      </div>

      {/* Sesi */}
      <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-subtle">
            <ShieldCheck className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
          </span>
          <div>
            <p className="text-sm font-semibold leading-5">Sesi</p>
            <p className="text-xs leading-4 text-text-secondary">
              {session
                ? `Masuk sebagai ${session.fullName} (${session.role === "OWNER" ? "Pemilik" : "Kasir"}, ${session.tier}).`
                : "Belum ada sesi. Masuk dengan PIN untuk mengganti pengguna."}
            </p>
          </div>
        </div>

        {session ? (
          <button type="button" className={`${secondaryButtonClass} mt-4 w-full`} onClick={handleLogout}>
            <LogOut className="mr-2 h-4 w-4" strokeWidth={1.75} aria-hidden />
            Keluar
          </button>
        ) : (
          <div className="mt-4 flex flex-col gap-3">
            <select
              className={inputClass}
              value={loginUserId}
              onChange={(e) => setLoginUserId(e.target.value)}
              aria-label="Pengguna"
            >
              <option value="">Pilih pengguna</option>
              {activeStaff.map((user) => (
                <option key={user.id} value={user.id}>
                  {user.fullName} ({user.role === "OWNER" ? "Pemilik" : "Kasir"})
                </option>
              ))}
            </select>
            <input
              className={inputClass}
              type="password"
              inputMode="numeric"
              maxLength={6}
              autoComplete="off"
              placeholder="PIN 6 digit"
              value={loginPin}
              onChange={(e) => setLoginPin(e.target.value.replace(/\D/g, "").slice(0, 6))}
              aria-label="PIN"
            />
            <p className="text-xs leading-4 text-text-secondary">
              PIN salah 5 kali berturut-turut mengunci keypad selama 30 detik.
            </p>
            {loginError && (
              <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
                {loginError}
              </p>
            )}
            <button type="button" className={buttonClass} onClick={handleLogin} disabled={loginBusy}>
              {loginBusy ? "Memeriksa PIN…" : "Masuk"}
            </button>
          </div>
        )}
      </section>

      {/* Lisensi */}
      <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-subtle">
            <KeyRound className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
          </span>
          <div>
            <p className="text-sm font-semibold leading-5">Lisensi</p>
            <p className="text-xs leading-4 text-text-secondary">
              {licensePending
                ? "Memuat status lisensi…"
                : `Paket ${license?.tier ?? "FREE"} — maks. ${license?.maxStaffAccounts ?? 1} akun pengguna.`}
            </p>
          </div>
        </div>

        {isPro && license && (
          <dl className="mt-4 flex flex-col gap-1 text-sm leading-5">
            <div className="flex justify-between gap-3">
              <dt className="text-text-secondary">ID lisensi</dt>
              <dd className="font-mono text-xs">{license.licenseId ?? "—"}</dd>
            </div>
            <div className="flex justify-between gap-3">
              <dt className="text-text-secondary">Pemegang</dt>
              <dd className="font-medium">{license.holderName ?? "—"}</dd>
            </div>
            <div className="flex justify-between gap-3">
              <dt className="text-text-secondary">Diaktifkan</dt>
              <dd className="font-medium">{formatDateTime(license.activatedAt)}</dd>
            </div>
          </dl>
        )}

        {!isPro && (
          <div className="mt-4 flex flex-col gap-3">
            <p className="text-xs leading-4 text-text-secondary">
              Pro membuka hingga 10 akun kasir. Aktivasi offline — kunci
              diverifikasi di perangkat, tanpa internet.
            </p>
            <input
              className={`${inputClass} font-mono text-xs`}
              type="text"
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              placeholder="KHPP-PRO-…"
              value={licenseKey}
              onChange={(e) => setLicenseKey(e.target.value)}
              aria-label="Kunci lisensi Pro"
            />
            {licenseError && (
              <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
                {licenseError}
              </p>
            )}
            {licenseDone && (
              <p role="status" className="text-sm font-medium leading-5 text-status-profit">
                {licenseDone}
              </p>
            )}
            <button type="button" className={buttonClass} onClick={handleActivateLicense} disabled={licenseBusy}>
              {licenseBusy ? "Memverifikasi…" : "Aktifkan Lisensi Pro"}
            </button>
          </div>
        )}
      </section>

      {/* Staf / kasir */}
      <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-subtle">
            <Users className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
          </span>
          <div>
            <p className="text-sm font-semibold leading-5">Kasir</p>
            <p className="text-xs leading-4 text-text-secondary">
              {isPro
                ? `${cashierCount} dari ${license?.maxStaffAccounts ?? 10} akun kasir dipakai.`
                : "Menambah kasir membutuhkan lisensi Pro."}
            </p>
          </div>
        </div>

        {isPro ? (
          <div className="mt-4 flex flex-col gap-3">
            {(cashiers ?? []).length === 0 ? (
              <p className="text-xs leading-4 text-text-secondary">
                Belum ada akun kasir. Tambahkan kasir pertama di bawah.
              </p>
            ) : (
              <ul className="flex flex-col divide-y divide-border-subtle">
                {(cashiers ?? []).map((cashier) => (
                  <li key={cashier.id} className="flex flex-col gap-2 py-3 first:pt-0 last:pb-0">
                    <div className="flex items-center justify-between gap-3">
                      <div>
                        <p className="text-sm font-semibold leading-5">{cashier.fullName}</p>
                        <p className="text-xs leading-4 text-text-secondary">
                          {cashier.isActive ? "Aktif" : "Nonaktif"} · dibuat {formatDateTime(cashier.createdAt)}
                        </p>
                      </div>
                      <button
                        type="button"
                        className="h-10 shrink-0 rounded-lg border border-border-subtle px-3 text-xs font-semibold leading-4 disabled:opacity-50"
                        onClick={() => handleToggleCashier(cashier.id, !cashier.isActive)}
                        disabled={staffBusy}
                      >
                        {cashier.isActive ? "Nonaktifkan" : "Aktifkan"}
                      </button>
                    </div>
                    {resetPinFor === cashier.id ? (
                      <div className="flex gap-2">
                        <input
                          className={`${inputClass} h-10`}
                          type="password"
                          inputMode="numeric"
                          maxLength={6}
                          autoComplete="off"
                          placeholder="PIN baru 6 digit"
                          value={resetPin}
                          onChange={(e) => setResetPin(e.target.value.replace(/\D/g, "").slice(0, 6))}
                          aria-label="PIN baru"
                        />
                        <button
                          type="button"
                          className="h-10 shrink-0 rounded-lg bg-brand-primary px-3 text-xs font-semibold leading-4 text-brand-on-primary disabled:opacity-50"
                          onClick={() => handleResetPin(cashier.id)}
                          disabled={resetPinBusy}
                        >
                          Simpan
                        </button>
                        <button
                          type="button"
                          className="h-10 shrink-0 rounded-lg border border-border-subtle px-3 text-xs font-semibold leading-4"
                          onClick={() => {
                            setResetPinFor(null);
                            setResetPin("");
                          }}
                        >
                          Batal
                        </button>
                      </div>
                    ) : (
                      <button
                        type="button"
                        className="self-start text-xs font-semibold leading-4 text-brand-primary"
                        onClick={() => setResetPinFor(cashier.id)}
                      >
                        Reset PIN
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            )}

            {staffError && (
              <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
                {staffError}
              </p>
            )}

            {atCashierCap ? (
              <p className="text-xs leading-4 text-status-warning">
                Batas {license?.maxStaffAccounts ?? 10} akun kasir tercapai. Nonaktifkan akun yang
                tidak dipakai sebelum menambah yang baru.
              </p>
            ) : (
              <div className="flex flex-col gap-3 border-t border-border-subtle pt-3">
                <input
                  className={inputClass}
                  type="text"
                  placeholder="Nama kasir"
                  value={newCashierName}
                  onChange={(e) => setNewCashierName(e.target.value)}
                  aria-label="Nama kasir"
                />
                <input
                  className={inputClass}
                  type="password"
                  inputMode="numeric"
                  maxLength={6}
                  autoComplete="off"
                  placeholder="PIN kasir 6 digit"
                  value={newCashierPin}
                  onChange={(e) => setNewCashierPin(e.target.value.replace(/\D/g, "").slice(0, 6))}
                  aria-label="PIN kasir"
                />
                <button type="button" className={buttonClass} onClick={handleCreateCashier} disabled={staffBusy}>
                  {staffBusy ? "Menyimpan…" : "Tambah Kasir"}
                </button>
              </div>
            )}
          </div>
        ) : (
          <p className="mt-3 text-xs leading-4 text-text-secondary">
            Paket Free hanya untuk satu Pemilik. Aktifkan lisensi Pro di atas
            untuk menambah akun kasir.
          </p>
        )}
      </section>

      {/* Backup & restore */}
      <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-subtle">
            <DatabaseBackup className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
          </span>
          <div>
            <p className="text-sm font-semibold leading-5">Backup &amp; Restore</p>
            <p className="text-xs leading-4 text-text-secondary">
              {backupPending
                ? "Memuat status backup…"
                : backupStatus?.lastBackupAt
                  ? `Backup terakhir ${formatDateTime(backupStatus.lastBackupAt)} (${backupStatus.daysSinceBackup ?? 0} hari lalu).`
                  : "Belum pernah backup."}
            </p>
          </div>
        </div>

        {backupStatus?.needsReminder && (
          <p role="status" className="mt-3 rounded-lg bg-bg-subtle px-3 py-2 text-xs font-semibold leading-4 text-status-warning">
            {backupStatus.lastBackupAt
              ? `Sudah ${backupStatus.daysSinceBackup ?? 0} hari sejak backup terakhir. Buat backup baru sekarang.`
              : "Belum ada backup. Buat backup pertama sebelum ada data penting yang hilang."}
          </p>
        )}

        <div className="mt-4 flex flex-col gap-3 border-t border-border-subtle pt-4">
          <p className="text-sm font-semibold leading-5">Buat backup</p>
          <input
            className={inputClass}
            type="text"
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            placeholder="Folder tujuan, contoh: /storage/emulated/0/Download"
            value={exportDir}
            onChange={(e) => setExportDir(e.target.value)}
            aria-label="Folder tujuan backup"
          />
          <p className="-mt-1 text-xs leading-4 text-text-secondary">
            Nama file dibuat otomatis: KasirHPP_Backup_TAHUNBULANTANGGAL_JAMMENIT.khpp.bak
          </p>
          <input
            className={inputClass}
            type="password"
            autoComplete="off"
            placeholder="Kata sandi backup"
            value={exportPassword}
            onChange={(e) => setExportPassword(e.target.value)}
            disabled={exportPortable}
            aria-label="Kata sandi backup"
          />
          <label className="flex items-start gap-2 text-xs leading-4 text-text-secondary">
            <input
              type="checkbox"
              className="mt-0.5 h-4 w-4 accent-teal-700"
              checked={exportPortable}
              onChange={(e) => setExportPortable(e.target.checked)}
            />
            <span>
              Ekspor portabel (tanpa kata sandi, bisa dipulihkan di perangkat
              lain). Simpan file ini di tempat aman — siapa pun yang memegang
              file bisa memulihkannya.
            </span>
          </label>
          {exportError && (
            <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
              {exportError}
            </p>
          )}
          {exportDone && (
            <p role="status" className="text-sm font-medium leading-5 text-status-profit">
              {exportDone}
            </p>
          )}
          <button type="button" className={buttonClass} onClick={handleExport} disabled={exportBusy}>
            {exportBusy ? "Membuat backup…" : "Buat Backup"}
          </button>
        </div>

        <div className="mt-4 flex flex-col gap-3 border-t border-border-subtle pt-4">
          <p className="text-sm font-semibold leading-5">Pulihkan backup</p>
          <input
            className={inputClass}
            type="text"
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            placeholder="Lokasi file backup, contoh: /storage/emulated/0/Download/KasirHPP_Backup_….khpp.bak"
            value={restoreSource}
            onChange={(e) => {
              setRestoreSource(e.target.value);
              setInspected(null);
              setRestoreArmed(false);
            }}
            aria-label="Lokasi file backup"
          />
          <input
            className={inputClass}
            type="password"
            autoComplete="off"
            placeholder="Kata sandi backup (kosongkan untuk ekspor portabel)"
            value={restorePassword}
            onChange={(e) => setRestorePassword(e.target.value)}
            aria-label="Kata sandi backup"
          />
          {restoreError && (
            <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
              {restoreError}
            </p>
          )}
          {restoreDone && (
            <p role="status" className="text-sm font-medium leading-5 text-status-profit">
              {restoreDone}
            </p>
          )}
          <button type="button" className={secondaryButtonClass} onClick={handleInspect} disabled={inspectBusy}>
            {inspectBusy ? "Memeriksa…" : "Periksa Backup"}
          </button>

          {inspected && (
            <div className="rounded-lg bg-bg-subtle p-3">
              <dl className="flex flex-col gap-1 text-sm leading-5">
                <div className="flex justify-between gap-3">
                  <dt className="text-text-secondary">Toko</dt>
                  <dd className="font-medium">{inspected.storeName}</dd>
                </div>
                <div className="flex justify-between gap-3">
                  <dt className="text-text-secondary">Diekspor</dt>
                  <dd className="font-medium">{formatDateTime(inspected.exportedAt)}</dd>
                </div>
                <div className="flex justify-between gap-3">
                  <dt className="text-text-secondary">Data</dt>
                  <dd className="font-medium">{totalRows(inspected.recordCounts)} baris</dd>
                </div>
                <div className="flex justify-between gap-3">
                  <dt className="text-text-secondary">Jenis</dt>
                  <dd className="font-medium">{inspected.isPortable ? "Portabel" : "Dilindungi kata sandi"}</dd>
                </div>
              </dl>
              <p className="mt-2 text-xs leading-4 text-status-warning">
                Memulihkan akan mengganti seluruh data saat ini. Salinan
                database lama disimpan otomatis sebagai kasirhpp_pre_restore.db.
              </p>
              <button
                type="button"
                className={`${restoreArmed ? "bg-status-danger text-white" : "bg-brand-primary text-brand-on-primary"} mt-3 flex h-12 w-full items-center justify-center rounded-xl px-4 text-sm font-semibold leading-5 disabled:opacity-50`}
                onClick={handleRestore}
                disabled={restoreBusy}
              >
                {restoreBusy
                  ? "Memulihkan…"
                  : restoreArmed
                    ? "Yakin — pulihkan sekarang"
                    : "Pulihkan Backup"}
              </button>
            </div>
          )}
        </div>

        {(backupStatus?.history?.length ?? 0) > 0 && (
          <div className="mt-4 border-t border-border-subtle pt-4">
            <p className="text-sm font-semibold leading-5">Riwayat backup</p>
            <ul className="mt-2 flex flex-col divide-y divide-border-subtle">
              {backupStatus!.history.map((row) => (
                <li key={row.id} className="flex flex-col gap-0.5 py-2 first:pt-0 last:pb-0">
                  <p className="text-sm font-medium leading-5">
                    {row.actionType === "EXPORT" ? "Backup dibuat" : "Backup dipulihkan"} · {row.fileName}
                  </p>
                  <p className="text-xs leading-4 text-text-secondary">
                    {formatDateTime(row.createdAt)}
                    {row.performedByName ? ` · oleh ${row.performedByName}` : ""}
                    {row.isPasswordProtected ? " · kata sandi" : " · portabel"}
                  </p>
                </li>
              ))}
            </ul>
          </div>
        )}
      </section>

      <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-subtle">
            <Settings className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
          </span>
          <div>
            <p className="text-sm font-semibold leading-5">Printer thermal</p>
            <p className="text-xs leading-4 text-text-secondary">
              Cetak dan bagikan struk tersedia dari tab POS setelah transaksi
              berhasil, atau dari detail transaksi di Riwayat. Pengaturan pasangan
              Bluetooth belum tersedia di build ini — bila belum ada printer
              terpasang, tombol Cetak akan memberi tahu dan Bagikan bisa dipakai
              sebagai gantinya.
            </p>
          </div>
        </div>
      </section>
    </div>
  );
}
