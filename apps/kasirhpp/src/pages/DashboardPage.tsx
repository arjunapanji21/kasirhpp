// Dashboard (M7, tab pertama Owner): ringkasan toko hari ini dari
// perintah IPC yang sudah ada — tidak ada angka karangan. Penjualan dan
// laba kotor hari ini dari daftar penjualan + Laba Rugi hari ini, saldo
// kas dari Arus Kas hari ini, produk margin rendah dan bahan stok rendah
// dari master HPP. Bila belum ada data, kartu menampilkan status kosong
// yang jujur, bukan angka nol yang menyesatkan.
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  ArrowRight,
  Banknote,
  BarChart3,
  Package,
  ShoppingBag,
  TrendingUp,
  Wallet,
} from "lucide-react";
import { formatRupiah } from "../lib/format";
import {
  hppListMaterials,
  hppListProducts,
  posListSales,
  reportGetCashFlow,
  reportGetProfitLoss,
} from "../lib/ipc";
import type {
  ProductWithHpp,
  RawMaterial,
  SaleSummary,
} from "../../../../packages/shared/src/index";
import type { TabId } from "../App";

function todayIso(): string {
  const d = new Date();
  const month = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${d.getFullYear()}-${month}-${day}`;
}

function formatQty(qty: number): string {
  return Number.parseFloat(qty.toFixed(2)).toString();
}

interface DashboardPageProps {
  onNavigate: (tab: TabId) => void;
  // Laporan is no longer a tab (M8) — this opens Pengaturan > Laporan.
  onOpenReports: () => void;
}

export default function DashboardPage({ onNavigate, onOpenReports }: DashboardPageProps) {
  const [sales, setSales] = useState<SaleSummary[] | null>(null);
  const [cashBalance, setCashBalance] = useState<number | null>(null);
  const [grossProfitToday, setGrossProfitToday] = useState<number | null>(null);
  const [products, setProducts] = useState<ProductWithHpp[] | null>(null);
  const [materials, setMaterials] = useState<RawMaterial[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setError(null);
    const today = todayIso();
    try {
      const [salesList, cashFlow, profitLoss, productList, materialList] =
        await Promise.all([
          posListSales(10),
          reportGetCashFlow(today, today),
          reportGetProfitLoss(today, today),
          hppListProducts(),
          hppListMaterials(),
        ]);
      setSales(salesList);
      setCashBalance(cashFlow.closingCash);
      setGrossProfitToday(profitLoss.grossProfit);
      setProducts(productList);
      setMaterials(materialList);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Tidak dapat memuat dashboard.");
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const today = todayIso();
  const todaySales = useMemo(
    () =>
      (sales ?? []).filter((s) => s.saleDate === today && s.status === "COMPLETED"),
    [sales, today],
  );
  const salesTotalToday = todaySales.reduce((sum, s) => sum + s.grandTotalAmount, 0);
  const lowMarginProducts = useMemo(
    () => (products ?? []).filter((p) => p.lowMargin && p.recipe.length > 0),
    [products],
  );
  const lowStockMaterials = useMemo(
    () =>
      (materials ?? []).filter(
        (m) => m.stockBaseQty <= 0 || (m.minStockBaseQty > 0 && m.stockBaseQty < m.minStockBaseQty),
      ),
    [materials],
  );

  const loading =
    sales === null ||
    cashBalance === null ||
    grossProfitToday === null ||
    products === null ||
    materials === null;

  return (
    <div className="flex flex-col gap-4 px-4 pt-6">
      <div>
        <h1 className="text-xl font-bold leading-7">Dashboard</h1>
        <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
          Ringkasan toko hari ini, {today}.
        </p>
      </div>

      {error && (
        <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
          {error}
        </p>
      )}

      {loading ? (
        <div className="flex flex-col gap-3" aria-label="Memuat dashboard">
          <div className="h-24 animate-pulse rounded-xl bg-bg-subtle" />
          <div className="h-24 animate-pulse rounded-xl bg-bg-subtle" />
          <div className="h-24 animate-pulse rounded-xl bg-bg-subtle" />
        </div>
      ) : (
        <>
          <div className="grid grid-cols-2 gap-3">
            <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
              <p className="flex items-center gap-1.5 text-xs font-semibold leading-4 text-text-secondary">
                <ShoppingBag className="h-4 w-4" strokeWidth={1.75} aria-hidden />
                Penjualan Hari Ini
              </p>
              <p className="num-hero mt-2">
                {formatRupiah(salesTotalToday)}
              </p>
              <p className="mt-1 text-xs leading-4 text-text-secondary">
                {todaySales.length === 0
                  ? "Belum ada penjualan hari ini."
                  : <><span className="numeric">{todaySales.length}</span> transaksi hari ini.</>}
              </p>
            </div>
            <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
              <p className="flex items-center gap-1.5 text-xs font-semibold leading-4 text-text-secondary">
                <TrendingUp className="h-4 w-4" strokeWidth={1.75} aria-hidden />
                Laba Kotor Hari Ini
              </p>
              <p className="num-hero mt-2">
                {formatRupiah(grossProfitToday)}
              </p>
              <p className="mt-1 text-xs leading-4 text-text-secondary">
                Penjualan bersih dikurangi HPP.
              </p>
            </div>
            <div className="col-span-2 rounded-xl border border-border-subtle bg-bg-surface p-4">
              <p className="flex items-center gap-1.5 text-xs font-semibold leading-4 text-text-secondary">
                <Wallet className="h-4 w-4" strokeWidth={1.75} aria-hidden />
                Saldo Kas (Tunai + Bank)
              </p>
              <p className="num-hero mt-2">
                {formatRupiah(cashBalance)}
              </p>
              <p className="mt-1 text-xs leading-4 text-text-secondary">
                Saldo akhir kas hari ini dari jurnal.
              </p>
            </div>
          </div>

          <div className="grid grid-cols-2 gap-2">
            <button
              type="button"
              onClick={() => onNavigate("pos")}
              className="flex min-h-12 flex-col items-center justify-center gap-1 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary"
            >
              <ShoppingBag className="h-5 w-5" strokeWidth={1.75} aria-hidden />
              Kasir
            </button>
            <button
              type="button"
              onClick={() => onNavigate("products")}
              className="flex min-h-12 flex-col items-center justify-center gap-1 rounded-xl border border-border-subtle bg-bg-surface text-sm font-semibold text-text-primary"
            >
              <Package className="h-5 w-5" strokeWidth={1.75} aria-hidden />
              Tambah Produk
            </button>
            <button
              type="button"
              onClick={() => onNavigate("purchases")}
              className="flex min-h-12 flex-col items-center justify-center gap-1 rounded-xl border border-border-subtle bg-bg-surface text-sm font-semibold text-text-primary"
            >
              <Banknote className="h-5 w-5" strokeWidth={1.75} aria-hidden />
              Tambah Belanja
            </button>
            <button
              type="button"
              onClick={onOpenReports}
              className="flex min-h-12 flex-col items-center justify-center gap-1 rounded-xl border border-border-subtle bg-bg-surface text-sm font-semibold text-text-primary"
            >
              <BarChart3 className="h-5 w-5" strokeWidth={1.75} aria-hidden />
              Lihat Laporan
            </button>
          </div>

          <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
            <h2 className="text-[15px] font-semibold leading-6">Perlu Perhatian</h2>
            {lowMarginProducts.length === 0 && lowStockMaterials.length === 0 ? (
              <p className="mt-2 text-sm font-medium leading-5 text-text-secondary">
                Tidak ada produk margin rendah atau bahan stok rendah.
              </p>
            ) : (
              <ul className="mt-2 flex flex-col gap-2">
                {lowMarginProducts.slice(0, 3).map((p) => (
                  <li key={p.id}>
                    <button
                      type="button"
                      onClick={() => onNavigate("products")}
                      className="flex w-full items-center justify-between gap-2 text-left text-sm leading-5"
                    >
                      <span className="flex min-w-0 items-center gap-2">
                        <AlertTriangle
                          className="h-4 w-4 shrink-0 text-status-warning"
                          strokeWidth={1.75}
                          aria-hidden
                        />
                        <span className="truncate font-medium">
                          {p.name} — margin <span className="numeric">{p.marginPct}%</span>
                        </span>
                      </span>
                      <ArrowRight
                        className="h-4 w-4 shrink-0 text-text-secondary"
                        strokeWidth={1.75}
                        aria-hidden
                      />
                    </button>
                  </li>
                ))}
                {lowStockMaterials.slice(0, 3).map((m) => (
                  <li key={m.id}>
                    <button
                      type="button"
                      onClick={() => onNavigate("products")}
                      className="flex w-full items-center justify-between gap-2 text-left text-sm leading-5"
                    >
                      <span className="flex min-w-0 items-center gap-2">
                        <AlertTriangle
                          className="h-4 w-4 shrink-0 text-status-warning"
                          strokeWidth={1.75}
                          aria-hidden
                        />
                        <span className="truncate font-medium">
                          {m.name} — stok <span className="numeric">{formatQty(m.stockBaseQty)} {m.baseUnitLabel}</span>
                        </span>
                      </span>
                      <ArrowRight
                        className="h-4 w-4 shrink-0 text-text-secondary"
                        strokeWidth={1.75}
                        aria-hidden
                      />
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>

          <section className="rounded-xl border border-border-subtle bg-bg-surface p-4">
            <div className="flex items-center justify-between">
              <h2 className="text-[15px] font-semibold leading-6">Penjualan Terakhir</h2>
              <button
                type="button"
                onClick={() => onNavigate("pos")}
                className="text-sm font-semibold text-brand-primary"
              >
                Lihat Riwayat
              </button>
            </div>
            {(sales ?? []).length === 0 ? (
              <p className="mt-2 text-sm font-medium leading-5 text-text-secondary">
                Belum ada transaksi. Transaksi pertama akan muncul di sini.
              </p>
            ) : (
              <ul className="mt-2 flex flex-col divide-y divide-border-subtle">
                {(sales ?? []).slice(0, 5).map((sale) => (
                  <li key={sale.id} className="flex items-center justify-between gap-2 py-2 first:pt-0 last:pb-0">
                    <span className="min-w-0">
                      <span className="numeric block truncate text-sm font-semibold leading-5">
                        {sale.receiptNumber}
                      </span>
                      <span className="block text-xs leading-4 text-text-secondary">
                        {sale.saleDate} · {sale.cashierName} · <span className="numeric">{sale.itemCount}</span> item
                      </span>
                    </span>
                    <span className="numeric shrink-0 text-sm font-bold leading-5">
                      {formatRupiah(sale.grandTotalAmount)}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </section>
        </>
      )}
    </div>
  );
}
