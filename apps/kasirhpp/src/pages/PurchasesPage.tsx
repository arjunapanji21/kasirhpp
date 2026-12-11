// Belanja & Biaya (M3): nota belanja bahan dan biaya operasional harian.
// Semua angka datang dari IPC Rust; halaman ini tidak pernah mengarang
// nota, harga, atau jurnal. Stok dan harga satuan bahan hanya berubah
// lewat nota belanja yang dicatat di sini (FR-PUR-01..02), dan setiap
// nota/biaya langsung memposting jurnal berimbang (FR-PUR-02, FR-OPX-02).
// Template cepat berasal dari seed DATABASE.md §3.2 (FR-OPX-03).
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ChevronLeft,
  ChevronRight,
  Plus,
  Receipt,
  Trash2,
  Wallet,
  X,
} from "lucide-react";
import { formatRupiah, parseRupiahInput } from "../lib/format";
import {
  expenseCreate,
  expenseList,
  expenseListAccounts,
  expenseTemplatesList,
  hppListMaterials,
  purchaseCreate,
  purchaseGet,
  purchaseList,
  purchaseMaterialPriceHistory,
} from "../lib/ipc";
import type {
  ExpenseAccount,
  ExpenseTemplate,
  OperationalExpense,
  OperationalExpenseInput,
  PurchaseReceiptDetail,
  PurchaseReceiptInput,
  PurchaseReceiptSummary,
  RawMaterial,
} from "../../../../packages/shared/src/index";

type Segment = "purchases" | "expenses";

type View =
  | { kind: "list" }
  | { kind: "purchaseForm" }
  | { kind: "purchaseDetail"; purchaseId: string }
  | { kind: "expenseForm"; template?: ExpenseTemplate };

function todayIso(): string {
  const d = new Date();
  const month = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${d.getFullYear()}-${month}-${day}`;
}

function formatQty(qty: number): string {
  return Number.parseFloat(qty.toFixed(2)).toString();
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="block">
      <span className="text-xs font-semibold leading-4 text-text-secondary">{label}</span>
      <span className="mt-1 block">{children}</span>
    </label>
  );
}

const inputClass =
  "min-h-12 w-full rounded-xl border border-border-subtle bg-bg-surface px-3 text-sm font-medium text-text-primary outline-none focus:border-brand-primary";

function RupiahField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: number;
  onChange: (value: number) => void;
}) {
  return (
    <Field label={label}>
      <span className="flex min-h-12 items-center rounded-xl border border-border-subtle bg-bg-surface focus-within:border-brand-primary">
        <span className="pl-3 text-sm font-medium text-text-secondary">Rp</span>
        <input
          type="text"
          inputMode="numeric"
          value={value === 0 ? "" : String(value)}
          onChange={(e) => onChange(parseRupiahInput(e.target.value))}
          placeholder="0"
          aria-label={label}
          className="numeric w-full bg-transparent px-2 text-sm font-medium text-text-primary outline-none"
        />
      </span>
    </Field>
  );
}

// ---------------------------------------------------------------------------
// Purchase form (nota belanja bahan)
// ---------------------------------------------------------------------------

interface PurchaseDraftLine {
  key: number;
  materialId: string;
  qty: string;
  lineTotal: number;
  lastCost: number | null;
  lastCostDate: string | null;
}

function PurchaseForm({
  materials,
  onCancel,
  onSaved,
}: {
  materials: RawMaterial[];
  onCancel: () => void;
  onSaved: () => void;
}) {
  const [supplier, setSupplier] = useState("");
  const [purchaseDate, setPurchaseDate] = useState(todayIso());
  const [payment, setPayment] = useState<"1101" | "1102">("1101");
  const [notes, setNotes] = useState("");
  const [lines, setLines] = useState<PurchaseDraftLine[]>(() =>
    materials.length > 0
      ? [
          {
            key: 0,
            materialId: materials[0].id,
            qty: "",
            lineTotal: 0,
            lastCost: null,
            lastCostDate: null,
          },
        ]
      : [],
  );
  const [nextKey, setNextKey] = useState(1);
  const [saving, setSaving] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  const total = useMemo(
    () => lines.reduce((sum, line) => sum + line.lineTotal, 0),
    [lines],
  );

  async function refreshLastCost(key: number, materialId: string) {
    if (materialId === "") return;
    try {
      const history = await purchaseMaterialPriceHistory(materialId);
      const latest = history[0];
      setLines((prev) =>
        prev.map((l) =>
          l.key === key
            ? {
                ...l,
                lastCost: latest ? latest.computedUnitCost : null,
                lastCostDate: latest ? latest.purchaseDate : null,
              }
            : l,
        ),
      );
    } catch {
      // The last price is only a hint; a failed lookup must not block
      // the form.
    }
  }

  function addLine() {
    const used = new Set(lines.map((l) => l.materialId));
    const firstFree = materials.find((m) => !used.has(m.id));
    if (!firstFree) {
      setFormError("Semua bahan sudah ada di nota. Tambah bahan baru dulu di Produk & HPP.");
      return;
    }
    setLines((prev) => [
      ...prev,
      { key: nextKey, materialId: firstFree.id, qty: "", lineTotal: 0, lastCost: null, lastCostDate: null },
    ]);
    setNextKey((k) => k + 1);
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (lines.length === 0) {
      setFormError("Nota belanja harus berisi minimal satu bahan.");
      return;
    }
    const items: PurchaseReceiptInput["items"] = [];
    for (const line of lines) {
      const qty = Number.parseFloat(line.qty);
      if (line.materialId === "" || !Number.isFinite(qty) || qty <= 0) {
        setFormError("Setiap baris harus memilih bahan dan jumlah beli lebih dari 0.");
        return;
      }
      if (line.lineTotal <= 0) {
        setFormError("Setiap baris harus memiliki total harga lebih dari 0.");
        return;
      }
      items.push({ materialId: line.materialId, purchasedQty: qty, lineTotalCost: line.lineTotal });
    }
    setSaving(true);
    setFormError(null);
    const input: PurchaseReceiptInput = {
      supplierName: supplier.trim(),
      purchaseDate,
      paymentAccountCode: payment,
      items,
      notes: notes.trim() === "" ? undefined : notes.trim(),
    };
    try {
      await purchaseCreate(input);
      onSaved();
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Tidak dapat menyimpan nota belanja.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <form onSubmit={handleSubmit} className="flex flex-col gap-4 px-4 pt-2">
      <div className="flex items-center justify-between">
        <h2 className="text-[15px] font-bold leading-6">Catat Nota Belanja</h2>
        <button
          type="button"
          onClick={onCancel}
          aria-label="Tutup formulir"
          className="flex h-12 w-12 items-center justify-center rounded-xl border border-border-subtle bg-bg-surface"
        >
          <X className="h-5 w-5" strokeWidth={1.75} aria-hidden />
        </button>
      </div>
      <Field label="Nama Supplier">
        <input
          type="text"
          value={supplier}
          onChange={(e) => setSupplier(e.target.value)}
          placeholder="Toko Bahan Jaya"
          className={inputClass}
        />
      </Field>
      <p className="-mt-2 text-xs leading-4 text-text-secondary">
        Kosongkan bila supplier umum — nota tetap tercatat atas nama Supplier
        Umum.
      </p>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Tanggal Belanja">
          <input
            type="date"
            value={purchaseDate}
            onChange={(e) => setPurchaseDate(e.target.value)}
            className={`${inputClass} numeric`}
          />
        </Field>
        <Field label="Sumber Pembayaran">
          <select
            value={payment}
            onChange={(e) => setPayment(e.target.value as "1101" | "1102")}
            className={inputClass}
          >
            <option value="1101">Kas Tunai</option>
            <option value="1102">Bank / QRIS</option>
          </select>
        </Field>
      </div>

      <div>
        <div className="flex items-center justify-between">
          <h3 className="text-[15px] font-semibold leading-6">Bahan yang Dibeli</h3>
          <button
            type="button"
            onClick={addLine}
            className="flex min-h-12 items-center gap-1 rounded-xl border border-border-subtle bg-bg-surface px-3 text-sm font-semibold text-brand-primary"
          >
            <Plus className="h-4 w-4" strokeWidth={1.75} aria-hidden />
            Tambah Bahan
          </button>
        </div>
        {lines.length === 0 ? (
          <p className="mt-2 text-sm font-medium leading-5 text-text-secondary">
            Belum ada bahan. Daftarkan bahan baku dulu di Produk &amp; HPP.
          </p>
        ) : (
          <ul className="mt-2 flex flex-col gap-2">
            {lines.map((line, index) => {
              const material = materials.find((m) => m.id === line.materialId);
              const usedElsewhere = new Set(
                lines.filter((_, i) => i !== index).map((l) => l.materialId),
              );
              const qty = Number.parseFloat(line.qty);
              const converted =
                material && Number.isFinite(qty) && qty > 0
                  ? qty * material.conversionFactor
                  : 0;
              const perUnit =
                converted > 0 && line.lineTotal > 0
                  ? Math.floor(line.lineTotal / converted)
                  : 0;
              return (
                <li
                  key={line.key}
                  className="rounded-xl border border-border-subtle bg-bg-surface p-3"
                >
                  <div className="flex gap-2">
                    <select
                      value={line.materialId}
                      onChange={(e) => {
                        const materialId = e.target.value;
                        setLines((prev) =>
                          prev.map((l, i) =>
                            i === index
                              ? { ...l, materialId, lastCost: null, lastCostDate: null }
                              : l,
                          ),
                        );
                        void refreshLastCost(line.key, materialId);
                      }}
                      aria-label="Bahan baku"
                      className={`${inputClass} min-w-0 flex-1`}
                    >
                      {materials
                        .filter((m) => m.id === line.materialId || !usedElsewhere.has(m.id))
                        .map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.name} ({m.purchaseUnitLabel})
                          </option>
                        ))}
                    </select>
                    <button
                      type="button"
                      onClick={() => setLines((prev) => prev.filter((_, i) => i !== index))}
                      aria-label="Hapus baris belanja"
                      className="flex h-12 w-12 shrink-0 items-center justify-center rounded-xl border border-border-subtle bg-bg-surface text-status-danger"
                    >
                      <Trash2 className="h-5 w-5" strokeWidth={1.75} aria-hidden />
                    </button>
                  </div>
                  <div className="mt-2 flex items-center gap-2">
                    <input
                      type="number"
                      inputMode="decimal"
                      min="0"
                      step="any"
                      value={line.qty}
                      onChange={(e) =>
                        setLines((prev) =>
                          prev.map((l, i) =>
                            i === index ? { ...l, qty: e.target.value } : l,
                          ),
                        )
                      }
                      placeholder="Jumlah beli"
                      aria-label={`Jumlah beli ${material?.name ?? "bahan"}`}
                      className={`${inputClass} numeric min-w-0 flex-1`}
                    />
                    <span className="shrink-0 text-sm font-medium text-text-secondary">
                      {material?.purchaseUnitLabel ?? ""}
                    </span>
                  </div>
                  <div className="mt-2">
                    <RupiahField
                      label="Total Harga Baris"
                      value={line.lineTotal}
                      onChange={(value) =>
                        setLines((prev) =>
                          prev.map((l, i) =>
                            i === index ? { ...l, lineTotal: value } : l,
                          ),
                        )
                      }
                    />
                  </div>
                  {material && (
                    <p className="mt-2 text-xs leading-4 text-text-secondary">
                      {converted > 0 && (
                        <>
                          = {formatQty(converted)} {material.baseUnitLabel}
                          {perUnit > 0 && (
                            <>
                              {" "}· {formatRupiah(perUnit)} / {material.baseUnitLabel} untuk
                              baris ini
                            </>
                          )}
                          <br />
                        </>
                      )}
                      {line.lastCost !== null
                        ? `Terakhir beli: ${formatRupiah(line.lastCost)} / ${material.baseUnitLabel} (${line.lastCostDate ?? ""}).`
                        : "Belum pernah dibeli sebelumnya."}
                    </p>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </div>

      <Field label="Catatan (opsional)">
        <input
          type="text"
          value={notes}
          onChange={(e) => setNotes(e.target.value)}
          placeholder="Contoh: dibayar tunai di tempat"
          className={inputClass}
        />
      </Field>

      <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <div className="flex justify-between text-sm leading-5">
          <span className="font-semibold">Total Nota</span>
          <span className="numeric font-bold">{formatRupiah(total)}</span>
        </div>
        <p className="mt-2 text-xs leading-4 text-text-secondary">
          Menyimpan nota akan menambah stok, menghitung ulang harga satuan
          bahan (rata-rata tertimbang dengan stok yang ada), memperbarui HPP
          semua produk yang memakai bahan itu, dan memposting jurnal Debit
          Persediaan Bahan Baku / Kredit {payment === "1101" ? "Kas Tunai" : "Bank / QRIS"}.
        </p>
      </div>

      {formError && (
        <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
          {formError}
        </p>
      )}
      <button
        type="submit"
        disabled={saving}
        className="min-h-12 w-full rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary disabled:opacity-60"
      >
        {saving ? "Menyimpan…" : "Simpan Nota Belanja"}
      </button>
    </form>
  );
}

// ---------------------------------------------------------------------------
// Purchase receipt detail
// ---------------------------------------------------------------------------

function PurchaseDetail({
  purchaseId,
  onBack,
}: {
  purchaseId: string;
  onBack: () => void;
}) {
  const [detail, setDetail] = useState<PurchaseReceiptDetail | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    purchaseGet(purchaseId)
      .then((d) => {
        if (!cancelled) setDetail(d);
      })
      .catch((err: unknown) => {
        if (!cancelled)
          setError(err instanceof Error ? err.message : "Tidak dapat memuat nota belanja.");
      });
    return () => {
      cancelled = true;
    };
  }, [purchaseId]);

  return (
    <div className="flex flex-col gap-4 px-4 pt-6">
      <button
        type="button"
        onClick={onBack}
        className="flex min-h-12 w-fit items-center gap-1 rounded-xl border border-border-subtle bg-bg-surface px-3 text-sm font-semibold text-brand-primary"
      >
        <ChevronLeft className="h-5 w-5" strokeWidth={1.75} aria-hidden />
        Kembali ke Daftar Belanja
      </button>
      {error && (
        <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
          {error}
        </p>
      )}
      {detail === null && !error ? (
        <div className="flex flex-col gap-3" aria-label="Memuat nota">
          <div className="h-24 animate-pulse rounded-xl bg-bg-subtle" />
          <div className="h-24 animate-pulse rounded-xl bg-bg-subtle" />
        </div>
      ) : detail !== null ? (
        <>
          <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
            <p className="text-[15px] font-bold leading-6">{detail.receiptNumber}</p>
            <p className="mt-0.5 text-sm font-medium leading-5 text-text-secondary">
              {detail.supplierName} · {detail.purchaseDate}
            </p>
            <p className="mt-2 flex justify-between text-sm leading-5">
              <span className="font-medium text-text-secondary">Dibayar dari</span>
              <span className="font-semibold">{detail.paymentAccountName}</span>
            </p>
            <p className="mt-1 flex justify-between text-sm leading-5">
              <span className="font-medium text-text-secondary">Total Nota</span>
              <span className="numeric font-bold">{formatRupiah(detail.totalAmount)}</span>
            </p>
            {detail.notes && (
              <p className="mt-2 text-sm font-medium leading-5 text-text-secondary">
                {detail.notes}
              </p>
            )}
          </div>
          <h2 className="text-[15px] font-semibold leading-6">Rincian Bahan</h2>
          <ul className="flex flex-col gap-3">
            {detail.items.map((item) => (
              <li
                key={item.id}
                className="rounded-xl border border-border-subtle bg-bg-surface p-4"
              >
                <p className="text-[15px] font-semibold leading-6">{item.materialName}</p>
                <p className="mt-0.5 text-xs leading-4 text-text-secondary">
                  {item.materialSku} · {formatQty(item.purchasedQty)}{" "}
                  {item.purchaseUnitLabel} = {formatQty(item.convertedBaseQty)}{" "}
                  {item.baseUnitLabel}
                </p>
                <p className="mt-2 flex justify-between text-sm leading-5">
                  <span className="font-medium text-text-secondary">Total baris</span>
                  <span className="numeric font-semibold">
                    {formatRupiah(item.lineTotalCost)}
                  </span>
                </p>
                <p className="mt-1 flex justify-between text-sm leading-5">
                  <span className="font-medium text-text-secondary">
                    Harga satuan tercatat
                  </span>
                  <span className="numeric font-semibold">
                    {formatRupiah(item.computedUnitCost)} / {item.baseUnitLabel}
                  </span>
                </p>
              </li>
            ))}
          </ul>
          <p className="text-xs leading-4 text-text-secondary">
            Harga satuan tercatat adalah rata-rata tertimbang dengan stok yang
            ada saat nota disimpan; harga inilah yang dipakai menghitung HPP
            produk.
          </p>
        </>
      ) : null}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Expense form
// ---------------------------------------------------------------------------

function ExpenseForm({
  accounts,
  template,
  onCancel,
  onSaved,
}: {
  accounts: ExpenseAccount[];
  template?: ExpenseTemplate;
  onCancel: () => void;
  onSaved: () => void;
}) {
  const [title, setTitle] = useState(template?.title ?? "");
  const [expenseAccountCode, setExpenseAccountCode] = useState(
    template?.expenseAccountCode ?? accounts[0]?.code ?? "",
  );
  const [amount, setAmount] = useState(template?.defaultAmount ?? 0);
  const [expenseDate, setExpenseDate] = useState(todayIso());
  const [payment, setPayment] = useState<"1101" | "1102">(
    template?.defaultPaymentAccountCode ?? "1101",
  );
  const [notes, setNotes] = useState("");
  const [saving, setSaving] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (title.trim() === "") {
      setFormError("Judul biaya harus diisi.");
      return;
    }
    if (expenseAccountCode === "") {
      setFormError("Pilih kategori biaya.");
      return;
    }
    if (amount <= 0) {
      setFormError("Jumlah biaya harus lebih dari 0.");
      return;
    }
    setSaving(true);
    setFormError(null);
    const input: OperationalExpenseInput = {
      title: title.trim(),
      expenseAccountCode,
      paymentAccountCode: payment,
      amount,
      expenseDate,
      notes: notes.trim() === "" ? undefined : notes.trim(),
    };
    try {
      await expenseCreate(input);
      onSaved();
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Tidak dapat menyimpan biaya.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <form onSubmit={handleSubmit} className="flex flex-col gap-4 px-4 pt-2">
      <div className="flex items-center justify-between">
        <h2 className="text-[15px] font-bold leading-6">Catat Biaya Operasional</h2>
        <button
          type="button"
          onClick={onCancel}
          aria-label="Tutup formulir"
          className="flex h-12 w-12 items-center justify-center rounded-xl border border-border-subtle bg-bg-surface"
        >
          <X className="h-5 w-5" strokeWidth={1.75} aria-hidden />
        </button>
      </div>
      <Field label="Judul Biaya">
        <input
          type="text"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder="Isi Ulang Gas LPG 3kg"
          className={inputClass}
        />
      </Field>
      <Field label="Kategori Biaya">
        <select
          value={expenseAccountCode}
          onChange={(e) => setExpenseAccountCode(e.target.value)}
          className={inputClass}
        >
          {accounts.map((a) => (
            <option key={a.code} value={a.code}>
              {a.code} — {a.name}
            </option>
          ))}
        </select>
      </Field>
      <RupiahField label="Jumlah Biaya" value={amount} onChange={setAmount} />
      <div className="grid grid-cols-2 gap-3">
        <Field label="Tanggal Biaya">
          <input
            type="date"
            value={expenseDate}
            onChange={(e) => setExpenseDate(e.target.value)}
            className={`${inputClass} numeric`}
          />
        </Field>
        <Field label="Sumber Pembayaran">
          <select
            value={payment}
            onChange={(e) => setPayment(e.target.value as "1101" | "1102")}
            className={inputClass}
          >
            <option value="1101">Kas Tunai</option>
            <option value="1102">Bank / QRIS</option>
          </select>
        </Field>
      </div>
      <Field label="Catatan (opsional)">
        <input
          type="text"
          value={notes}
          onChange={(e) => setNotes(e.target.value)}
          placeholder="Contoh: dibayar ke agen langganan"
          className={inputClass}
        />
      </Field>
      <p className="text-xs leading-4 text-text-secondary">
        Menyimpan biaya akan memposting jurnal Debit{" "}
        {expenseAccountCode === "" ? "akun biaya" : expenseAccountCode} / Kredit{" "}
        {payment === "1101" ? "Kas Tunai" : "Bank / QRIS"} dan langsung
        terlihat di Laba Rugi dan Arus Kas.
      </p>
      {formError && (
        <p role="alert" className="text-sm font-medium leading-5 text-status-danger">
          {formError}
        </p>
      )}
      <button
        type="submit"
        disabled={saving}
        className="min-h-12 w-full rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary disabled:opacity-60"
      >
        {saving ? "Menyimpan…" : "Simpan Biaya"}
      </button>
    </form>
  );
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

export default function PurchasesPage() {
  const [segment, setSegment] = useState<Segment>("purchases");
  const [view, setView] = useState<View>({ kind: "list" });
  const [materials, setMaterials] = useState<RawMaterial[] | null>(null);
  const [purchases, setPurchases] = useState<PurchaseReceiptSummary[] | null>(null);
  const [expenses, setExpenses] = useState<OperationalExpense[] | null>(null);
  const [templates, setTemplates] = useState<ExpenseTemplate[] | null>(null);
  const [expenseAccounts, setExpenseAccounts] = useState<ExpenseAccount[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [recordingTemplateId, setRecordingTemplateId] = useState<string | null>(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [m, p, e, t, a] = await Promise.all([
        hppListMaterials(),
        purchaseList(),
        expenseList(),
        expenseTemplatesList(),
        expenseListAccounts(),
      ]);
      setMaterials(m);
      setPurchases(p);
      setExpenses(e);
      setTemplates(t);
      setExpenseAccounts(a);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Tidak dapat memuat data belanja.");
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const loading =
    materials === null ||
    purchases === null ||
    expenses === null ||
    templates === null ||
    expenseAccounts === null;

  async function quickRecordTemplate(template: ExpenseTemplate) {
    setRecordingTemplateId(template.id);
    setNotice(null);
    setError(null);
    try {
      await expenseCreate({
        title: template.title,
        expenseAccountCode: template.expenseAccountCode,
        paymentAccountCode: template.defaultPaymentAccountCode,
        amount: template.defaultAmount,
        expenseDate: todayIso(),
      });
      setNotice(`Tercatat: ${template.title} — ${formatRupiah(template.defaultAmount)}`);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Tidak dapat mencatat biaya.");
    } finally {
      setRecordingTemplateId(null);
    }
  }

  if (view.kind === "purchaseForm") {
    return (
      <div className="pb-6 pt-6">
        <PurchaseForm
          materials={materials ?? []}
          onCancel={() => setView({ kind: "list" })}
          onSaved={() => {
            setView({ kind: "list" });
            void load();
          }}
        />
      </div>
    );
  }

  if (view.kind === "purchaseDetail") {
    return (
      <div className="pb-6">
        <PurchaseDetail
          purchaseId={view.purchaseId}
          onBack={() => setView({ kind: "list" })}
        />
      </div>
    );
  }

  if (view.kind === "expenseForm") {
    return (
      <div className="pb-6 pt-6">
        <ExpenseForm
          accounts={expenseAccounts ?? []}
          template={view.template}
          onCancel={() => setView({ kind: "list" })}
          onSaved={() => {
            setView({ kind: "list" });
            void load();
          }}
        />
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-4 px-4 pt-6">
      <div>
        <h1 className="text-xl font-bold leading-7">Belanja &amp; Biaya</h1>
        <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
          Nota belanja bahan, riwayat harga, dan biaya operasional harian.
        </p>
      </div>

      <div
        role="tablist"
        aria-label="Segmen Belanja dan Biaya"
        className="flex rounded-xl border border-border-subtle bg-bg-surface p-1"
      >
        {(
          [
            { id: "purchases", label: "Belanja" },
            { id: "expenses", label: "Biaya" },
          ] as Array<{ id: Segment; label: string }>
        ).map(({ id, label }) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={segment === id}
            onClick={() => {
              setSegment(id);
              setNotice(null);
            }}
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
      {notice && (
        <p role="status" className="text-sm font-medium leading-5 text-status-profit">
          {notice}
        </p>
      )}

      {loading ? (
        <div className="flex flex-col gap-3" aria-label="Memuat data">
          <div className="h-24 animate-pulse rounded-xl bg-bg-subtle" />
          <div className="h-24 animate-pulse rounded-xl bg-bg-subtle" />
          <div className="h-24 animate-pulse rounded-xl bg-bg-subtle" />
        </div>
      ) : segment === "purchases" ? (
        <>
          <button
            type="button"
            onClick={() => setView({ kind: "purchaseForm" })}
            disabled={materials.length === 0}
            className="flex min-h-12 w-full items-center justify-center gap-1 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary disabled:opacity-60"
          >
            <Plus className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            Catat Nota Belanja
          </button>
          {materials.length === 0 && (
            <p className="text-sm font-medium leading-5 text-text-secondary">
              Nota belanja membutuhkan bahan baku. Daftarkan bahan di Produk
              &amp; HPP terlebih dahulu.
            </p>
          )}
          {purchases.length === 0 ? (
            <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
              <p className="flex items-start gap-2 text-sm font-semibold leading-5">
                <Receipt className="mt-0.5 h-4 w-4 shrink-0" strokeWidth={1.75} aria-hidden />
                Belum ada nota belanja
              </p>
              <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
                Catat nota pertama untuk menambah stok dan menghitung harga
                satuan bahan.
              </p>
            </div>
          ) : (
            <ul className="flex flex-col gap-3">
              {purchases.map((p) => (
                <li key={p.id}>
                  <button
                    type="button"
                    onClick={() => setView({ kind: "purchaseDetail", purchaseId: p.id })}
                    className="w-full rounded-xl border border-border-subtle bg-bg-surface p-4 text-left"
                  >
                    <span className="flex items-start justify-between gap-2">
                      <span>
                        <span className="numeric block text-[15px] font-semibold leading-6">
                          {p.receiptNumber}
                        </span>
                        <span className="mt-0.5 block text-xs leading-4 text-text-secondary">
                          {p.supplierName} · {p.purchaseDate}
                        </span>
                      </span>
                      <ChevronRight
                        className="mt-1 h-5 w-5 shrink-0 text-text-secondary"
                        strokeWidth={1.75}
                        aria-hidden
                      />
                    </span>
                    <span className="mt-3 flex flex-wrap items-center justify-between gap-2">
                      <span className="text-sm leading-5">
                        <span className="font-medium text-text-secondary">Total </span>
                        <span className="numeric font-semibold">
                          {formatRupiah(p.totalAmount)}
                        </span>
                      </span>
                      <span className="text-sm font-medium leading-5 text-text-secondary">
                        {p.itemCount} bahan · {p.paymentAccountName}
                      </span>
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </>
      ) : (
        <>
          <button
            type="button"
            onClick={() => setView({ kind: "expenseForm" })}
            className="flex min-h-12 w-full items-center justify-center gap-1 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary"
          >
            <Plus className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            Catat Biaya
          </button>
          {templates.length > 0 && (
            <div>
              <h2 className="text-[15px] font-semibold leading-6">Template Cepat</h2>
              <ul className="mt-2 flex flex-col gap-2">
                {templates.map((t) => (
                  <li
                    key={t.id}
                    className="rounded-xl border border-border-subtle bg-bg-surface p-3"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div>
                        <p className="text-sm font-semibold leading-5">{t.title}</p>
                        <p className="mt-0.5 text-xs leading-4 text-text-secondary">
                          {t.expenseAccountName} ·{" "}
                          <span className="numeric">{formatRupiah(t.defaultAmount)}</span>
                        </p>
                      </div>
                      <div className="flex shrink-0 gap-2">
                        <button
                          type="button"
                          onClick={() => setView({ kind: "expenseForm", template: t })}
                          className="flex min-h-12 items-center rounded-xl border border-border-subtle bg-bg-surface px-3 text-sm font-semibold text-text-primary"
                        >
                          Isi
                        </button>
                        <button
                          type="button"
                          onClick={() => void quickRecordTemplate(t)}
                          disabled={recordingTemplateId !== null}
                          className="flex min-h-12 items-center rounded-xl bg-brand-primary px-3 text-sm font-semibold text-brand-on-primary disabled:opacity-60"
                        >
                          {recordingTemplateId === t.id ? "Mencatat…" : "Catat"}
                        </button>
                      </div>
                    </div>
                  </li>
                ))}
              </ul>
            </div>
          )}
          {expenses.length === 0 ? (
            <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
              <p className="flex items-start gap-2 text-sm font-semibold leading-5">
                <Wallet className="mt-0.5 h-4 w-4 shrink-0" strokeWidth={1.75} aria-hidden />
                Belum ada biaya tercatat
              </p>
              <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
                Catat biaya harian seperti gas, listrik, dan es batu agar Laba
                Rugi selalu akurat.
              </p>
            </div>
          ) : (
            <ul className="flex flex-col gap-3">
              {expenses.map((e) => (
                <li
                  key={e.id}
                  className="rounded-xl border border-border-subtle bg-bg-surface p-4"
                >
                  <span className="flex items-start justify-between gap-2">
                    <span>
                      <span className="block text-[15px] font-semibold leading-6">
                        {e.title}
                      </span>
                      <span className="mt-0.5 block text-xs leading-4 text-text-secondary">
                        {e.expenseAccountName} · {e.expenseDate}
                      </span>
                    </span>
                    <span className="numeric shrink-0 text-sm font-bold leading-5">
                      {formatRupiah(e.amount)}
                    </span>
                  </span>
                  <span className="mt-2 block text-xs leading-4 text-text-secondary">
                    {e.expenseNumber} · {e.paymentAccountName}
                    {e.notes ? ` · ${e.notes}` : ""}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </div>
  );
}
