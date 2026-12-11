# KasirHPP — Project Plan

Source of truth: `docs/` — PRD, DESIGN, DATABASE, FLOWCHART, PANDUAN_PENGGUNAAN, USER_GUIDE v1.0.0 (Docs v1.0.0).
Status: started 2026-12-10. All six docs read in full. Scaffold only — no app code yet beyond manifests and migrations.

Separate project from RelayDesk. Do not mix RelayDesk docs, plans, or decisions here.

## What it is

Offline-first mobile POS + true HPP (Harga Pokok Penjualan) calculator + double-entry accounting for UMKM, on portrait smartphones. Android v1.0 primary launch; iOS architecture-ready but out of scope for v1.0 packaging.

- **Stack:** Tauri v2 Mobile (Android WebView + Rust Core), React 19 + TypeScript + TailwindCSS v4, Zustand + TanStack Query, SQLite WAL (`rusqlite` bundled), `i64` Rupiah everywhere (zero float drift).
- **Core idea:** raw-material purchase receipts (*nota belanja bahan*) feed weighted-average ingredient costs into product recipes (BOM) + per-unit production cost, producing a live **True Unit HPP**. Every sale, purchase, and expense posts balanced double-entry journals, so Laba Rugi, Arus Kas, and Neraca are always reconciled — with no internet, no cloud fee.
- **Personas:** Budi (31, solo owner-operator, Free tier, primary); Sari (36, bakery owner, Pro); Rina (22, cashier, Pro restricted role).
- **Freemium:** Free = single Owner, all 6 core modules unlimited. Pro = Owner + up to 10 Cashiers, unlocked by an offline Ed25519-signed license key (`KHPP-PRO-...`) sealed in Android Keystore.
- **Backup:** full DB export to AES-256-GCM encrypted `.khpp.bak` with SHA-256 manifest; verified restore on a new phone with zero re-setup.

## Design direction (anti-slop: DESIGN.md is mandatory)

DESIGN.md in `docs/` is the direction. Do not invent another one.

- Tokens: `--bg-primary` #F8FAFC / #090D16, `--bg-surface` #FFFFFF / #111827, `--bg-subtle` #F1F5F9 / #1E293B, `--border-subtle` #E2E8F0 / #273449, `--text-primary` #0F172A / #F8FAFC, `--text-secondary` #475569 / #94A3B8, `--brand-primary` Teal #0F766E / #14B8A6, profit #15803D / #22C55E, warning #B45309 / #F59E0B, danger #B91C1C / #EF4444.
- Typography: Plus Jakarta Sans (fallback Inter/system-ui); JetBrains Mono tabular-nums for all currency, quantities, HPP figures, receipts.
- Portrait 360–430dp (up to 480dp), bottom nav 64px, thumb-zone CTAs min-height 48px, radius 12px, swipeable bottom sheets (Vaul), skeleton loading states.
- Strictly zero-emoji everywhere. Lucide icons, 1.75px stroke. Light + dark mode. Status pills uppercase: `PROFIT`, `LOW MARGIN`, `BALANCED`.
- Owner nav (5 tabs): POS, Produk & HPP, Belanja & Biaya, Laporan, Pengaturan. Cashier nav (Pro, 2 tabs): POS, Shift & Printer.
- Low-margin threshold default 20%.

Anti-slop applies to every UI, user-facing copy, and code comment in this project. Mode: **During** (same working method as RelayDesk, chosen by Arjuna for this project) — guide while building, close every UI delivery with the Delivery Gate report (PASS/FAIL, honest).

## Milestones

### M0 — Scaffold (this step)
Monorepo layout, docs in place, toolchain check, plan. Done except the open decisions below.

### M1 — Core shell + database (P0) — DONE 2026-12-10
- `crates/kasir-core/`: real engine — `hpp.rs` (weighted-average cost, True Unit HPP, margin), `ledger.rs` (balanced-journal validation + `insert_journal`/`post_journal`), `migrate.rs` (pragmas WAL + `foreign_keys = ON` + `synchronous = FULL`, migration runner), `auth.rs` (Argon2id PIN hash/verify, 6-digit format check), `error.rs`. `cargo test`: **13 passed, 0 failed** (weighted-average, True Unit HPP Rp 10.800 / margin 28% verified example, unbalanced-journal rejection, migrations + seed, PIN auth).
- `apps/kasirhpp/src-tauri/`: Tauri v2 shell (`com.kasirhpp.app`, portrait 430×932), DB init in `setup` (migrations 001+002, assert `user_version = 1`), IPC envelope per DESIGN.md §3.2. Real: `onboarding_get_status`, `onboarding_complete_setup` (Owner insert + opening journal Debit 1101/1102 vs Kredit 3101 in one transaction), `auth_login_pin` (Argon2id verify), `license_get_status` (FREE default). Stub `NOT_IMPLEMENTED` (no fake results): HPP (M2), purchase/expense (M3), POS/printer (M4), reports (M5), backup/license activation (M6). `cargo check`: passes, zero warnings.
- `apps/kasirhpp/src/`: React shell — 5-tab bottom nav (POS, Produk & HPP, Belanja & Biaya, Laporan, Pengaturan), theme toggle terang/gelap with DESIGN.md tokens, 4-step onboarding wizard calling `onboarding_complete_setup`, honest placeholders for M2–M6. `npm run build` (`tsc` + Vite): passes.
- Migrations re-verified on a throwaway DB: 17 tables, 10 indexes, 15 accounts, 3 categories, 3 templates, `user_version = 1`, `integrity_check` ok. Onboarding journal flow simulated in SQL: opening Rp 1.500.000 balanced, Assets == Equity.
- Fixes made during M1: `@tauri-apps/plugin-share` does not exist on npm — removed from `package.json` (share stays a Rust-side M6 item); `tauri.conf.json` `bundle.identifier` is not a valid Tauri v2 field — removed (top-level `identifier` kept); placeholder `icons/icon.png` added (teal square + K; final launcher icon lands with Android packaging).
- NOT verified on this machine: running the Tauri app itself (`cargo tauri dev` / `cargo tauri build`) — desktop run needs WebView system libs and Android run needs Java + Android SDK + `aarch64-linux-android` target, all still missing (see Toolchain check). The onboarding flow is type-checked and its SQL + journal logic are unit-tested, but no live end-to-end run has happened yet.

### M2 — HPP engine + products & recipes (P0) — DONE 2026-12-10
- `crates/kasir-core/src/catalog.rs` (new): master bahan baku (CRUD + validasi SKU unik, faktor konversi > 0, FR-HPP-01), produk + resep BOM (FR-HPP-02), biaya produksi per unit (FR-HPP-03), live True Unit HPP + margin % + flag LOW MARGIN dari threshold `store_settings` (default 20%, FR-HPP-04). `recalculate_product_hpp` / `recalculate_products_for_materials` menghitung ulang HPP cached dari `current_unit_cost` bahan — dipakai lagi di M3 saat nota belanja masuk. Edit harga satuan bahan langsung juga me-refresh HPP cached produk terkait dalam transaksi yang sama. `cargo test`: **22 passed, 0 failed** (13 dari M1 + 9 baru: CRUD bahan, validasi + SKU duplikat, HPP terverifikasi Rp 10.800 / margin 28%, HPP berubah saat harga bahan naik — weighted-average 100 @ Rp 1.500 + 50 @ Rp 90.000 → Rp 1.600 — sampai LOW MARGIN, batas margin tepat 20% (bukan LOW) vs 19% (LOW), resep kosong → HPP bahan 0, penolakan resep bahan tak dikenal/duplikat/jumlah 0, recalc hanya produk terkait).
- `apps/kasirhpp/src-tauri/src/main.rs`: stub `hpp_*` diganti implementasi nyata — `hpp_list_materials`, `hpp_upsert_material`, `hpp_list_categories`, `hpp_list_products`, `hpp_get_product`, `hpp_upsert_product_recipe` — dengan envelope IPC DESIGN.md §3.2. RBAC guard `require_owner` di boundary: sesi Kasir yang tersimpan ditolak `FORBIDDEN_ROLE` untuk `hpp_*`; sesi disimpan saat onboarding/login. Tanpa sesi tersimpan (aliran M1, perangkat single-owner tanpa login gate) guard mengizinkan — login wajib + akun Kasir penuh baru di M6. `cargo check`: passes, zero warnings.
- `apps/kasirhpp/src/pages/ProductsPage.tsx`: placeholder diganti layar sungguhan — segmen Produk Jual / Bahan Baku, kartu bahan (stok, harga satuan, pill STOK RENDAH), kartu produk (harga jual, HPP riil, laba kotor, margin %, pill PROFIT / LOW MARGIN / TANPA RESEP), form bahan baku, editor resep BOM dengan ringkasan HPP live (rumus sama dengan Rust, ceil per baris). Tanpa angka karangan: daftar kosong sampai pengguna mengisi; produk tanpa resep ditandai TANPA RESEP. `npm run build` (`tsc` + Vite): passes.
- NOT verified on this machine: live end-to-end run of the Tauri app (`cargo tauri dev`/`build`) — desktop run now has the GTK/WebKit dev libs (see Toolchain check) but was not attempted; Android run still needs Java + Android SDK + `aarch64-linux-android` target.

### M3 — Purchases & expenses (P0) — DONE 2026-12-11
- `crates/kasir-core/src/purchases.rs` (new): nota belanja bahan (FR-PUR-01..02) dalam satu transaksi — insert nota + baris, tambah stok, hitung ulang harga satuan rata-rata tertimbang (rumus M2 yang sama), catat `inventory_movements` `PURCHASE_IN`, posting jurnal berimbang Debit **1201** Persediaan Bahan Baku / Kredit 1101 Kas atau 1102 Bank (FR-PUR-02), lalu kaskade HPP via `recalculate_products_for_materials` dari M2. Riwayat harga per bahan dibaca dari `purchase_receipt_items` (FR-PUR-03, P1). Biaya operasional (FR-OPX-01..03): validasi akun 5201–5207 dari COA, jurnal otomatis Debit 52xx / Kredit 1101 atau 1102, template cepat dari seed (Gas LPG 3kg Rp 22.000, Token Listrik Rp 50.000, Es Batu Kristal Rp 15.000), nomor nota `NB-YYYYMMDD-NNN` dan nomor biaya `BY-YYYYMMDD-NNN` berurutan per hari. Semua uang `i64` Rupiah. **Koreksi terhadap brief M3:** brief menyebut jurnal Debit 1103 / Kredit 2101, tetapi COA seed di DATABASE.md §3.2 tidak memiliki akun 1103 maupun 2101 — akun persediaan adalah **1201**, dan `payment_account_code` nota dibatasi CHECK ke 1101/1102 — jadi jurnal mengikuti skema, bukan brief. Semua input buruk ditolak sebelum tulis apa pun (bahan tak dikenal/duplikat, qty 0, total baris 0, akun di luar 5201–5207, tanggal bukan YYYY-MM-DD); rollback atomik dibuktikan tes. `cargo test`: **29 passed, 0 failed** (22 dari M1+M2 + 7 baru: rata-rata tertimbang 100 @ Rp 1.500 + 50 @ Rp 90.000 → Rp 1.600 dengan stok 150, HPP Roti Bakar Cokelat naik 10.800 → 11.000 / margin 26%, jurnal berimbang tunai dan bank, rollback atomik 7 input buruk, nomor berurutan, jurnal biaya seimbang, template cocok seed, penolakan biaya buruk).
- `apps/kasirhpp/src-tauri/src/main.rs`: stub `purchase_record_receipt`/`expense_record_operational` diganti perintah nyata — `purchase_create`, `purchase_list`, `purchase_get`, `purchase_material_price_history`, `expense_create`, `expense_list`, `expense_list_accounts`, `expense_templates_list` — dengan envelope IPC DESIGN.md §3.2 dan guard `require_owner` (kini berparameter area: "HPP, bahan baku, dan resep" vs "Belanja & Biaya"; sesi Kasir → FORBIDDEN_ROLE). `resolve_actor` memakai sesi login bila ada, atau akun OWNER bila belum ada login gate (aliran M1, M6 penuh). `cargo check`: passes, zero warnings.
- `apps/kasirhpp/src/pages/PurchasesPage.tsx`: placeholder diganti layar sungguhan mengikuti pola ProductsPage — segmen Belanja / Biaya, daftar nota (nomor, supplier, tanggal, total, jumlah bahan, sumber bayar) dengan tampilan detail (rincian bahan, harga satuan tercatat), form nota (supplier, tanggal, sumber bayar, baris bahan dinamis dengan konversi satuan, total baris, hint harga beli terakhir per bahan, total nota live, penjelasan jurnal), daftar biaya + template cepat (tombol Isi dan Catat langsung) + form biaya (kategori dari COA 5201–5207, jumlah, tanggal, sumber bayar). `npm run build` (`tsc` + Vite): passes.
- NOT verified on this machine: live end-to-end run of the Tauri app (`cargo tauri dev`/`build`) — IPC end-to-end belum diuji di aplikasi berjalan; hanya unit test Rust, `cargo check`, dan `npm run build`.
- CI fix 2026-12-11 (run #19): `tauri android build` menjalankan `cargo build --lib`, jadi `src-tauri` harus punya target library — `src/main.rs` dipecah menjadi `src/lib.rs` (seluruh app + `#[cfg_attr(mobile, tauri::mobile_entry_point)] pub fn run()`) dan `src/main.rs` tipis (`kasirhpp_lib::run()`), dengan `[lib] name = "kasirhpp_lib"` di Cargo.toml. `cargo check` dan `cargo check --lib` lolos di mesin ini; build `--lib` untuk Android hanya bisa dibuktikan oleh CI.

### M4 — POS checkout + thermal printing (P0)
Portrait catalog + cart sheet, Cash/QRIS/Transfer with change calculation (FR-POS-01..02), atomic sale with HPP snapshot + recipe stock deduction + revenue/COGS journals + idempotency `client_request_id` (FR-POS-03, P1 void FR-POS-04); Bluetooth ESC/POS 58/80mm printing with reprint + digital share fallback (FR-PRT-01..02). KPI-02: checkout-to-print < 1.5 s.

### M5 — Financial reports (P0)
Laba Rugi, Arus Kas, Neraca (FR-FIN-01..03) from journal lines only, with `Assets == Liabilities + Equity` assertion, date filters (Today/Week/Month/Custom), PDF/CSV export (FR-FIN-04, P1).

### M6 — Backup, licensing & polish (P0/P1)
AES-256-GCM `.khpp.bak` export/restore with SHA-256 manifest + pre-restore rollback snapshot (FR-BAK-01..03); offline Ed25519 Pro license activation + Cashier PIN management with RBAC at the Rust IPC boundary (FR-LIC-01..03); backup reminder badge; KPI verification (onboarding < 4 min, cold start < 1.2 s, 100% offline, 100% restore parity).

## Toolchain check (2026-12-10, this machine)

- Node v24.22.1, npm 10.9.4, bun 1.4.4 — present.
- Rust / Cargo 1.100.1 — present via rustup at `~/.cargo/bin` (installed 2026-12-10 for RelayDesk). Note: `~/.cargo/bin` is NOT on the default shell PATH here; prefix commands with `export PATH="$HOME/.cargo/bin:$PATH"`.
- Installed Rust target: only `x86_64-unknown-linux-gnu`. No `aarch64-linux-android` target yet.
- Java — NOT installed. Android SDK (`ANDROID_HOME`/`ANDROID_SDK_ROOT`) — NOT installed. Tauri CLI — NOT installed.
- Python 3.12.3, sqlite3 3.45.1 — present.
- 2026-12-10 (during M2): library dev Linux untuk Tauri desktop dipasang via apt (`libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`) — `cargo check` di `src-tauri` kini berjalan di mesin ini. Sebelumnya `cargo check` gagal karena `gdk-3.0` tidak ditemukan; klaim M1 bahwa check itu lolos tidak dapat direproduksi sebelum library ini dipasang.
- **Blocker for a real Android build:** no Java + no Android SDK means `cargo tauri android build` cannot run on this machine yet. Scaffold, React shell, Rust Core logic, and SQLite verification CAN proceed here; the first real `.apk` build needs Java + Android SDK installed here, or the build moved to Arjuna's computer.
- M0 database groundwork done 2026-12-10: `migrations/001_initial_schema.sql` (DATABASE.md §3.1 verbatim) + `002_seed_defaults.sql` (§3.2 verbatim) verified against a throwaway DB — 17 tables, 10 indexes, 15 accounts, 3 categories, 3 expense templates, `user_version = 1`, `integrity_check` ok, `foreign_key_check` clean. HPP formula spot-checked: Roti Bakar Cokelat (2×Rp 1.500 roti + 15g×Rp 120 mentega + 25g×Rp 200 cokelat = Rp 9.800 material + Rp 1.000 produksi = Rp 10.800 true HPP, margin 28% on Rp 15.000 → PROFIT).

## Open decisions (need Arjuna)

1. Anti-slop mode: **During** — applied from the start for this project, same as RelayDesk.
2. First build step: **Prototipe UI dulu** — decided by Arjuna 2026-12-10, delivered as clickable prototype `kasirhpp-ui-prototype` (5 tabs, DESIGN.md tokens, Delivery Gate PASS as prototype). M1 core/database done 2026-12-10 (13 unit tests lolos, `cargo check` dan `npm run build` bersih). M2 HPP engine + products & recipes done 2026-12-10 (22 unit tests lolos, `cargo check` dan `npm run build` bersih). Next: M3 purchases & expenses.
3. Build machine for Android: install Java + Android SDK here so the `.apk` can be built in this workspace, or build on Arjuna's computer? (Rust is already here; only the Android side is missing.)
4. Project hub Space: build one like RelayDesk's, on request.

## Layout

```
apps/kasirhpp/         Tauri v2 Mobile app (React 19 + TS + Tailwind v4)
crates/kasir-core/     Rust Core (HPP engine, ledger, crypto, backup, IPC)
packages/shared/       Shared TS IPC contracts + design tokens
migrations/            SQLite migrations (001 schema + 002 seed, from DATABASE.md §3)
docs/                  PRD, DESIGN, DATABASE, FLOWCHART, guides (v1.0.0)
```
