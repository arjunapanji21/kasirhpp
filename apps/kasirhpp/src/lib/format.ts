// Rupiah formatting. Amounts stay integers (i64) end to end; formatting
// only happens at the display edge.
export function formatRupiah(amount: number): string {
  return `Rp ${new Intl.NumberFormat("id-ID").format(amount)}`;
}

export function parseRupiahInput(value: string): number {
  const digits = value.replace(/[^0-9]/g, "");
  if (digits === "") return 0;
  const parsed = Number.parseInt(digits, 10);
  return Number.isSafeInteger(parsed) ? parsed : 0;
}
