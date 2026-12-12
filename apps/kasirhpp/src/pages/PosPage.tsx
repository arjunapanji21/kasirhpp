// POS (M4): katalog, keranjang, pembayaran Tunai/QRIS/Transfer, cetak struk
// thermal, dan riwayat transaksi. Semua angka datang dari IPC Rust; halaman
// ini tidak pernah mengarang produk, harga, atau struk. Pembayaran tunai
// menghitung kembalian; QRIS/Transfer lunas pas tanpa kembalian. Cetak
// struk memakai printer thermal yang terpasang; bila tidak ada printer,
// perintahnya gagal jujur (PRINTER_DISCONNECTED) dan pengguna memakai
// Bagikan sebagai gantinya.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Banknote,
  CheckCircle2,
  ChevronRight,
  Landmark,
  Minus,
  Plus,
  Printer,
  QrCode,
  ReceiptText,
  Search,
  Share2,
  ShoppingCart,
  Trash2,
  Undo2,
} from "lucide-react";
import Sheet from "../components/Sheet";
import ProductPhoto from "../components/ProductPhoto";
import { formatRupiah, parseRupiahInput } from "../lib/format";
import {
  hppListCategories,
  hppListProducts,
  posCommitSale,
  posGetSale,
  posListCategories,
  posListProducts,
  posListSales,
  posVoidSale,
  printerPrintReceipt,
  printerReceiptText,
} from "../lib/ipc";
import type {
  PaymentMethod,
  PosCheckoutInput,
  PosProduct,
  ProductCategory,
  SaleDetail,
  SaleSummary,
} from "../../../../packages/shared/src/index";

// What a POS product card needs. `recipeCount` / `lowMargin` are
// Owner-only display hints for the margin pills — they are only ever
// filled from the Owner's `hpp_list_products` response, never from the
// cashier-safe `pos_list_products` payload, so a cashier never sees a
// margin signal (M10).
interface PosCatalogProduct extends PosProduct {
  recipeCount?: number;
  lowMargin?: boolean;
}

type Segment = "kasir" | "riwayat";

const PAYMENT_METHODS: Array<{ id: PaymentMethod; label: string }> = [
  { id: "CASH", label: "Tunai" },
  { id: "QRIS", label: "QRIS" },
  { id: "TRANSFER", label: "Transfer" },
];

const DENOMINATIONS = [10_000, 20_000, 50_000, 100_000];

function paymentLabel(method: PaymentMethod): string {
  if (method === "CASH") return "Tunai";
  if (method === "QRIS") return "QRIS";
  return "Transfer";
}

function newRequestId(): string {
  if (typeof crypto !== "undefined" && "randomUUID" in crypto) {
    return crypto.randomUUID();
  }
  return `req-${Date.now()}-${Math.floor(Math.random() * 1_000_000_000)}`;
}

// Tauri menolak perintah dengan objek error { code, message } yang
// diserialisasi, bukan instance Error — baca pesannya dari bentuk apa pun.
function ipcErrorMessage(err: unknown): string {
  if (err instanceof Error) return err.message;
  if (typeof err === "string" && err.length > 0) return err;
  if (typeof err === "object" && err !== null && "message" in err) {
    const message = (err as { message: unknown }).message;
    if (typeof message === "string" && message.length > 0) return message;
  }
  return "Terjadi kesalahan.";
}

function Pill({ tone, label }: { tone: "profit" | "warning" | "muted"; label: string }) {
  const toneClass =
    tone === "profit"
      ? "text-status-profit"
      : tone === "warning"
        ? "text-status-warning"
        : "text-text-secondary";
  return (
    <span
      className={`inline-block whitespace-nowrap rounded-full bg-bg-subtle px-2 py-0.5 text-[11px] font-semibold uppercase leading-4 tracking-wide ${toneClass}`}
    >
      {label}
    </span>
  );
}

// showManageHint: only the Owner can add products, so only the Owner
// sees the "add more products" hint under a small catalog. Cashiers see
// the grid as-is — no fake products are ever shown to fill it.
// isOwner: the Owner keeps the full `hpp_list_products` catalog (with
// margin pills); a Cashier loads the cashier-safe `pos_list_products`
// catalog instead — the old code called the Owner-only command for both
// roles, so a logged-in cashier could not load the catalog at all (M10
// fix for the latent M9 bug).
export default function PosPage({
  showManageHint = false,
  isOwner = false,
}: {
  showManageHint?: boolean;
  isOwner?: boolean;
}) {
  const [segment, setSegment] = useState<Segment>("kasir");
  const [products, setProducts] = useState<PosCatalogProduct[] | null>(null);
  const [categories, setCategories] = useState<ProductCategory[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [categoryId, setCategoryId] = useState<string | null>(null);
  const [cart, setCart] = useState<Record<string, number>>({});
  const [cartOpen, setCartOpen] = useState(false);
  const [paymentOpen, setPaymentOpen] = useState(false);
  const [discountAmount, setDiscountAmount] = useState(0);
  const [paymentMethod, setPaymentMethod] = useState<PaymentMethod>("CASH");
  const [amountTendered, setAmountTendered] = useState(0);
  const [paying, setPaying] = useState(false);
  const [payError, setPayError] = useState<string | null>(null);
  const [completedSale, setCompletedSale] = useState<SaleDetail | null>(null);
  const [printNote, setPrintNote] = useState<string | null>(null);
  const [shareNote, setShareNote] = useState<string | null>(null);
  const [printing, setPrinting] = useState(false);
  const [sales, setSales] = useState<SaleSummary[] | null>(null);
  const [salesError, setSalesError] = useState<string | null>(null);
  const [selectedSale, setSelectedSale] = useState<SaleDetail | null>(null);
  const [voiding, setVoiding] = useState(false);
  const [voidReason, setVoidReason] = useState("");
  const [voidError, setVoidError] = useState<string | null>(null);
  const requestIdRef = useRef<string>(newRequestId());

  const loadCatalog = useCallback(async () => {
    setError(null);
    try {
      if (isOwner) {
        // Owner path unchanged: full list with HPP data, mapped down
        // to the card fields (margin pills stay Owner-only).
        const [full, c] = await Promise.all([hppListProducts(), hppListCategories()]);
        setProducts(
          full.map((p) => ({
            id: p.id,
            categoryId: p.categoryId,
            categoryName: p.categoryName,
            name: p.name,
            sellingPrice: p.sellingPrice,
            isActive: p.isActive,
            photoPath: p.photoPath,
            recipeCount: p.recipe.length,
            lowMargin: p.lowMargin,
          })),
        );
        setCategories(c);
      } else {
        // Cashier path (M10): cashier-safe catalog — no HPP, cost,
        // recipe, or margin field anywhere in the payload.
        const [p, c] = await Promise.all([posListProducts(), posListCategories()]);
        setProducts(p);
        setCategories(c);
      }
    } catch (err) {
      setError(ipcErrorMessage(err));
    }
  }, [isOwner]);

  const loadSales = useCallback(async () => {
    setSalesError(null);
    try {
      setSales(await posListSales(100));
    } catch (err) {
      setSalesError(ipcErrorMessage(err));
    }
  }, []);

  useEffect(() => {
    void loadCatalog();
  }, [loadCatalog]);

  useEffect(() => {
    if (segment === "riwayat") void loadSales();
  }, [segment, loadSales]);

  const productById = useMemo(() => {
    const map = new Map<string, PosCatalogProduct>();
    for (const p of products ?? []) map.set(p.id, p);
    return map;
  }, [products]);

  const cartLines = useMemo(() => {
    return Object.entries(cart)
      .map(([productId, qty]) => ({ product: productById.get(productId), qty }))
      .filter((line): line is { product: PosCatalogProduct; qty: number } => line.product !== undefined && line.qty > 0);
  }, [cart, productById]);

  const cartCount = cartLines.reduce((sum, line) => sum + line.qty, 0);
  const subtotal = cartLines.reduce((sum, line) => sum + line.qty * line.product.sellingPrice, 0);
  const discount = Math.min(Math.max(discountAmount, 0), subtotal);
  const grandTotal = subtotal - discount;

  const filteredProducts = useMemo(() => {
    const query = search.trim().toLowerCase();
    return (products ?? [])
      .filter((p) => p.isActive)
      .filter((p) => categoryId === null || p.categoryId === categoryId)
      .filter((p) => query === "" || p.name.toLowerCase().includes(query));
  }, [products, search, categoryId]);

  function addToCart(productId: string) {
    setCart((prev) => ({ ...prev, [productId]: (prev[productId] ?? 0) + 1 }));
  }

  function setQty(productId: string, qty: number) {
    setCart((prev) => {
      if (qty <= 0) {
        const next = { ...prev };
        delete next[productId];
        return next;
      }
      return { ...prev, [productId]: qty };
    });
  }

  function startNewSale() {
    setCart({});
    setDiscountAmount(0);
    setPaymentMethod("CASH");
    setAmountTendered(0);
    setPayError(null);
    setPrintNote(null);
    setShareNote(null);
    setCompletedSale(null);
    requestIdRef.current = newRequestId();
  }

  function openPayment() {
    setPayError(null);
    setAmountTendered(grandTotal);
    setCartOpen(false);
    setPaymentOpen(true);
  }

  const tendered = paymentMethod === "CASH" ? amountTendered : grandTotal;
  const change = paymentMethod === "CASH" ? Math.max(tendered - grandTotal, 0) : 0;
  const cashShort = paymentMethod === "CASH" && tendered < grandTotal;

  async function handlePay() {
    if (cartLines.length === 0 || paying) return;
    setPaying(true);
    setPayError(null);
    const input: PosCheckoutInput = {
      items: cartLines.map((line) => ({
        productId: line.product.id,
        qty: line.qty,
        unitPrice: line.product.sellingPrice,
      })),
      discountAmount: discount,
      paymentMethod,
      amountTendered: tendered,
      autoPrintReceipt: false,
      clientRequestId: requestIdRef.current,
    };
    try {
      const sale = await posCommitSale(input);
      setPaymentOpen(false);
      setCompletedSale(sale);
      setCart({});
    } catch (err) {
      setPayError(ipcErrorMessage(err));
    } finally {
      setPaying(false);
    }
  }

  async function handlePrint(sale: SaleDetail) {
    setPrinting(true);
    setPrintNote(null);
    try {
      const result = await printerPrintReceipt(sale.id);
      setPrintNote(`Struk ${result.receiptNumber} dikirim ke printer.`);
    } catch (err) {
      setPrintNote(ipcErrorMessage(err));
    } finally {
      setPrinting(false);
    }
  }

  async function handleShare(sale: SaleDetail) {
    setShareNote(null);
    try {
      const receipt = await printerReceiptText(sale.id);
      if (typeof navigator !== "undefined" && "share" in navigator) {
        try {
          await navigator.share({ text: receipt.text });
          setShareNote("Struk dibagikan.");
          return;
        } catch (err) {
          if (err instanceof DOMException && err.name === "AbortError") return;
        }
      }
      await navigator.clipboard.writeText(receipt.text);
      setShareNote("Tidak ada menu bagikan — struk disalin ke clipboard.");
    } catch (err) {
      setShareNote(ipcErrorMessage(err));
    }
  }

  async function openSaleDetail(summary: SaleSummary) {
    setVoidError(null);
    setVoiding(false);
    setVoidReason("");
    try {
      setSelectedSale(await posGetSale(summary.id));
    } catch (err) {
      setSalesError(ipcErrorMessage(err));
    }
  }

  async function handleVoid() {
    if (selectedSale === null || voidReason.trim() === "") {
      setVoidError("Alasan pembatalan wajib diisi.");
      return;
    }
    setVoidError(null);
    try {
      const updated = await posVoidSale({ saleId: selectedSale.id, reason: voidReason.trim() });
      setSelectedSale(updated);
      setVoiding(false);
      setVoidReason("");
      await loadSales();
    } catch (err) {
      setVoidError(ipcErrorMessage(err));
    }
  }

  const loading = products === null;

  // -------------------------------------------------------------------------
  // Success view
  // -------------------------------------------------------------------------
  if (completedSale !== null) {
    return (
      <div className="flex flex-col gap-4 px-4 pt-6">
        <div className="rounded-xl border border-border-subtle bg-bg-surface p-4 text-center">
          <CheckCircle2
            className="mx-auto h-12 w-12 text-status-profit"
            strokeWidth={1.75}
            aria-hidden
          />
          <h1 className="mt-3 text-xl font-bold leading-7">Transaksi Berhasil</h1>
          <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
            {completedSale.receiptNumber} · {paymentLabel(completedSale.paymentMethod)}
          </p>
          <p className="num-hero mt-4">
            {formatRupiah(completedSale.grandTotalAmount)}
          </p>
          {completedSale.paymentMethod === "CASH" && (
            <dl className="mt-4 flex flex-col gap-1 text-sm">
              <div className="flex justify-between">
                <dt className="font-medium text-text-secondary">Tunai</dt>
                <dd className="numeric font-semibold">
                  {formatRupiah(completedSale.amountTendered)}
                </dd>
              </div>
              <div className="flex justify-between">
                <dt className="font-medium text-text-secondary">Kembalian</dt>
                <dd className="numeric font-semibold text-status-profit">
                  {formatRupiah(completedSale.changeAmount)}
                </dd>
              </div>
            </dl>
          )}
          {printNote && (
            <p role="status" className="mt-4 text-sm font-medium leading-5 text-text-secondary">
              {printNote}
            </p>
          )}
          {shareNote && (
            <p role="status" className="mt-2 text-sm font-medium leading-5 text-text-secondary">
              {shareNote}
            </p>
          )}
        </div>

        <button
          type="button"
          disabled={printing}
          onClick={() => void handlePrint(completedSale)}
          className="flex min-h-12 w-full items-center justify-center gap-2 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary disabled:opacity-50"
        >
          <Printer className="h-5 w-5" strokeWidth={1.75} aria-hidden />
          {printing ? "Mengirim ke printer..." : "Cetak Struk"}
        </button>
        <button
          type="button"
          onClick={() => void handleShare(completedSale)}
          className="flex min-h-12 w-full items-center justify-center gap-2 rounded-xl border border-border-subtle bg-bg-surface text-sm font-semibold text-text-primary"
        >
          <Share2 className="h-5 w-5" strokeWidth={1.75} aria-hidden />
          Bagikan Struk
        </button>
        <button
          type="button"
          onClick={startNewSale}
          className="flex min-h-12 w-full items-center justify-center gap-2 rounded-xl border border-border-subtle bg-bg-surface text-sm font-semibold text-text-primary"
        >
          <ShoppingCart className="h-5 w-5" strokeWidth={1.75} aria-hidden />
          Transaksi Baru
        </button>
      </div>
    );
  }

  // -------------------------------------------------------------------------
  // Sale detail view
  // -------------------------------------------------------------------------
  if (selectedSale !== null) {
    const sale = selectedSale;
    return (
      <div className="flex flex-col gap-4 px-4 pt-6">
        <button
          type="button"
          onClick={() => setSelectedSale(null)}
          className="self-start text-sm font-semibold text-brand-primary"
        >
          &larr; Kembali ke Riwayat
        </button>
        <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
          <div className="flex items-start justify-between gap-2">
            <div>
              <h1 className="numeric text-lg font-bold leading-6">{sale.receiptNumber}</h1>
              <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
                {sale.saleDate} · Kasir {sale.cashierName}
              </p>
            </div>
            {sale.status === "VOIDED" ? (
              <Pill tone="muted" label="Dibatalkan" />
            ) : (
              <Pill tone="profit" label="Selesai" />
            )}
          </div>
          <ul className="mt-4 flex flex-col gap-3 border-t border-border-subtle pt-4">
            {sale.items.map((item) => (
              <li key={item.id} className="flex items-start justify-between gap-2 text-sm">
                <div>
                  <p className="font-semibold leading-5">{item.productName}</p>
                  <p className="numeric mt-0.5 font-medium leading-5 text-text-secondary">
                    {item.qty} x {formatRupiah(item.unitSellingPrice)}
                  </p>
                </div>
                <p className="numeric font-semibold leading-5">{formatRupiah(item.lineRevenueTotal)}</p>
              </li>
            ))}
          </ul>
          <dl className="mt-4 flex flex-col gap-1 border-t border-border-subtle pt-4 text-sm">
            <div className="flex justify-between">
              <dt className="font-medium text-text-secondary">Subtotal</dt>
              <dd className="numeric font-semibold">{formatRupiah(sale.subtotalAmount)}</dd>
            </div>
            {sale.discountAmount > 0 && (
              <div className="flex justify-between">
                <dt className="font-medium text-text-secondary">Diskon</dt>
                <dd className="numeric font-semibold">
                  -{formatRupiah(sale.discountAmount)}
                </dd>
              </div>
            )}
            <div className="flex justify-between">
              <dt className="font-semibold">Total</dt>
              <dd className="numeric font-bold">{formatRupiah(sale.grandTotalAmount)}</dd>
            </div>
            <div className="flex justify-between">
              <dt className="font-medium text-text-secondary">
                {paymentLabel(sale.paymentMethod)}
              </dt>
              <dd className="numeric font-semibold">{formatRupiah(sale.amountTendered)}</dd>
            </div>
            {sale.paymentMethod === "CASH" && (
              <div className="flex justify-between">
                <dt className="font-medium text-text-secondary">Kembalian</dt>
                <dd className="numeric font-semibold">{formatRupiah(sale.changeAmount)}</dd>
              </div>
            )}
            {/* Gross profit is Owner-only (M10): the cashier sees the
                sale totals, never the margin on it. */}
            {isOwner && (
              <div className="flex justify-between">
                <dt className="font-medium text-text-secondary">Laba kotor</dt>
                <dd className="numeric font-semibold text-status-profit">
                  {formatRupiah(sale.grossProfitAmount)}
                </dd>
              </div>
            )}
          </dl>
          {sale.status === "VOIDED" && sale.voidReason && (
            <p className="mt-4 text-sm font-medium leading-5 text-text-secondary">
              Alasan batal: {sale.voidReason}
            </p>
          )}
        </div>

        {sale.status === "COMPLETED" && (
          <>
            <button
              type="button"
              disabled={printing}
              onClick={() => void handlePrint(sale)}
              className="flex min-h-12 w-full items-center justify-center gap-2 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary disabled:opacity-50"
            >
              <Printer className="h-5 w-5" strokeWidth={1.75} aria-hidden />
              {printing ? "Mengirim ke printer..." : "Cetak Ulang"}
            </button>
            <button
              type="button"
              onClick={() => void handleShare(sale)}
              className="flex min-h-12 w-full items-center justify-center gap-2 rounded-xl border border-border-subtle bg-bg-surface text-sm font-semibold text-text-primary"
            >
              <Share2 className="h-5 w-5" strokeWidth={1.75} aria-hidden />
              Bagikan Struk
            </button>
            <button
              type="button"
              onClick={() => setVoiding(true)}
              className="flex min-h-12 w-full items-center justify-center gap-2 rounded-xl border border-status-danger bg-bg-surface text-sm font-semibold text-status-danger"
            >
              <Undo2 className="h-5 w-5" strokeWidth={1.75} aria-hidden />
              Batalkan Transaksi
            </button>
          </>
        )}
        {voiding && (
          <Sheet
            title="Batalkan Transaksi"
            onClose={() => {
              setVoiding(false);
              setVoidReason("");
              setVoidError(null);
            }}
          >
            <label className="block">
              <span className="text-xs font-semibold leading-4 text-text-secondary">
                Alasan pembatalan (wajib diisi)
              </span>
              <input
                type="text"
                value={voidReason}
                onChange={(e) => setVoidReason(e.target.value)}
                placeholder="Contoh: pelanggan salah pesan"
                className="mt-1 min-h-12 w-full rounded-xl border border-border-subtle bg-bg-surface px-3 text-sm font-medium text-text-primary outline-none focus:border-brand-primary"
              />
            </label>
            {voidError && (
              <p role="alert" className="mt-2 text-sm font-medium leading-5 text-status-danger">
                {voidError}
              </p>
            )}
            <div className="mt-3 flex gap-2">
              <button
                type="button"
                onClick={() => {
                  setVoiding(false);
                  setVoidReason("");
                  setVoidError(null);
                }}
                className="min-h-12 flex-1 rounded-xl border border-border-subtle bg-bg-surface text-sm font-semibold text-text-primary"
              >
                Urungkan
              </button>
              <button
                type="button"
                onClick={() => void handleVoid()}
                className="min-h-12 flex-1 rounded-xl border border-status-danger bg-bg-surface text-sm font-semibold text-status-danger"
              >
                Ya, Batalkan
              </button>
            </div>
            <p className="mt-2 text-xs leading-4 text-text-secondary">
              Pembatalan mengembalikan stok bahan dan membalik jurnal penjualan.
              Transaksi tetap tercatat sebagai dibatalkan.
            </p>
          </Sheet>
        )}
        {printNote && (
          <p role="status" className="text-sm font-medium leading-5 text-text-secondary">
            {printNote}
          </p>
        )}
        {shareNote && (
          <p role="status" className="text-sm font-medium leading-5 text-text-secondary">
            {shareNote}
          </p>
        )}
      </div>
    );
  }

  // -------------------------------------------------------------------------
  // Catalog + history
  // -------------------------------------------------------------------------
  return (
    <div className="flex flex-col gap-4 px-4 pt-6">
      <div>
        <h1 className="text-xl font-bold leading-7">POS</h1>
        <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
          Pilih produk, terima pembayaran, dan cetak atau bagikan struk.
        </p>
      </div>

      <div
        role="tablist"
        aria-label="Segmen POS"
        className="flex rounded-xl border border-border-subtle bg-bg-surface p-1"
      >
        {(
          [
            { id: "kasir", label: "Kasir" },
            { id: "riwayat", label: "Riwayat" },
          ] as Array<{ id: Segment; label: string }>
        ).map(({ id, label }) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={segment === id}
            onClick={() => setSegment(id)}
            className={`min-h-12 flex-1 rounded-lg text-sm font-semibold ${
              segment === id ? "bg-brand-primary text-brand-on-primary" : "text-text-secondary"
            }`}
          >
            {label}
          </button>
        ))}
      </div>

      {error && (
        <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
          {error}
        </p>
      )}

      {segment === "kasir" && (
        <>
          <label className="flex min-h-12 items-center rounded-xl border border-border-subtle bg-bg-surface px-3 focus-within:border-brand-primary">
            <Search className="h-5 w-5 shrink-0 text-text-secondary" strokeWidth={1.75} aria-hidden />
            <input
              type="search"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Cari produk..."
              aria-label="Cari produk"
              className="w-full bg-transparent px-2 text-sm font-medium text-text-primary outline-none placeholder:text-text-secondary"
            />
          </label>

          <div className="flex gap-2 overflow-x-auto pb-1" role="group" aria-label="Kategori produk">
            <button
              type="button"
              onClick={() => setCategoryId(null)}
              aria-pressed={categoryId === null}
              className={`min-h-10 shrink-0 rounded-full border px-3 text-sm font-semibold ${
                categoryId === null
                  ? "border-brand-primary bg-brand-primary text-brand-on-primary"
                  : "border-border-subtle bg-bg-surface text-text-secondary"
              }`}
            >
              Semua
            </button>
            {categories.map((category) => (
              <button
                key={category.id}
                type="button"
                onClick={() => setCategoryId(category.id)}
                aria-pressed={categoryId === category.id}
                className={`min-h-10 shrink-0 rounded-full border px-3 text-sm font-semibold ${
                  categoryId === category.id
                    ? "border-brand-primary bg-brand-primary text-brand-on-primary"
                    : "border-border-subtle bg-bg-surface text-text-secondary"
                }`}
              >
                {category.name}
              </button>
            ))}
          </div>

          {loading ? (
            <div className="grid grid-cols-2 gap-3" aria-label="Memuat produk">
              {[0, 1, 2, 3].map((i) => (
                <div key={i} className="h-28 animate-pulse rounded-xl bg-bg-subtle" />
              ))}
            </div>
          ) : filteredProducts.length === 0 ? (
            <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
              <p className="text-sm font-medium leading-5 text-text-secondary">
                {search.trim() !== "" || categoryId !== null
                  ? "Tidak ada produk yang cocok dengan pencarian ini."
                  : "Belum ada produk aktif. Tambahkan produk di tab Produk & HPP."}
              </p>
            </div>
          ) : (
            <div className="grid grid-cols-2 gap-3">
              {filteredProducts.map((product) => {
                const qtyInCart = cart[product.id] ?? 0;
                return (
                  <button
                    key={product.id}
                    type="button"
                    onClick={() => addToCart(product.id)}
                    aria-label={`Tambah ${product.name} ke keranjang`}
                    className="flex min-h-28 flex-col justify-between rounded-xl border border-border-subtle bg-bg-surface p-3 text-left"
                  >
                    <ProductPhoto
                      productId={product.id}
                      photoPath={product.photoPath}
                      alt={product.name}
                      className="mb-2 h-20 w-full rounded-lg"
                    />
                    <span className="flex flex-col gap-1">
                      <span className="text-sm font-semibold leading-5">{product.name}</span>
                      <span className="numeric text-sm font-medium leading-5 text-text-secondary">
                        {formatRupiah(product.sellingPrice)}
                      </span>
                    </span>
                    <span className="mt-2 flex items-center justify-between gap-1">
                      {/* Margin pills are Owner-only (M10): the cashier
                          catalog carries no recipe/margin data, so
                          recipeCount is undefined and no pill renders. */}
                      {product.recipeCount === undefined ? null : product.recipeCount === 0 ? (
                        <Pill tone="muted" label="Tanpa Resep" />
                      ) : product.lowMargin ? (
                        <Pill tone="warning" label="Low Margin" />
                      ) : (
                        <Pill tone="profit" label="Profit" />
                      )}
                      {qtyInCart > 0 && (
                        <span className="numeric rounded-full bg-brand-primary px-2 py-1 text-xs font-bold text-brand-on-primary">
                          ×{qtyInCart} di keranjang
                        </span>
                      )}
                    </span>
                  </button>
                );
              })}
            </div>
          )}

          {showManageHint && filteredProducts.length > 0 && filteredProducts.length < 3 && (
            <p className="mt-3 text-sm font-medium leading-5 text-text-secondary">
              Katalog baru berisi {filteredProducts.length} produk. Tambah produk
              lain di tab Produk &amp; HPP agar kasir lebih lengkap.
            </p>
          )}

          {cartCount > 0 && (
            <button
              type="button"
              onClick={() => setCartOpen(true)}
              className="fixed bottom-16 left-1/2 z-30 flex h-14 w-[calc(100%-2rem)] max-w-[448px] -translate-x-1/2 items-center justify-between gap-2 rounded-full bg-brand-primary px-4 text-brand-on-primary shadow-lg"
              aria-label={`Lihat keranjang, ${cartCount} item, total ${formatRupiah(subtotal)}`}
            >
              <span className="flex items-center gap-2 text-sm font-semibold">
                <ShoppingCart className="h-5 w-5" strokeWidth={1.75} aria-hidden />
                <span className="numeric">{cartCount}</span> item
              </span>
              <span className="flex items-center gap-2">
                <span className="numeric text-sm font-bold">{formatRupiah(subtotal)}</span>
                <span className="text-sm font-semibold">Lihat Keranjang</span>
                <ChevronRight className="h-4 w-4" strokeWidth={1.75} aria-hidden />
              </span>
            </button>
          )}
        </>
      )}

      {segment === "riwayat" && (
        <>
          {salesError && (
            <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
              {salesError}
            </p>
          )}
          {sales === null ? (
            <div className="flex flex-col gap-3" aria-label="Memuat riwayat">
              <div className="h-16 animate-pulse rounded-xl bg-bg-subtle" />
              <div className="h-16 animate-pulse rounded-xl bg-bg-subtle" />
              <div className="h-16 animate-pulse rounded-xl bg-bg-subtle" />
            </div>
          ) : sales.length === 0 ? (
            <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
              <p className="text-sm font-medium leading-5 text-text-secondary">
                Belum ada transaksi. Transaksi yang berhasil dicatat akan muncul di sini.
              </p>
            </div>
          ) : (
            <ul className="flex flex-col gap-3">
              {sales.map((sale) => (
                <li key={sale.id}>
                  <button
                    type="button"
                    onClick={() => void openSaleDetail(sale)}
                    className="flex w-full items-center justify-between gap-2 rounded-xl border border-border-subtle bg-bg-surface p-4 text-left"
                  >
                    <span className="min-w-0">
                      <span className="numeric block truncate text-sm font-semibold leading-5">
                        {sale.receiptNumber}
                      </span>
                      <span className="mt-0.5 block text-xs font-medium leading-4 text-text-secondary">
                        {sale.saleDate} · {sale.cashierName} · <span className="numeric">{sale.itemCount}</span> item ·{" "}
                        {paymentLabel(sale.paymentMethod)}
                      </span>
                    </span>
                    <span className="flex shrink-0 flex-col items-end gap-1">
                      <span className="numeric text-sm font-bold leading-5">
                        {formatRupiah(sale.grandTotalAmount)}
                      </span>
                      {sale.status === "VOIDED" ? (
                        <Pill tone="muted" label="Dibatalkan" />
                      ) : (
                        <Pill tone="profit" label="Selesai" />
                      )}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </>
      )}

      {/* Cart sheet */}
      {cartOpen && (
        <Sheet title="Keranjang" onClose={() => setCartOpen(false)}>
          {cartLines.length === 0 ? (
            <p className="text-sm font-medium leading-5 text-text-secondary">
              Keranjang masih kosong.
            </p>
          ) : (
            <>
              <ul className="flex flex-col gap-3">
                {cartLines.map((line) => (
                  <li
                    key={line.product.id}
                    className="flex items-center justify-between gap-2 rounded-xl border border-border-subtle bg-bg-surface p-3"
                  >
                    <div className="flex min-w-0 items-center gap-3">
                      <ProductPhoto
                        productId={line.product.id}
                        photoPath={line.product.photoPath}
                        alt={line.product.name}
                        className="h-12 w-12 shrink-0 rounded-lg"
                      />
                      <div className="min-w-0">
                        <p className="truncate text-sm font-semibold leading-5">
                          {line.product.name}
                        </p>
                        <p className="numeric mt-0.5 text-sm font-medium leading-5 text-text-secondary">
                          {formatRupiah(line.product.sellingPrice)}
                        </p>
                      </div>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      <button
                        type="button"
                        onClick={() => setQty(line.product.id, line.qty - 1)}
                        aria-label={`Kurangi ${line.product.name}`}
                        className="flex h-12 w-12 items-center justify-center rounded-xl border border-border-subtle bg-bg-surface"
                      >
                        <Minus className="h-5 w-5" strokeWidth={1.75} aria-hidden />
                      </button>
                      <span className="numeric w-8 text-center text-sm font-bold">
                        {line.qty}
                      </span>
                      <button
                        type="button"
                        onClick={() => setQty(line.product.id, line.qty + 1)}
                        aria-label={`Tambah ${line.product.name}`}
                        className="flex h-12 w-12 items-center justify-center rounded-xl border border-border-subtle bg-bg-surface"
                      >
                        <Plus className="h-5 w-5" strokeWidth={1.75} aria-hidden />
                      </button>
                      <button
                        type="button"
                        onClick={() => setQty(line.product.id, 0)}
                        aria-label={`Hapus ${line.product.name} dari keranjang`}
                        className="flex h-12 w-12 items-center justify-center rounded-xl border border-border-subtle bg-bg-surface text-status-danger"
                      >
                        <Trash2 className="h-5 w-5" strokeWidth={1.75} aria-hidden />
                      </button>
                    </div>
                  </li>
                ))}
              </ul>
              <div className="mt-4">
                <label className="block">
                  <span className="text-xs font-semibold leading-4 text-text-secondary">
                    Diskon (Rp)
                  </span>
                  <span className="mt-1 flex min-h-12 items-center rounded-xl border border-border-subtle bg-bg-surface focus-within:border-brand-primary">
                    <span className="pl-3 text-sm font-medium text-text-secondary">Rp</span>
                    <input
                      type="text"
                      inputMode="numeric"
                      value={discountAmount === 0 ? "" : String(discountAmount)}
                      onChange={(e) => setDiscountAmount(parseRupiahInput(e.target.value))}
                      placeholder="0"
                      aria-label="Diskon dalam Rupiah"
                      className="numeric w-full bg-transparent px-2 text-sm font-medium text-text-primary outline-none"
                    />
                  </span>
                </label>
              </div>
              <dl className="mt-4 flex flex-col gap-1 border-t border-border-subtle pt-4 text-sm">
                <div className="flex justify-between">
                  <dt className="font-medium text-text-secondary">Subtotal</dt>
                  <dd className="numeric font-semibold">{formatRupiah(subtotal)}</dd>
                </div>
                {discount > 0 && (
                  <div className="flex justify-between">
                    <dt className="font-medium text-text-secondary">Diskon</dt>
                    <dd className="numeric font-semibold">-{formatRupiah(discount)}</dd>
                  </div>
                )}
                <div className="flex justify-between">
                  <dt className="font-semibold">Total</dt>
                  <dd className="numeric font-bold">{formatRupiah(grandTotal)}</dd>
                </div>
              </dl>
              <button
                type="button"
                onClick={openPayment}
                className="mt-4 flex min-h-12 w-full items-center justify-center gap-2 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary"
              >
                <Banknote className="h-5 w-5" strokeWidth={1.75} aria-hidden />
                Bayar · <span className="numeric">{formatRupiah(grandTotal)}</span>
              </button>
            </>
          )}
        </Sheet>
      )}

      {/* Payment sheet */}
      {paymentOpen && (
        <Sheet title="Pembayaran" onClose={() => setPaymentOpen(false)}>
          <dl className="flex flex-col gap-1 text-sm">
            <div className="flex justify-between">
              <dt className="font-medium text-text-secondary">Subtotal</dt>
              <dd className="numeric font-semibold">{formatRupiah(subtotal)}</dd>
            </div>
            {discount > 0 && (
              <div className="flex justify-between">
                <dt className="font-medium text-text-secondary">Diskon</dt>
                <dd className="numeric font-semibold">-{formatRupiah(discount)}</dd>
              </div>
            )}
            <div className="flex justify-between">
              <dt className="font-semibold">Total bayar</dt>
              <dd className="num-hero">{formatRupiah(grandTotal)}</dd>
            </div>
          </dl>

          <div
            role="radiogroup"
            aria-label="Metode pembayaran"
            className="mt-4 grid grid-cols-3 gap-2"
          >
            {PAYMENT_METHODS.map((method) => {
              const Icon =
                method.id === "CASH" ? Banknote : method.id === "QRIS" ? QrCode : Landmark;
              return (
                <button
                  key={method.id}
                  type="button"
                  role="radio"
                  aria-checked={paymentMethod === method.id}
                  onClick={() => setPaymentMethod(method.id)}
                  className={`flex min-h-12 flex-col items-center justify-center gap-1 rounded-xl border text-sm font-semibold ${
                    paymentMethod === method.id
                      ? "border-brand-primary bg-brand-primary text-brand-on-primary"
                      : "border-border-subtle bg-bg-surface text-text-primary"
                  }`}
                >
                  <Icon className="h-5 w-5" strokeWidth={1.75} aria-hidden />
                  {method.label}
                </button>
              );
            })}
          </div>

          {paymentMethod === "CASH" ? (
            <>
              <div className="mt-4">
                <label className="block">
                  <span className="text-xs font-semibold leading-4 text-text-secondary">
                    Uang diterima (Rp)
                  </span>
                  <span className="mt-1 flex min-h-12 items-center rounded-xl border border-border-subtle bg-bg-surface focus-within:border-brand-primary">
                    <span className="pl-3 text-sm font-medium text-text-secondary">Rp</span>
                    <input
                      type="text"
                      inputMode="numeric"
                      value={amountTendered === 0 ? "" : String(amountTendered)}
                      onChange={(e) => setAmountTendered(parseRupiahInput(e.target.value))}
                      placeholder="0"
                      aria-label="Uang diterima dalam Rupiah"
                      className="numeric w-full bg-transparent px-2 text-sm font-medium text-text-primary outline-none"
                    />
                  </span>
                </label>
              </div>
              <div className="mt-3 flex flex-wrap gap-2">
                <button
                  type="button"
                  onClick={() => setAmountTendered(grandTotal)}
                  className="min-h-10 rounded-full border border-border-subtle bg-bg-surface px-3 text-sm font-semibold text-text-primary"
                >
                  Pas
                </button>
                {DENOMINATIONS.map((denom) => (
                  <button
                    key={denom}
                    type="button"
                    onClick={() => setAmountTendered(denom)}
                    className="numeric min-h-10 rounded-full border border-border-subtle bg-bg-surface px-3 text-sm font-semibold text-text-primary"
                  >
                    {formatRupiah(denom)}
                  </button>
                ))}
              </div>
              <dl className="mt-4 flex flex-col gap-1 border-t border-border-subtle pt-4 text-sm">
                <div className="flex justify-between">
                  <dt className="font-medium text-text-secondary">Kembalian</dt>
                  <dd
                    className={`numeric font-bold ${
                      cashShort ? "text-status-danger" : "text-status-profit"
                    }`}
                  >
                    {cashShort
                      ? `Kurang ${formatRupiah(grandTotal - tendered)}`
                      : formatRupiah(change)}
                  </dd>
                </div>
              </dl>
            </>
          ) : (
            <p className="mt-4 rounded-xl bg-bg-subtle p-3 text-sm font-medium leading-5 text-text-secondary">
              {paymentMethod === "QRIS"
                ? "Pelanggan membayar pas sesuai total dengan QRIS. Tidak ada kembalian."
                : "Pelanggan membayar pas sesuai total dengan transfer bank. Tidak ada kembalian."}
            </p>
          )}

          {payError && (
            <p role="alert" className="mt-3 text-sm font-medium leading-5 text-status-danger">
              {payError}
            </p>
          )}
          <button
            type="button"
            disabled={paying || cashShort || cartLines.length === 0}
            onClick={() => void handlePay()}
            className="mt-4 flex min-h-12 w-full items-center justify-center gap-2 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary disabled:opacity-50"
          >
            <ReceiptText className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            {paying ? "Memproses..." : <>Konfirmasi Bayar · <span className="numeric">{formatRupiah(grandTotal)}</span></>}
          </button>
          <p className="mt-2 text-xs leading-4 text-text-secondary">
            Transaksi tercatat sekali saja — tombol yang ditekan dua kali tidak membuat
            struk ganda.
          </p>
        </Sheet>
      )}
    </div>
  );
}
