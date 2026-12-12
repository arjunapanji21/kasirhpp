// Rupiah formatting. Amounts stay integers (i64) end to end; formatting
// only happens at the display edge. Negatives render with the sign in
// front ("-Rp 22.000"), never "Rp -22.000" — the M6 build showed the
// wrong order on the Laporan screen (Arjuna's device screenshots).
//
// A non-finite value must never reach the screen as "Rp NaN" (M8: the
// sale detail showed exactly that when the frontend read IPC fields
// the Rust JSON never sent, so formatRupiah got undefined). The
// fallback is "—", the app's established placeholder for "no value"
// (SettingsPage already uses it for empty fields) — it states that
// the figure is missing instead of inventing a number. The underlying
// contract bug still needs fixing at its source; this guard only stops
// it from ever looking like a real amount on screen again.
export function formatRupiah(amount: number | null | undefined): string {
  if (typeof amount !== "number" || !Number.isFinite(amount)) return "—";
  const sign = amount < 0 ? "-" : "";
  return `${sign}Rp ${new Intl.NumberFormat("id-ID").format(Math.abs(amount))}`;
}

export function parseRupiahInput(value: string): number {
  const digits = value.replace(/[^0-9]/g, "");
  if (digits === "") return 0;
  const parsed = Number.parseInt(digits, 10);
  return Number.isSafeInteger(parsed) ? parsed : 0;
}
