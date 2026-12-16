// Purchase receipts (nota belanja bahan) and operational expenses —
// PRD FR-PUR-01..03, FR-OPX-01..03, DATABASE.md §3 tables
// purchase_receipts, purchase_receipt_items, operational_expenses,
// expense_templates, inventory_movements, journal_headers/lines.
//
// One transaction per receipt/expense: stock + weighted-average cost +
// HPP cascade + balanced journal, or nothing at all. A validation failure
// anywhere rolls the whole receipt back.
//
// Money is i64 whole Rupiah. Quantities are f64 in base units.
//
// NOTE on accounts: the inventory account is 1201 Persediaan Bahan Baku
// (DATABASE.md §3.2 seed COA). There is no 1103 or 2101 account in the
// chart, and purchase_receipts only allows payment from 1101 Kas Tunai or
// 1102 Rekening Bank & QRIS, so every purchase journal is Debit 1201 /
// Kredit 1101 or 1102. Expense journals are Debit 52xx / Kredit 1101
// or 1102. Price history (FR-PUR-03) is read from purchase_receipt_items,
// which stores the computed unit cost of every past purchase per material.

use crate::catalog::recalculate_products_for_materials;
use crate::hpp::{derived_unit_cost, weighted_average_purchase_price};
use crate::ledger::{insert_journal, JournalLine, JournalSource};
use crate::CoreError;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

const INVENTORY_ACCOUNT: &str = "1201";

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::InvalidInput(message.into())
}

fn is_payment_account(code: &str) -> bool {
    code == "1101" || code == "1102"
}

// Dates are stored as ISO YYYY-MM-DD strings. Only the shape is checked
// here; the UI sends the local calendar date.
fn validate_iso_date(date: &str) -> Result<(), CoreError> {
    let bytes = date.as_bytes();
    let shape_ok = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    if !shape_ok {
        return Err(invalid("Tanggal harus memakai format YYYY-MM-DD."));
    }
    let month: u32 = date[5..7].parse().unwrap_or(0);
    let day: u32 = date[8..10].parse().unwrap_or(0);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(invalid("Tanggal harus memakai format YYYY-MM-DD."));
    }
    Ok(())
}

fn date_compact(date: &str) -> String {
    date.replace('-', "")
}

// Receipt/expense numbers are sequential per day: NB-20261211-001,
// BY-20261211-001. Counted inside the transaction, and all writers are
// serialised by the app-level DB mutex, so two receipts never share one.
fn next_number(
    tx: &Transaction,
    prefix: &str,
    table: &str,
    column: &str,
    date: &str,
) -> Result<String, CoreError> {
    let compact = date_compact(date);
    let pattern = format!("{prefix}-{compact}-%");
    let sql = format!("SELECT COUNT(*) FROM {table} WHERE {column} LIKE ?1");
    let count: i64 = tx.query_row(&sql, params![pattern], |row| row.get(0))?;
    Ok(format!("{prefix}-{compact}-{:03}", count + 1))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseItemInput {
    pub material_id: String,
    pub purchased_qty: f64,
    pub line_total_cost: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseReceiptInput {
    pub supplier_name: String,
    pub purchase_date: String,
    pub payment_account_code: String,
    pub items: Vec<PurchaseItemInput>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseItemDetail {
    pub id: String,
    pub material_id: String,
    pub material_name: String,
    pub material_sku: String,
    pub purchase_unit_label: String,
    pub base_unit_label: String,
    pub purchased_qty: f64,
    pub converted_base_qty: f64,
    pub line_total_cost: i64,
    pub computed_unit_cost: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseReceiptSummary {
    pub id: String,
    pub receipt_number: String,
    pub supplier_name: String,
    pub purchase_date: String,
    pub payment_account_code: String,
    pub payment_account_name: String,
    pub total_amount: i64,
    pub notes: Option<String>,
    pub item_count: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseReceiptDetail {
    pub id: String,
    pub receipt_number: String,
    pub supplier_name: String,
    pub purchase_date: String,
    pub payment_account_code: String,
    pub payment_account_name: String,
    pub total_amount: i64,
    pub notes: Option<String>,
    pub item_count: i64,
    pub created_at: String,
    pub items: Vec<PurchaseItemDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceHistoryEntry {
    pub purchase_date: String,
    pub receipt_number: String,
    pub supplier_name: String,
    pub purchased_qty: f64,
    pub converted_base_qty: f64,
    pub line_total_cost: i64,
    pub computed_unit_cost: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseTemplate {
    pub id: String,
    pub title: String,
    pub expense_account_code: String,
    pub expense_account_name: String,
    pub default_amount: i64,
    pub default_payment_account_code: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseAccount {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationalExpenseInput {
    pub title: String,
    pub expense_account_code: String,
    pub payment_account_code: String,
    pub amount: i64,
    pub expense_date: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationalExpense {
    pub id: String,
    pub expense_number: String,
    pub expense_date: String,
    pub title: String,
    pub expense_account_code: String,
    pub expense_account_name: String,
    pub payment_account_code: String,
    pub payment_account_name: String,
    pub amount: i64,
    pub notes: Option<String>,
    pub created_at: String,
}

fn validate_purchase_input(input: &PurchaseReceiptInput) -> Result<(), CoreError> {
    validate_iso_date(&input.purchase_date)?;
    if !is_payment_account(&input.payment_account_code) {
        return Err(invalid(
            "Sumber pembayaran nota belanja harus Kas (1101) atau Bank/QRIS (1102).",
        ));
    }
    if input.items.is_empty() {
        return Err(invalid("Nota belanja harus berisi minimal satu bahan."));
    }
    let mut seen: Vec<String> = Vec::new();
    for item in &input.items {
        if !item.purchased_qty.is_finite() || item.purchased_qty <= 0.0 {
            return Err(invalid("Jumlah beli tiap baris harus lebih dari 0."));
        }
        if item.line_total_cost <= 0 {
            return Err(invalid("Total harga tiap baris harus lebih dari 0."));
        }
        if seen.contains(&item.material_id) {
            return Err(invalid("Satu bahan tidak boleh muncul dua kali dalam satu nota."));
        }
        seen.push(item.material_id.clone());
    }
    Ok(())
}

fn user_exists(tx: &Transaction, user_id: &str) -> Result<bool, CoreError> {
    let found: Option<String> = tx
        .query_row(
            "SELECT id FROM users WHERE id = ?1",
            params![user_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

// Record a purchase receipt. One transaction: receipt + items, stock
// increments, weighted-average unit costs, inventory movements, the
// balanced purchase journal (Debit 1201 / Kredit 1101 or 1102), and the
// True Unit HPP recalculation for every product using these materials.
pub fn create_purchase_receipt(
    conn: &mut Connection,
    input: &PurchaseReceiptInput,
    created_by: &str,
) -> Result<PurchaseReceiptDetail, CoreError> {
    validate_purchase_input(input)?;
    if created_by.trim().is_empty() {
        return Err(invalid("Pembuat nota tidak diketahui."));
    }
    let supplier = if input.supplier_name.trim().is_empty() {
        "Supplier Umum".to_string()
    } else {
        input.supplier_name.trim().to_string()
    };
    let tx = conn.transaction()?;
    if !user_exists(&tx, created_by)? {
        return Err(invalid("Pembuat nota tidak ditemukan."));
    }
    let purchase_id = uuid::Uuid::new_v4().to_string();
    let receipt_number = next_number(&tx, "NB", "purchase_receipts", "receipt_number", &input.purchase_date)?;
    // The total is known up front (every line total is validated above),
    // so the journal and the receipt row go in first: the item rows
    // reference the receipt row, and the receipt row references the
    // journal, so neither can be inserted after the items.
    let total_amount: i64 = input
        .items
        .iter()
        .map(|item| item.line_total_cost)
        .fold(0, i64::saturating_add);
    let journal_id = insert_journal(
        &tx,
        JournalSource::Purchase,
        &purchase_id,
        &input.purchase_date,
        &format!("Nota belanja {receipt_number} ({supplier})"),
        created_by,
        &[
            JournalLine::debit(INVENTORY_ACCOUNT, total_amount),
            JournalLine::credit(&input.payment_account_code, total_amount),
        ],
    )?;
    tx.execute(
        "INSERT INTO purchase_receipts (id, receipt_number, supplier_name, purchase_date, \
         payment_account_code, total_amount, notes, journal_id, created_by) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            purchase_id,
            receipt_number,
            supplier,
            input.purchase_date,
            input.payment_account_code,
            total_amount,
            input.notes.as_deref().map(str::trim).filter(|n| !n.is_empty()),
            journal_id,
            created_by,
        ],
    )?;
    let mut material_ids: Vec<String> = Vec::new();
    for item in &input.items {
        let (conversion_factor, stock_base_qty, purchase_price, is_active): (
            f64,
            f64,
            i64,
            i64,
        ) = tx
            .query_row(
                "SELECT conversion_factor, stock_base_qty, purchase_price, is_active \
                 FROM raw_materials WHERE id = ?1",
                params![item.material_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| invalid(format!("Bahan baku {} tidak ditemukan.", item.material_id)))?;
        if is_active != 1 {
            return Err(invalid("Bahan baku yang sudah tidak aktif tidak bisa dibeli."));
        }
        let converted_base_qty = item.purchased_qty * conversion_factor;
        if !converted_base_qty.is_finite() || converted_base_qty <= 0.0 {
            return Err(invalid("Jumlah beli setelah konversi satuan harus lebih dari 0."));
        }
        // M12: the average is kept in harga-beli terms (Rupiah per
        // purchase unit); the per-base-unit figure is only a derived
        // cache for movement/receipt snapshots.
        let new_purchase_price = weighted_average_purchase_price(
            stock_base_qty,
            purchase_price,
            conversion_factor,
            item.purchased_qty,
            item.line_total_cost,
        );
        let new_unit_cost = derived_unit_cost(new_purchase_price, conversion_factor);
        let new_stock = stock_base_qty + converted_base_qty;
        tx.execute(
            "INSERT INTO purchase_receipt_items (id, purchase_id, material_id, purchased_qty, \
             converted_base_qty, line_total_cost, computed_unit_cost) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                uuid::Uuid::new_v4().to_string(),
                purchase_id,
                item.material_id,
                item.purchased_qty,
                converted_base_qty,
                item.line_total_cost,
                new_unit_cost,
            ],
        )?;
        tx.execute(
            "UPDATE raw_materials SET stock_base_qty = ?1, purchase_price = ?2, \
             current_unit_cost = ?3, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?4",
            params![new_stock, new_purchase_price, new_unit_cost, item.material_id],
        )?;
        tx.execute(
            "INSERT INTO inventory_movements (id, material_id, movement_type, reference_id, \
             qty_delta_base, balance_after_base, unit_cost_at_event, created_by) \
             VALUES (?1, ?2, 'PURCHASE_IN', ?3, ?4, ?5, ?6, ?7)",
            params![
                uuid::Uuid::new_v4().to_string(),
                item.material_id,
                purchase_id,
                converted_base_qty,
                new_stock,
                new_unit_cost,
                created_by,
            ],
        )?;
        material_ids.push(item.material_id.clone());
    }
    recalculate_products_for_materials(&tx, &material_ids)?;
    tx.commit()?;
    read_purchase_detail(conn, &purchase_id)
}

fn read_purchase_detail(
    conn: &Connection,
    purchase_id: &str,
) -> Result<PurchaseReceiptDetail, CoreError> {
    let row: (
        String,
        String,
        String,
        String,
        String,
        String,
        i64,
        Option<String>,
        String,
    ) = conn
        .query_row(
            "SELECT p.id, p.receipt_number, p.supplier_name, p.purchase_date, \
             p.payment_account_code, a.name, p.total_amount, p.notes, p.created_at \
             FROM purchase_receipts p JOIN accounts a ON a.code = p.payment_account_code \
             WHERE p.id = ?1",
            params![purchase_id],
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
        .ok_or_else(|| invalid(format!("Nota belanja {purchase_id} tidak ditemukan.")))?;
    let mut stmt = conn.prepare(
        "SELECT i.id, i.material_id, m.name, m.sku, m.purchase_unit_label, m.base_unit_label, \
         i.purchased_qty, i.converted_base_qty, i.line_total_cost, i.computed_unit_cost \
         FROM purchase_receipt_items i JOIN raw_materials m ON m.id = i.material_id \
         WHERE i.purchase_id = ?1 ORDER BY m.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map(params![purchase_id], |row| {
        Ok(PurchaseItemDetail {
            id: row.get(0)?,
            material_id: row.get(1)?,
            material_name: row.get(2)?,
            material_sku: row.get(3)?,
            purchase_unit_label: row.get(4)?,
            base_unit_label: row.get(5)?,
            purchased_qty: row.get(6)?,
            converted_base_qty: row.get(7)?,
            line_total_cost: row.get(8)?,
            computed_unit_cost: row.get(9)?,
        })
    })?;
    let mut items = Vec::new();
    for item in rows {
        items.push(item?);
    }
    Ok(PurchaseReceiptDetail {
        id: row.0,
        receipt_number: row.1,
        supplier_name: row.2,
        purchase_date: row.3,
        payment_account_code: row.4,
        payment_account_name: row.5,
        total_amount: row.6,
        notes: row.7,
        item_count: items.len() as i64,
        created_at: row.8,
        items,
    })
}

pub fn list_purchases(conn: &Connection) -> Result<Vec<PurchaseReceiptSummary>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.receipt_number, p.supplier_name, p.purchase_date, \
         p.payment_account_code, a.name, p.total_amount, p.notes, \
         (SELECT COUNT(*) FROM purchase_receipt_items i WHERE i.purchase_id = p.id), \
         p.created_at \
         FROM purchase_receipts p JOIN accounts a ON a.code = p.payment_account_code \
         ORDER BY p.purchase_date DESC, p.created_at DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(PurchaseReceiptSummary {
            id: row.get(0)?,
            receipt_number: row.get(1)?,
            supplier_name: row.get(2)?,
            purchase_date: row.get(3)?,
            payment_account_code: row.get(4)?,
            payment_account_name: row.get(5)?,
            total_amount: row.get(6)?,
            notes: row.get(7)?,
            item_count: row.get(8)?,
            created_at: row.get(9)?,
        })
    })?;
    let mut receipts = Vec::new();
    for row in rows {
        receipts.push(row?);
    }
    Ok(receipts)
}

pub fn get_purchase(conn: &Connection, purchase_id: &str) -> Result<PurchaseReceiptDetail, CoreError> {
    read_purchase_detail(conn, purchase_id)
}

// Price history for one material (FR-PUR-03): every past purchase of it,
// newest first, with the weighted-average unit cost recorded at the time.
pub fn list_material_price_history(
    conn: &Connection,
    material_id: &str,
) -> Result<Vec<PriceHistoryEntry>, CoreError> {
    let exists: Option<String> = conn
        .query_row(
            "SELECT id FROM raw_materials WHERE id = ?1",
            params![material_id],
            |row| row.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Err(invalid(format!("Bahan baku {material_id} tidak ditemukan.")));
    }
    let mut stmt = conn.prepare(
        "SELECT pr.purchase_date, pr.receipt_number, pr.supplier_name, i.purchased_qty, \
         i.converted_base_qty, i.line_total_cost, i.computed_unit_cost \
         FROM purchase_receipt_items i JOIN purchase_receipts pr ON pr.id = i.purchase_id \
         WHERE i.material_id = ?1 ORDER BY pr.purchase_date DESC, pr.created_at DESC",
    )?;
    let rows = stmt.query_map(params![material_id], |row| {
        Ok(PriceHistoryEntry {
            purchase_date: row.get(0)?,
            receipt_number: row.get(1)?,
            supplier_name: row.get(2)?,
            purchased_qty: row.get(3)?,
            converted_base_qty: row.get(4)?,
            line_total_cost: row.get(5)?,
            computed_unit_cost: row.get(6)?,
        })
    })?;
    let mut history = Vec::new();
    for row in rows {
        history.push(row?);
    }
    Ok(history)
}

fn validate_expense_input(
    conn: &Connection,
    input: &OperationalExpenseInput,
) -> Result<(), CoreError> {
    if input.title.trim().is_empty() {
        return Err(invalid("Judul biaya harus diisi."));
    }
    validate_iso_date(&input.expense_date)?;
    if !is_payment_account(&input.payment_account_code) {
        return Err(invalid(
            "Sumber pembayaran biaya harus Kas (1101) atau Bank/QRIS (1102).",
        ));
    }
    if input.amount <= 0 {
        return Err(invalid("Jumlah biaya harus lebih dari 0."));
    }
    let account: Option<String> = conn
        .query_row(
            "SELECT code FROM accounts WHERE code = ?1 AND account_type = 'EXPENSE' AND is_active = 1",
            params![input.expense_account_code],
            |row| row.get(0),
        )
        .optional()?;
    if account.is_none() {
        return Err(invalid(format!(
            "Akun biaya {} tidak ditemukan. Akun biaya yang berlaku adalah 5201 sampai 5207.",
            input.expense_account_code
        )));
    }
    Ok(())
}

// Record an operational expense. One transaction: the expense row and its
// balanced journal (Debit 52xx / Kredit 1101 or 1102).
pub fn create_expense(
    conn: &mut Connection,
    input: &OperationalExpenseInput,
    created_by: &str,
) -> Result<OperationalExpense, CoreError> {
    validate_expense_input(conn, input)?;
    if created_by.trim().is_empty() {
        return Err(invalid("Pembuat catatan biaya tidak diketahui."));
    }
    let tx = conn.transaction()?;
    if !user_exists(&tx, created_by)? {
        return Err(invalid("Pembuat catatan biaya tidak ditemukan."));
    }
    let expense_id = uuid::Uuid::new_v4().to_string();
    let expense_number = next_number(&tx, "BY", "operational_expenses", "expense_number", &input.expense_date)?;
    let journal_id = insert_journal(
        &tx,
        JournalSource::Expense,
        &expense_id,
        &input.expense_date,
        &format!("Biaya: {}", input.title.trim()),
        created_by,
        &[
            JournalLine::debit(&input.expense_account_code, input.amount),
            JournalLine::credit(&input.payment_account_code, input.amount),
        ],
    )?;
    tx.execute(
        "INSERT INTO operational_expenses (id, expense_number, expense_date, title, \
         expense_account_code, payment_account_code, amount, notes, journal_id, created_by) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            expense_id,
            expense_number,
            input.expense_date,
            input.title.trim(),
            input.expense_account_code,
            input.payment_account_code,
            input.amount,
            input.notes.as_deref().map(str::trim).filter(|n| !n.is_empty()),
            journal_id,
            created_by,
        ],
    )?;
    tx.commit()?;
    read_expense(conn, &expense_id)
}

fn read_expense(conn: &Connection, expense_id: &str) -> Result<OperationalExpense, CoreError> {
    conn.query_row(
        "SELECT e.id, e.expense_number, e.expense_date, e.title, e.expense_account_code, \
         a1.name, e.payment_account_code, a2.name, e.amount, e.notes, e.created_at \
         FROM operational_expenses e \
         JOIN accounts a1 ON a1.code = e.expense_account_code \
         JOIN accounts a2 ON a2.code = e.payment_account_code \
         WHERE e.id = ?1",
        params![expense_id],
        |row| {
            Ok(OperationalExpense {
                id: row.get(0)?,
                expense_number: row.get(1)?,
                expense_date: row.get(2)?,
                title: row.get(3)?,
                expense_account_code: row.get(4)?,
                expense_account_name: row.get(5)?,
                payment_account_code: row.get(6)?,
                payment_account_name: row.get(7)?,
                amount: row.get(8)?,
                notes: row.get(9)?,
                created_at: row.get(10)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| invalid(format!("Biaya {expense_id} tidak ditemukan.")))
}

pub fn list_expenses(conn: &Connection) -> Result<Vec<OperationalExpense>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT e.id, e.expense_number, e.expense_date, e.title, e.expense_account_code, \
         a1.name, e.payment_account_code, a2.name, e.amount, e.notes, e.created_at \
         FROM operational_expenses e \
         JOIN accounts a1 ON a1.code = e.expense_account_code \
         JOIN accounts a2 ON a2.code = e.payment_account_code \
         ORDER BY e.expense_date DESC, e.created_at DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(OperationalExpense {
            id: row.get(0)?,
            expense_number: row.get(1)?,
            expense_date: row.get(2)?,
            title: row.get(3)?,
            expense_account_code: row.get(4)?,
            expense_account_name: row.get(5)?,
            payment_account_code: row.get(6)?,
            payment_account_name: row.get(7)?,
            amount: row.get(8)?,
            notes: row.get(9)?,
            created_at: row.get(10)?,
        })
    })?;
    let mut expenses = Vec::new();
    for row in rows {
        expenses.push(row?);
    }
    Ok(expenses)
}

// Quick templates from the seed (DATABASE.md §3.2): Gas LPG 3kg, Token
// Listrik, Es Batu Kristal — plus any template added later. Account names
// come from the chart of accounts, not from the UI.
pub fn list_expense_templates(conn: &Connection) -> Result<Vec<ExpenseTemplate>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.title, t.expense_account_code, a.name, t.default_amount, \
         t.default_payment_account_code, t.sort_order \
         FROM expense_templates t JOIN accounts a ON a.code = t.expense_account_code \
         ORDER BY t.sort_order, t.title",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ExpenseTemplate {
            id: row.get(0)?,
            title: row.get(1)?,
            expense_account_code: row.get(2)?,
            expense_account_name: row.get(3)?,
            default_amount: row.get(4)?,
            default_payment_account_code: row.get(5)?,
            sort_order: row.get(6)?,
        })
    })?;
    let mut templates = Vec::new();
    for row in rows {
        templates.push(row?);
    }
    Ok(templates)
}

// Expense accounts (5201..5207) for the expense form dropdown.
pub fn list_expense_accounts(conn: &Connection) -> Result<Vec<ExpenseAccount>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT code, name FROM accounts \
         WHERE account_type = 'EXPENSE' AND is_active = 1 ORDER BY code",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ExpenseAccount { code: row.get(0)?, name: row.get(1)? })
    })?;
    let mut accounts = Vec::new();
    for row in rows {
        accounts.push(row?);
    }
    Ok(accounts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{
        get_product_with_hpp, upsert_material, upsert_product_recipe, ProductRecipeInput,
        RawMaterialInput, RecipeIngredientInput,
    };
    use crate::migrate::{open_database, run_migrations};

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

    // Same verified example as M2: Roti Bakar Cokelat, Rp 15.000 selling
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

    fn purchase_input(
        material_id: &str,
        qty: f64,
        line_total: i64,
    ) -> PurchaseReceiptInput {
        PurchaseReceiptInput {
            supplier_name: "Toko Bahan Jaya".to_string(),
            purchase_date: "2026-12-11".to_string(),
            payment_account_code: "1101".to_string(),
            items: vec![PurchaseItemInput {
                material_id: material_id.to_string(),
                purchased_qty: qty,
                line_total_cost: line_total,
            }],
            notes: None,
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

    #[test]
    fn purchase_weighted_average_stock_hpp_and_journal() {
        let mut conn = test_db();
        let (roti_id, _, _, product_id) = seed_roti_bakar(&mut conn);
        // First receipt: 10 Pack x 10 lembar = 100 lembar at Rp 150.000,
        // so the harga beli stays Rp 15.000/Pack and stock becomes 100.
        let first = create_purchase_receipt(
            &mut conn,
            &PurchaseReceiptInput {
                purchase_date: "2026-12-10".to_string(),
                ..purchase_input(&roti_id, 10.0, 150_000)
            },
            "user-1",
        )
        .expect("first purchase");
        assert_eq!(first.total_amount, 150_000);
        assert!(first.receipt_number.starts_with("NB-20261210-"));
        assert_eq!(first.items.len(), 1);
        assert_eq!(first.items[0].converted_base_qty, 100.0);
        assert_eq!(first.items[0].computed_unit_cost, 1500);
        let (stock, cost): (f64, i64) = conn
            .query_row(
                "SELECT stock_base_qty, purchase_price FROM raw_materials WHERE id = ?1",
                params![roti_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("read material after first purchase");
        assert_eq!((stock, cost), (100.0, 15_000));
        // Second receipt, the weighted-average case: 5 more Pack at
        // Rp 90.000 total -> (10 x 15.000 + 90.000) / 15 = Rp 16.000/Pack.
        let second = create_purchase_receipt(
            &mut conn,
            &PurchaseReceiptInput {
                purchase_date: "2026-12-11".to_string(),
                ..purchase_input(&roti_id, 5.0, 90_000)
            },
            "user-1",
        )
        .expect("second purchase");
        assert_eq!(second.total_amount, 90_000);
        assert_ne!(second.receipt_number, first.receipt_number);
        assert_eq!(second.items[0].converted_base_qty, 50.0);
        assert_eq!(second.items[0].computed_unit_cost, 1600);
        let (stock, cost): (f64, i64) = conn
            .query_row(
                "SELECT stock_base_qty, purchase_price FROM raw_materials WHERE id = ?1",
                params![roti_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("read material after second purchase");
        assert_eq!((stock, cost), (150.0, 16_000));
        // HPP cascade: 2 lembar (16.000/10) + 15 g (120.000/Kg) + 25 g
        // (200.000/Kg) = 10.000 material,
        // 11.000 total, margin 26% on Rp 15.000.
        let product = get_product_with_hpp(&conn, &product_id).expect("read product");
        assert_eq!(product.material_hpp, 10_000);
        assert_eq!(product.total_hpp, 11_000);
        assert_eq!(product.margin_pct, 26);
        // Balanced journal: Debit 1201 / Kredit 1101, Rp 90.000 each.
        assert_eq!(
            journal_lines(&conn, &second.id),
            vec![
                ("1101".to_string(), 0, 90_000),
                ("1201".to_string(), 90_000, 0),
            ]
        );
        // Inventory movements: one PURCHASE_IN per receipt, balances 100, 150.
        // rowid order is insertion order; created_at only has millisecond
        // precision, so it cannot order two rows written in the same test.
        let movements: Vec<(f64, f64, i64)> = conn
            .prepare(
                "SELECT qty_delta_base, balance_after_base, unit_cost_at_event \
                 FROM inventory_movements WHERE material_id = ?1 ORDER BY rowid",
            )
            .expect("prepare movements")
            .query_map(params![roti_id], |row| {
                Ok((row.get::<_, f64>(0)?, row.get::<_, f64>(1)?, row.get::<_, i64>(2)?))
            })
            .expect("query movements")
            .map(|r| r.expect("movement row"))
            .collect();
        assert_eq!(
            movements,
            vec![(100.0, 100.0, 1500), (50.0, 150.0, 1600)]
        );
        // Price history (FR-PUR-03): newest first.
        let history = list_material_price_history(&conn, &roti_id).expect("price history");
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].computed_unit_cost, 1600);
        assert_eq!(history[1].computed_unit_cost, 1500);
        assert_eq!(history[0].receipt_number, second.receipt_number);
        // List is newest date first.
        let listed = list_purchases(&conn).expect("list purchases");
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, second.id);
        assert_eq!(listed[0].item_count, 1);
        assert_eq!(listed[0].payment_account_name, "Kas Tunai (Cash Drawer)");
    }

    #[test]
    fn purchase_bank_payment_credits_1102() {
        let mut conn = test_db();
        let (roti_id, _, _, _) = seed_roti_bakar(&mut conn);
        let receipt = create_purchase_receipt(
            &mut conn,
            &PurchaseReceiptInput {
                payment_account_code: "1102".to_string(),
                ..purchase_input(&roti_id, 2.0, 30_000)
            },
            "user-1",
        )
        .expect("bank purchase");
        assert_eq!(
            journal_lines(&conn, &receipt.id),
            vec![
                ("1102".to_string(), 0, 30_000),
                ("1201".to_string(), 30_000, 0),
            ]
        );
        let header_source: String = conn
            .query_row(
                "SELECT source_type FROM journal_headers WHERE source_id = ?1",
                params![receipt.id],
                |row| row.get(0),
            )
            .expect("journal source");
        assert_eq!(header_source, "PURCHASE");
    }

    #[test]
    fn purchase_rejects_bad_input_and_writes_nothing() {
        let mut conn = test_db();
        let (roti_id, _, _, _) = seed_roti_bakar(&mut conn);
        let attempts: Vec<PurchaseReceiptInput> = vec![
            // Unknown material.
            purchase_input("no-such-material", 1.0, 10_000),
            // Duplicate material in one receipt.
            PurchaseReceiptInput {
                items: vec![
                    PurchaseItemInput { material_id: roti_id.clone(), purchased_qty: 1.0, line_total_cost: 15_000 },
                    PurchaseItemInput { material_id: roti_id.clone(), purchased_qty: 1.0, line_total_cost: 15_000 },
                ],
                ..purchase_input(&roti_id, 1.0, 15_000)
            },
            // Zero quantity.
            purchase_input(&roti_id, 0.0, 15_000),
            // Zero line total.
            purchase_input(&roti_id, 1.0, 0),
            // No items at all.
            PurchaseReceiptInput { items: vec![], ..purchase_input(&roti_id, 1.0, 15_000) },
            // Payment account outside 1101/1102.
            PurchaseReceiptInput {
                payment_account_code: "1103".to_string(),
                ..purchase_input(&roti_id, 1.0, 15_000)
            },
            // Bad date shape.
            PurchaseReceiptInput {
                purchase_date: "11-12-2026".to_string(),
                ..purchase_input(&roti_id, 1.0, 15_000)
            },
        ];
        for input in &attempts {
            assert!(
                matches!(
                    create_purchase_receipt(&mut conn, input, "user-1"),
                    Err(CoreError::InvalidInput(_))
                ),
                "input {input:?} must be rejected"
            );
        }
        assert_eq!(count(&conn, "purchase_receipts"), 0);
        assert_eq!(count(&conn, "purchase_receipt_items"), 0);
        assert_eq!(count(&conn, "journal_headers"), 0);
        assert_eq!(count(&conn, "journal_lines"), 0);
        assert_eq!(count(&conn, "inventory_movements"), 0);
        let (stock, cost): (f64, i64) = conn
            .query_row(
                "SELECT stock_base_qty, purchase_price FROM raw_materials WHERE id = ?1",
                params![roti_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("read material");
        assert_eq!((stock, cost), (0.0, 15_000));
    }

    #[test]
    fn receipt_numbers_are_unique_and_sequential() {
        let mut conn = test_db();
        let (roti_id, _, _, _) = seed_roti_bakar(&mut conn);
        let first = create_purchase_receipt(&mut conn, &purchase_input(&roti_id, 1.0, 15_000), "user-1")
            .expect("first receipt");
        let second = create_purchase_receipt(&mut conn, &purchase_input(&roti_id, 1.0, 15_000), "user-1")
            .expect("second receipt");
        assert_eq!(first.receipt_number, "NB-20261211-001");
        assert_eq!(second.receipt_number, "NB-20261211-002");
    }

    #[test]
    fn expense_posts_balanced_journal() {
        let mut conn = test_db();
        let expense = create_expense(
            &mut conn,
            &OperationalExpenseInput {
                title: "Isi Ulang Gas LPG 3kg".to_string(),
                expense_account_code: "5201".to_string(),
                payment_account_code: "1101".to_string(),
                amount: 22_000,
                expense_date: "2026-12-11".to_string(),
                notes: None,
            },
            "user-1",
        )
        .expect("create expense");
        assert_eq!(expense.amount, 22_000);
        assert_eq!(expense.expense_number, "BY-20261211-001");
        assert_eq!(expense.expense_account_name, "Biaya Gas LPG & Bahan Bakar");
        assert_eq!(expense.payment_account_name, "Kas Tunai (Cash Drawer)");
        assert_eq!(
            journal_lines(&conn, &expense.id),
            vec![
                ("1101".to_string(), 0, 22_000),
                ("5201".to_string(), 22_000, 0),
            ]
        );
        let header_source: String = conn
            .query_row(
                "SELECT source_type FROM journal_headers WHERE source_id = ?1",
                params![expense.id],
                |row| row.get(0),
            )
            .expect("journal source");
        assert_eq!(header_source, "EXPENSE");
        let listed = list_expenses(&conn).expect("list expenses");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, expense.id);
    }

    #[test]
    fn expense_templates_match_seed() {
        let conn = test_db();
        let templates = list_expense_templates(&conn).expect("list templates");
        assert_eq!(templates.len(), 3);
        assert_eq!(templates[0].title, "Isi Ulang Gas LPG 3kg");
        assert_eq!(templates[0].expense_account_code, "5201");
        assert_eq!(templates[0].default_amount, 22_000);
        assert_eq!(templates[1].title, "Token Listrik Lapak");
        assert_eq!(templates[1].expense_account_code, "5202");
        assert_eq!(templates[1].default_amount, 50_000);
        assert_eq!(templates[2].title, "Es Batu Kristal Harian");
        assert_eq!(templates[2].expense_account_code, "5205");
        assert_eq!(templates[2].default_amount, 15_000);
        let accounts = list_expense_accounts(&conn).expect("list expense accounts");
        assert_eq!(accounts.len(), 7);
        assert_eq!(accounts[0].code, "5201");
        assert_eq!(accounts[6].code, "5207");
    }

    #[test]
    fn expense_rejects_bad_input_and_writes_nothing() {
        let mut conn = test_db();
        let base = OperationalExpenseInput {
            title: "Isi Ulang Gas LPG 3kg".to_string(),
            expense_account_code: "5201".to_string(),
            payment_account_code: "1101".to_string(),
            amount: 22_000,
            expense_date: "2026-12-11".to_string(),
            notes: None,
        };
        let attempts: Vec<OperationalExpenseInput> = vec![
            OperationalExpenseInput { amount: 0, ..base.clone() },
            OperationalExpenseInput { amount: -5000, ..base.clone() },
            OperationalExpenseInput {
                expense_account_code: "5208".to_string(),
                ..base.clone()
            },
            OperationalExpenseInput {
                expense_account_code: "1101".to_string(),
                ..base.clone()
            },
            OperationalExpenseInput {
                payment_account_code: "1103".to_string(),
                ..base.clone()
            },
            OperationalExpenseInput { title: "   ".to_string(), ..base.clone() },
            OperationalExpenseInput {
                expense_date: "2026/12/11".to_string(),
                ..base.clone()
            },
        ];
        for input in &attempts {
            assert!(
                matches!(
                    create_expense(&mut conn, input, "user-1"),
                    Err(CoreError::InvalidInput(_))
                ),
                "input {input:?} must be rejected"
            );
        }
        assert_eq!(count(&conn, "operational_expenses"), 0);
        assert_eq!(count(&conn, "journal_headers"), 0);
        assert_eq!(count(&conn, "journal_lines"), 0);
    }
}
