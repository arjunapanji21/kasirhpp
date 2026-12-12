import { useState } from "react";
import { onboardingCompleteSetup } from "../lib/ipc";
import { formatRupiah, parseRupiahInput } from "../lib/format";
import { PIN_ERROR_MESSAGE, PIN_LENGTH, isValidPinFormat } from "../lib/pin";
import type { OnboardingPayload, SessionContext } from "../../../../packages/shared/src/index";

const STEPS = ["Identitas Toko", "Saldo Awal", "Keamanan", "Konfirmasi"];

interface OnboardingProps {
  onDone: (session: SessionContext) => void;
}

function inputClass(error: boolean): string {
  return `min-h-12 w-full rounded-xl border bg-bg-surface px-3 text-sm font-medium outline-none focus:border-brand-primary ${
    error ? "border-status-danger" : "border-border-subtle"
  }`;
}

function labelClass(): string {
  return "mb-1 block text-sm font-semibold leading-5";
}

export default function Onboarding({ onDone }: OnboardingProps) {
  const [step, setStep] = useState(0);
  const [storeName, setStoreName] = useState("");
  const [storeAddress, setStoreAddress] = useState("");
  const [storePhone, setStorePhone] = useState("");
  const [receiptFooter, setReceiptFooter] = useState("Terima kasih atas kunjungan Anda");
  const [paperWidthMm, setPaperWidthMm] = useState<58 | 80>(58);
  const [cashInput, setCashInput] = useState("");
  const [bankInput, setBankInput] = useState("");
  const [ownerName, setOwnerName] = useState("");
  const [ownerPin, setOwnerPin] = useState("");
  const [ownerPinConfirm, setOwnerPinConfirm] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  const cash = parseRupiahInput(cashInput);
  const bank = parseRupiahInput(bankInput);

  function next(): void {
    setError(null);
    if (step === 0 && storeName.trim() === "") {
      setError("Nama toko wajib diisi.");
      return;
    }
    if (step === 2) {
      if (ownerName.trim() === "") {
        setError("Nama pemilik wajib diisi.");
        return;
      }
      if (!isValidPinFormat(ownerPin)) {
        setError(PIN_ERROR_MESSAGE);
        return;
      }
      if (ownerPin !== ownerPinConfirm) {
        setError("Konfirmasi PIN tidak sama dengan PIN.");
        return;
      }
    }
    setStep((s) => Math.min(s + 1, STEPS.length - 1));
  }

  async function submit(): Promise<void> {
    setError(null);
    setSubmitting(true);
    const payload: OnboardingPayload = {
      storeName: storeName.trim(),
      storeAddress: storeAddress.trim(),
      storePhone: storePhone.trim(),
      receiptFooter: receiptFooter.trim(),
      paperWidthMm,
      initialCashBalance: cash,
      initialBankBalance: bank,
      ownerName: ownerName.trim(),
      ownerPin,
      seedSampleData: false,
    };
    try {
      const session = await onboardingCompleteSetup(payload);
      onDone(session);
    } catch (e) {
      setError(
        e instanceof Error
          ? e.message
          : "Setup gagal. Periksa kembali isian dan coba lagi.",
      );
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="mx-auto flex min-h-full w-full max-w-[480px] flex-col bg-bg-primary px-4 pb-8 pt-8">
      <p className="text-xs font-semibold uppercase tracking-wide text-text-secondary">
        Langkah <span className="numeric">{step + 1}</span> dari <span className="numeric">{STEPS.length}</span> — {STEPS[step]}
      </p>
      <h1 className="mt-2 text-xl font-bold leading-7">Setup Awal Bisnis</h1>

      <div className="mt-2 flex gap-1.5" aria-hidden>
        {STEPS.map((label, i) => (
          <span
            key={label}
            className={`h-1.5 flex-1 rounded-full ${i <= step ? "bg-brand-primary" : "bg-bg-subtle"}`}
          />
        ))}
      </div>

      <div className="mt-6 flex flex-col gap-4">
        {step === 0 && (
          <>
            <button
              type="button"
              disabled
              className="min-h-12 w-full rounded-xl border border-border-subtle bg-bg-subtle px-3 text-left text-sm font-semibold text-text-secondary opacity-70"
            >
              Pulihkan dari File Backup (.khpp.bak) — tersedia di M6
            </button>
            <div>
              <label className={labelClass()} htmlFor="store-name">
                Nama Toko
              </label>
              <input
                id="store-name"
                className={inputClass(false)}
                value={storeName}
                onChange={(e) => setStoreName(e.target.value)}
                placeholder="Contoh: Kedai Roti Bakar Budi"
                autoComplete="organization"
              />
            </div>
            <div>
              <label className={labelClass()} htmlFor="store-address">
                Alamat
              </label>
              <input
                id="store-address"
                className={inputClass(false)}
                value={storeAddress}
                onChange={(e) => setStoreAddress(e.target.value)}
                placeholder="Alamat lapak atau toko"
                autoComplete="street-address"
              />
            </div>
            <div>
              <label className={labelClass()} htmlFor="store-phone">
                Nomor Telepon
              </label>
              <input
                id="store-phone"
                className={inputClass(false)}
                value={storePhone}
                onChange={(e) => setStorePhone(e.target.value)}
                placeholder="08xxxxxxxxxx"
                inputMode="tel"
                autoComplete="tel"
              />
            </div>
            <div>
              <label className={labelClass()} htmlFor="receipt-footer">
                Catatan Kaki Struk
              </label>
              <input
                id="receipt-footer"
                className={inputClass(false)}
                value={receiptFooter}
                onChange={(e) => setReceiptFooter(e.target.value)}
              />
            </div>
            <fieldset>
              <legend className={labelClass()}>Lebar Kertas Printer</legend>
              <div className="flex gap-2">
                {([58, 80] as const).map((width) => (
                  <button
                    key={width}
                    type="button"
                    onClick={() => setPaperWidthMm(width)}
                    aria-pressed={paperWidthMm === width}
                    className={`numeric min-h-12 flex-1 rounded-xl border text-sm font-semibold ${
                      paperWidthMm === width
                        ? "border-brand-primary bg-bg-surface text-brand-primary"
                        : "border-border-subtle bg-bg-surface text-text-secondary"
                    }`}
                  >
                    {width} mm
                  </button>
                ))}
              </div>
            </fieldset>
          </>
        )}

        {step === 1 && (
          <>
            <p className="text-sm font-medium leading-5 text-text-secondary">
              Saldo awal dicatat sebagai modal pemilik, supaya Neraca langsung
              seimbang.
            </p>
            <div>
              <label className={labelClass()} htmlFor="cash-balance">
                Kas Tunai (Laci Kasir)
              </label>
              <input
                id="cash-balance"
                className={`${inputClass(false)} numeric`}
                value={cashInput}
                onChange={(e) => setCashInput(e.target.value)}
                placeholder="0"
                inputMode="numeric"
              />
              <p className="numeric mt-1 text-xs text-text-secondary">
                {formatRupiah(cash)}
              </p>
            </div>
            <div>
              <label className={labelClass()} htmlFor="bank-balance">
                Saldo Bank / QRIS
              </label>
              <input
                id="bank-balance"
                className={`${inputClass(false)} numeric`}
                value={bankInput}
                onChange={(e) => setBankInput(e.target.value)}
                placeholder="0"
                inputMode="numeric"
              />
              <p className="numeric mt-1 text-xs text-text-secondary">
                {formatRupiah(bank)}
              </p>
            </div>
          </>
        )}

        {step === 2 && (
          <>
            <div>
              <label className={labelClass()} htmlFor="owner-name">
                Nama Pemilik
              </label>
              <input
                id="owner-name"
                className={inputClass(false)}
                value={ownerName}
                onChange={(e) => setOwnerName(e.target.value)}
                autoComplete="name"
              />
            </div>
            <div>
              <label className={labelClass()} htmlFor="owner-pin">
                PIN Keamanan (6 digit)
              </label>
              <input
                id="owner-pin"
                className={`${inputClass(false)} numeric`}
                value={ownerPin}
                onChange={(e) =>
                  setOwnerPin(e.target.value.replace(/[^0-9]/g, "").slice(0, PIN_LENGTH))
                }
                inputMode="numeric"
                autoComplete="new-password"
              />
            </div>
            <div>
              <label className={labelClass()} htmlFor="owner-pin-confirm">
                Konfirmasi PIN
              </label>
              <input
                id="owner-pin-confirm"
                className={`${inputClass(false)} numeric`}
                value={ownerPinConfirm}
                onChange={(e) =>
                  setOwnerPinConfirm(e.target.value.replace(/[^0-9]/g, "").slice(0, PIN_LENGTH))
                }
                inputMode="numeric"
                autoComplete="new-password"
              />
            </div>
          </>
        )}

        {step === 3 && (
          <>
            <dl className="flex flex-col gap-2 rounded-xl border border-border-subtle bg-bg-surface p-4 text-sm">
              <div className="flex justify-between gap-4">
                <dt className="text-text-secondary">Toko</dt>
                <dd className="font-semibold">{storeName}</dd>
              </div>
              <div className="flex justify-between gap-4">
                <dt className="text-text-secondary">Pemilik</dt>
                <dd className="font-semibold">{ownerName}</dd>
              </div>
              <div className="flex justify-between gap-4">
                <dt className="text-text-secondary">Kas Tunai</dt>
                <dd className="numeric font-semibold">{formatRupiah(cash)}</dd>
              </div>
              <div className="flex justify-between gap-4">
                <dt className="text-text-secondary">Bank / QRIS</dt>
                <dd className="numeric font-semibold">{formatRupiah(bank)}</dd>
              </div>
              <div className="flex justify-between gap-4">
                <dt className="text-text-secondary">Kertas struk</dt>
                <dd className="numeric font-semibold">{paperWidthMm} mm</dd>
              </div>
            </dl>
            <label className="flex items-center gap-3 rounded-xl border border-border-subtle bg-bg-surface p-4 opacity-70">
              <input type="checkbox" disabled className="h-5 w-5 accent-[#0F766E]" />
              <span className="text-sm font-medium leading-5 text-text-secondary">
                Muat data contoh — belum didefinisikan di dokumen v1.0.0, menyusul.
              </span>
            </label>
          </>
        )}
      </div>

      {error !== null && (
        <p role="alert" className="mt-4 rounded-xl border border-status-danger bg-bg-surface p-3 text-sm font-medium text-status-danger">
          {error}
        </p>
      )}

      <div className="mt-auto flex gap-2 pt-8">
        {step > 0 && (
          <button
            type="button"
            onClick={() => {
              setError(null);
              setStep((s) => s - 1);
            }}
            className="min-h-12 flex-1 rounded-xl border border-border-subtle bg-bg-surface text-sm font-semibold"
          >
            Kembali
          </button>
        )}
        {step < STEPS.length - 1 ? (
          <button
            type="button"
            onClick={next}
            className="min-h-12 flex-1 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary"
          >
            Lanjut
          </button>
        ) : (
          <button
            type="button"
            onClick={submit}
            disabled={submitting}
            className="min-h-12 flex-1 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary disabled:opacity-60"
          >
            {submitting ? "Menyimpan…" : "Selesai & Masuk ke Aplikasi"}
          </button>
        )}
      </div>
    </div>
  );
}
