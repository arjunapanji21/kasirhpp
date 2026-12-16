// POS sales: atomic checkout, HPP snapshot, void with reversal —
// PRD FR-POS-01..04, DATABASE.md §3 tables sales, sale_items,
// inventory_movements, journal_headers/lines, DESIGN.md §3.1 matrix.
//
// One transaction per sale: sale + items with a frozen True Unit HPP
// snapshot, recipe stock deduction (BOM explosion), and the balanced
// revenue + COGS journals — or nothing at all. A retried commit with the
// same client_request_id returns the original sale, never a duplicate.
//
// Journals (DESIGN.md §3.1 matrix, one header, source SALE):
//   Debit  1101 Kas Tunai (CASH) or 1102 Bank & QRIS (QRIS/TRANSFER)
//          — grand total
//   Debit  4102 Potongan / Diskon Penjualan — discount, only when > 0
//   Credit 4101 Pendapatan Penjualan Produk — subtotal
//   Debit  5101 Harga Pokok Penjualan (HPP) — total HPP snapshot
//   Credit 1201 Persediaan Bahan Baku — total HPP snapshot
// The 4102 discount leg is not spelled out in the matrix, but the seed
// COA carries 4102 and DATABASE.md §3.3 defines Net Revenue as credit
// minus debit over REVENUE accounts — that only works if discounts flow
// through 4102. Zero-amount lines are omitted (the ledger rejects them).
//
// Stock is deducted per recipe and may go negative: the docs specify no
// stock check at checkout, and a shop that has not recorded purchases
// yet (stock 0, cost 0) must still be able to sell. Negative stock stays
// visible as STOK RENDAH on the Products page.
//
// Money is i64 whole Rupiah. Quantities are f64 in base units.

use crate::catalog::compute_product_hpp;
use crate::ledger::{insert_journal, JournalLine, JournalSource};
use crate::CoreError;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const CASH_ACCOUNT: &str = "1101";
const BANK_ACCOUNT: &str = "1102";
const REVENUE_ACCOUNT: &str = "4101";
const DISCOUNT_ACCOUNT: &str = "4102";
const COGS_ACCOUNT: &str = "5101";
const INVENTORY_ACCOUNT: &str = "1201";

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::InvalidInput(message.into())
}

fn payment_account_code(method: &str) -> &'static str {
    if method == "CASH" {
        CASH_ACCOUNT
    } else {
        BANK_ACCOUNT
    }
}

fn payment_method_label(method: &str) -> &'static str {
    match method {
        "CASH" => "Tunai",
        "QRIS" => "QRIS",
        _ => "Transfer",
    }
}

fn date_compact(date: &str) -> String {
    date.replace('-', "")
}

// Receipt numbers are sequential per day: TRX-20261211-001. Same pattern
// as the NB-/BY- numbers in purchases.rs; counted inside the transaction
// and all writers are serialised by the app-level DB mutex.
fn next_receipt_number(tx: &Transaction, date: &str) -> Result<String, CoreError> {
    let compact = date_compact(date);
    let pattern = format!("TRX-{compact}-%");
    let count: i64 = tx.query_row(
        "SELECT COUNT(*) FROM sales WHERE receipt_number LIKE ?1",
        params![pattern],
        |row| row.get(0),
    )?;
    Ok(format!("TRX-{compact}-{:03}", count + 1))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleItemInput {
    pub product_id: String,
    pub qty: i64,
    pub unit_price: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleCheckoutInput {
    pub client_request_id: String,
    pub items: Vec<SaleItemInput>,
    pub discount_amount: i64,
    pub payment_method: String,
    pub amount_tendered: i64,
    pub auto_print_receipt: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleItemDetail {
    pub id: String,
    pub product_id: String,
    pub product_name: String,
    pub qty: i64,
    pub unit_selling_price: i64,
    pub unit_material_hpp: i64,
    pub unit_production_cost: i64,
    pub unit_total_hpp: i64,
    pub line_revenue_total: i64,
    pub line_hpp_total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleDetail {
    pub id: String,
    pub client_request_id: String,
    pub receipt_number: String,
    pub sale_date: String,
    pub cashier_id: String,
    pub cashier_name: String,
    pub subtotal_amount: i64,
    pub discount_amount: i64,
    pub grand_total_amount: i64,
    pub total_hpp_amount: i64,
    /// Realised gross profit: net revenue (grand total = subtotal minus
    /// discount) minus the total HPP snapshot. Same definition as the
    /// Laba Rugi report (reports.rs). A voided sale was fully reversed
    /// by its mirror journal, so its realised profit is 0, not the
    /// pre-void figure. Added in M8: the frontend used to read a
    /// `grossProfitAmount` this struct never sent, which rendered as
    /// "Rp NaN" on the sale detail screen.
    pub gross_profit_amount: i64,
    pub payment_method: String,
    pub payment_account_code: String,
    pub payment_account_name: String,
    pub amount_tendered: i64,
    pub change_amount: i64,
    pub status: String,
    pub void_reason: Option<String>,
    pub voided_at: Option<String>,
    pub created_at: String,
    pub items: Vec<SaleItemDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleSummary {
    pub id: String,
    pub receipt_number: String,
    pub sale_date: String,
    pub cashier_name: String,
    pub grand_total_amount: i64,
    pub total_hpp_amount: i64,
    pub payment_method: String,
    pub status: String,
    pub item_count: i64,
    pub created_at: String,
}

fn validate_checkout_input(input: &SaleCheckoutInput) -> Result<(), CoreError> {
    if input.client_request_id.trim().is_empty() {
        return Err(invalid("ID permintaan transaksi tidak boleh kosong."));
    }
    if input.client_request_id.len() > 64 {
        return Err(invalid("ID permintaan transaksi terlalu panjang."));
    }
    if input.items.is_empty() {
        return Err(invalid("Keranjang belanja masih kosong."));
    }
    if input.discount_amount < 0 {
        return Err(invalid("Diskon tidak boleh negatif."));
    }
    if !matches!(input.payment_method.as_str(), "CASH" | "QRIS" | "TRANSFER") {
        return Err(invalid("Metode pembayaran tidak dikenal."));
    }
    if input.amount_tendered < 0 {
        return Err(invalid("Jumlah uang yang diterima tidak boleh negatif."));
    }
    let mut seen: Vec<&str> = Vec::new();
    for item in &input.items {
        if item.product_id.trim().is_empty() {
            return Err(invalid("Produk pada keranjang tidak dikenal."));
        }
        if item.qty <= 0 {
            return Err(invalid("Jumlah produk harus lebih dari 0."));
        }
        if item.unit_price < 0 {
            return Err(invalid("Harga jual produk tidak boleh negatif."));
        }
        if seen.contains(&item.product_id.as_str()) {
            return Err(invalid("Satu produk tidak boleh muncul dua kali dalam satu transaksi."));
        }
        seen.push(item.product_id.as_str());
    }
    Ok(())
}

struct PricedLine {
    product_id: String,
    product_name: String,
    qty: i64,
    unit_price: i64,
    unit_material_hpp: i64,
    unit_production_cost: i64,
    unit_total_hpp: i64,
    line_revenue: i64,
    line_hpp: i64,
    // material_id -> usage in base units for this line (qty * recipe qty)
    usage: Vec<(String, f64)>,
}

fn load_priced_lines(
    tx: &Transaction,
    input: &SaleCheckoutInput,
) -> Result<Vec<PricedLine>, CoreError> {
    let mut lines = Vec::new();
    for item in &input.items {
        let product: Option<(String, i64, i64)> = tx
            .query_row(
                "SELECT name, unit_production_cost, is_active FROM products WHERE id = ?1",
                params![item.product_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let (product_name, unit_production_cost, is_active) = product
            .ok_or_else(|| invalid(format!("Produk {} tidak ditemukan.", item.product_id)))?;
        if is_active != 1 {
            return Err(invalid(format!("Produk {product_name} sudah tidak aktif.")));
        }
        let (material_hpp, total_hpp) = compute_product_hpp(tx, &item.product_id)?;
        let line_revenue = item
            .qty
            .checked_mul(item.unit_price)
            .ok_or_else(|| invalid("Total harga baris terlalu besar."))?;
        let line_hpp = item
            .qty
            .checked_mul(total_hpp)
            .ok_or_else(|| invalid("Total HPP baris terlalu besar."))?;
        let mut stmt = tx.prepare(
            "SELECT r.material_id, r.usage_base_qty \
             FROM product_recipes r WHERE r.product_id = ?1",
        )?;
        let rows = stmt.query_map(params![item.product_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })?;
        let mut usage = Vec::new();
        for row in rows {
            let (material_id, usage_base_qty) = row?;
            usage.push((material_id, usage_base_qty * item.qty as f64));
        }
        lines.push(PricedLine {
            product_id: item.product_id.clone(),
            product_name,
            qty: item.qty,
            unit_price: item.unit_price,
            unit_material_hpp: material_hpp,
            unit_production_cost,
            unit_total_hpp: total_hpp,
            line_revenue,
            line_hpp,
            usage,
        });
    }
    Ok(lines)
}

// Insert a journal header with no lines. Only used for a zero-value sale
// (subtotal 0 and HPP 0), where there is no monetary movement to post at
// all — the schema still requires sales.journal_id to be set, and the
// ledger rejects zero-amount lines. Reports sum over lines, so an empty
// header changes no total.
fn insert_empty_journal_header(
    tx: &Transaction,
    source: JournalSource,
    source_id: &str,
    entry_date: &str,
    description: &str,
    created_by: &str,
) -> Result<String, CoreError> {
    let header_id = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO journal_headers (id, entry_date, source_type, source_id, description, created_by) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![header_id, entry_date, source.as_str(), source_id, description, created_by],
    )?;
    Ok(header_id)
}

fn post_sale_journal(
    tx: &Transaction,
    sale_id: &str,
    sale_date: &str,
    receipt_number: &str,
    payment_account: &str,
    subtotal: i64,
    discount: i64,
    grand_total: i64,
    total_hpp: i64,
    created_by: &str,
) -> Result<String, CoreError> {
    let mut lines: Vec<JournalLine> = Vec::new();
    if grand_total > 0 {
        lines.push(JournalLine::debit(payment_account, grand_total));
    }
    if discount > 0 {
        lines.push(JournalLine::debit(DISCOUNT_ACCOUNT, discount));
    }
    if subtotal > 0 {
        lines.push(JournalLine::credit(REVENUE_ACCOUNT, subtotal));
    }
    if total_hpp > 0 {
        lines.push(JournalLine::debit(COGS_ACCOUNT, total_hpp));
        lines.push(JournalLine::credit(INVENTORY_ACCOUNT, total_hpp));
    }
    if lines.is_empty() {
        return insert_empty_journal_header(
            tx,
            JournalSource::Sale,
            sale_id,
            sale_date,
            &format!("Penjualan {receipt_number} (tanpa nilai)"),
            created_by,
        );
    }
    insert_journal(
        tx,
        JournalSource::Sale,
        sale_id,
        sale_date,
        &format!("Penjualan {receipt_number}"),
        created_by,
        &lines,
    )
}

pub fn commit_sale(
    conn: &mut Connection,
    input: &SaleCheckoutInput,
    cashier_id: &str,
) -> Result<SaleDetail, CoreError> {
    validate_checkout_input(input)?;
    if cashier_id.trim().is_empty() {
        return Err(invalid("Kasir transaksi tidak diketahui."));
    }
    let tx = conn.transaction()?;
    // Idempotency first: a retried commit with the same client request id
    // returns the original sale, never a duplicate row, journal, or stock
    // deduction.
    let existing: Option<String> = tx
        .query_row(
            "SELECT id FROM sales WHERE client_request_id = ?1",
            params![input.client_request_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(sale_id) = existing {
        drop(tx);
        return read_sale_detail(conn, &sale_id);
    }
    let cashier_exists: Option<String> = tx
        .query_row(
            "SELECT id FROM users WHERE id = ?1 AND is_active = 1",
            params![cashier_id],
            |row| row.get(0),
        )
        .optional()?;
    if cashier_exists.is_none() {
        return Err(invalid("Kasir transaksi tidak ditemukan."));
    }
    let sale_date: String =
        tx.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))?;
    let lines = load_priced_lines(&tx, input)?;
    let subtotal: i64 = lines.iter().map(|l| l.line_revenue).fold(0, i64::saturating_add);
    let total_hpp: i64 = lines.iter().map(|l| l.line_hpp).fold(0, i64::saturating_add);
    if input.discount_amount > subtotal {
        return Err(invalid("Diskon tidak boleh lebih besar dari subtotal."));
    }
    let grand_total = subtotal.saturating_sub(input.discount_amount);
    let change_amount = match input.payment_method.as_str() {
        "CASH" => {
            if input.amount_tendered < grand_total {
                return Err(CoreError::InsufficientPayment {
                    required: grand_total,
                    tendered: input.amount_tendered,
                });
            }
            input.amount_tendered.saturating_sub(grand_total)
        }
        _ => {
            if input.amount_tendered != grand_total {
                return Err(invalid(
                    "Jumlah bayar QRIS atau transfer harus sama dengan total belanja.",
                ));
            }
            0
        }
    };
    let payment_account = payment_account_code(&input.payment_method);
    let sale_id = uuid::Uuid::new_v4().to_string();
    let receipt_number = next_receipt_number(&tx, &sale_date)?;
    let journal_id = post_sale_journal(
        &tx,
        &sale_id,
        &sale_date,
        &receipt_number,
        payment_account,
        subtotal,
        input.discount_amount,
        grand_total,
        total_hpp,
        cashier_id,
    )?;
    tx.execute(
        "INSERT INTO sales (id, client_request_id, receipt_number, sale_date, cashier_id, \
         subtotal_amount, discount_amount, grand_total_amount, total_hpp_amount, \
         payment_method, payment_account_code, amount_tendered, change_amount, status, journal_id) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'COMPLETED', ?14)",
        params![
            sale_id,
            input.client_request_id,
            receipt_number,
            sale_date,
            cashier_id,
            subtotal,
            input.discount_amount,
            grand_total,
            total_hpp,
            input.payment_method,
            payment_account,
            input.amount_tendered,
            change_amount,
            journal_id,
        ],
    )?;
    for line in &lines {
        tx.execute(
            "INSERT INTO sale_items (id, sale_id, product_id, product_name_snapshot, qty, \
             unit_selling_price, unit_material_hpp_snapshot, unit_production_cost_snapshot, \
             unit_total_hpp_snapshot, line_revenue_total, line_hpp_total) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                uuid::Uuid::new_v4().to_string(),
                sale_id,
                line.product_id,
                line.product_name,
                line.qty,
                line.unit_price,
                line.unit_material_hpp,
                line.unit_production_cost,
                line.unit_total_hpp,
                line.line_revenue,
                line.line_hpp,
            ],
        )?;
    }
    // Aggregate deductions per material across all lines (two products can
    // share one ingredient), then deduct once per material with one
    // movement row each.
    let mut deductions: BTreeMap<String, f64> = BTreeMap::new();
    for line in &lines {
        for (material_id, usage) in &line.usage {
            *deductions.entry(material_id.clone()).or_insert(0.0) += usage;
        }
    }
    for (material_id, total_usage) in &deductions {
        let (current_unit_cost, stock_base_qty): (i64, f64) = tx
            .query_row(
                "SELECT current_unit_cost, stock_base_qty FROM raw_materials WHERE id = ?1",
                params![material_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| invalid(format!("Bahan baku {material_id} tidak ditemukan.")))?;
        let new_stock = stock_base_qty - *total_usage;
        tx.execute(
            "UPDATE raw_materials SET stock_base_qty = ?1, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?2",
            params![new_stock, material_id],
        )?;
        tx.execute(
            "INSERT INTO inventory_movements (id, material_id, movement_type, reference_id, \
             qty_delta_base, balance_after_base, unit_cost_at_event, created_by) \
             VALUES (?1, ?2, 'SALE_DEDUCT', ?3, ?4, ?5, ?6, ?7)",
            params![
                uuid::Uuid::new_v4().to_string(),
                material_id,
                sale_id,
                -*total_usage,
                new_stock,
                current_unit_cost,
                cashier_id,
            ],
        )?;
    }
    tx.commit()?;
    read_sale_detail(conn, &sale_id)
}

pub fn void_sale(
    conn: &mut Connection,
    sale_id: &str,
    reason: &str,
    actor_id: &str,
) -> Result<SaleDetail, CoreError> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(invalid("Alasan pembatalan wajib diisi."));
    }
    if actor_id.trim().is_empty() {
        return Err(invalid("Pengguna yang membatalkan tidak diketahui."));
    }
    let tx = conn.transaction()?;
    let sale: Option<(String, String, String, i64, i64, i64, i64, String, String)> = tx
        .query_row(
            "SELECT receipt_number, sale_date, status, subtotal_amount, discount_amount, \
             grand_total_amount, total_hpp_amount, payment_method, payment_account_code \
             FROM sales WHERE id = ?1",
            params![sale_id],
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
        .optional()?;
    let (
        receipt_number,
        _sale_date,
        status,
        subtotal,
        discount,
        grand_total,
        total_hpp,
        _payment_method,
        payment_account,
    ) = sale.ok_or_else(|| invalid(format!("Transaksi {sale_id} tidak ditemukan.")))?;
    if status != "COMPLETED" {
        return Err(invalid(format!(
            "Transaksi {receipt_number} sudah dibatalkan sebelumnya."
        )));
    }
    let actor_exists: Option<String> = tx
        .query_row(
            "SELECT id FROM users WHERE id = ?1 AND is_active = 1",
            params![actor_id],
            |row| row.get(0),
        )
        .optional()?;
    if actor_exists.is_none() {
        return Err(invalid("Pengguna yang membatalkan tidak ditemukan."));
    }
    let void_date: String = tx.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))?;
    // Reversal journal: the exact mirror of the sale journal. Zero-amount
    // legs are omitted, same as at sale time.
    let mut lines: Vec<JournalLine> = Vec::new();
    if subtotal > 0 {
        lines.push(JournalLine::debit(REVENUE_ACCOUNT, subtotal));
    }
    if grand_total > 0 {
        lines.push(JournalLine::credit(&payment_account, grand_total));
    }
    if discount > 0 {
        lines.push(JournalLine::credit(DISCOUNT_ACCOUNT, discount));
    }
    if total_hpp > 0 {
        lines.push(JournalLine::debit(INVENTORY_ACCOUNT, total_hpp));
        lines.push(JournalLine::credit(COGS_ACCOUNT, total_hpp));
    }
    let void_journal_id = if lines.is_empty() {
        insert_empty_journal_header(
            &tx,
            JournalSource::SaleVoid,
            sale_id,
            &void_date,
            &format!("Pembatalan {receipt_number} (tanpa nilai): {reason}"),
            actor_id,
        )?
    } else {
        insert_journal(
            &tx,
            JournalSource::SaleVoid,
            sale_id,
            &void_date,
            &format!("Pembatalan {receipt_number}: {reason}"),
            actor_id,
            &lines,
        )?
    };
    // Return stock exactly as deducted: reverse the SALE_DEDUCT movement
    // rows recorded at sale time, so a recipe change after the sale cannot
    // distort the reversal.
    let mut stmt = tx.prepare(
        "SELECT material_id, qty_delta_base FROM inventory_movements \
         WHERE reference_id = ?1 AND movement_type = 'SALE_DEDUCT'",
    )?;
    let rows = stmt.query_map(params![sale_id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
    })?;
    let mut returns: Vec<(String, f64)> = Vec::new();
    for row in rows {
        returns.push(row?);
    }
    drop(stmt);
    for (material_id, deducted) in &returns {
        let returned = -*deducted;
        let (current_unit_cost, stock_base_qty): (i64, f64) = tx
            .query_row(
                "SELECT current_unit_cost, stock_base_qty FROM raw_materials WHERE id = ?1",
                params![material_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| invalid(format!("Bahan baku {material_id} tidak ditemukan.")))?;
        let new_stock = stock_base_qty + returned;
        tx.execute(
            "UPDATE raw_materials SET stock_base_qty = ?1, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?2",
            params![new_stock, material_id],
        )?;
        tx.execute(
            "INSERT INTO inventory_movements (id, material_id, movement_type, reference_id, \
             qty_delta_base, balance_after_base, unit_cost_at_event, created_by) \
             VALUES (?1, ?2, 'SALE_VOID_RETURN', ?3, ?4, ?5, ?6, ?7)",
            params![
                uuid::Uuid::new_v4().to_string(),
                material_id,
                sale_id,
                returned,
                new_stock,
                current_unit_cost,
                actor_id,
            ],
        )?;
    }
    tx.execute(
        "UPDATE sales SET status = 'VOIDED', void_reason = ?1, \
         voided_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), void_journal_id = ?2 \
         WHERE id = ?3",
        params![reason, void_journal_id, sale_id],
    )?;
    tx.commit()?;
    read_sale_detail(conn, sale_id)
}

fn read_sale_detail(conn: &Connection, sale_id: &str) -> Result<SaleDetail, CoreError> {
    let row: (
        String,
        String,
        String,
        String,
        String,
        String,
        i64,
        i64,
        i64,
        i64,
        String,
        String,
        String,
        i64,
        i64,
        String,
        Option<String>,
        Option<String>,
        String,
    ) = conn
        .query_row(
            "SELECT s.id, s.client_request_id, s.receipt_number, s.sale_date, s.cashier_id, \
             u.full_name, s.subtotal_amount, s.discount_amount, s.grand_total_amount, \
             s.total_hpp_amount, s.payment_method, s.payment_account_code, a.name, \
             s.amount_tendered, s.change_amount, s.status, s.void_reason, s.voided_at, \
             s.created_at \
             FROM sales s JOIN users u ON u.id = s.cashier_id \
             JOIN accounts a ON a.code = s.payment_account_code \
             WHERE s.id = ?1",
            params![sale_id],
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
                    row.get(9)?,
                    row.get(10)?,
                    row.get(11)?,
                    row.get(12)?,
                    row.get(13)?,
                    row.get(14)?,
                    row.get(15)?,
                    row.get(16)?,
                    row.get(17)?,
                    row.get(18)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| invalid(format!("Transaksi {sale_id} tidak ditemukan.")))?;
    let mut stmt = conn.prepare(
        "SELECT id, product_id, product_name_snapshot, qty, unit_selling_price, \
         unit_material_hpp_snapshot, unit_production_cost_snapshot, unit_total_hpp_snapshot, \
         line_revenue_total, line_hpp_total \
         FROM sale_items WHERE sale_id = ?1 ORDER BY product_name_snapshot COLLATE NOCASE",
    )?;
    let rows = stmt.query_map(params![sale_id], |row| {
        Ok(SaleItemDetail {
            id: row.get(0)?,
            product_id: row.get(1)?,
            product_name: row.get(2)?,
            qty: row.get(3)?,
            unit_selling_price: row.get(4)?,
            unit_material_hpp: row.get(5)?,
            unit_production_cost: row.get(6)?,
            unit_total_hpp: row.get(7)?,
            line_revenue_total: row.get(8)?,
            line_hpp_total: row.get(9)?,
        })
    })?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row?);
    }
    // Gross profit uses the same definition as the Laba Rugi report:
    // net revenue (grand total = subtotal - discount) minus total HPP.
    // A voided sale's mirror journal reversed everything, so its
    // realised profit is 0, not the pre-void figure.
    let gross_profit_amount = if row.15 == "VOIDED" {
        0
    } else {
        // saturating_sub, like reports.rs — same definition, same guard.
        row.8.saturating_sub(row.9)
    };
    Ok(SaleDetail {
        id: row.0,
        client_request_id: row.1,
        receipt_number: row.2,
        sale_date: row.3,
        cashier_id: row.4,
        cashier_name: row.5,
        subtotal_amount: row.6,
        discount_amount: row.7,
        grand_total_amount: row.8,
        total_hpp_amount: row.9,
        gross_profit_amount,
        payment_method: row.10,
        payment_account_code: row.11,
        payment_account_name: row.12,
        amount_tendered: row.13,
        change_amount: row.14,
        status: row.15,
        void_reason: row.16,
        voided_at: row.17,
        created_at: row.18,
        items,
    })
}

pub fn list_sales(conn: &Connection, limit: i64) -> Result<Vec<SaleSummary>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.receipt_number, s.sale_date, u.full_name, s.grand_total_amount, \
         s.total_hpp_amount, s.payment_method, s.status, \
         (SELECT COUNT(*) FROM sale_items WHERE sale_id = s.id), s.created_at \
         FROM sales s JOIN users u ON u.id = s.cashier_id \
         ORDER BY s.sale_date DESC, s.created_at DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(rusqlite::params![limit.max(1)], |row| {
        Ok(SaleSummary {
            id: row.get(0)?,
            receipt_number: row.get(1)?,
            sale_date: row.get(2)?,
            cashier_name: row.get(3)?,
            grand_total_amount: row.get(4)?,
            total_hpp_amount: row.get(5)?,
            payment_method: row.get(6)?,
            status: row.get(7)?,
            item_count: row.get(8)?,
            created_at: row.get(9)?,
        })
    })?;
    let mut sales = Vec::new();
    for row in rows {
        sales.push(row?);
    }
    Ok(sales)
}

pub fn get_sale(conn: &Connection, sale_id: &str) -> Result<SaleDetail, CoreError> {
    read_sale_detail(conn, sale_id)
}

pub fn payment_label(method: &str) -> &'static str {
    payment_method_label(method)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{upsert_material, upsert_product_recipe, ProductRecipeInput, RawMaterialInput, RecipeIngredientInput};
    use crate::migrate::{open_database, run_migrations};
    use crate::purchases::{create_purchase_receipt, PurchaseItemInput, PurchaseReceiptInput};

    fn test_db() -> rusqlite::Connection {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("kasirhpp.db");
        std::mem::forget(dir);
        let mut conn = open_database(&path).expect("open database");
        assert_eq!(run_migrations(&mut conn).expect("run migrations"), 1);
        conn.execute(
            "INSERT INTO users (id, full_name, role, pin_hash, pin_salt) VALUES (?1, 'Owner', 'OWNER', 'hash', 'salt')",
            rusqlite::params!["user-1"],
        )
        .expect("insert test user");
        conn
    }

    fn count(conn: &rusqlite::Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))
            .expect("count rows")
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

    // Same verified example as M2/M3: Roti Bakar Cokelat, Rp 15.000 selling
    // price, True HPP Rp 10.800, margin 28%.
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

    // Stock the materials through a real purchase receipt (M3), so the sale
    // deducts from real stock: 10 Pack roti (100 lembar), 1 Kg mentega
    // (1000 gram), 1 Kg cokelat (1000 gram).
    fn stock_roti_bakar(conn: &mut Connection, roti_id: &str, mentega_id: &str, cokelat_id: &str) {
        for (material_id, qty, total) in [
            (roti_id, 10.0, 150_000),
            (mentega_id, 1.0, 120_000),
            (cokelat_id, 1.0, 200_000),
        ] {
            create_purchase_receipt(
                conn,
                &PurchaseReceiptInput {
                    supplier_name: "Toko Bahan Jaya".to_string(),
                    purchase_date: "2026-12-11".to_string(),
                    payment_account_code: "1101".to_string(),
                    items: vec![PurchaseItemInput {
                        material_id: material_id.to_string(),
                        purchased_qty: qty,
                        line_total_cost: total,
                    }],
                    notes: None,
                },
                "user-1",
            )
            .expect("stock purchase");
        }
    }

    fn checkout_input(product_id: &str, qty: i64) -> SaleCheckoutInput {
        SaleCheckoutInput {
            client_request_id: uuid::Uuid::new_v4().to_string(),
            items: vec![SaleItemInput {
                product_id: product_id.to_string(),
                qty,
                unit_price: 15_000,
            }],
            discount_amount: 0,
            payment_method: "CASH".to_string(),
            amount_tendered: 15_000 * qty,
            auto_print_receipt: false,
        }
    }

    fn journal_lines(conn: &rusqlite::Connection, source_id: &str) -> Vec<(String, i64, i64)> {
        let mut stmt = conn
            .prepare(
                "SELECT l.account_code, l.debit_amount, l.credit_amount \
                 FROM journal_lines l JOIN journal_headers h ON h.id = l.journal_id \
                 WHERE h.source_id = ?1 ORDER BY l.account_code",
            )
            .expect("prepare journal lines");
        let rows = stmt
            .query_map(rusqlite::params![source_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?))
            })
            .expect("query journal lines");
        let mut lines = Vec::new();
        for row in rows {
            lines.push(row.expect("journal line row"));
        }
        lines
    }

    fn journal_lines_for_type(
        conn: &rusqlite::Connection,
        source_id: &str,
        source_type: &str,
    ) -> Vec<(String, i64, i64)> {
        // A sale and its void share one source_id, so filter by type to
        // assert each journal separately.
        let mut stmt = conn
            .prepare(
                "SELECT l.account_code, l.debit_amount, l.credit_amount \
                 FROM journal_lines l JOIN journal_headers h ON h.id = l.journal_id \
                 WHERE h.source_id = ?1 AND h.source_type = ?2 ORDER BY l.account_code",
            )
            .expect("prepare journal lines by type");
        let rows = stmt
            .query_map(rusqlite::params![source_id, source_type], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?))
            })
            .expect("query journal lines by type");
        let mut lines = Vec::new();
        for row in rows {
            lines.push(row.expect("journal line row"));
        }
        lines
    }

    fn journal_source(conn: &rusqlite::Connection, source_id: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare(
                "SELECT source_type FROM journal_headers WHERE source_id = ?1 ORDER BY created_at",
            )
            .expect("prepare journal source");
        let rows = stmt
            .query_map(rusqlite::params![source_id], |row| row.get::<_, String>(0))
            .expect("query journal source");
        let mut sources = Vec::new();
        for row in rows {
            sources.push(row.expect("journal source row"));
        }
        sources
    }

    fn stock_of(conn: &rusqlite::Connection, material_id: &str) -> f64 {
        conn.query_row(
            "SELECT stock_base_qty FROM raw_materials WHERE id = ?1",
            rusqlite::params![material_id],
            |row| row.get(0),
        )
        .expect("read stock")
    }

    #[test]
    fn sale_commits_stock_hpp_snapshot_and_balanced_journals() {
        let mut conn = test_db();
        let (roti_id, mentega_id, cokelat_id, product_id) = seed_roti_bakar(&mut conn);
        stock_roti_bakar(&mut conn, &roti_id, &mentega_id, &cokelat_id);
        // Sell 2 Roti Bakar Cokelat, cash Rp 50.000.
        let mut input = checkout_input(&product_id, 2);
        input.amount_tendered = 50_000;
        let sale = commit_sale(&mut conn, &input, "user-1").expect("commit sale");
        assert!(sale.receipt_number.starts_with("TRX-"));
        assert_eq!(sale.subtotal_amount, 30_000);
        assert_eq!(sale.discount_amount, 0);
        assert_eq!(sale.grand_total_amount, 30_000);
        assert_eq!(sale.total_hpp_amount, 21_600);
        assert_eq!(sale.amount_tendered, 50_000);
        assert_eq!(sale.change_amount, 20_000);
        assert_eq!(sale.payment_account_code, "1101");
        assert_eq!(sale.status, "COMPLETED");
        assert_eq!(sale.items.len(), 1);
        let item = &sale.items[0];
        assert_eq!(item.qty, 2);
        assert_eq!(item.unit_selling_price, 15_000);
        assert_eq!(item.unit_material_hpp, 9_800);
        assert_eq!(item.unit_production_cost, 1_000);
        assert_eq!(item.unit_total_hpp, 10_800);
        assert_eq!(item.line_revenue_total, 30_000);
        assert_eq!(item.line_hpp_total, 21_600);
        // Stock deducted by recipe: 2 pcs x (2 lembar, 15 g, 25 g).
        assert_eq!(stock_of(&conn, &roti_id), 96.0);
        assert_eq!(stock_of(&conn, &mentega_id), 970.0);
        assert_eq!(stock_of(&conn, &cokelat_id), 950.0);
        // Journals: revenue leg + COGS leg, both balanced.
        assert_eq!(
            journal_lines(&conn, &sale.id),
            vec![
                ("1101".to_string(), 30_000, 0),
                ("1201".to_string(), 0, 21_600),
                ("4101".to_string(), 0, 30_000),
                ("5101".to_string(), 21_600, 0),
            ]
        );
        assert_eq!(journal_source(&conn, &sale.id), vec!["SALE".to_string()]);
        assert_eq!(count(&conn, "sales"), 1);
        assert_eq!(count(&conn, "sale_items"), 1);
    }

    #[test]
    fn sale_with_discount_posts_discount_leg_and_qris_uses_bank() {
        let mut conn = test_db();
        let (_, _, _, product_id) = seed_roti_bakar(&mut conn);
        let mut input = checkout_input(&product_id, 2);
        input.discount_amount = 5_000;
        input.payment_method = "QRIS".to_string();
        input.amount_tendered = 25_000;
        let sale = commit_sale(&mut conn, &input, "user-1").expect("commit sale");
        assert_eq!(sale.subtotal_amount, 30_000);
        assert_eq!(sale.grand_total_amount, 25_000);
        assert_eq!(sale.change_amount, 0);
        assert_eq!(sale.payment_account_code, "1102");
        assert_eq!(
            journal_lines(&conn, &sale.id),
            vec![
                ("1102".to_string(), 25_000, 0),
                ("1201".to_string(), 0, 21_600),
                ("4101".to_string(), 0, 30_000),
                ("4102".to_string(), 5_000, 0),
                ("5101".to_string(), 21_600, 0),
            ]
        );
    }

    #[test]
    fn idempotent_retry_returns_same_sale_and_deducts_once() {
        let mut conn = test_db();
        let (roti_id, _, _, product_id) = seed_roti_bakar(&mut conn);
        // Only the roti stock is asserted here; stock it alone through a
        // real purchase so the other materials stay at zero.
        create_purchase_receipt(
            &mut conn,
            &PurchaseReceiptInput {
                supplier_name: "Toko Bahan Jaya".to_string(),
                purchase_date: "2026-12-11".to_string(),
                payment_account_code: "1101".to_string(),
                items: vec![PurchaseItemInput {
                    material_id: roti_id.clone(),
                    purchased_qty: 10.0,
                    line_total_cost: 150_000,
                }],
                notes: None,
            },
            "user-1",
        )
        .expect("stock roti");
        let first = commit_sale(&mut conn, &checkout_input(&product_id, 1), "user-1")
            .expect("first commit");
        let retry_input = SaleCheckoutInput {
            client_request_id: first.client_request_id.clone(),
            ..checkout_input(&product_id, 1)
        };
        let second = commit_sale(&mut conn, &retry_input, "user-1").expect("retry commit");
        assert_eq!(second.id, first.id);
        assert_eq!(second.receipt_number, first.receipt_number);
        assert_eq!(count(&conn, "sales"), 1);
        assert_eq!(count(&conn, "sale_items"), 1);
        // One header from the stocking purchase plus one from the sale;
        // the retry must not add a third.
        assert_eq!(count(&conn, "journal_headers"), 2);
        // Only one deduction: 2 lembar roti from 100.
        assert_eq!(stock_of(&conn, &roti_id), 98.0);
    }

    #[test]
    fn void_reverses_stock_and_journals() {
        let mut conn = test_db();
        let (roti_id, mentega_id, cokelat_id, product_id) = seed_roti_bakar(&mut conn);
        stock_roti_bakar(&mut conn, &roti_id, &mentega_id, &cokelat_id);
        let sale = commit_sale(&mut conn, &checkout_input(&product_id, 2), "user-1")
            .expect("commit sale");
        let voided = void_sale(&mut conn, &sale.id, "Pelanggan membatalkan pesanan", "user-1")
            .expect("void sale");
        assert_eq!(voided.status, "VOIDED");
        assert_eq!(voided.void_reason.as_deref(), Some("Pelanggan membatalkan pesanan"));
        assert!(voided.voided_at.is_some());
        // Stock fully restored.
        assert_eq!(stock_of(&conn, &roti_id), 100.0);
        assert_eq!(stock_of(&conn, &mentega_id), 1000.0);
        assert_eq!(stock_of(&conn, &cokelat_id), 1000.0);
        // Reversal journal (SALE_VOID) mirrors the sale journal.
        assert_eq!(
            journal_lines_for_type(&conn, &sale.id, "SALE_VOID"),
            vec![
                ("1101".to_string(), 0, 30_000),
                ("1201".to_string(), 21_600, 0),
                ("4101".to_string(), 30_000, 0),
                ("5101".to_string(), 0, 21_600),
            ]
        );
        // The original SALE journal is untouched by the void.
        assert_eq!(
            journal_lines_for_type(&conn, &sale.id, "SALE"),
            vec![
                ("1101".to_string(), 30_000, 0),
                ("1201".to_string(), 0, 21_600),
                ("4101".to_string(), 0, 30_000),
                ("5101".to_string(), 21_600, 0),
            ]
        );
        assert_eq!(
            journal_source(&conn, &sale.id),
            vec!["SALE".to_string(), "SALE_VOID".to_string()]
        );
        // Voiding again, or without a reason, is rejected.
        assert!(matches!(
            void_sale(&mut conn, &sale.id, "Sekali lagi", "user-1"),
            Err(CoreError::InvalidInput(_))
        ));
        assert!(matches!(
            void_sale(&mut conn, &sale.id, "   ", "user-1"),
            Err(CoreError::InvalidInput(_))
        ));
        assert_eq!(count(&conn, "sales"), 1);
    }

    #[test]
    fn hpp_snapshot_is_frozen_after_cost_change() {
        let mut conn = test_db();
        let (roti_id, _, _, product_id) = seed_roti_bakar(&mut conn);
        let sale = commit_sale(&mut conn, &checkout_input(&product_id, 1), "user-1")
            .expect("commit sale");
        assert_eq!(sale.items[0].unit_total_hpp, 10_800);
        // Double the roti price through a purchase: the live HPP moves,
        // but the recorded snapshot must not.
        create_purchase_receipt(
            &mut conn,
            &PurchaseReceiptInput {
                supplier_name: "Toko Bahan Jaya".to_string(),
                purchase_date: "2026-12-11".to_string(),
                payment_account_code: "1101".to_string(),
                items: vec![PurchaseItemInput {
                    material_id: roti_id.clone(),
                    purchased_qty: 10.0,
                    line_total_cost: 300_000,
                }],
                notes: None,
            },
            "user-1",
        )
        .expect("price change purchase");
        let reread = get_sale(&conn, &sale.id).expect("read sale back");
        assert_eq!(reread.items[0].unit_total_hpp, 10_800);
        assert_eq!(reread.items[0].unit_material_hpp, 9_800);
        assert_eq!(reread.total_hpp_amount, 10_800);
    }

    #[test]
    fn sale_rejects_bad_input_and_writes_nothing() {
        let mut conn = test_db();
        let (_, _, _, product_id) = seed_roti_bakar(&mut conn);
        let base = checkout_input(&product_id, 1);
        let attempts: Vec<SaleCheckoutInput> = vec![
            SaleCheckoutInput { items: vec![], ..base.clone() },
            SaleCheckoutInput {
                items: vec![SaleItemInput { product_id: "tidak-ada".to_string(), qty: 1, unit_price: 15_000 }],
                ..base.clone()
            },
            SaleCheckoutInput {
                items: vec![SaleItemInput { product_id: product_id.clone(), qty: 0, unit_price: 15_000 }],
                ..base.clone()
            },
            SaleCheckoutInput {
                items: vec![
                    SaleItemInput { product_id: product_id.clone(), qty: 1, unit_price: 15_000 },
                    SaleItemInput { product_id: product_id.clone(), qty: 1, unit_price: 15_000 },
                ],
                ..base.clone()
            },
            SaleCheckoutInput { discount_amount: 15_001, ..base.clone() },
            SaleCheckoutInput { discount_amount: -1, ..base.clone() },
            SaleCheckoutInput { payment_method: "KARTU".to_string(), ..base.clone() },
            SaleCheckoutInput { amount_tendered: 14_999, ..base.clone() },
            SaleCheckoutInput {
                payment_method: "QRIS".to_string(),
                amount_tendered: 14_999,
                ..base.clone()
            },
            SaleCheckoutInput { client_request_id: "".to_string(), ..base.clone() },
        ];
        for input in &attempts {
            assert!(
                commit_sale(&mut conn, input, "user-1").is_err(),
                "input {input:?} must be rejected"
            );
        }
        // Insufficient cash is the typed error, not a generic failure.
        assert!(matches!(
            commit_sale(&mut conn, &SaleCheckoutInput { amount_tendered: 14_999, ..base.clone() }, "user-1"),
            Err(CoreError::InsufficientPayment { required: 15_000, tendered: 14_999 })
        ));
        assert_eq!(count(&conn, "sales"), 0);
        assert_eq!(count(&conn, "sale_items"), 0);
        assert_eq!(count(&conn, "journal_headers"), 0);
        assert_eq!(count(&conn, "journal_lines"), 0);
        assert_eq!(count(&conn, "inventory_movements"), 0);
    }

    #[test]
    fn sale_without_recipe_posts_no_cogs_and_deducts_nothing() {
        let mut conn = test_db();
        let product = upsert_product_recipe(
            &mut conn,
            &ProductRecipeInput {
                product_id: None,
                sku: "RB-002".to_string(),
                name: "Roti Bakar Keju".to_string(),
                category_id: "cat-food-01".to_string(),
                selling_price: 15_000,
                unit_production_cost: 0,
                ingredients: vec![],
            },
        )
        .expect("seed recipe-less product");
        let sale = commit_sale(&mut conn, &checkout_input(&product.id, 1), "user-1")
            .expect("commit sale");
        assert_eq!(sale.total_hpp_amount, 0);
        assert_eq!(sale.items[0].unit_total_hpp, 0);
        assert_eq!(
            journal_lines(&conn, &sale.id),
            vec![
                ("1101".to_string(), 15_000, 0),
                ("4101".to_string(), 0, 15_000),
            ]
        );
        assert_eq!(count(&conn, "inventory_movements"), 0);
    }

    #[test]
    fn receipt_numbers_are_unique_and_sequential() {
        let mut conn = test_db();
        let (_, _, _, product_id) = seed_roti_bakar(&mut conn);
        let first = commit_sale(&mut conn, &checkout_input(&product_id, 1), "user-1")
            .expect("first sale");
        let second = commit_sale(&mut conn, &checkout_input(&product_id, 1), "user-1")
            .expect("second sale");
        assert_ne!(first.receipt_number, second.receipt_number);
        assert!(first.receipt_number.starts_with("TRX-"));
        assert!(second.receipt_number.starts_with("TRX-"));
        let first_seq: i64 = first.receipt_number.rsplit('-').next().unwrap().parse().unwrap();
        let second_seq: i64 = second.receipt_number.rsplit('-').next().unwrap().parse().unwrap();
        assert_eq!(second_seq, first_seq + 1);
    }

    #[test]
    fn sale_detail_json_has_the_keys_the_frontend_reads() {
        // Regression test (M8): the sale detail screen showed "Rp NaN"
        // in three places because the TypeScript types named fields the
        // Rust JSON never sent (unitPrice / lineTotal / grossProfitAmount
        // did not exist). Serialise exactly what the IPC boundary sends
        // and assert every key the frontend reads exists — and the stale
        // names are gone, so this class of bug fails here first.
        let mut conn = test_db();
        let (_, _, _, product_id) = seed_roti_bakar(&mut conn);
        let sale = commit_sale(&mut conn, &checkout_input(&product_id, 2), "user-1")
            .expect("commit sale");
        let json = serde_json::to_value(&sale).expect("serialise sale detail");
        let item = json["items"][0].as_object().expect("first sale item");
        for key in [
            "unitSellingPrice",
            "unitMaterialHpp",
            "unitProductionCost",
            "unitTotalHpp",
            "lineRevenueTotal",
            "lineHppTotal",
        ] {
            assert!(item.contains_key(key), "sale item JSON must contain {key}");
        }
        for key in ["unitPrice", "unitHppSnapshot", "lineTotal"] {
            assert!(
                !item.contains_key(key),
                "sale item JSON must not contain stale key {key}"
            );
        }
        let sale_obj = json.as_object().expect("sale object");
        for key in [
            "subtotalAmount",
            "discountAmount",
            "grandTotalAmount",
            "totalHppAmount",
            "grossProfitAmount",
            "amountTendered",
            "changeAmount",
        ] {
            assert!(sale_obj.contains_key(key), "sale JSON must contain {key}");
        }
        // The Roti Bakar example: 2 x Rp 15.000, HPP Rp 10.800 each.
        assert_eq!(sale.gross_profit_amount, 2 * (15_000 - 10_800));
    }

    #[test]
    fn arjuna_transaction_twenty_kopi_susu_with_discount() {
        // Regression test (M8, TRX-20261211-001 on Arjuna's phone):
        // 20 x Kopi Susu Kekinian @ Rp 10.000, diskon Rp 20.000. The
        // detail screen showed "Rp NaN" for the unit price, the line
        // total, and the gross profit; every figure here must be a real
        // number, not NaN.
        let mut conn = test_db();
        let kopi = upsert_material(
            &mut conn,
            &material_input("KP-001", "Kopi", "Kg", "gram", 1000.0, 100_000),
        )
        .expect("seed kopi");
        let susu = upsert_material(
            &mut conn,
            &material_input("SS-001", "Susu Full Cream", "L", "ml", 1000.0, 20_000),
        )
        .expect("seed susu");
        let product = upsert_product_recipe(
            &mut conn,
            &ProductRecipeInput {
                product_id: None,
                sku: "KSK-001".to_string(),
                name: "Kopi Susu Kekinian".to_string(),
                category_id: "cat-bev-02".to_string(),
                selling_price: 10_000,
                unit_production_cost: 500,
                ingredients: vec![
                    RecipeIngredientInput {
                        material_id: kopi.id.clone(),
                        usage_qty: 10.0,
                    },
                    RecipeIngredientInput {
                        material_id: susu.id.clone(),
                        usage_qty: 100.0,
                    },
                ],
            },
        )
        .expect("seed product");
        // Unit HPP: 10 g x Rp 100 + 100 ml x Rp 20 + Rp 500 = Rp 3.500.
        assert_eq!(product.total_hpp, 3_500);
        let sale = commit_sale(
            &mut conn,
            &SaleCheckoutInput {
                client_request_id: uuid::Uuid::new_v4().to_string(),
                items: vec![SaleItemInput {
                    product_id: product.id.clone(),
                    qty: 20,
                    unit_price: 10_000,
                }],
                discount_amount: 20_000,
                payment_method: "CASH".to_string(),
                amount_tendered: 180_000,
                auto_print_receipt: false,
            },
            "user-1",
        )
        .expect("commit sale");
        assert_eq!(sale.subtotal_amount, 200_000);
        assert_eq!(sale.discount_amount, 20_000);
        assert_eq!(sale.grand_total_amount, 180_000);
        assert_eq!(sale.total_hpp_amount, 70_000);
        assert_eq!(sale.gross_profit_amount, 110_000);
        let item = &sale.items[0];
        assert_eq!(item.qty, 20);
        assert_eq!(item.unit_selling_price, 10_000);
        assert_eq!(item.unit_total_hpp, 3_500);
        assert_eq!(item.line_revenue_total, 200_000);
        assert_eq!(item.line_hpp_total, 70_000);
        // And the JSON the frontend actually receives carries the same
        // figures under the keys it reads.
        let json = serde_json::to_value(&sale).expect("serialise sale detail");
        assert_eq!(json["items"][0]["unitSellingPrice"].as_i64(), Some(10_000));
        assert_eq!(json["items"][0]["lineRevenueTotal"].as_i64(), Some(200_000));
        assert_eq!(json["grossProfitAmount"].as_i64(), Some(110_000));
    }
}
