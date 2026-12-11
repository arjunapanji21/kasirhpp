// Laporan Keuangan (M5): Laba Rugi, Arus Kas, dan Neraca dari jurnal
// double-entry saja (FR-FIN-01..03, DATABASE.md §1.2). Halaman ini tidak
// pernah menghitung dari tabel penjualan/belanja/biaya — semua angka
// datang dari perintah IPC Rust yang membaca baris jurnal.
// Filter tanggal: Hari ini / Minggu ini (Senin s.d. hari ini) / Bulan ini
// (tanggal 1 s.d. hari ini) / Kustom. Neraca memakai satu tanggal
// per-tanggal (as-of), bukan rentang.
// Ekspor (FR-FIN-04, P1): CSV nyata dari Rust (RFC 4180, Rupiah bilangan
// bulat) — Unduh atau Salin. PDF tidak dibuat sebagai file: tombol Cetak
// membuka dialog print sistem dan pengguna memilih Simpan sebagai PDF.
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Copy,
  Download,
  FileText,
  Printer,
  Scale,
} from "lucide-react";
import { formatRupiah } from "../lib/format";
import {
  reportExportCsv,
  reportGetBalanceSheet,
  reportGetCashFlow,
  reportGetProfitLoss,
} from "../lib/ipc";
import type {
  BalanceSheetReport,
  CashFlowReport,
  ProfitLossReport,
  ReportKind,
} from "../../../../packages/shared/src/index";

type ReportTab = "profit_loss" | "cash_flow" | "balance_sheet";
type Preset = "today" | "week" | "month" | "custom";

function todayIso(): string {
  const d = new Date();
  const month = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${d.getFullYear()}-${month}-${day}`;
}

function isoOf(d: Date): string {
  const month = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${d.getFullYear()}-${month}-${day}`;
}

function mondayIso(): string {
  const d = new Date();
  // ISO week starts Monday; Sunday (getDay 0) belongs to the week that
  // started 6 days earlier.
  const offset = (d.getDay() + 6) % 7;
  d.setDate(d.getDate() - offset);
  return isoOf(d);
}

function firstOfMonthIso(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-01`;
}

function presetLabel(preset: Preset, start: string, end: string, asOf: string, kind: ReportTab): string {
  if (kind === "balance_sheet") {
    return `Per ${asOf}`;
  }
  if (preset === "today") return `Hari ini, ${start}`;
  if (preset === "week") return `Minggu ini, ${start} s.d. ${end}`;
  if (preset === "month") return `Bulan ini, ${start} s.d. ${end}`;
  return `${start} s.d. ${end}`;
}

function moneyClass(amount: number): string {
  if (amount < 0) return "text-status-danger";
  return "";
}

function Row({
  label,
  amount,
  bold,
  sub,
}: {
  label: string;
  amount: number;
  bold?: boolean;
  sub?: string;
}) {
  return (
    <div className="flex items-baseline justify-between gap-3 py-2">
      <div>
        <p className={`text-sm leading-5 ${bold ? "font-bold" : "font-medium"}`}>{label}</p>
        {sub ? (
          <p className="mt-0.5 text-xs leading-4 text-text-secondary">{sub}</p>
        ) : null}
      </div>
      <p className={`numeric shrink-0 text-sm leading-5 ${bold ? "font-bold" : "font-semibold"} ${moneyClass(amount)}`}>
        {formatRupiah(amount)}
      </p>
    </div>
  );
}

function SectionTitle({ children }: { children: string }) {
  return (
    <h3 className="mt-4 border-t border-border-subtle pt-4 text-[15px] font-bold leading-6 first:mt-0 first:border-t-0 first:pt-0">
      {children}
    </h3>
  );
}

export default function ReportsPage() {
  const [tab, setTab] = useState<ReportTab>("profit_loss");
  const [preset, setPreset] = useState<Preset>("month");
  const [customStart, setCustomStart] = useState(firstOfMonthIso());
  const [customEnd, setCustomEnd] = useState(todayIso());
  const [customAsOf, setCustomAsOf] = useState(todayIso());
  const [pl, setPl] = useState<ProfitLossReport | null>(null);
  const [cf, setCf] = useState<CashFlowReport | null>(null);
  const [bs, setBs] = useState<BalanceSheetReport | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [exportMessage, setExportMessage] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);

  const range = useMemo(() => {
    const today = todayIso();
    if (preset === "today") return { start: today, end: today };
    if (preset === "week") return { start: mondayIso(), end: today };
    if (preset === "month") return { start: firstOfMonthIso(), end: today };
    return { start: customStart, end: customEnd };
  }, [preset, customStart, customEnd]);

  const asOf = preset === "custom" ? customAsOf : todayIso();

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    setExportMessage(null);
    try {
      if (tab === "profit_loss") {
        setPl(await reportGetProfitLoss(range.start, range.end));
      } else if (tab === "cash_flow") {
        setCf(await reportGetCashFlow(range.start, range.end));
      } else {
        setBs(await reportGetBalanceSheet(asOf));
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : "Laporan gagal dimuat.");
    } finally {
      setLoading(false);
    }
  }, [tab, range, asOf]);

  useEffect(() => {
    void load();
  }, [load]);

  const exportKind: ReportKind = tab;

  async function handleExportCsv(download: boolean) {
    setExporting(true);
    setExportMessage(null);
    try {
      const result = await reportExportCsv({
        reportKind: exportKind,
        startDate: range.start,
        endDate: range.end,
        asOfDate: asOf,
      });
      if (download) {
        const blob = new Blob([result.csv], { type: "text/csv;charset=utf-8" });
        const url = URL.createObjectURL(blob);
        const anchor = document.createElement("a");
        anchor.href = url;
        anchor.download = result.fileName;
        document.body.appendChild(anchor);
        anchor.click();
        anchor.remove();
        window.setTimeout(() => URL.revokeObjectURL(url), 1000);
        setExportMessage(`CSV tersimpan sebagai ${result.fileName}.`);
      } else {
        await navigator.clipboard.writeText(result.csv);
        setExportMessage("CSV disalin ke clipboard.");
      }
    } catch (e) {
      setExportMessage(
        e instanceof Error ? `Ekspor gagal: ${e.message}` : "Ekspor CSV gagal.",
      );
    } finally {
      setExporting(false);
    }
  }

  const periodText = presetLabel(preset, range.start, range.end, asOf, tab);
  const emptyNote =
    tab === "profit_loss"
      ? pl !== null && pl.journalCount === 0
      : tab === "cash_flow"
        ? cf !== null && cf.rows.length === 0 && cf.openingCash === 0
        : false;

  return (
    <div className="flex flex-col gap-4 px-4 pb-24 pt-4">
      <header>
        <h1 className="text-xl font-bold leading-7">Laporan</h1>
        <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
          Laba Rugi, Arus Kas, dan Neraca dari jurnal double-entry.
        </p>
      </header>

      <div className="no-print flex flex-col gap-3">
        <div
          role="tablist"
          aria-label="Jenis laporan"
          className="flex gap-1 rounded-xl bg-bg-subtle p-1"
        >
          {(
            [
              { id: "profit_loss", label: "Laba Rugi" },
              { id: "cash_flow", label: "Arus Kas" },
              { id: "balance_sheet", label: "Neraca" },
            ] as Array<{ id: ReportTab; label: string }>
          ).map(({ id, label }) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={tab === id}
              onClick={() => setTab(id)}
              className={`min-h-10 flex-1 rounded-lg px-2 text-sm font-semibold ${
                tab === id
                  ? "bg-brand-primary text-brand-on-primary"
                  : "text-text-secondary"
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <div
          role="tablist"
          aria-label="Periode laporan"
          className="flex gap-1 rounded-xl bg-bg-subtle p-1"
        >
          {(
            [
              { id: "today", label: "Hari ini" },
              { id: "week", label: "Minggu ini" },
              { id: "month", label: "Bulan ini" },
              { id: "custom", label: "Kustom" },
            ] as Array<{ id: Preset; label: string }>
          ).map(({ id, label }) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={preset === id}
              onClick={() => setPreset(id)}
              className={`min-h-10 flex-1 rounded-lg px-2 text-sm font-semibold ${
                preset === id
                  ? "bg-brand-primary text-brand-on-primary"
                  : "text-text-secondary"
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        {preset === "custom" && tab === "balance_sheet" ? (
          <label className="block">
            <span className="text-xs font-semibold leading-4 text-text-secondary">
              Per tanggal
            </span>
            <span className="mt-1 flex min-h-12 items-center rounded-xl border border-border-subtle bg-bg-surface focus-within:border-brand-primary">
              <input
                type="date"
                value={customAsOf}
                onChange={(e) => setCustomAsOf(e.target.value)}
                className="numeric w-full bg-transparent px-3 text-sm font-medium text-text-primary outline-none"
              />
            </span>
          </label>
        ) : null}

        {preset === "custom" && tab !== "balance_sheet" ? (
          <div className="grid grid-cols-2 gap-3">
            <label className="block">
              <span className="text-xs font-semibold leading-4 text-text-secondary">
                Dari tanggal
              </span>
              <span className="mt-1 flex min-h-12 items-center rounded-xl border border-border-subtle bg-bg-surface focus-within:border-brand-primary">
                <input
                  type="date"
                  value={customStart}
                  onChange={(e) => setCustomStart(e.target.value)}
                  className="numeric w-full bg-transparent px-3 text-sm font-medium text-text-primary outline-none"
                />
              </span>
            </label>
            <label className="block">
              <span className="text-xs font-semibold leading-4 text-text-secondary">
                Sampai tanggal
              </span>
              <span className="mt-1 flex min-h-12 items-center rounded-xl border border-border-subtle bg-bg-surface focus-within:border-brand-primary">
                <input
                  type="date"
                  value={customEnd}
                  onChange={(e) => setCustomEnd(e.target.value)}
                  className="numeric w-full bg-transparent px-3 text-sm font-medium text-text-primary outline-none"
                />
              </span>
            </label>
          </div>
        ) : null}
      </div>

      <p className="text-xs font-semibold leading-4 text-text-secondary">
        Periode: <span className="numeric">{periodText}</span>
      </p>

      {loading ? (
        <div className="flex flex-col gap-3" aria-busy="true">
          {[0, 1, 2].map((i) => (
            <div
              key={i}
              className="h-24 animate-pulse rounded-xl border border-border-subtle bg-bg-surface"
            />
          ))}
        </div>
      ) : error ? (
        <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
          <p className="flex items-start gap-2 text-sm font-semibold leading-5">
            <AlertTriangle
              className="mt-0.5 h-4 w-4 shrink-0 text-status-danger"
              strokeWidth={1.75}
              aria-hidden
            />
            Laporan gagal dimuat
          </p>
          <p role="alert" className="mt-1 text-sm font-medium leading-5 text-text-secondary">
            {error}
          </p>
          <button
            type="button"
            onClick={() => void load()}
            className="mt-3 flex min-h-12 w-full items-center justify-center rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary"
          >
            Coba Lagi
          </button>
        </div>
      ) : (
        <div id="print-area" className="rounded-xl border border-border-subtle bg-bg-surface p-4">
          {tab === "profit_loss" && pl ? (
            <>
              <div className="print-only hidden">
                <p className="text-base font-bold leading-6">Laporan Laba Rugi</p>
                <p className="numeric mt-0.5 text-xs leading-4 text-text-secondary">
                  {periodText}
                </p>
              </div>
              <div className="flex items-baseline justify-between gap-3">
                <div>
                  <p className="text-sm font-medium leading-5 text-text-secondary">
                    Laba Bersih
                  </p>
                  <p
                    className={`numeric mt-1 text-xl font-bold leading-7 ${moneyClass(pl.netProfit)}`}
                  >
                    {formatRupiah(pl.netProfit)}
                  </p>
                </div>
                <p className="numeric text-sm font-semibold leading-5 text-text-secondary">
                  Margin {pl.netMarginPct}%
                </p>
              </div>
              <SectionTitle>Pendapatan</SectionTitle>
              <Row label="Penjualan Kotor" amount={pl.grossSales} />
              <Row label="Diskon Penjualan" amount={-pl.discounts} sub="4102 Potongan / Diskon Penjualan" />
              <Row label="Pendapatan Bersih" amount={pl.netRevenue} bold />
              <SectionTitle>HPP &amp; Laba Kotor</SectionTitle>
              <Row label="HPP Terjual" amount={-pl.cogs} sub="5101 Harga Pokok Penjualan" />
              <Row
                label="Laba Kotor"
                amount={pl.grossProfit}
                bold
                sub={`Margin kotor ${pl.grossMarginPct}%`}
              />
              <SectionTitle>Biaya Operasional</SectionTitle>
              {pl.overhead.length === 0 ? (
                <p className="py-2 text-sm font-medium leading-5 text-text-secondary">
                  Tidak ada biaya operasional pada periode ini.
                </p>
              ) : (
                pl.overhead.map((line) => (
                  <Row
                    key={line.accountCode}
                    label={line.accountName}
                    amount={-line.amount}
                    sub={line.accountCode}
                  />
                ))
              )}
              <Row label="Total Biaya Operasional" amount={-pl.totalOverhead} bold />
              <SectionTitle>Hasil</SectionTitle>
              <Row label="Laba Bersih" amount={pl.netProfit} bold sub={`Margin bersih ${pl.netMarginPct}%`} />
              <p className="mt-3 text-xs leading-4 text-text-secondary">
                <span className="numeric">{pl.journalCount}</span> jurnal pada periode ini.
              </p>
            </>
          ) : null}

          {tab === "cash_flow" && cf ? (
            <>
              <div className="print-only hidden">
                <p className="text-base font-bold leading-6">Laporan Arus Kas</p>
                <p className="numeric mt-0.5 text-xs leading-4 text-text-secondary">
                  {periodText}
                </p>
              </div>
              <div className="grid grid-cols-2 gap-3">
                <div className="rounded-xl bg-bg-subtle p-3">
                  <p className="text-xs font-semibold leading-4 text-text-secondary">
                    Saldo Awal
                  </p>
                  <p className="numeric mt-1 text-[15px] font-bold leading-6">
                    {formatRupiah(cf.openingCash)}
                  </p>
                </div>
                <div className="rounded-xl bg-bg-subtle p-3">
                  <p className="text-xs font-semibold leading-4 text-text-secondary">
                    Saldo Akhir
                  </p>
                  <p className="numeric mt-1 text-[15px] font-bold leading-6">
                    {formatRupiah(cf.closingCash)}
                  </p>
                </div>
              </div>
              {cf.accounts.map((account) => (
                <Row
                  key={account.accountCode}
                  label={account.accountName}
                  amount={account.closing}
                  sub={`Awal ${formatRupiah(account.opening)} · Masuk ${formatRupiah(account.inflow)} · Keluar ${formatRupiah(account.outflow)}`}
                />
              ))}
              <SectionTitle>Arus Kas Operasional</SectionTitle>
              {cf.rows.filter((r) => r.category === "OPERATING").length === 0 ? (
                <p className="py-2 text-sm font-medium leading-5 text-text-secondary">
                  Tidak ada arus kas operasional pada periode ini.
                </p>
              ) : (
                cf.rows
                  .filter((r) => r.category === "OPERATING")
                  .map((row) => (
                    <div key={row.sourceType}>
                      <Row
                        label={row.sourceLabel}
                        amount={row.netFlow}
                        sub={`Masuk ${formatRupiah(row.inflow)} · Keluar ${formatRupiah(row.outflow)}`}
                      />
                    </div>
                  ))
              )}
              <SectionTitle>Arus Kas Permodalan</SectionTitle>
              {cf.rows.filter((r) => r.category === "FINANCING").length === 0 ? (
                <p className="py-2 text-sm font-medium leading-5 text-text-secondary">
                  Tidak ada arus kas permodalan pada periode ini.
                </p>
              ) : (
                cf.rows
                  .filter((r) => r.category === "FINANCING")
                  .map((row) => (
                    <div key={row.sourceType}>
                      <Row
                        label={row.sourceLabel}
                        amount={row.netFlow}
                        sub={`Masuk ${formatRupiah(row.inflow)} · Keluar ${formatRupiah(row.outflow)}`}
                      />
                    </div>
                  ))
              )}
              <SectionTitle>Hasil</SectionTitle>
              <Row label="Total Masuk" amount={cf.totalInflow} />
              <Row label="Total Keluar" amount={-cf.totalOutflow} />
              <Row label="Arus Kas Bersih" amount={cf.netFlow} bold />
            </>
          ) : null}

          {tab === "balance_sheet" && bs ? (
            <>
              <div className="print-only hidden">
                <p className="text-base font-bold leading-6">Neraca</p>
                <p className="numeric mt-0.5 text-xs leading-4 text-text-secondary">
                  {periodText}
                </p>
              </div>
              <div className="flex items-center justify-between gap-3">
                <p className="text-sm font-semibold leading-5">
                  {bs.balanced ? "Seimbang" : "Tidak Seimbang"}
                </p>
                <span
                  className={`rounded-full px-2 py-1 text-[11px] font-bold uppercase leading-4 ${
                    bs.balanced
                      ? "bg-bg-subtle text-status-profit"
                      : "bg-bg-subtle text-status-danger"
                  }`}
                >
                  {bs.balanced ? "Balanced" : "Selisih"}
                </span>
              </div>
              {!bs.balanced ? (
                <p role="alert" className="mt-2 text-sm font-medium leading-5 text-status-danger">
                  Selisih <span className="numeric">{formatRupiah(bs.discrepancy)}</span> antara
                  Aset dan Kewajiban + Ekuitas. Ini menandakan jurnal yang tidak berimbang —
                  periksa riwayat jurnal sebelum memakai laporan ini.
                </p>
              ) : null}
              <SectionTitle>Aset</SectionTitle>
              {bs.assets.map((row) => (
                <Row
                  key={row.accountCode}
                  label={row.accountName}
                  amount={row.balance}
                  sub={row.accountCode}
                />
              ))}
              <Row label="Total Aset" amount={bs.totalAssets} bold />
              <SectionTitle>Kewajiban</SectionTitle>
              {bs.liabilities.length === 0 ? (
                <p className="py-2 text-sm font-medium leading-5 text-text-secondary">
                  Tidak ada kewajiban tercatat.
                </p>
              ) : (
                bs.liabilities.map((row) => (
                  <Row
                    key={row.accountCode}
                    label={row.accountName}
                    amount={row.balance}
                    sub={row.accountCode}
                  />
                ))
              )}
              <Row label="Total Kewajiban" amount={bs.totalLiabilities} bold />
              <SectionTitle>Ekuitas</SectionTitle>
              {bs.equityAccounts.map((row) => (
                <Row
                  key={row.accountCode}
                  label={row.accountName}
                  amount={row.balance}
                  sub={row.accountCode}
                />
              ))}
              <Row
                label="Laba Ditahan"
                amount={bs.retainedEarnings}
                sub="Laba bersih periode sebelum bulan berjalan"
              />
              <Row
                label="Laba Periode Berjalan"
                amount={bs.currentPeriodProfit}
                sub="Laba bersih bulan berjalan s.d. tanggal neraca"
              />
              <Row label="Total Ekuitas" amount={bs.totalEquity} bold />
              <SectionTitle>Hasil</SectionTitle>
              <Row
                label="Total Kewajiban dan Ekuitas"
                amount={bs.totalLiabilitiesAndEquity}
                bold
              />
            </>
          ) : null}
        </div>
      )}

      {emptyNote ? (
        <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
          <p className="flex items-start gap-2 text-sm font-semibold leading-5">
            <FileText
              className="mt-0.5 h-4 w-4 shrink-0"
              strokeWidth={1.75}
              aria-hidden
            />
            Belum ada transaksi pada periode ini
          </p>
          <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
            Laporan menampilkan angka nol. Catat penjualan, belanja, atau biaya
            terlebih dahulu, atau pilih periode lain.
          </p>
        </div>
      ) : null}

      {!loading && !error ? (
        <div className="no-print flex flex-col gap-2">
          <div className="grid grid-cols-2 gap-2">
            <button
              type="button"
              disabled={exporting}
              onClick={() => void handleExportCsv(true)}
              className="flex min-h-12 items-center justify-center gap-1 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary disabled:opacity-50"
            >
              <Download className="h-5 w-5" strokeWidth={1.75} aria-hidden />
              Unduh CSV
            </button>
            <button
              type="button"
              disabled={exporting}
              onClick={() => void handleExportCsv(false)}
              className="flex min-h-12 items-center justify-center gap-1 rounded-xl border border-border-subtle bg-bg-surface text-sm font-semibold disabled:opacity-50"
            >
              <Copy className="h-5 w-5" strokeWidth={1.75} aria-hidden />
              Salin CSV
            </button>
          </div>
          <button
            type="button"
            onClick={() => window.print()}
            className="flex min-h-12 w-full items-center justify-center gap-1 rounded-xl border border-border-subtle bg-bg-surface text-sm font-semibold"
          >
            <Printer className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            Cetak / Simpan PDF
          </button>
          <p className="flex items-start gap-2 text-xs leading-4 text-text-secondary">
            <Scale className="mt-0.5 h-4 w-4 shrink-0" strokeWidth={1.75} aria-hidden />
            PDF dibuat lewat dialog print sistem (pilih Simpan sebagai PDF).
            CSV memakai format standar dengan Rupiah sebagai bilangan bulat.
          </p>
          {exportMessage ? (
            <p role="status" className="text-sm font-medium leading-5">
              {exportMessage}
            </p>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
