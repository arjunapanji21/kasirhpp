import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  BarChart3,
  ChevronLeft,
  ChevronRight,
  DatabaseBackup,
  Info,
  KeyRound,
  LogOut,
  Settings,
  ShieldCheck,
  Store,
  Users,
} from "lucide-react";
import ReportsPage from "./ReportsPage";
import Sheet from "../components/Sheet";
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
  storeGetProfile,
} from "../lib/ipc";
import { PIN_ERROR_MESSAGE, PIN_LENGTH, isValidPinFormat } from "../lib/pin";
import type {
  BackupManifestInfo,
  SessionContext,
} from "../../../../packages/shared/src/index";

// Settings (M6 + M7): license, staff, backup & restore, and session are
// all real now. Nothing here is a placeholder. Cashier PINs are 6 digits;
// a wrong PIN 5 times in a row locks the keypad for 30 seconds
// (DESIGN.md §5.1). Backup files are written to a plain folder path
// the Owner types in — there is no system file picker in this build.
// M7: the long scroll of sections became a menu list — each row opens
// its detail view, so nothing is buried below the fold.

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
  // The open menu is owned by App (M8): the Dashboard "Lihat Laporan"
  // action opens Pengaturan straight into the Laporan detail view.
  // Null shows the menu list.
  activeMenu: MenuId | null;
  onMenuChange: (menu: MenuId | null) => void;
}

export type MenuId =
  | "toko"
  | "sesi"
  | "lisensi"
  | "kasir"
  | "laporan"
  | "backup"
  | "printer"
  | "tentang";

function MenuRow({
  icon: Icon,
  title,
  subtitle,
  onOpen,
}: {
  icon: typeof Store;
  title: string;
  // ReactNode, not string (M8): counts inside a subtitle must render
  // in tabular mono, which a plain string cannot do.
  subtitle: React.ReactNode;
  onOpen: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onOpen}
      className="flex min-h-14 w-full items-center gap-3 rounded-xl border border-border-subtle bg-bg-surface px-4 text-left"
    >
      <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-bg-subtle">
        <Icon className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
      </span>
      <span className="min-w-0 flex-1">
        <span className="block text-sm font-semibold leading-5">{title}</span>
        <span className="block truncate text-xs leading-4 text-text-secondary">
          {subtitle}
        </span>
      </span>
      <ChevronRight className="h-5 w-5 shrink-0 text-text-secondary" strokeWidth={1.75} aria-hidden />
    </button>
  );
}

export default function SettingsPage({
  session,
  onSessionChange,
  activeMenu,
  onMenuChange,
}: SettingsPageProps) {
  const queryClient = useQueryClient();
  const setActiveMenu = onMenuChange;

  const { data: license, isPending: licensePending } = useQuery({
    queryKey: ["license-status"],
    queryFn: licenseGetStatus,
  });
  const { data: backupStatus, isPending: backupPending } = useQuery({
    queryKey: ["backup-status"],
    queryFn: backupGetStatus,
  });
  // Store profile for the "Toko" menu (M7, read-only in this build).
  const {
    data: storeProfile,
    isPending: storePending,
    isError: storeError,
  } = useQuery({
    queryKey: ["store-profile"],
    queryFn: storeGetProfile,
    enabled: session?.role === "OWNER",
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

  // Which menu detail is open; null shows the menu list (M7). The
  // state lives in App (M8) so the Dashboard can deep-link to Laporan.

  // License activation
  const [licenseKey, setLicenseKey] = useState("");
  const [licenseBusy, setLicenseBusy] = useState(false);
  const [licenseError, setLicenseError] = useState<string | null>(null);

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

  // M9, Task C: every form in Pengaturan opens as a bottom sheet behind
  // a clearly labelled button — the detail sections keep read-only info
  // plus buttons, and no input renders inline in the page flow.
  const [loginSheetOpen, setLoginSheetOpen] = useState(false);
  const [licenseSheetOpen, setLicenseSheetOpen] = useState(false);
  const [addCashierSheetOpen, setAddCashierSheetOpen] = useState(false);
  const [exportSheetOpen, setExportSheetOpen] = useState(false);
  const [restoreSheetOpen, setRestoreSheetOpen] = useState(false);

  const isPro = license?.tier === "PRO";
  const cashierCount = cashiers?.length ?? 0;
  const atCashierCap = isPro && cashierCount >= (license?.maxStaffAccounts ?? 10);

  // Returns true when the license was activated (the caller closes the
  // sheet); false keeps the sheet open with the error visible.
  async function handleActivateLicense(): Promise<boolean> {
    setLicenseError(null);
    if (!licenseKey.trim()) {
      setLicenseError("Masukkan kunci lisensi Pro.");
      return false;
    }
    setLicenseBusy(true);
    try {
      await licenseActivateKey(licenseKey.trim());
      await queryClient.invalidateQueries({ queryKey: ["license-status"] });
      await queryClient.invalidateQueries({ queryKey: ["staff-cashiers"] });
      setLicenseKey("");
      return true;
    } catch (e) {
      setLicenseError(errorMessage(e));
      return false;
    } finally {
      setLicenseBusy(false);
    }
  }

  // Returns true on a successful login (the caller closes the sheet).
  async function handleLogin(): Promise<boolean> {
    setLoginError(null);
    if (!loginUserId) {
      setLoginError("Pilih pengguna terlebih dahulu.");
      return false;
    }
    if (!isValidPinFormat(loginPin)) {
      setLoginError(PIN_ERROR_MESSAGE);
      return false;
    }
    setLoginBusy(true);
    try {
      const ctx = await authLoginPin(loginUserId, loginPin);
      setLoginPin("");
      onSessionChange(ctx);
      return true;
    } catch (e) {
      setLoginError(errorMessage(e));
      return false;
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

  // Returns true when the cashier was created (the caller closes the
  // sheet); false keeps the sheet open with the error visible.
  async function handleCreateCashier(): Promise<boolean> {
    setStaffError(null);
    if (!newCashierName.trim()) {
      setStaffError("Nama kasir wajib diisi.");
      return false;
    }
    if (!isValidPinFormat(newCashierPin)) {
      setStaffError(`PIN kasir harus ${PIN_LENGTH} digit angka.`);
      return false;
    }
    setStaffBusy(true);
    try {
      await staffCreateCashier({ fullName: newCashierName.trim(), pin: newCashierPin });
      setNewCashierName("");
      setNewCashierPin("");
      await queryClient.invalidateQueries({ queryKey: ["staff-cashiers"] });
      await queryClient.invalidateQueries({ queryKey: ["staff-list"] });
      return true;
    } catch (e) {
      setStaffError(errorMessage(e));
      return false;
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
    if (!isValidPinFormat(resetPin)) {
      setStaffError(`PIN baru harus ${PIN_LENGTH} digit angka.`);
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

  // Returns true when the backup was written (the caller closes the
  // sheet and shows the result in the section); false keeps the sheet
  // open with the error visible.
  async function handleExport(): Promise<boolean> {
    setExportError(null);
    setExportDone(null);
    if (!exportDir.trim()) {
      setExportError("Isi folder tujuan untuk file backup.");
      return false;
    }
    if (!exportPortable && !exportPassword) {
      setExportError("Masukkan kata sandi backup, atau centang ekspor portabel.");
      return false;
    }
    setExportBusy(true);
    try {
      const result = await backupExportArchive({
        destinationUri: exportDir.trim(),
        customPassword: exportPortable ? null : exportPassword,
        isPortable: exportPortable,
      });
      setExportDone(
        `Backup tersimpan: ${result.fileName} (${totalRows(result.recordCounts)} baris data` +
          `${result.photoCount > 0 ? `, ${result.photoCount} foto produk` : ""}` +
          `, SHA-256 ${result.sha256.slice(0, 12)}…).`,
      );
      setExportPassword("");
      await queryClient.invalidateQueries({ queryKey: ["backup-status"] });
      return true;
    } catch (e) {
      setExportError(errorMessage(e));
      return false;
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
      setRestoreSheetOpen(false);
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
      {activeMenu === null ? (
        <>
          <div>
            <h1 className="text-xl font-bold leading-7">Pengaturan</h1>
            <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
              Profil toko, printer, backup, dan lisensi.
            </p>
          </div>
          <nav className="flex flex-col gap-2" aria-label="Menu pengaturan">
            <MenuRow
              icon={Store}
              title="Toko"
              subtitle="Nama, alamat, dan struk toko"
              onOpen={() => setActiveMenu("toko")}
            />
            <MenuRow
              icon={ShieldCheck}
              title="Sesi & PIN"
              subtitle={
                session
                  ? `Masuk sebagai ${session.fullName} (${session.role === "OWNER" ? "Pemilik" : "Kasir"})`
                  : "Masuk dengan PIN"
              }
              onOpen={() => setActiveMenu("sesi")}
            />
            <MenuRow
              icon={KeyRound}
              title="Lisensi"
              subtitle={`Paket ${license?.tier ?? "FREE"}`}
              onOpen={() => setActiveMenu("lisensi")}
            />
            <MenuRow
              icon={Users}
              title="Kasir"
              subtitle={
                isPro ? (
                  <>
                    <span className="numeric">{cashierCount}</span> dari{" "}
                    <span className="numeric">{license?.maxStaffAccounts ?? 10}</span> akun
                    kasir dipakai
                  </>
                ) : (
                  "Butuh lisensi Pro"
                )
              }
              onOpen={() => setActiveMenu("kasir")}
            />
            <MenuRow
              icon={BarChart3}
              title="Laporan"
              subtitle="Laba Rugi, Arus Kas, dan Neraca"
              onOpen={() => setActiveMenu("laporan")}
            />
            <MenuRow
              icon={DatabaseBackup}
              title="Backup & Restore"
              subtitle={
                backupStatus?.lastBackupAt
                  ? `Terakhir ${formatDateTime(backupStatus.lastBackupAt)}`
                  : "Belum pernah backup"
              }
              onOpen={() => setActiveMenu("backup")}
            />
            <MenuRow
              icon={Settings}
              title="Printer"
              subtitle="Printer thermal & struk"
              onOpen={() => setActiveMenu("printer")}
            />
            <MenuRow
              icon={Info}
              title="Tentang"
              subtitle="Versi aplikasi KasirHPP"
              onOpen={() => setActiveMenu("tentang")}
            />
          </nav>
        </>
      ) : (
        <>
          <button
            type="button"
            onClick={() => setActiveMenu(null)}
            className="flex min-h-12 items-center gap-1 self-start text-sm font-semibold text-brand-primary"
          >
            <ChevronLeft className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            Kembali ke Pengaturan
          </button>

          {activeMenu === "toko" && (
            <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
              <div className="flex items-center gap-3">
                <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-subtle">
                  <Store className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
                </span>
                <div>
                  <p className="text-sm font-semibold leading-5">Toko</p>
                  <p className="text-xs leading-4 text-text-secondary">
                    Profil toko yang dipakai di struk dan laporan.
                  </p>
                </div>
              </div>
              {storePending ? (
                <div className="mt-4 h-24 animate-pulse rounded-xl bg-bg-subtle" aria-label="Memuat profil toko" />
              ) : storeError || !storeProfile ? (
                <p role="alert" className="mt-4 text-sm font-medium leading-5 text-status-danger">
                  Tidak dapat memuat profil toko.
                </p>
              ) : (
                <dl className="mt-4 flex flex-col gap-2 text-sm leading-5">
                  <div className="flex justify-between gap-3">
                    <dt className="text-text-secondary">Nama toko</dt>
                    <dd className="text-right font-medium">{storeProfile.storeName}</dd>
                  </div>
                  <div className="flex justify-between gap-3">
                    <dt className="text-text-secondary">Alamat</dt>
                    <dd className="text-right font-medium">{storeProfile.storeAddress || "—"}</dd>
                  </div>
                  <div className="flex justify-between gap-3">
                    <dt className="text-text-secondary">Telepon</dt>
                    <dd className="text-right font-medium">{storeProfile.storePhone || "—"}</dd>
                  </div>
                  <div className="flex justify-between gap-3">
                    <dt className="text-text-secondary">Kaki struk</dt>
                    <dd className="text-right font-medium">{storeProfile.receiptFooter || "—"}</dd>
                  </div>
                  <div className="flex justify-between gap-3">
                    <dt className="text-text-secondary">Lebar kertas</dt>
                    <dd className="numeric font-medium">{storeProfile.paperWidthMm} mm</dd>
                  </div>
                </dl>
              )}
              <p className="mt-4 text-xs leading-4 text-text-secondary">
                Pengubahan profil toko belum tersedia di build ini.
              </p>
            </section>
          )}

          {activeMenu === "sesi" && (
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
          <button
            type="button"
            className={`${buttonClass} mt-4 w-full`}
            onClick={() => {
              setLoginError(null);
              setLoginSheetOpen(true);
            }}
          >
            Masuk
          </button>
        )}
      </section>)}
      {activeMenu === "lisensi" && (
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
            <button
              type="button"
              className={buttonClass}
              onClick={() => {
                setLicenseError(null);
                setLicenseSheetOpen(true);
              }}
            >
              Aktifkan Lisensi Pro
            </button>
          </div>
        )}
      </section>)}
      {activeMenu === "kasir" && (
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
                    <button
                      type="button"
                      className="self-start text-xs font-semibold leading-4 text-brand-primary"
                      onClick={() => {
                        setResetPin("");
                        setResetPinFor(cashier.id);
                      }}
                    >
                      Reset PIN
                    </button>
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
              <div className="border-t border-border-subtle pt-3">
                <button
                  type="button"
                  className={`${buttonClass} w-full`}
                  onClick={() => {
                    setStaffError(null);
                    setAddCashierSheetOpen(true);
                  }}
                >
                  Tambah Kasir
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
      </section>)}
      {activeMenu === "laporan" && (
        <ReportsPage embedded />
      )}
      {activeMenu === "backup" && (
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
          <p className="-mt-1 text-xs leading-4 text-text-secondary">
            Nama file dibuat otomatis:
            KasirHPP_Backup_TAHUNBULANTANGGAL_JAMMENIT.khpp.bak. Foto produk
            ikut tersimpan di dalam file backup.
          </p>
          {exportDone && (
            <p role="status" className="text-sm font-medium leading-5 text-status-profit">
              {exportDone}
            </p>
          )}
          <button
            type="button"
            className={buttonClass}
            onClick={() => {
              setExportError(null);
              setExportSheetOpen(true);
            }}
          >
            Buat Backup
          </button>
        </div>

        <div className="mt-4 flex flex-col gap-3 border-t border-border-subtle pt-4">
          <p className="text-sm font-semibold leading-5">Pulihkan backup</p>
          <p className="-mt-1 text-xs leading-4 text-text-secondary">
            Memulihkan akan mengganti seluruh data saat ini, termasuk foto
            produk. Salinan database lama disimpan otomatis sebagai
            kasirhpp_pre_restore.db.
          </p>
          {restoreDone && (
            <p role="status" className="text-sm font-medium leading-5 text-status-profit">
              {restoreDone}
            </p>
          )}
          <button
            type="button"
            className={secondaryButtonClass}
            onClick={() => {
              setRestoreError(null);
              setRestoreSheetOpen(true);
            }}
          >
            Pulihkan Backup
          </button>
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
      </section>)}
      {activeMenu === "printer" && (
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
      </section>)}
      {activeMenu === "tentang" && (
      <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-bg-subtle">
            <Info className="h-5 w-5 text-brand-primary" strokeWidth={1.75} aria-hidden />
          </span>
          <div>
            <p className="text-sm font-semibold leading-5">Tentang KasirHPP</p>
            <p className="text-xs leading-4 text-text-secondary">
              Kasir offline-first untuk UMKM.
            </p>
          </div>
        </div>
        <dl className="mt-4 flex flex-col gap-2 text-sm leading-5">
          <div className="flex justify-between gap-3">
            <dt className="text-text-secondary">Versi</dt>
            <dd className="font-medium">v1.0.0-debug (M0–M9)</dd>
          </div>
          <div className="flex justify-between gap-3">
            <dt className="text-text-secondary">Paket</dt>
            <dd className="font-medium">{license?.tier ?? "FREE"}</dd>
          </div>
        </dl>
        <p className="mt-4 text-xs leading-4 text-text-secondary">
          POS, HPP riil, belanja &amp; biaya, laporan keuangan double-entry,
          backup terenkripsi, dan lisensi Pro offline. Semua data tersimpan
          di perangkat ini. Dibangun dengan Tauri, React, dan Rust.
        </p>
      </section>)}
        </>
      )}

      {/* M9, Task C: all forms live in these sheets, behind the buttons
          in the detail sections above. */}
      {loginSheetOpen && (
        <Sheet
          title="Masuk"
          onClose={() => {
            setLoginSheetOpen(false);
            setLoginError(null);
          }}
        >
          <div className="flex flex-col gap-3">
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
              className={`${inputClass} numeric`}
              type="password"
              inputMode="numeric"
              maxLength={PIN_LENGTH}
              autoComplete="off"
              placeholder="PIN 6 digit"
              value={loginPin}
              onChange={(e) => setLoginPin(e.target.value.replace(/\D/g, "").slice(0, PIN_LENGTH))}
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
            <button
              type="button"
              className={buttonClass}
              onClick={async () => {
                const ok = await handleLogin();
                if (ok) setLoginSheetOpen(false);
              }}
              disabled={loginBusy}
            >
              {loginBusy ? "Memeriksa PIN…" : "Masuk"}
            </button>
          </div>
        </Sheet>
      )}

      {licenseSheetOpen && (
        <Sheet
          title="Aktifkan Lisensi Pro"
          onClose={() => {
            setLicenseSheetOpen(false);
            setLicenseError(null);
          }}
        >
          <div className="flex flex-col gap-3">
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
            <button
              type="button"
              className={buttonClass}
              onClick={async () => {
                const ok = await handleActivateLicense();
                if (ok) setLicenseSheetOpen(false);
              }}
              disabled={licenseBusy}
            >
              {licenseBusy ? "Memverifikasi…" : "Aktifkan Lisensi Pro"}
            </button>
          </div>
        </Sheet>
      )}

      {resetPinFor !== null && (
        <Sheet
          title="Reset PIN Kasir"
          onClose={() => {
            setResetPinFor(null);
            setResetPin("");
          }}
        >
          <div className="flex flex-col gap-3">
            <input
              className={`${inputClass} numeric`}
              type="password"
              inputMode="numeric"
              maxLength={PIN_LENGTH}
              autoComplete="off"
              placeholder="PIN baru 6 digit"
              value={resetPin}
              onChange={(e) => setResetPin(e.target.value.replace(/\D/g, "").slice(0, PIN_LENGTH))}
              aria-label="PIN baru"
            />
            {staffError && (
              <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
                {staffError}
              </p>
            )}
            <div className="flex gap-2">
              <button
                type="button"
                className={`${secondaryButtonClass} flex-1`}
                onClick={() => {
                  setResetPinFor(null);
                  setResetPin("");
                }}
              >
                Batal
              </button>
              <button
                type="button"
                className={`${buttonClass} flex-1`}
                onClick={() => void handleResetPin(resetPinFor)}
                disabled={resetPinBusy}
              >
                {resetPinBusy ? "Menyimpan…" : "Simpan PIN Baru"}
              </button>
            </div>
          </div>
        </Sheet>
      )}

      {addCashierSheetOpen && (
        <Sheet
          title="Tambah Kasir"
          onClose={() => {
            setAddCashierSheetOpen(false);
            setStaffError(null);
          }}
        >
          <div className="flex flex-col gap-3">
            <input
              className={inputClass}
              type="text"
              placeholder="Nama kasir"
              value={newCashierName}
              onChange={(e) => setNewCashierName(e.target.value)}
              aria-label="Nama kasir"
            />
            <input
              className={`${inputClass} numeric`}
              type="password"
              inputMode="numeric"
              maxLength={PIN_LENGTH}
              autoComplete="off"
              placeholder="PIN kasir 6 digit"
              value={newCashierPin}
              onChange={(e) => setNewCashierPin(e.target.value.replace(/\D/g, "").slice(0, PIN_LENGTH))}
              aria-label="PIN kasir"
            />
            {staffError && (
              <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
                {staffError}
              </p>
            )}
            <button
              type="button"
              className={buttonClass}
              onClick={async () => {
                const ok = await handleCreateCashier();
                if (ok) setAddCashierSheetOpen(false);
              }}
              disabled={staffBusy}
            >
              {staffBusy ? "Menyimpan…" : "Tambah Kasir"}
            </button>
          </div>
        </Sheet>
      )}

      {exportSheetOpen && (
        <Sheet
          title="Buat Backup"
          onClose={() => {
            setExportSheetOpen(false);
            setExportError(null);
          }}
        >
          <div className="flex flex-col gap-3">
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
            <p className="-mt-1 break-all text-xs leading-4 text-text-secondary">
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
            <button
              type="button"
              className={buttonClass}
              onClick={async () => {
                const ok = await handleExport();
                if (ok) setExportSheetOpen(false);
              }}
              disabled={exportBusy}
            >
              {exportBusy ? "Membuat backup…" : "Buat Backup"}
            </button>
          </div>
        </Sheet>
      )}

      {restoreSheetOpen && (
        <Sheet
          title="Pulihkan Backup"
          onClose={() => {
            setRestoreSheetOpen(false);
            setRestoreError(null);
            setInspected(null);
            setRestoreArmed(false);
          }}
        >
          <div className="flex flex-col gap-3">
            <input
              className={inputClass}
              type="text"
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              placeholder="Lokasi file .khpp.bak"
              value={restoreSource}
              onChange={(e) => {
                setRestoreSource(e.target.value);
                setInspected(null);
                setRestoreArmed(false);
              }}
              aria-label="Lokasi file backup"
            />
            <p className="-mt-1 break-all text-xs leading-4 text-text-secondary">
              Contoh: /storage/emulated/0/Download/KasirHPP_Backup_20261211_120000.khpp.bak
            </p>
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
            <button
              type="button"
              className={secondaryButtonClass}
              onClick={handleInspect}
              disabled={inspectBusy}
            >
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
                    <dd className="font-medium"><span className="numeric">{totalRows(inspected.recordCounts)}</span> baris</dd>
                  </div>
                  <div className="flex justify-between gap-3">
                    <dt className="text-text-secondary">Foto produk</dt>
                    <dd className="font-medium"><span className="numeric">{inspected.photoCount}</span> foto</dd>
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
        </Sheet>
      )}
    </div>
  );
}
