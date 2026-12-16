// Produk & HPP (M2): master bahan baku, produk, dan resep BOM dengan HPP
// riil live. Semua angka datang dari IPC Rust; halaman ini tidak pernah
// mengarang produk, harga, atau HPP. Produk tanpa resep ditandai jujur
// sebagai TANPA RESEP sampai pengguna mengisi resepnya.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  Camera,
  ChevronRight,
  ImagePlus,
  Layers,
  Package,
  Plus,
  Trash2,
} from "lucide-react";
import Sheet from "../components/Sheet";
import ProductPhoto from "../components/ProductPhoto";
import { formatRupiah, parseRupiahInput } from "../lib/format";
import { processProductPhoto } from "../lib/photo";
import type { ProcessedPhoto } from "../lib/photo";
import {
  hppListCategories,
  hppListMaterials,
  hppListProducts,
  hppUpsertMaterial,
  hppUpsertProductRecipe,
  productRemovePhoto,
  productSetPhoto,
} from "../lib/ipc";
import type {
  ProductCategory,
  ProductRecipeInput,
  ProductWithHpp,
  RawMaterial,
  RawMaterialInput,
} from "../../../../packages/shared/src/index";

type Segment = "materials" | "products";

function formatQty(qty: number): string {
  return Number.parseFloat(qty.toFixed(2)).toString();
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
      className={`inline-block whitespace-nowrap rounded-full bg-bg-subtle px-2.5 py-1 text-[11px] font-semibold uppercase leading-3.5 tracking-wide ${toneClass}`}
    >
      {label}
    </span>
  );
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
// Material form (M9, Task C): rendered inside the shared Sheet by the page,
// never as a full-page replacement of the list.
// ---------------------------------------------------------------------------

function MaterialForm({
  initial,
  onSaved,
}: {
  initial?: RawMaterial;
  onSaved: () => void;
}) {
  const [sku, setSku] = useState(initial?.sku ?? "");
  const [name, setName] = useState(initial?.name ?? "");
  const [purchaseUnit, setPurchaseUnit] = useState(initial?.purchaseUnitLabel ?? "");
  const [baseUnit, setBaseUnit] = useState(initial?.baseUnitLabel ?? "");
  const [conversionFactor, setConversionFactor] = useState(
    initial ? String(initial.conversionFactor) : "",
  );
  const [minStock, setMinStock] = useState(
    initial ? String(initial.minStockBaseQty) : "",
  );
  const [purchasePrice, setPurchasePrice] = useState(initial?.purchasePrice ?? 0);
  const [saving, setSaving] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    const factor = Number.parseFloat(conversionFactor);
    const min = minStock === "" ? 0 : Number.parseFloat(minStock);
    if (sku.trim() === "" || name.trim() === "") {
      setFormError("SKU dan nama bahan harus diisi.");
      return;
    }
    if (!Number.isFinite(factor) || factor <= 0) {
      setFormError("Faktor konversi harus lebih dari 0.");
      return;
    }
    if (!Number.isFinite(min) || min < 0) {
      setFormError("Batas minimum stok tidak boleh negatif.");
      return;
    }
    setSaving(true);
    setFormError(null);
    const input: RawMaterialInput = {
      materialId: initial?.id,
      sku: sku.trim(),
      name: name.trim(),
      purchaseUnitLabel: purchaseUnit.trim(),
      baseUnitLabel: baseUnit.trim(),
      conversionFactor: factor,
      minStockBaseQty: min,
      purchasePrice,
    };
    try {
      await hppUpsertMaterial(input);
      onSaved();
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Tidak dapat menyimpan bahan baku.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <form onSubmit={handleSubmit} className="flex flex-col gap-4">
      {initial && (
        <p className="text-sm font-medium leading-5 text-text-secondary">
          Stok saat ini{" "}
          <span className="numeric font-semibold text-text-primary">
            {formatQty(initial.stockBaseQty)} {initial.baseUnitLabel}
          </span>
          . Stok hanya berubah lewat nota belanja bahan (M3), bukan dari
          formulir ini.
        </p>
      )}
      <div className="grid grid-cols-2 gap-3">
        <Field label="SKU">
          <input
            type="text"
            value={sku}
            onChange={(e) => setSku(e.target.value)}
            placeholder="BR-001"
            className={inputClass}
          />
        </Field>
        <Field label="Nama Bahan">
          <input
            type="text"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Roti Tawar Kupas"
            className={inputClass}
          />
        </Field>
      </div>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Satuan Beli">
          <input
            type="text"
            value={purchaseUnit}
            onChange={(e) => setPurchaseUnit(e.target.value)}
            placeholder="Pack"
            className={inputClass}
          />
        </Field>
        <Field label="Satuan Pakai Resep">
          <input
            type="text"
            value={baseUnit}
            onChange={(e) => setBaseUnit(e.target.value)}
            placeholder="lembar"
            className={inputClass}
          />
        </Field>
      </div>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Faktor Konversi">
          <input
            type="number"
            inputMode="decimal"
            min="0"
            step="any"
            value={conversionFactor}
            onChange={(e) => setConversionFactor(e.target.value)}
            placeholder="10"
            aria-label="Faktor konversi, contoh 10 lembar per Pack"
            className={`${inputClass} numeric`}
          />
        </Field>
        <Field label="Batas Minimum Stok">
          <input
            type="number"
            inputMode="decimal"
            min="0"
            step="any"
            value={minStock}
            onChange={(e) => setMinStock(e.target.value)}
            placeholder="0"
            className={`${inputClass} numeric`}
          />
        </Field>
      </div>
      <RupiahField
        label={`Harga beli per 1 ${purchaseUnit.trim() || "satuan beli"}`}
        value={purchasePrice}
        onChange={setPurchasePrice}
      />
      <p className="text-xs leading-4 text-text-secondary">
        Isi dengan harga yang dibayar untuk 1{" "}
        {purchaseUnit.trim() || "satuan beli"} — bukan harga per{" "}
        {baseUnit.trim() || "satuan pakai"}. Modal per{" "}
        {baseUnit.trim() || "satuan pakai"} di resep dihitung otomatis dari
        harga beli ini dibagi faktor konversi.
        {Number.isFinite(Number.parseFloat(conversionFactor)) &&
          Number.parseFloat(conversionFactor) > 0 &&
          purchasePrice > 0 && (
            <>
              {" "}
              Modal per 1 {baseUnit.trim() || "satuan pakai"} ≈{" "}
              <span className="numeric">
                Rp{" "}
                {(purchasePrice / Number.parseFloat(conversionFactor)).toLocaleString(
                  "id-ID",
                  { maximumFractionDigits: 2 },
                )}
              </span>
              .
            </>
          )}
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
        {saving ? "Menyimpan…" : "Simpan Bahan"}
      </button>
    </form>
  );
}

// ---------------------------------------------------------------------------
// Product editor (BOM + production cost). Rendered inside the shared Sheet
// by the page (M9, Task C), never as a full-page replacement of the list.
// Photo (M9, Task B): picked here, but uploaded only when the product is
// saved — a cancelled edit discards the photo too. A new product has no
// id until the recipe is saved, so the photo upload runs after the
// upsert, using the returned product id.
// ---------------------------------------------------------------------------

interface DraftLine {
  key: number;
  materialId: string;
  usageQty: string;
}

function ProductEditor({
  initial,
  materials,
  categories,
  onSaved,
}: {
  initial?: ProductWithHpp;
  materials: RawMaterial[];
  categories: ProductCategory[];
  onSaved: () => void;
}) {
  const [name, setName] = useState(initial?.name ?? "");
  const [sku, setSku] = useState(initial?.sku ?? "");
  const [categoryId, setCategoryId] = useState(
    initial?.categoryId ?? categories[0]?.id ?? "",
  );
  const [sellingPrice, setSellingPrice] = useState(initial?.sellingPrice ?? 0);
  const [unitProductionCost, setUnitProductionCost] = useState(
    initial?.unitProductionCost ?? 0,
  );
  const [lines, setLines] = useState<DraftLine[]>(() =>
    (initial?.recipe ?? []).map((line, index) => ({
      key: index,
      materialId: line.materialId,
      usageQty: String(line.usageBaseQty),
    })),
  );
  const [nextKey, setNextKey] = useState((initial?.recipe ?? []).length);
  const [saving, setSaving] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  // Photo (M9, Task B): held locally until save. pendingPhoto is the
  // downscaled image to upload; removePhoto marks an existing photo for
  // removal; photoPreview is the immediate local preview.
  const [pendingPhoto, setPendingPhoto] = useState<ProcessedPhoto | null>(null);
  const [removePhoto, setRemovePhoto] = useState(false);
  const [photoPreview, setPhotoPreview] = useState<string | null>(null);
  const [photoError, setPhotoError] = useState<string | null>(null);
  const galleryInputRef = useRef<HTMLInputElement | null>(null);
  const cameraInputRef = useRef<HTMLInputElement | null>(null);

  async function handlePickPhoto(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const processed = await processProductPhoto(file);
      setPendingPhoto(processed);
      setPhotoPreview(processed.previewUrl);
      setRemovePhoto(false);
      setPhotoError(null);
    } catch (err) {
      setPhotoError(
        err instanceof Error ? err.message : "Tidak dapat memproses foto.",
      );
    }
  }

  function handleRemovePhoto() {
    setPendingPhoto(null);
    setPhotoPreview(null);
    setRemovePhoto(true);
    setPhotoError(null);
  }

  // Live preview uses the same formula as Rust (DESIGN.md §3.1, M12):
  // each line is ceil(qty x harga beli / faktor konversi), then the
  // production cost is added.
  const preview = useMemo(() => {
    let materialHpp = 0;
    for (const line of lines) {
      const material = materials.find((m) => m.id === line.materialId);
      const qty = Number.parseFloat(line.usageQty);
      if (!material || !Number.isFinite(qty) || qty <= 0) continue;
      materialHpp += Math.ceil((qty * material.purchasePrice) / material.conversionFactor);
    }
    const totalHpp = materialHpp + unitProductionCost;
    const profit = sellingPrice - totalHpp;
    const margin =
      sellingPrice > 0 ? Math.trunc(((sellingPrice - totalHpp) * 100) / sellingPrice) : 0;
    return { materialHpp, totalHpp, profit, margin, lowMargin: margin < 20 };
  }, [lines, materials, sellingPrice, unitProductionCost]);

  function addLine() {
    const used = new Set(lines.map((l) => l.materialId));
    const firstFree = materials.find((m) => !used.has(m.id));
    if (!firstFree) {
      setFormError("Semua bahan sudah ada di resep. Tambah bahan baru dulu di segmen Bahan Baku.");
      return;
    }
    setLines((prev) => [...prev, { key: nextKey, materialId: firstFree.id, usageQty: "" }]);
    setNextKey((k) => k + 1);
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (name.trim() === "" || sku.trim() === "") {
      setFormError("Nama dan SKU produk harus diisi.");
      return;
    }
    if (categoryId === "") {
      setFormError("Pilih kategori produk.");
      return;
    }
    const ingredients = [];
    for (const line of lines) {
      const qty = Number.parseFloat(line.usageQty);
      if (line.materialId === "" || !Number.isFinite(qty) || qty <= 0) {
        setFormError("Setiap baris resep harus memilih bahan dan jumlah pakai lebih dari 0.");
        return;
      }
      ingredients.push({ materialId: line.materialId, usageQty: qty });
    }
    setSaving(true);
    setFormError(null);
    const input: ProductRecipeInput = {
      productId: initial?.id,
      sku: sku.trim(),
      name: name.trim(),
      categoryId,
      sellingPrice,
      unitProductionCost,
      ingredients,
    };
    try {
      const saved = await hppUpsertProductRecipe(input);
      // Photo applies only after the product exists (new products get
      // their id here). A photo failure keeps the sheet open with the
      // error — the recipe itself is already saved, and saving again
      // retries just the photo.
      try {
        if (removePhoto) {
          await productRemovePhoto(saved.id);
        } else if (pendingPhoto) {
          await productSetPhoto({
            productId: saved.id,
            mimeType: pendingPhoto.mimeType,
            base64: pendingPhoto.base64,
          });
        }
      } catch (photoErr) {
        setFormError(
          photoErr instanceof Error
            ? `Produk tersimpan, tetapi foto gagal disimpan: ${photoErr.message}`
            : "Produk tersimpan, tetapi foto gagal disimpan.",
        );
        return;
      }
      onSaved();
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Tidak dapat menyimpan produk.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <form onSubmit={handleSubmit} className="flex flex-col gap-4">
      <div className="grid grid-cols-2 gap-3">
        <Field label="Nama Produk">
          <input
            type="text"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Roti Bakar Cokelat"
            className={inputClass}
          />
        </Field>
        <Field label="SKU">
          <input
            type="text"
            value={sku}
            onChange={(e) => setSku(e.target.value)}
            placeholder="RB-001"
            className={inputClass}
          />
        </Field>
      </div>
      <Field label="Kategori">
        <select
          value={categoryId}
          onChange={(e) => setCategoryId(e.target.value)}
          className={inputClass}
        >
          {categories.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </select>
      </Field>
      <div className="grid grid-cols-2 gap-3">
        <RupiahField label="Harga Jual" value={sellingPrice} onChange={setSellingPrice} />
        <RupiahField
          label="Biaya Pembuatan per Pcs"
          value={unitProductionCost}
          onChange={setUnitProductionCost}
        />
      </div>

      <div>
        <span className="text-xs font-semibold leading-4 text-text-secondary">
          Foto Produk (opsional)
        </span>
        <div className="mt-1 flex items-center gap-3">
          {photoPreview ? (
            <img
              src={photoPreview}
              alt="Pratinjau foto produk"
              className="h-20 w-20 rounded-xl object-cover"
            />
          ) : (
            <ProductPhoto
              productId={initial?.id ?? ""}
              photoPath={removePhoto ? null : (initial?.photoPath ?? null)}
              alt={name.trim() || "Produk"}
              className="h-20 w-20 rounded-xl"
            />
          )}
          <div className="flex flex-col gap-2">
            <button
              type="button"
              onClick={() => galleryInputRef.current?.click()}
              className="flex min-h-10 items-center gap-1 rounded-xl border border-border-subtle bg-bg-surface px-3 text-sm font-semibold text-text-primary"
            >
              <ImagePlus className="h-4 w-4" strokeWidth={1.75} aria-hidden />
              Pilih dari Galeri
            </button>
            <button
              type="button"
              onClick={() => cameraInputRef.current?.click()}
              className="flex min-h-10 items-center gap-1 rounded-xl border border-border-subtle bg-bg-surface px-3 text-sm font-semibold text-text-primary"
            >
              <Camera className="h-4 w-4" strokeWidth={1.75} aria-hidden />
              Ambil Foto
            </button>
            {(photoPreview || initial?.photoPath) && !removePhoto && (
              <button
                type="button"
                onClick={handleRemovePhoto}
                className="flex min-h-10 items-center gap-1 rounded-xl border border-status-danger bg-bg-surface px-3 text-sm font-semibold text-status-danger"
              >
                <Trash2 className="h-4 w-4" strokeWidth={1.75} aria-hidden />
                Hapus Foto
              </button>
            )}
          </div>
        </div>
        <input
          ref={galleryInputRef}
          type="file"
          accept="image/*"
          className="hidden"
          aria-label="Pilih foto produk dari galeri"
          onChange={(e) => void handlePickPhoto(e)}
        />
        <input
          ref={cameraInputRef}
          type="file"
          accept="image/*"
          capture="environment"
          className="hidden"
          aria-label="Ambil foto produk dengan kamera"
          onChange={(e) => void handlePickPhoto(e)}
        />
        {photoError && (
          <p role="alert" className="mt-2 text-sm font-medium leading-5 text-status-danger">
            {photoError}
          </p>
        )}
        <p className="mt-1 text-xs leading-4 text-text-secondary">
          Foto disimpan saat produk disimpan. Foto diperkecil otomatis
          (maksimal 512px, JPEG).
        </p>
      </div>

      <div>
        <div className="flex items-center justify-between">
          <h3 className="text-[15px] font-semibold leading-6">Komposisi Resep (per 1 pcs)</h3>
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
            Belum ada bahan di resep. Produk tanpa resep hanya menghitung biaya
            pembuatan sebagai HPP.
          </p>
        ) : (
          <ul className="mt-2 flex flex-col gap-2">
            {lines.map((line, index) => {
              const material = materials.find((m) => m.id === line.materialId);
              const usedElsewhere = new Set(
                lines.filter((_, i) => i !== index).map((l) => l.materialId),
              );
              return (
                <li
                  key={line.key}
                  className="rounded-xl border border-border-subtle bg-bg-surface p-3"
                >
                  <div className="flex gap-2">
                    <select
                      value={line.materialId}
                      onChange={(e) =>
                        setLines((prev) =>
                          prev.map((l, i) =>
                            i === index ? { ...l, materialId: e.target.value } : l,
                          ),
                        )
                      }
                      aria-label="Bahan baku"
                      className={`${inputClass} min-w-0 flex-1`}
                    >
                      {materials
                        .filter((m) => m.id === line.materialId || !usedElsewhere.has(m.id))
                        .map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.name} ({m.baseUnitLabel})
                          </option>
                        ))}
                    </select>
                    <button
                      type="button"
                      onClick={() =>
                        setLines((prev) => prev.filter((_, i) => i !== index))
                      }
                      aria-label="Hapus baris resep"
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
                      value={line.usageQty}
                      onChange={(e) =>
                        setLines((prev) =>
                          prev.map((l, i) =>
                            i === index ? { ...l, usageQty: e.target.value } : l,
                          ),
                        )
                      }
                      placeholder="Jumlah pakai"
                      aria-label={`Jumlah pakai ${material?.name ?? "bahan"}`}
                      className={`${inputClass} numeric min-w-0 flex-1`}
                    />
                    <span className="shrink-0 text-sm font-medium text-text-secondary">
                      {material?.baseUnitLabel ?? ""}
                    </span>
                  </div>
                  {material && line.usageQty !== "" && (
                    <p className="numeric mt-1 text-xs leading-4 text-text-secondary">
                      {formatQty(Number.parseFloat(line.usageQty || "0"))}{" "}
                      {material.baseUnitLabel} dari{" "}
                      {formatRupiah(material.purchasePrice)}/
                      {material.purchaseUnitLabel} ={" "}
                      <span className="font-semibold text-text-primary">
                        {formatRupiah(
                          Math.ceil(
                            (Number.parseFloat(line.usageQty || "0") *
                              material.purchasePrice) /
                              material.conversionFactor,
                          ),
                        )}
                      </span>
                    </p>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </div>

      <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
        <h3 className="text-[15px] font-semibold leading-6">Ringkasan HPP</h3>
        <dl className="mt-2 flex flex-col gap-1.5 text-sm leading-5">
          <div className="flex justify-between">
            <dt className="font-medium text-text-secondary">HPP Bahan Baku</dt>
            <dd className="numeric font-semibold">{formatRupiah(preview.materialHpp)}</dd>
          </div>
          <div className="flex justify-between">
            <dt className="font-medium text-text-secondary">Biaya Pembuatan per Pcs</dt>
            <dd className="numeric font-semibold">{formatRupiah(unitProductionCost)}</dd>
          </div>
          <div className="flex justify-between border-t border-border-subtle pt-1.5">
            <dt className="font-semibold">HPP Riil Total</dt>
            <dd className="numeric font-bold">{formatRupiah(preview.totalHpp)}</dd>
          </div>
          <div className="flex justify-between">
            <dt className="font-medium text-text-secondary">Laba Kotor</dt>
            <dd className="numeric font-semibold">{formatRupiah(preview.profit)}</dd>
          </div>
          <div className="flex items-center justify-between">
            <dt className="font-medium text-text-secondary">Margin</dt>
            <dd className="flex items-center gap-2">
              <span className="numeric font-semibold">{preview.margin}%</span>
              <Pill
                tone={lines.length === 0 ? "muted" : preview.lowMargin ? "warning" : "profit"}
                label={
                  lines.length === 0 ? "Tanpa Resep" : preview.lowMargin ? "Low Margin" : "Profit"
                }
              />
            </dd>
          </div>
        </dl>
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
        {saving ? "Menyimpan…" : "Simpan Produk & Resep"}
      </button>
    </form>
  );
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

export default function ProductsPage() {
  const [segment, setSegment] = useState<Segment>("products");
  const [materials, setMaterials] = useState<RawMaterial[] | null>(null);
  const [products, setProducts] = useState<ProductWithHpp[] | null>(null);
  const [categories, setCategories] = useState<ProductCategory[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [editingMaterial, setEditingMaterial] = useState<RawMaterial | "new" | null>(null);
  const [editingProduct, setEditingProduct] = useState<ProductWithHpp | "new" | null>(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [m, p, c] = await Promise.all([
        hppListMaterials(),
        hppListProducts(),
        hppListCategories(),
      ]);
      setMaterials(m);
      setProducts(p);
      setCategories(c);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Tidak dapat memuat data produk.");
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const loading = materials === null || products === null || categories === null;

  // M9, Task C: the forms open as bottom sheets over the list — the list
  // stays mounted behind them, so the user never loses their place.
  return (
    <div className="flex flex-col gap-4 px-4 pt-6">
      <div>
        <h1 className="text-xl font-bold leading-7">Produk & HPP</h1>
        <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
          Bahan baku, resep produk, dan HPP riil per pcs beserta margin.
        </p>
      </div>

      <div
        role="tablist"
        aria-label="Segmen Produk dan HPP"
        className="flex rounded-xl border border-border-subtle bg-bg-surface p-1"
      >
        {(
          [
            { id: "products", label: "Produk Jual" },
            { id: "materials", label: "Bahan Baku" },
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

      {loading ? (
        <div className="flex flex-col gap-3" aria-label="Memuat data">
          <div className="h-24 animate-pulse rounded-xl bg-bg-subtle" />
          <div className="h-24 animate-pulse rounded-xl bg-bg-subtle" />
          <div className="h-24 animate-pulse rounded-xl bg-bg-subtle" />
        </div>
      ) : segment === "materials" ? (
        <>
          <button
            type="button"
            onClick={() => setEditingMaterial("new")}
            className="flex min-h-12 w-full items-center justify-center gap-1 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary"
          >
            <Plus className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            Tambah Bahan
          </button>
          {materials.length === 0 ? (
            <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
              <p className="text-sm font-semibold leading-5">Belum ada bahan baku</p>
              <p className="mt-1 text-sm font-medium leading-5 text-text-secondary">
                Daftarkan bahan baku dulu sebelum menyusun resep produk.
              </p>
            </div>
          ) : (
            <ul className="flex flex-col gap-3">
              {materials.map((m) => {
                const lowStock = m.minStockBaseQty > 0 && m.stockBaseQty < m.minStockBaseQty;
                return (
                  <li key={m.id}>
                    <button
                      type="button"
                      onClick={() => setEditingMaterial(m)}
                      className="w-full rounded-xl border border-border-subtle bg-bg-surface p-4 text-left"
                    >
                      <span className="flex items-start justify-between gap-2">
                        <span>
                          <span className="block text-[15px] font-semibold leading-6">
                            {m.name}
                          </span>
                          <span className="mt-0.5 block text-xs leading-4 text-text-secondary">
                            {m.sku} · 1 {m.purchaseUnitLabel} = <span className="numeric">{formatQty(m.conversionFactor)} {m.baseUnitLabel}</span>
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
                          <span className="font-medium text-text-secondary">Stok </span>
                          <span className="numeric font-semibold">
                            {formatQty(m.stockBaseQty)} {m.baseUnitLabel}
                          </span>
                        </span>
                        <span className="text-sm leading-5">
                          <span className="font-medium text-text-secondary">
                            Harga beli per 1 {m.purchaseUnitLabel}{" "}
                          </span>
                          <span className="numeric font-semibold">
                            {formatRupiah(m.purchasePrice)}
                          </span>
                        </span>
                        {lowStock && (
                          <span className="flex items-center gap-1 text-status-warning">
                            <AlertTriangle className="h-4 w-4" strokeWidth={1.75} aria-hidden />
                            <Pill tone="warning" label="Stok Rendah" />
                          </span>
                        )}
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </>
      ) : (
        <>
          <button
            type="button"
            onClick={() => setEditingProduct("new")}
            disabled={materials.length === 0 && products.length === 0}
            className="flex min-h-12 w-full items-center justify-center gap-1 rounded-xl bg-brand-primary text-sm font-semibold text-brand-on-primary disabled:opacity-60"
          >
            <Plus className="h-5 w-5" strokeWidth={1.75} aria-hidden />
            Tambah Produk
          </button>
          {materials.length === 0 && (
            <p className="text-sm font-medium leading-5 text-text-secondary">
              Produk membutuhkan bahan baku. Tambah bahan di segmen Bahan Baku
              terlebih dahulu.
            </p>
          )}
          {products.length === 0 ? (
            <div className="rounded-xl border border-border-subtle bg-bg-surface p-4">
              <p className="text-sm font-semibold leading-5">Belum ada produk</p>
              <p className="mt-1 flex items-start gap-2 text-sm font-medium leading-5 text-text-secondary">
                <Layers className="mt-0.5 h-4 w-4 shrink-0" strokeWidth={1.75} aria-hidden />
                Tambah produk pertama beserta resep dan biaya pembuatannya untuk
                melihat HPP riil dan margin.
              </p>
            </div>
          ) : (
            <ul className="flex flex-col gap-3">
              {products.map((p) => (
                <li key={p.id}>
                  <button
                    type="button"
                    onClick={() => setEditingProduct(p)}
                    className="w-full rounded-xl border border-border-subtle bg-bg-surface p-4 text-left"
                  >
                    <span className="flex items-start justify-between gap-2">
                      <span className="flex min-w-0 items-start gap-3">
                        <ProductPhoto
                          productId={p.id}
                          photoPath={p.photoPath}
                          alt={p.name}
                          className="h-14 w-14 shrink-0 rounded-lg"
                        />
                        <span className="min-w-0">
                          <span className="block text-[15px] font-semibold leading-6">
                            {p.name}
                          </span>
                          <span className="mt-0.5 block text-xs leading-4 text-text-secondary">
                            {p.sku} · {p.categoryName}
                          </span>
                        </span>
                      </span>
                      <ChevronRight
                        className="mt-1 h-5 w-5 shrink-0 text-text-secondary"
                        strokeWidth={1.75}
                        aria-hidden
                      />
                    </span>
                    <span className="mt-3 grid grid-cols-2 gap-2 text-sm leading-5">
                      <span>
                        <span className="block font-medium text-text-secondary">Harga Jual</span>
                        <span className="numeric font-semibold">
                          {formatRupiah(p.sellingPrice)}
                        </span>
                      </span>
                      <span>
                        <span className="block font-medium text-text-secondary">HPP Riil</span>
                        <span className="numeric font-semibold">
                          {formatRupiah(p.totalHpp)}
                        </span>
                      </span>
                      <span>
                        <span className="block font-medium text-text-secondary">Laba Kotor</span>
                        <span className="numeric font-semibold">
                          {formatRupiah(p.grossProfit)}
                        </span>
                      </span>
                      <span>
                        <span className="block font-medium text-text-secondary">Margin</span>
                        <span className="numeric font-semibold">{p.marginPct}%</span>
                      </span>
                    </span>
                    <span className="mt-3 flex items-center gap-2">
                      <Pill
                        tone={
                          p.recipe.length === 0
                            ? "muted"
                            : p.lowMargin
                              ? "warning"
                              : "profit"
                        }
                        label={
                          p.recipe.length === 0
                            ? "Tanpa Resep"
                            : p.lowMargin
                              ? "Low Margin"
                              : "Profit"
                        }
                      />
                      <span className="flex items-center gap-1 text-xs font-medium leading-4 text-text-secondary">
                        <Package className="h-4 w-4" strokeWidth={1.75} aria-hidden />
                        {p.recipe.length === 0
                          ? "Resep belum diisi"
                          : <><span className="numeric">{p.recipe.length}</span> bahan · HPP bahan <span className="numeric">{formatRupiah(p.materialHpp)}</span></>}
                      </span>
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </>
      )}

      {editingMaterial !== null && (
        <Sheet
          title={editingMaterial === "new" ? "Tambah Bahan Baku" : "Ubah Bahan Baku"}
          onClose={() => setEditingMaterial(null)}
        >
          <MaterialForm
            initial={editingMaterial === "new" ? undefined : editingMaterial}
            onSaved={() => {
              setEditingMaterial(null);
              void load();
            }}
          />
        </Sheet>
      )}

      {editingProduct !== null && (
        <Sheet
          title={editingProduct === "new" ? "Tambah Produk" : "Ubah Produk & Resep"}
          onClose={() => setEditingProduct(null)}
        >
          <ProductEditor
            initial={editingProduct === "new" ? undefined : editingProduct}
            materials={materials ?? []}
            categories={categories ?? []}
            onSaved={() => {
              setEditingProduct(null);
              void load();
            }}
          />
        </Sheet>
      )}
    </div>
  );
}
