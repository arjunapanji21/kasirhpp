-- KasirHPP — 004_material_purchase_price.sql (M12)
--
-- Material cost basis changes from "price per smallest base unit" to
-- "harga beli per satuan beli" (Arjuna, 2026-12-16: users know the
-- purchase price, not the per-ml/per-gram price). raw_materials gains
-- purchase_price (i64 Rupiah per 1 purchase unit); recipe line cost is
-- ceil(usage_base_qty * purchase_price / conversion_factor), computed
-- exactly in kasir-core. current_unit_cost stays as a derived cache
-- (round(purchase_price / conversion_factor)) for inventory movement
-- snapshots only — HPP no longer reads it.
--
-- Additive only, user_version stays 1: old .khpp.bak files keep
-- restoring and gain the column on reopen. migrate.rs applies this
-- file only when the column is missing. Existing rows are backfilled
-- from the old per-base-unit cost so their HPP does not change.
ALTER TABLE raw_materials ADD COLUMN purchase_price INTEGER NOT NULL DEFAULT 0 CHECK (purchase_price >= 0);
UPDATE raw_materials
SET purchase_price = CAST(ROUND(current_unit_cost * conversion_factor) AS INTEGER)
WHERE purchase_price = 0 AND current_unit_cost > 0;
