// Login gate (M7): the app no longer opens straight into the tabs.
// The user picks a role — Owner or one of the active Cashiers — then
// enters the 6-digit PIN. PIN checking uses the existing auth_login_pin
// command, so the M6 lockout (5 wrong PINs -> 30 seconds locked) applies
// here too. The session lives in memory: closing the app means logging
// in again, which is the honest behaviour for a shared shop device.
// The user list is read with staff_list_staff, which the RBAC guard
// allows while no session exists — exactly when this page is shown.
// StaffUser serialises camelCase (fullName/isActive); the snake_case
// bug that hid every user here was fixed in M12 (2026-12-16).
import { useEffect, useState } from "react";
import { Lock, User } from "lucide-react";
import { authLoginPin, staffListStaff } from "../lib/ipc";
import { PIN_ERROR_MESSAGE, PIN_LENGTH, isValidPinFormat } from "../lib/pin";
import type { SessionContext, StaffUser } from "../../../../packages/shared/src/index";

interface LoginPageProps {
  storeName: string | null;
  onLoggedIn: (session: SessionContext) => void;
  onNeedsOnboarding: () => void;
}

export default function LoginPage({ storeName, onLoggedIn, onNeedsOnboarding }: LoginPageProps) {
  const [users, setUsers] = useState<StaffUser[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [selectedUserId, setSelectedUserId] = useState("");
  const [pin, setPin] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    staffListStaff()
      .then((list) => {
        if (cancelled) return;
        setUsers(list.filter((u) => u.isActive));
      })
      .catch((e: unknown) => {
        if (cancelled) return;
        setLoadError(e instanceof Error ? e.message : "Tidak dapat memuat daftar pengguna.");
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const selectedUser = (users ?? []).find((u) => u.id === selectedUserId) ?? null;

  async function handleLogin(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    if (!selectedUser) {
      setError("Pilih pengguna terlebih dahulu.");
      return;
    }
    if (!isValidPinFormat(pin)) {
      setError(PIN_ERROR_MESSAGE);
      return;
    }
    setBusy(true);
    try {
      const session = await authLoginPin(selectedUser.id, pin);
      onLoggedIn(session);
    } catch (err) {
      setError(err instanceof Error ? err.message : "PIN salah.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex min-h-full items-center justify-center bg-bg-primary px-4 py-8">
      <div className="w-full max-w-[480px]">
        <div className="text-center">
          <span className="mx-auto flex h-14 w-14 items-center justify-center rounded-2xl bg-brand-primary text-brand-on-primary">
            <Lock className="h-7 w-7" strokeWidth={1.75} aria-hidden />
          </span>
          <h1 className="mt-4 text-xl font-bold leading-7">{storeName ?? "KasirHPP"}</h1>
          <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
            Pilih pengguna, lalu masukkan PIN 6 digit.
          </p>
        </div>

        {loadError ? (
          <div className="mt-6 rounded-xl border border-border-subtle bg-bg-surface p-4">
            <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
              {loadError}
            </p>
            <button
              type="button"
              onClick={() => window.location.reload()}
              className="mt-3 min-h-12 w-full rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary"
            >
              Coba Lagi
            </button>
          </div>
        ) : users === null ? (
          <div className="mt-6 flex flex-col gap-3" aria-label="Memuat pengguna">
            <div className="h-14 animate-pulse rounded-xl bg-bg-subtle" />
            <div className="h-14 animate-pulse rounded-xl bg-bg-subtle" />
            <div className="h-12 animate-pulse rounded-xl bg-bg-subtle" />
          </div>
        ) : users.length === 0 ? (
          <div className="mt-6 rounded-xl border border-border-subtle bg-bg-surface p-4">
            <p className="text-sm font-medium leading-5 text-text-secondary">
              Belum ada pengguna aktif. Selesaikan onboarding terlebih dahulu
              untuk membuat akun Pemilik.
            </p>
            <button
              type="button"
              onClick={onNeedsOnboarding}
              className="mt-3 min-h-12 w-full rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary"
            >
              Mulai Onboarding
            </button>
          </div>
        ) : (
          <form onSubmit={handleLogin} className="mt-6 flex flex-col gap-3">
            <div
              role="radiogroup"
              aria-label="Pilih pengguna"
              className="flex flex-col gap-2"
            >
              {users.map((user) => {
                const active = user.id === selectedUserId;
                return (
                  <button
                    key={user.id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    onClick={() => {
                      setSelectedUserId(user.id);
                      setError(null);
                    }}
                    className={`flex min-h-14 items-center gap-3 rounded-xl border px-4 text-left ${
                      active
                        ? "border-brand-primary bg-bg-surface"
                        : "border-border-subtle bg-bg-surface"
                    }`}
                  >
                    <span
                      className={`flex h-10 w-10 shrink-0 items-center justify-center rounded-full ${
                        active ? "bg-brand-primary text-brand-on-primary" : "bg-bg-subtle"
                      }`}
                    >
                      <User className="h-5 w-5" strokeWidth={1.75} aria-hidden />
                    </span>
                    <span className="min-w-0">
                      <span className="block truncate text-[15px] font-semibold leading-6">
                        {user.fullName}
                      </span>
                      <span className="block text-xs leading-4 text-text-secondary">
                        {user.role === "OWNER" ? "Pemilik" : "Kasir"}
                      </span>
                    </span>
                  </button>
                );
              })}
            </div>

            {selectedUser && (
              <>
                <label className="block">
                  <span className="text-xs font-semibold leading-4 text-text-secondary">
                    PIN {selectedUser.fullName}
                  </span>
                  <input
                    className="numeric mt-1 min-h-12 w-full rounded-xl border border-border-subtle bg-bg-surface px-3 text-center text-lg font-bold tracking-[0.5em] text-text-primary outline-none placeholder:text-text-secondary focus:border-brand-primary"
                    type="password"
                    inputMode="numeric"
                    maxLength={PIN_LENGTH}
                    autoComplete="off"
                    placeholder="••••••"
                    value={pin}
                    onChange={(e) => setPin(e.target.value.replace(/\D/g, "").slice(0, PIN_LENGTH))}
                    aria-label="PIN 6 digit"
                  />
                </label>
                <p className="text-xs leading-4 text-text-secondary">
                  PIN salah 5 kali berturut-turut mengunci keypad selama 30 detik.
                </p>
              </>
            )}

            {error && (
              <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
                {error}
              </p>
            )}

            <button
              type="submit"
              disabled={busy || !selectedUser}
              className="min-h-12 w-full rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary disabled:opacity-60"
            >
              {busy ? "Memeriksa PIN…" : "Masuk"}
            </button>
          </form>
        )}
      </div>
    </div>
  );
}
