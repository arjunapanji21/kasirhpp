// Raw-material master, products, and recipes (BOM) — PRD FR-HPP-01..04,
// DESIGN.md §3.1 formulas, DATABASE.md §3 tables raw_materials, products,
// product_recipes, store_settings.
//
// Money is i64 whole Rupiah everywhere. Physical quantities are f64 in
// standardised base units (gram, ml, pcs). A material's price is its
// harga beli per purchase unit (purchase_price, M12); product HPP is
// always computed live from it, so a price change flows
// into every affected product; the cached_material_hpp / cached_total_hpp
// columns are refreshed by the same recalculation and are what POS
// snapshots freeze at sale time (M4).

use crate::hpp::{derived_unit_cost, gross_profit, is_low_margin, margin_pct, recipe_line_cost, true_unit_hpp};
use crate::CoreError;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawMaterial {
    pub id: String,
    pub sku: String,
    pub name: String,
    pub purchase_unit_label: String,
    pub base_unit_label: String,
    pub conversion_factor: f64,
    pub stock_base_qty: f64,
    pub min_stock_base_qty: f64,
    /// Harga beli: Rupiah per 1 purchase unit (M12 cost basis).
    pub purchase_price: i64,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawMaterialInput {
    pub material_id: Option<String>,
    pub sku: String,
    pub name: String,
    pub purchase_unit_label: String,
    pub base_unit_label: String,
    pub conversion_factor: f64,
    pub min_stock_base_qty: f64,
    /// Harga beli: Rupiah per 1 purchase unit.
    pub purchase_price: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductCategory {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeLine {
    pub material_id: String,
    pub material_name: String,
    pub material_sku: String,
    pub base_unit_label: String,
    pub usage_base_qty: f64,
    pub purchase_unit_label: String,
    /// Harga beli per purchase unit; line cost divides by the factor.
    pub purchase_price: i64,
    pub conversion_factor: f64,
    pub line_cost: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductWithHpp {
    pub id: String,
    pub category_id: String,
    pub category_name: String,
    pub sku: String,
    pub name: String,
    pub selling_price: i64,
    pub unit_production_cost: i64,
    pub material_hpp: i64,
    pub total_hpp: i64,
    pub gross_profit: i64,
    pub margin_pct: i64,
    pub low_margin: bool,
    pub is_active: bool,
    pub recipe: Vec<RecipeLine>,
    /// Optional photo file name (M9), stored in <app data dir>/photos/.
    /// `None` when the product has no photo — the UI shows a fallback
    /// tile instead (category icon / initial, never a fake photo).
    pub photo_path: Option<String>,
}

/// Cashier-safe product row for the POS catalog (M10 fix for the latent
/// M9 bug: `hpp_list_products` is Owner-only, so a logged-in cashier
/// could not load the POS catalog at all).
///
/// Deliberately contains NO cost data: no HPP, no unit production cost,
/// no recipe, no margin. Only what POS needs to sell: identity, price,
/// availability, category, photo. There is no per-product stock column
/// in the schema (products are made to order; stock lives in
/// raw_materials) — availability here is `is_active`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PosProduct {
    pub id: String,
    pub category_id: String,
    pub category_name: String,
    pub name: String,
    pub selling_price: i64,
    pub is_active: bool,
    /// Optional photo file name (M9), stored in <app data dir>/photos/.
    pub photo_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeIngredientInput {
    pub material_id: String,
    pub usage_qty: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductRecipeInput {
    pub product_id: Option<String>,
    pub sku: String,
    pub name: String,
    pub category_id: String,
    pub selling_price: i64,
    pub unit_production_cost: i64,
    pub ingredients: Vec<RecipeIngredientInput>,
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::InvalidInput(message.into())
}

fn is_unique_violation(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(ffi, _)
            if ffi.code == rusqlite::ErrorCode::ConstraintViolation
    )
}

// Low-margin threshold from store_settings (default 20, DATABASE.md §3.1).
pub fn low_margin_threshold(conn: &Connection) -> Result<i64, CoreError> {
    let threshold: i64 = conn.query_row(
        "SELECT low_margin_threshold_pct FROM store_settings WHERE id = 1",
        [],
        |row| row.get(0),
    )?;
    Ok(threshold.clamp(0, 100))
}

fn read_material(conn: &Connection, material_id: &str) -> Result<RawMaterial, CoreError> {
    conn.query_row(
        "SELECT id, sku, name, purchase_unit_label, base_unit_label, conversion_factor, \
         stock_base_qty, min_stock_base_qty, purchase_price, is_active \
         FROM raw_materials WHERE id = ?1",
        params![material_id],
        |row| {
            Ok(RawMaterial {
                id: row.get(0)?,
                sku: row.get(1)?,
                name: row.get(2)?,
                purchase_unit_label: row.get(3)?,
                base_unit_label: row.get(4)?,
                conversion_factor: row.get(5)?,
                stock_base_qty: row.get(6)?,
                min_stock_base_qty: row.get(7)?,
                purchase_price: row.get(8)?,
                is_active: row.get::<_, i64>(9)? == 1,
            })
        },
    )
    .optional()?
    .ok_or_else(|| invalid(format!("Bahan baku {material_id} tidak ditemukan.")))
}

pub fn list_materials(conn: &Connection) -> Result<Vec<RawMaterial>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, sku, name, purchase_unit_label, base_unit_label, conversion_factor, \
         stock_base_qty, min_stock_base_qty, purchase_price, is_active \
         FROM raw_materials WHERE is_active = 1 ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(RawMaterial {
            id: row.get(0)?,
            sku: row.get(1)?,
            name: row.get(2)?,
            purchase_unit_label: row.get(3)?,
            base_unit_label: row.get(4)?,
            conversion_factor: row.get(5)?,
            stock_base_qty: row.get(6)?,
            min_stock_base_qty: row.get(7)?,
            purchase_price: row.get(8)?,
            is_active: row.get::<_, i64>(9)? == 1,
        })
    })?;
    let mut materials = Vec::new();
    for row in rows {
        materials.push(row?);
    }
    Ok(materials)
}

fn validate_material_input(input: &RawMaterialInput) -> Result<(), CoreError> {
    if input.sku.trim().is_empty() {
        return Err(invalid("SKU bahan baku harus diisi."));
    }
    if input.name.trim().is_empty() {
        return Err(invalid("Nama bahan baku harus diisi."));
    }
    if input.purchase_unit_label.trim().is_empty() {
        return Err(invalid("Satuan beli harus diisi."));
    }
    if input.base_unit_label.trim().is_empty() {
        return Err(invalid("Satuan pakai resep harus diisi."));
    }
    if !input.conversion_factor.is_finite() || input.conversion_factor <= 0.0 {
        return Err(invalid("Faktor konversi harus lebih dari 0."));
    }
    if !input.min_stock_base_qty.is_finite() || input.min_stock_base_qty < 0.0 {
        return Err(invalid("Batas minimum stok tidak boleh negatif."));
    }
    if input.purchase_price < 0 {
        return Err(invalid("Harga beli bahan tidak boleh negatif."));
    }
    Ok(())
}

pub fn upsert_material(
    conn: &mut Connection,
    input: &RawMaterialInput,
) -> Result<RawMaterial, CoreError> {
    validate_material_input(input)?;
    let tx = conn.transaction()?;
    let material_id = match &input.material_id {
        Some(id) => {
            let exists: Option<String> = tx
                .query_row(
                    "SELECT id FROM raw_materials WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()?;
            let id = exists.ok_or_else(|| invalid(format!("Bahan baku {id} tidak ditemukan.")))?;
            tx.execute(
                "UPDATE raw_materials SET sku = ?1, name = ?2, purchase_unit_label = ?3, \
                 base_unit_label = ?4, conversion_factor = ?5, min_stock_base_qty = ?6, \
                 purchase_price = ?7, current_unit_cost = ?8, \
                 updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?9",
                params![
                    input.sku.trim(),
                    input.name.trim(),
                    input.purchase_unit_label.trim(),
                    input.base_unit_label.trim(),
                    input.conversion_factor,
                    input.min_stock_base_qty,
                    input.purchase_price,
                    derived_unit_cost(input.purchase_price, input.conversion_factor),
                    id,
                ],
            )
            .map_err(|e| {
                if is_unique_violation(&e) {
                    invalid(format!("SKU {} sudah dipakai bahan lain.", input.sku.trim()))
                } else {
                    CoreError::Database(e)
                }
            })?;
            id
        }
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO raw_materials (id, sku, name, purchase_unit_label, base_unit_label, \
                 conversion_factor, stock_base_qty, min_stock_base_qty, purchase_price, \
                 current_unit_cost, is_active) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?9, 1)",
                params![
                    id,
                    input.sku.trim(),
                    input.name.trim(),
                    input.purchase_unit_label.trim(),
                    input.base_unit_label.trim(),
                    input.conversion_factor,
                    input.min_stock_base_qty,
                    input.purchase_price,
                    derived_unit_cost(input.purchase_price, input.conversion_factor),
                ],
            )
            .map_err(|e| {
                if is_unique_violation(&e) {
                    invalid(format!("SKU {} sudah dipakai bahan lain.", input.sku.trim()))
                } else {
                    CoreError::Database(e)
                }
            })?;
            id
        }
    };
    // A direct edit of the purchase price is a price change like a purchase is:
    // every product using this material gets its cached HPP refreshed in
    // the same transaction, so the cached value never lags the live one.
    recalculate_products_for_materials(&tx, &[material_id.clone()])?;
    tx.commit()?;
    read_material(conn, &material_id)
}

pub fn list_categories(conn: &Connection) -> Result<Vec<ProductCategory>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, name FROM product_categories WHERE is_active = 1 ORDER BY sort_order, name",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ProductCategory { id: row.get(0)?, name: row.get(1)? })
    })?;
    let mut categories = Vec::new();
    for row in rows {
        categories.push(row?);
    }
    Ok(categories)
}

// Live HPP for one product, computed from the harga beli of every
// ingredient in its recipe (DESIGN.md §3.1). Returns (material HPP, total HPP).
pub fn compute_product_hpp(conn: &Connection, product_id: &str) -> Result<(i64, i64), CoreError> {
    let unit_production_cost: i64 = conn
        .query_row(
            "SELECT unit_production_cost FROM products WHERE id = ?1",
            params![product_id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| invalid(format!("Produk {product_id} tidak ditemukan.")))?;
    let mut stmt = conn.prepare(
        "SELECT r.usage_base_qty, m.purchase_price, m.conversion_factor \
         FROM product_recipes r JOIN raw_materials m ON m.id = r.material_id \
         WHERE r.product_id = ?1",
    )?;
    let rows = stmt.query_map(params![product_id], |row| {
        Ok((
            row.get::<_, f64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, f64>(2)?,
        ))
    })?;
    let mut ingredients = Vec::new();
    for row in rows {
        ingredients.push(row?);
    }
    let material_hpp = true_unit_hpp(&ingredients, 0);
    Ok((material_hpp, material_hpp.saturating_add(unit_production_cost.max(0))))
}

// Refresh the cached HPP columns of one product from live costs.
pub fn recalculate_product_hpp(
    tx: &Transaction,
    product_id: &str,
) -> Result<(i64, i64), CoreError> {
    let (material_hpp, total_hpp) = compute_product_hpp(tx, product_id)?;
    tx.execute(
        "UPDATE products SET cached_material_hpp = ?1, cached_total_hpp = ?2, \
         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?3",
        params![material_hpp, total_hpp, product_id],
    )?;
    Ok((material_hpp, total_hpp))
}

// Refresh the cached HPP of every product that uses any of the given
// materials. M3 calls this after a purchase receipt changes ingredient
// costs; M2 calls it after a direct unit-cost edit.
pub fn recalculate_products_for_materials(
    tx: &Transaction,
    material_ids: &[String],
) -> Result<Vec<String>, CoreError> {
    let mut affected = Vec::new();
    for material_id in material_ids {
        let mut stmt = tx.prepare(
            "SELECT DISTINCT product_id FROM product_recipes WHERE material_id = ?1",
        )?;
        let rows = stmt.query_map(params![material_id], |row| row.get::<_, String>(0))?;
        for row in rows {
            let product_id = row?;
            recalculate_product_hpp(tx, &product_id)?;
            if !affected.contains(&product_id) {
                affected.push(product_id);
            }
        }
    }
    Ok(affected)
}

fn read_product_with_hpp(conn: &Connection, product_id: &str) -> Result<ProductWithHpp, CoreError> {
    let (id, category_id, category_name, sku, name, selling_price, unit_production_cost, is_active, photo_path): (
        String,
        String,
        String,
        String,
        String,
        i64,
        i64,
        i64,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT p.id, p.category_id, c.name, p.sku, p.name, p.selling_price, \
             p.unit_production_cost, p.is_active, p.photo_path \
             FROM products p JOIN product_categories c ON c.id = p.category_id \
             WHERE p.id = ?1",
            params![product_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| invalid(format!("Produk {product_id} tidak ditemukan.")))?;
    let mut stmt = conn.prepare(
        "SELECT r.material_id, m.name, m.sku, m.base_unit_label, r.usage_base_qty, \
         m.purchase_unit_label, m.purchase_price, m.conversion_factor \
         FROM product_recipes r JOIN raw_materials m ON m.id = r.material_id \
         WHERE r.product_id = ?1 ORDER BY m.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map(params![product_id], |row| {
        let usage_base_qty: f64 = row.get(4)?;
        let purchase_price: i64 = row.get(6)?;
        let conversion_factor: f64 = row.get(7)?;
        Ok(RecipeLine {
            material_id: row.get(0)?,
            material_name: row.get(1)?,
            material_sku: row.get(2)?,
            base_unit_label: row.get(3)?,
            usage_base_qty,
            purchase_unit_label: row.get(5)?,
            purchase_price,
            conversion_factor,
            line_cost: recipe_line_cost(usage_base_qty, purchase_price, conversion_factor),
        })
    })?;
    let mut recipe = Vec::new();
    for row in rows {
        recipe.push(row?);
    }
    let ingredients: Vec<(f64, i64, f64)> = recipe
        .iter()
        .map(|line| (line.usage_base_qty, line.purchase_price, line.conversion_factor))
        .collect();
    let material_hpp = true_unit_hpp(&ingredients, 0);
    let total_hpp = material_hpp.saturating_add(unit_production_cost.max(0));
    let profit = gross_profit(selling_price, total_hpp);
    let margin = margin_pct(selling_price, total_hpp);
    let threshold = low_margin_threshold(conn)?;
    Ok(ProductWithHpp {
        id,
        category_id,
        category_name,
        sku,
        name,
        selling_price,
        unit_production_cost,
        material_hpp,
        total_hpp,
        gross_profit: profit,
        margin_pct: margin,
        low_margin: is_low_margin(margin, threshold),
        is_active: is_active == 1,
        recipe,
        photo_path,
    })
}

pub fn get_product_with_hpp(conn: &Connection, product_id: &str) -> Result<ProductWithHpp, CoreError> {
    read_product_with_hpp(conn, product_id)
}

/// Cashier-safe POS catalog (M10). One query, no recipe join, no HPP
/// computation — the returned rows physically cannot carry cost data,
/// because the struct has no field for it. Callable by Owner and
/// Cashier alike; the IPC boundary puts no `require_owner` on it.
pub fn list_products_for_pos(conn: &Connection) -> Result<Vec<PosProduct>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.category_id, c.name, p.name, p.selling_price, p.is_active, p.photo_path \
         FROM products p JOIN product_categories c ON c.id = p.category_id \
         WHERE p.is_active = 1 ORDER BY p.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(PosProduct {
            id: row.get(0)?,
            category_id: row.get(1)?,
            category_name: row.get(2)?,
            name: row.get(3)?,
            selling_price: row.get(4)?,
            is_active: row.get::<_, i64>(5)? == 1,
            photo_path: row.get(6)?,
        })
    })?;
    let mut products = Vec::new();
    for row in rows {
        products.push(row?);
    }
    Ok(products)
}

pub fn list_products_with_hpp(conn: &Connection) -> Result<Vec<ProductWithHpp>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id FROM products WHERE is_active = 1 ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut ids = Vec::new();
    for row in rows {
        ids.push(row?);
    }
    let mut products = Vec::new();
    for id in ids {
        products.push(read_product_with_hpp(conn, &id)?);
    }
    Ok(products)
}

fn validate_recipe_input(conn: &Connection, input: &ProductRecipeInput) -> Result<(), CoreError> {
    if input.sku.trim().is_empty() {
        return Err(invalid("SKU produk harus diisi."));
    }
    if input.name.trim().is_empty() {
        return Err(invalid("Nama produk harus diisi."));
    }
    if input.selling_price < 0 {
        return Err(invalid("Harga jual tidak boleh negatif."));
    }
    if input.unit_production_cost < 0 {
        return Err(invalid("Biaya pembuatan per pcs tidak boleh negatif."));
    }
    let category_exists: Option<String> = conn
        .query_row(
            "SELECT id FROM product_categories WHERE id = ?1 AND is_active = 1",
            params![input.category_id],
            |row| row.get(0),
        )
        .optional()?;
    if category_exists.is_none() {
        return Err(invalid("Kategori produk tidak ditemukan."));
    }
    let mut seen: Vec<String> = Vec::new();
    for ingredient in &input.ingredients {
        if !ingredient.usage_qty.is_finite() || ingredient.usage_qty <= 0.0 {
            return Err(invalid("Jumlah pemakaian bahan harus lebih dari 0."));
        }
        if seen.contains(&ingredient.material_id) {
            return Err(invalid("Satu bahan tidak boleh muncul dua kali dalam satu resep."));
        }
        seen.push(ingredient.material_id.clone());
        let material_exists: Option<String> = conn
            .query_row(
                "SELECT id FROM raw_materials WHERE id = ?1 AND is_active = 1",
                params![ingredient.material_id],
                |row| row.get(0),
            )
            .optional()?;
        if material_exists.is_none() {
            return Err(invalid(format!(
                "Bahan baku {} tidak ditemukan.",
                ingredient.material_id
            )));
        }
    }
    Ok(())
}

pub fn upsert_product_recipe(
    conn: &mut Connection,
    input: &ProductRecipeInput,
) -> Result<ProductWithHpp, CoreError> {
    validate_recipe_input(conn, input)?;
    let tx = conn.transaction()?;
    let product_id = match &input.product_id {
        Some(id) => {
            let exists: Option<String> = tx
                .query_row(
                    "SELECT id FROM products WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()?;
            let id = exists.ok_or_else(|| invalid(format!("Produk {id} tidak ditemukan.")))?;
            tx.execute(
                "UPDATE products SET category_id = ?1, sku = ?2, name = ?3, selling_price = ?4, \
                 unit_production_cost = ?5, \
                 updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?6",
                params![
                    input.category_id,
                    input.sku.trim(),
                    input.name.trim(),
                    input.selling_price,
                    input.unit_production_cost,
                    id,
                ],
            )
            .map_err(|e| {
                if is_unique_violation(&e) {
                    invalid(format!("SKU {} sudah dipakai produk lain.", input.sku.trim()))
                } else {
                    CoreError::Database(e)
                }
            })?;
            id
        }
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO products (id, category_id, sku, name, selling_price, \
                 unit_production_cost, cached_material_hpp, cached_total_hpp, is_active) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, 0, 1)",
                params![
                    id,
                    input.category_id,
                    input.sku.trim(),
                    input.name.trim(),
                    input.selling_price,
                    input.unit_production_cost,
                ],
            )
            .map_err(|e| {
                if is_unique_violation(&e) {
                    invalid(format!("SKU {} sudah dipakai produk lain.", input.sku.trim()))
                } else {
                    CoreError::Database(e)
                }
            })?;
            id
        }
    };
    tx.execute(
        "DELETE FROM product_recipes WHERE product_id = ?1",
        params![product_id],
    )?;
    for ingredient in &input.ingredients {
        tx.execute(
            "INSERT INTO product_recipes (id, product_id, material_id, usage_base_qty) \
             VALUES (?1, ?2, ?3, ?4)",
            params![
                uuid::Uuid::new_v4().to_string(),
                product_id,
                ingredient.material_id,
                ingredient.usage_qty,
            ],
        )?;
    }
    recalculate_product_hpp(&tx, &product_id)?;
    tx.commit()?;
    read_product_with_hpp(conn, &product_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hpp::weighted_average_purchase_price;
    use crate::migrate::{open_database, run_migrations};

    fn test_db() -> rusqlite::Connection {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("kasirhpp.db");
        std::mem::forget(dir);
        let mut conn = open_database(&path).expect("open database");
        assert_eq!(run_migrations(&mut conn).expect("run migrations"), 1);
        conn
    }

    fn material_input(
        sku: &str,
        name: &str,
        purchase_unit: &str,
        base_unit: &str,
        factor: f64,
        cost: i64,
    ) -> RawMaterialInput {
        RawMaterialInput {
            material_id: None,
            sku: sku.to_string(),
            name: name.to_string(),
            purchase_unit_label: purchase_unit.to_string(),
            base_unit_label: base_unit.to_string(),
            conversion_factor: factor,
            min_stock_base_qty: 0.0,
            purchase_price: cost,
        }
    }

    fn seed_roti_bakar(conn: &mut Connection) -> (String, String, String, String) {
        let roti = upsert_material(conn, &material_input("BR-001", "Roti Tawar Kupas", "Pack", "lembar", 10.0, 15_000))
            .expect("seed roti");
        let mentega = upsert_material(conn, &material_input("MT-001", "Mentega", "Kg", "gram", 1000.0, 120_000))
            .expect("seed mentega");
        let cokelat = upsert_material(conn, &material_input("CK-001", "Selai Cokelat", "Kg", "gram", 1000.0, 200_000))
            .expect("seed cokelat");
        let product = upsert_product_recipe(
            conn,
            &ProductRecipeInput {
                product_id: None,
                sku: "RB-001".to_string(),
                name: "Roti Bakar Cokelat".to_string(),
                category_id: "cat-food-01".to_string(),
                selling_price: 15_000,
                unit_production_cost: 1000,
                ingredients: vec![
                    RecipeIngredientInput { material_id: roti.id.clone(), usage_qty: 2.0 },
                    RecipeIngredientInput { material_id: mentega.id.clone(), usage_qty: 15.0 },
                    RecipeIngredientInput { material_id: cokelat.id.clone(), usage_qty: 25.0 },
                ],
            },
        )
        .expect("seed product");
        (roti.id, mentega.id, cokelat.id, product.id)
    }

    #[test]
    fn material_crud_roundtrip() {
        let mut conn = test_db();
        let created = upsert_material(
            &mut conn,
            &material_input("BR-001", "Roti Tawar Kupas", "Pack", "lembar", 10.0, 15_000),
        )
        .expect("create material");
        assert_eq!(created.stock_base_qty, 0.0);
        assert!(created.is_active);
        let listed = list_materials(&conn).expect("list materials");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].sku, "BR-001");
        let updated = upsert_material(
            &mut conn,
            &RawMaterialInput { material_id: Some(created.id.clone()), ..material_input("BR-001", "Roti Tawar Kupas", "Pack", "lembar", 10.0, 16_000) },
        )
        .expect("update material");
        assert_eq!(updated.purchase_price, 16_000);
        assert_eq!(list_materials(&conn).expect("list again").len(), 1);
    }

    #[test]
    fn material_validation_rejects_bad_input() {
        let mut conn = test_db();
        let zero_factor = material_input("BR-001", "Roti", "Pack", "lembar", 0.0, 1500);
        assert!(matches!(
            upsert_material(&mut conn, &zero_factor),
            Err(CoreError::InvalidInput(_))
        ));
        let negative_cost = material_input("BR-001", "Roti", "Pack", "lembar", 10.0, -1);
        assert!(matches!(
            upsert_material(&mut conn, &negative_cost),
            Err(CoreError::InvalidInput(_))
        ));
        let empty_name = material_input("BR-001", "  ", "Pack", "lembar", 10.0, 1500);
        assert!(matches!(
            upsert_material(&mut conn, &empty_name),
            Err(CoreError::InvalidInput(_))
        ));
        upsert_material(&mut conn, &material_input("BR-001", "Roti", "Pack", "lembar", 10.0, 1500))
            .expect("first insert");
        let duplicate_sku = material_input("BR-001", "Roti Lain", "Pack", "lembar", 10.0, 1500);
        assert!(matches!(
            upsert_material(&mut conn, &duplicate_sku),
            Err(CoreError::InvalidInput(_))
        ));
        assert_eq!(list_materials(&conn).expect("list").len(), 1);
    }

    #[test]
    fn product_recipe_computes_verified_hpp() {
        let mut conn = test_db();
        let (_, _, _, product_id) = seed_roti_bakar(&mut conn);
        let product = get_product_with_hpp(&conn, &product_id).expect("read product");
        assert_eq!(product.material_hpp, 9800);
        assert_eq!(product.total_hpp, 10_800);
        assert_eq!(product.gross_profit, 4200);
        assert_eq!(product.margin_pct, 28);
        assert!(!product.low_margin);
        assert_eq!(product.recipe.len(), 3);
        // Cached columns match the live computation.
        let (cached_material, cached_total): (i64, i64) = conn
            .query_row(
                "SELECT cached_material_hpp, cached_total_hpp FROM products WHERE id = ?1",
                params![product_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("read cached hpp");
        assert_eq!((cached_material, cached_total), (9800, 10_800));
    }

    #[test]
    fn hpp_changes_when_material_cost_rises_after_purchase() {
        let mut conn = test_db();
        let (roti_id, _, _, product_id) = seed_roti_bakar(&mut conn);
        // A purchase receipt brings 5 more Pack (50 lembar) at Rp 90.000
        // total: stock 100 lembar = 10 Pack at Rp 15.000, so the average
        // harga beli becomes (10 x 15.000 + 90.000) / 15 = Rp 16.000/Pack.
        // M3 writes this price; here the recalculation is what M2 proves.
        let new_cost = weighted_average_purchase_price(100.0, 15_000, 10.0, 5.0, 90_000);
        assert_eq!(new_cost, 16_000);
        upsert_material(
            &mut conn,
            &RawMaterialInput {
                material_id: Some(roti_id),
                ..material_input("BR-001", "Roti Tawar Kupas", "Pack", "lembar", 10.0, new_cost)
            },
        )
        .expect("update material cost");
        let product = get_product_with_hpp(&conn, &product_id).expect("read product");
        assert_eq!(product.material_hpp, 10_000);
        assert_eq!(product.total_hpp, 11_000);
        assert_eq!(product.margin_pct, 26);
        assert!(!product.low_margin);
        // A sharper rise pushes the same product under the 20% threshold.
        // Directly raise the chocolate harga beli to Rp 400.000/Kg.
        let cokelat_id: String = conn
            .query_row(
                "SELECT id FROM raw_materials WHERE sku = 'CK-001'",
                [],
                |row| row.get(0),
            )
            .expect("cokelat id");
        upsert_material(
            &mut conn,
            &RawMaterialInput {
                material_id: Some(cokelat_id),
                ..material_input("CK-001", "Selai Cokelat", "Kg", "gram", 1000.0, 400_000)
            },
        )
        .expect("raise chocolate cost");
        let product = get_product_with_hpp(&conn, &product_id).expect("read product again");
        // 2 lembar (Rp 16.000/10) + 15 g (Rp 120.000/Kg) + 25 g
        // (Rp 400.000/Kg) = 3.200 + 1.800 + 10.000.
        assert_eq!(product.material_hpp, 15_000);
        assert_eq!(product.total_hpp, 16_000);
        assert_eq!(product.margin_pct, -6);
        assert!(product.low_margin);
    }

    #[test]
    fn low_margin_boundary_at_threshold() {
        let mut conn = test_db();
        let material = upsert_material(
            &mut conn,
            &material_input("BH-001", "Bahan Uji", "Kg", "gram", 1000.0, 8_000_000),
        )
        .expect("seed material");
        let product = upsert_product_recipe(
            &mut conn,
            &ProductRecipeInput {
                product_id: None,
                sku: "PR-001".to_string(),
                name: "Produk Uji".to_string(),
                category_id: "cat-food-01".to_string(),
                selling_price: 10_000,
                unit_production_cost: 0,
                ingredients: vec![RecipeIngredientInput {
                    material_id: material.id.clone(),
                    usage_qty: 1.0,
                }],
            },
        )
        .expect("seed product");
        // Margin exactly 20% is not low: the flag fires only below it.
        let at_threshold = get_product_with_hpp(&conn, &product.id).expect("read product");
        assert_eq!(at_threshold.margin_pct, 20);
        assert!(!at_threshold.low_margin);
        upsert_material(
            &mut conn,
            &RawMaterialInput {
                material_id: Some(material.id.clone()),
                ..material_input("BH-001", "Bahan Uji", "Kg", "gram", 1000.0, 8_100_000)
            },
        )
        .expect("raise harga beli to 8.100.000");
        let below = get_product_with_hpp(&conn, &product.id).expect("read product again");
        assert_eq!(below.margin_pct, 19);
        assert!(below.low_margin);
    }

    #[test]
    fn empty_recipe_hpp_is_production_cost_only() {
        let mut conn = test_db();
        let product = upsert_product_recipe(
            &mut conn,
            &ProductRecipeInput {
                product_id: None,
                sku: "PR-002".to_string(),
                name: "Produk Tanpa Resep".to_string(),
                category_id: "cat-bev-02".to_string(),
                selling_price: 5000,
                unit_production_cost: 1000,
                ingredients: vec![],
            },
        )
        .expect("create product without recipe");
        assert_eq!(product.material_hpp, 0);
        assert_eq!(product.total_hpp, 1000);
        assert_eq!(product.gross_profit, 4000);
        assert_eq!(product.margin_pct, 80);
        assert!(product.recipe.is_empty());
    }

    #[test]
    fn recipe_rejects_unknown_and_duplicate_material() {
        let mut conn = test_db();
        let material = upsert_material(
            &mut conn,
            &material_input("BH-001", "Bahan Uji", "Kg", "gram", 1000.0, 1000),
        )
        .expect("seed material");
        let base = |ingredients: Vec<RecipeIngredientInput>| ProductRecipeInput {
            product_id: None,
            sku: "PR-003".to_string(),
            name: "Produk Uji".to_string(),
            category_id: "cat-food-01".to_string(),
            selling_price: 5000,
            unit_production_cost: 0,
            ingredients,
        };
        let unknown = base(vec![RecipeIngredientInput {
            material_id: "no-such-material".to_string(),
            usage_qty: 1.0,
        }]);
        assert!(matches!(
            upsert_product_recipe(&mut conn, &unknown),
            Err(CoreError::InvalidInput(_))
        ));
        let duplicate = base(vec![
            RecipeIngredientInput { material_id: material.id.clone(), usage_qty: 1.0 },
            RecipeIngredientInput { material_id: material.id.clone(), usage_qty: 2.0 },
        ]);
        assert!(matches!(
            upsert_product_recipe(&mut conn, &duplicate),
            Err(CoreError::InvalidInput(_))
        ));
        let zero_qty = base(vec![RecipeIngredientInput {
            material_id: material.id.clone(),
            usage_qty: 0.0,
        }]);
        assert!(matches!(
            upsert_product_recipe(&mut conn, &zero_qty),
            Err(CoreError::InvalidInput(_))
        ));
        let unknown_category = ProductRecipeInput {
            category_id: "no-such-category".to_string(),
            ..base(vec![])
        };
        assert!(matches!(
            upsert_product_recipe(&mut conn, &unknown_category),
            Err(CoreError::InvalidInput(_))
        ));
        assert_eq!(list_products_with_hpp(&conn).expect("list").len(), 0);
    }

    #[test]
    fn recalculate_affects_only_linked_products() {
        let mut conn = test_db();
        let (roti_id, _, _, linked_id) = seed_roti_bakar(&mut conn);
        let other = upsert_product_recipe(
            &mut conn,
            &ProductRecipeInput {
                product_id: None,
                sku: "RB-002".to_string(),
                name: "Produk Lain".to_string(),
                category_id: "cat-food-01".to_string(),
                selling_price: 8000,
                unit_production_cost: 500,
                ingredients: vec![],
            },
        )
        .expect("other product");
        upsert_material(
            &mut conn,
            &RawMaterialInput {
                material_id: Some(roti_id),
                ..material_input("BR-001", "Roti Tawar Kupas", "Pack", "lembar", 10.0, 20_000)
            },
        )
        .expect("raise roti cost");
        let linked = get_product_with_hpp(&conn, &linked_id).expect("linked product");
        assert_eq!(linked.material_hpp, 10_800);
        let untouched = get_product_with_hpp(&conn, &other.id).expect("other product");
        assert_eq!(untouched.material_hpp, 0);
        assert_eq!(untouched.total_hpp, 500);
    }

    #[test]
    fn recipe_line_cost_is_qty_times_per_unit_price() {
        // M12 (Arjuna, 2026-12-16): the material price is the HARGA BELI
        // per purchase unit — what the user pays — and the line cost
        // divides by the conversion factor: ceil(qty x harga beli /
        // factor). Users never enter a per-gram/per-ml price. (M7 had
        // tried labelling the per-base-unit price clearly; entering
        // pack totals still exploded HPP to Rp 2.300.000, and a galon
        // of water has no sane whole-Rupiah per-ml price at all.)
        let mut conn = test_db();
        let kopi = upsert_material(
            &mut conn,
            &material_input("KP-001", "Kopi", "Kg", "gram", 1000.0, 400_000),
        )
        .expect("seed kopi");
        let susu = upsert_material(
            &mut conn,
            &material_input("SS-001", "Susu Full Cream", "Liter", "ml", 1000.0, 22_000),
        )
        .expect("seed susu");
        let product = upsert_product_recipe(
            &mut conn,
            &ProductRecipeInput {
                product_id: None,
                sku: "KS-001".to_string(),
                name: "Kopi Susu Kekinian".to_string(),
                category_id: "cat-bev-02".to_string(),
                selling_price: 15_000,
                unit_production_cost: 0,
                ingredients: vec![
                    RecipeIngredientInput { material_id: kopi.id.clone(), usage_qty: 18.0 },
                    RecipeIngredientInput { material_id: susu.id.clone(), usage_qty: 150.0 },
                ],
            },
        )
        .expect("seed product");
        let read = get_product_with_hpp(&conn, &product.id).expect("read product");
        // Per-line breakdown from harga beli: 18 g of Rp 400.000/Kg =
        // Rp 7.200; 150 ml of Rp 22.000/Liter = Rp 3.300; HPP Rp 10.500.
        assert_eq!(read.recipe.len(), 2);
        let kopi_line = read.recipe.iter().find(|l| l.material_id == kopi.id).expect("kopi line");
        assert_eq!(kopi_line.usage_base_qty, 18.0);
        assert_eq!(kopi_line.purchase_price, 400_000);
        assert_eq!(kopi_line.line_cost, 7200);
        let susu_line = read.recipe.iter().find(|l| l.material_id == susu.id).expect("susu line");
        assert_eq!(susu_line.usage_base_qty, 150.0);
        assert_eq!(susu_line.purchase_price, 22_000);
        assert_eq!(susu_line.line_cost, 3300);
        assert_eq!(read.material_hpp, 10_500);
        assert_eq!(read.total_hpp, 10_500);
        assert_eq!(read.gross_profit, 4500);
        assert_eq!(read.margin_pct, 30);
        assert!(!read.low_margin);
    }

    #[test]
    fn categories_come_from_seed() {
        let conn = test_db();
        let categories = list_categories(&conn).expect("list categories");
        assert_eq!(categories.len(), 3);
        assert_eq!(categories[0].name, "Makanan Utama");
    }

    #[test]
    fn pos_list_has_no_hpp_cost_or_margin_fields() {
        // M10: the cashier-safe catalog must not leak cost data, even
        // for a product with a full recipe and a real HPP. The check
        // runs on the serialised JSON — the exact bytes the IPC
        // boundary sends — so a field added to the struct later would
        // fail this test instead of leaking silently.
        let mut conn = test_db();
        let (_, _, _, product_id) = seed_roti_bakar(&mut conn);
        let full = get_product_with_hpp(&conn, &product_id).expect("read full product");
        assert_eq!(full.material_hpp, 9800);
        assert_eq!(full.total_hpp, 10_800);
        assert!(!full.recipe.is_empty());

        let pos = list_products_for_pos(&conn).expect("pos list");
        assert_eq!(pos.len(), 1);
        assert_eq!(pos[0].id, product_id);
        assert_eq!(pos[0].name, "Roti Bakar Cokelat");
        assert_eq!(pos[0].selling_price, 15_000);
        assert_eq!(pos[0].category_name, "Makanan Utama");
        assert!(pos[0].is_active);
        assert_eq!(pos[0].photo_path, None);

        let json = serde_json::to_string(&pos).expect("serialise pos list");
        for forbidden in [
            "materialHpp",
            "totalHpp",
            "unitProductionCost",
            "grossProfit",
            "marginPct",
            "lowMargin",
            "recipe",
            "unitCost",
            "lineCost",
            "currentUnitCost",
            "purchasePrice",
        ] {
            assert!(
                !json.contains(forbidden),
                "pos catalog JSON must not contain {forbidden}: {json}"
            );
        }
        // And the fields POS does need are present.
        assert!(json.contains("\"sellingPrice\":15000"));
        assert!(json.contains("\"categoryName\":\"Makanan Utama\""));
    }

    #[test]
    fn pos_list_shows_only_active_products() {
        let mut conn = test_db();
        let (_, _, _, product_id) = seed_roti_bakar(&mut conn);
        conn.execute(
            "UPDATE products SET is_active = 0 WHERE id = ?1",
            params![product_id],
        )
        .expect("deactivate product");
        assert_eq!(list_products_for_pos(&conn).expect("pos list").len(), 0);
        // The Owner list is filtered the same way — the behaviour is
        // shared, not a cashier-only quirk.
        assert_eq!(list_products_with_hpp(&conn).expect("owner list").len(), 0);
    }
}
