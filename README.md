# KasirHPP

Offline-first mobile POS, true HPP (Harga Pokok Penjualan) calculator, and
double-entry accounting for UMKM — on portrait smartphones.

- **Stack:** Tauri v2 Mobile (Android WebView + Rust Core), React 19 +
  TypeScript + TailwindCSS v4, Zustand + TanStack Query, SQLite WAL
  (`rusqlite`), all money as `i64` Rupiah (zero float drift).
- **Core idea:** supplier purchase receipts (*nota belanja bahan*) feed
  weighted-average ingredient costs into product recipes (BOM) plus per-unit
  production cost, producing a live **True Unit HPP**. Every sale, purchase,
  and expense posts balanced double-entry journals, so Laba Rugi, Arus Kas,
  and Neraca stay reconciled — with no internet and no cloud fee.
- **Tiers:** Free — single Owner, all 6 core modules unlimited. Pro — Owner +
  up to 10 Cashiers, unlocked by an offline Ed25519-signed license key
  (`KHPP-PRO-...`) sealed in the Android Keystore.
- **Backup:** full database export to an AES-256-GCM encrypted `.khpp.bak`
  archive with a SHA-256 manifest; verified restore on a new phone with
  zero re-setup.

## Docs

`docs/` holds the v1.0.0 specification: PRD, DESIGN (mandatory design
direction), DATABASE (17 tables, seed data, reporting queries), FLOWCHART,
PANDUAN_PENGGUNAAN, USER_GUIDE.

## Status

Milestones M0–M6 are tracked in `PROJECT_PLAN.md`. M0 (scaffold) and M1
(core shell + database, 13 unit tests) are done. Android builds run on
GitHub Actions (see `.github/workflows/` once added) — no Java or Android
SDK is required on a dev machine for the Rust Core and frontend checks:

```sh
cargo test -p kasir-core
npm --prefix apps/kasirhpp install
npm --prefix apps/kasirhpp run build
```

## Layout

```
apps/kasirhpp/         Tauri v2 Mobile app (React 19 + TS + Tailwind v4)
crates/kasir-core/     Rust Core (HPP engine, ledger, crypto, backup, IPC)
packages/shared/       Shared TS IPC contracts + design tokens
migrations/            SQLite migrations (001 schema + 002 seed)
docs/                  PRD, DESIGN, DATABASE, FLOWCHART, guides (v1.0.0)
```
