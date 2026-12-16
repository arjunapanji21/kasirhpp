// Financial reports (M5) — FR-FIN-01..04.
//
// Every figure reads ONLY journal_lines joined to journal_headers. The
// journals are the single source of truth (DATABASE.md §1.2): reports
// never recompute from sales, purchases, or expenses tables directly, so
// Laba Rugi, Arus Kas, and Neraca always reconcile with each other.
//
// Date convention: entry_date in journal_headers is a plain YYYY-MM-DD
// date for sales, purchases, and expenses, but an ISO timestamp for
// onboarding. Every query filters on date(entry_date), which normalises
// both forms to a calendar day in the shop's local time — the same local
// day M3/M4 use (date('now', 'localtime')).
//
// Money stays i64 Rupiah end to end. Percentages are whole percents
// (i64) with an i128 intermediate, the same convention as hpp::margin_pct.
// A negative profit yields a negative margin; a zero denominator yields 0.
//
// Balance sheet "current period" is the calendar month containing the
// as-of date: Laba Periode Berjalan is the P&L net profit from the 1st of
// that month through the as-of date, and Laba Ditahan is the cumulative
// net income before that month. This split is a reporting convention,
// not a docs rule; it is stated here so the numbers stay auditable.

use crate::CoreError;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

fn invalid(message: &str) -> CoreError {
    CoreError::InvalidInput(message.to_string())
}

/// Strict YYYY-MM-DD check without a date library: exact shape, month
/// 01-12, and a real day for that month (leap years included).
pub fn is_valid_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    for (i, b) in bytes.iter().enumerate() {
        if i != 4 && i != 7 && !b.is_ascii_digit() {
            return false;
        }
    }
    let year: i64 = value[0..4].parse().unwrap_or(0);
    let month: i64 = value[5..7].parse().unwrap_or(0);
    let day: i64 = value[8..10].parse().unwrap_or(0);
    if !(1..=12).contains(&month) {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if leap {
                29
            } else {
                28
            }
        }
    };
    (1..=days_in_month).contains(&day)
}

fn validate_range(start_date: &str, end_date: &str) -> Result<(), CoreError> {
    if !is_valid_date(start_date) {
        return Err(invalid("Tanggal awal harus YYYY-MM-DD."));
    }
    if !is_valid_date(end_date) {
        return Err(invalid("Tanggal akhir harus YYYY-MM-DD."));
    }
    if start_date > end_date {
        return Err(invalid("Tanggal awal tidak boleh setelah tanggal akhir."));
    }
    Ok(())
}

fn validate_as_of(as_of_date: &str) -> Result<(), CoreError> {
    if !is_valid_date(as_of_date) {
        return Err(invalid("Tanggal neraca harus YYYY-MM-DD."));
    }
    Ok(())
}

/// Whole-percent ratio with an i128 intermediate (same style as
/// hpp::margin_pct). Zero denominator yields 0; truncation is toward zero.
fn pct(numerator: i64, denominator: i64) -> i64 {
    if denominator == 0 {
        return 0;
    }
    let value = numerator as i128 * 100 / denominator as i128;
    value.clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

// ---------------------------------------------------------------------------
// Profit & Loss (FR-FIN-01)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseLine {
    pub account_code: String,
    pub account_name: String,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfitLossReport {
    pub start_date: String,
    pub end_date: String,
    pub gross_sales: i64,
    pub discounts: i64,
    pub net_revenue: i64,
    pub cogs: i64,
    pub gross_profit: i64,
    pub gross_margin_pct: i64,
    pub overhead: Vec<ExpenseLine>,
    pub total_overhead: i64,
    pub net_profit: i64,
    pub net_margin_pct: i64,
    pub journal_count: i64,
}

pub fn profit_loss(
    conn: &Connection,
    start_date: &str,
    end_date: &str,
) -> Result<ProfitLossReport, CoreError> {
    validate_range(start_date, end_date)?;
    // One grouped pass over the journals in range; aggregation happens in
    // Rust so the revenue/COGS/expense split stays in one auditable place.
    let mut stmt = conn.prepare(
        "SELECT jl.account_code, a.name, a.account_type,
                COALESCE(SUM(jl.credit_amount), 0), COALESCE(SUM(jl.debit_amount), 0)
         FROM journal_lines jl
         JOIN journal_headers jh ON jh.id = jl.journal_id
         JOIN accounts a ON a.code = jl.account_code
         WHERE date(jh.entry_date) BETWEEN ?1 AND ?2
         GROUP BY jl.account_code, a.name, a.account_type
         ORDER BY jl.account_code",
    )?;
    let rows = stmt.query_map(rusqlite::params![start_date, end_date], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, i64>(4)?,
        ))
    })?;
    let mut gross_sales: i64 = 0;
    let mut discounts: i64 = 0;
    let mut net_revenue: i64 = 0;
    let mut cogs: i64 = 0;
    let mut overhead: Vec<ExpenseLine> = Vec::new();
    for row in rows {
        let (code, name, account_type, credit, debit) = row?;
        match account_type.as_str() {
            "REVENUE" => {
                // 4101 Penjualan is credit-normal, 4102 Diskon is
                // debit-normal; net revenue is credit minus debit.
                net_revenue = net_revenue.saturating_add(credit.saturating_sub(debit));
                if code == "4101" {
                    gross_sales = gross_sales.saturating_add(credit);
                } else if code == "4102" {
                    discounts = discounts.saturating_add(debit);
                }
            }
            "COGS" => {
                cogs = cogs.saturating_add(debit.saturating_sub(credit));
            }
            "EXPENSE" => {
                overhead.push(ExpenseLine {
                    account_code: code,
                    account_name: name,
                    amount: debit.saturating_sub(credit),
                });
            }
            _ => {}
        }
    }
    let total_overhead: i64 = overhead.iter().map(|line| line.amount).sum();
    let gross_profit = net_revenue.saturating_sub(cogs);
    let net_profit = gross_profit.saturating_sub(total_overhead);
    let journal_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM journal_headers WHERE date(entry_date) BETWEEN ?1 AND ?2",
        rusqlite::params![start_date, end_date],
        |row| row.get(0),
    )?;
    Ok(ProfitLossReport {
        start_date: start_date.to_string(),
        end_date: end_date.to_string(),
        gross_sales,
        discounts,
        net_revenue,
        cogs,
        gross_profit,
        gross_margin_pct: pct(gross_profit, net_revenue),
        overhead,
        total_overhead,
        net_profit,
        net_margin_pct: pct(net_profit, net_revenue),
        journal_count,
    })
}

// ---------------------------------------------------------------------------
// Cash Flow (FR-FIN-02)
// ---------------------------------------------------------------------------

/// Indonesian label and activity category for each journal source.
/// Operating: SALE, SALE_VOID, PURCHASE, EXPENSE. Financing/capital:
// ONBOARDING, CAPITAL_TRANSFER (FR-FIN-02).
fn cash_flow_source(source_type: &str) -> (&'static str, &'static str) {
    match source_type {
        "SALE" => ("Penjualan", "OPERATING"),
        "SALE_VOID" => ("Pembatalan penjualan", "OPERATING"),
        "PURCHASE" => ("Belanja bahan", "OPERATING"),
        "EXPENSE" => ("Biaya operasional", "OPERATING"),
        "ONBOARDING" => ("Modal awal pemilik", "FINANCING"),
        "CAPITAL_TRANSFER" => ("Modal / Prive", "FINANCING"),
        _ => ("Lainnya", "OPERATING"),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CashFlowRow {
    pub source_type: String,
    pub source_label: String,
    pub category: String,
    pub inflow: i64,
    pub outflow: i64,
    pub net_flow: i64,
    pub journal_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CashAccountBalance {
    pub account_code: String,
    pub account_name: String,
    pub opening: i64,
    pub inflow: i64,
    pub outflow: i64,
    pub closing: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CashFlowReport {
    pub start_date: String,
    pub end_date: String,
    pub opening_cash: i64,
    pub closing_cash: i64,
    pub accounts: Vec<CashAccountBalance>,
    pub rows: Vec<CashFlowRow>,
    pub total_inflow: i64,
    pub total_outflow: i64,
    pub net_flow: i64,
}

pub fn cash_flow(
    conn: &Connection,
    start_date: &str,
    end_date: &str,
) -> Result<CashFlowReport, CoreError> {
    validate_range(start_date, end_date)?;
    // Cash accounts are debit-normal: cash in is a debit, cash out is a
    // credit. Opening is the balance before the range; closing reconciles
    // as opening + inflow - outflow.
    let mut accounts: Vec<CashAccountBalance> = Vec::new();
    for (code, name) in [("1101", "Kas Tunai (Cash Drawer)"), ("1102", "Rekening Bank & QRIS")] {
        let opening: i64 = conn.query_row(
            "SELECT COALESCE(SUM(jl.debit_amount - jl.credit_amount), 0)
             FROM journal_lines jl
             JOIN journal_headers jh ON jh.id = jl.journal_id
             WHERE jl.account_code = ?1 AND date(jh.entry_date) < ?2",
            rusqlite::params![code, start_date],
            |row| row.get(0),
        )?;
        let (inflow, outflow): (i64, i64) = conn.query_row(
            "SELECT COALESCE(SUM(jl.debit_amount), 0), COALESCE(SUM(jl.credit_amount), 0)
             FROM journal_lines jl
             JOIN journal_headers jh ON jh.id = jl.journal_id
             WHERE jl.account_code = ?1 AND date(jh.entry_date) BETWEEN ?2 AND ?3",
            rusqlite::params![code, start_date, end_date],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        accounts.push(CashAccountBalance {
            account_code: code.to_string(),
            account_name: name.to_string(),
            opening,
            inflow,
            outflow,
            closing: opening.saturating_add(inflow).saturating_sub(outflow),
        });
    }
    let mut stmt = conn.prepare(
        "SELECT jh.source_type,
                COALESCE(SUM(jl.debit_amount), 0),
                COALESCE(SUM(jl.credit_amount), 0),
                COUNT(DISTINCT jh.id)
         FROM journal_lines jl
         JOIN journal_headers jh ON jh.id = jl.journal_id
         WHERE jl.account_code IN ('1101', '1102')
           AND date(jh.entry_date) BETWEEN ?1 AND ?2
         GROUP BY jh.source_type
         ORDER BY jh.source_type",
    )?;
    let grouped = stmt.query_map(rusqlite::params![start_date, end_date], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
        ))
    })?;
    let mut rows: Vec<CashFlowRow> = Vec::new();
    for item in grouped {
        let (source_type, inflow, outflow, journal_count) = item?;
        let (source_label, category) = cash_flow_source(&source_type);
        rows.push(CashFlowRow {
            source_type,
            source_label: source_label.to_string(),
            category: category.to_string(),
            inflow,
            outflow,
            net_flow: inflow.saturating_sub(outflow),
            journal_count,
        });
    }
    let opening_cash: i64 = accounts.iter().map(|a| a.opening).sum();
    let closing_cash: i64 = accounts.iter().map(|a| a.closing).sum();
    let total_inflow: i64 = rows.iter().map(|r| r.inflow).sum();
    let total_outflow: i64 = rows.iter().map(|r| r.outflow).sum();
    Ok(CashFlowReport {
        start_date: start_date.to_string(),
        end_date: end_date.to_string(),
        opening_cash,
        closing_cash,
        accounts,
        rows,
        total_inflow,
        total_outflow,
        net_flow: total_inflow.saturating_sub(total_outflow),
    })
}

// ---------------------------------------------------------------------------
// Balance Sheet (FR-FIN-03)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceSheetRow {
    pub account_code: String,
    pub account_name: String,
    pub balance: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceSheetReport {
    pub as_of_date: String,
    pub assets: Vec<BalanceSheetRow>,
    pub total_assets: i64,
    pub liabilities: Vec<BalanceSheetRow>,
    pub total_liabilities: i64,
    pub equity_accounts: Vec<BalanceSheetRow>,
    pub retained_earnings: i64,
    pub current_period_profit: i64,
    pub total_equity: i64,
    pub total_liabilities_and_equity: i64,
    pub balanced: bool,
    pub discrepancy: i64,
}

pub fn balance_sheet(
    conn: &Connection,
    as_of_date: &str,
) -> Result<BalanceSheetReport, CoreError> {
    validate_as_of(as_of_date)?;
    // Per-account balance as of the date: debit minus credit on every
    // journal line whose header falls on or before the date. The
    // correlated subquery keeps accounts with no journals in the list
    // (balance 0) instead of dropping them.
    let mut stmt = conn.prepare(
        "SELECT a.code, a.name, a.account_type,
                COALESCE((SELECT SUM(jl.debit_amount - jl.credit_amount)
                          FROM journal_lines jl
                          JOIN journal_headers jh ON jh.id = jl.journal_id
                          WHERE jl.account_code = a.code
                            AND date(jh.entry_date) <= ?1), 0)
         FROM accounts a
         ORDER BY a.code",
    )?;
    let rows = stmt.query_map(rusqlite::params![as_of_date], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
        ))
    })?;
    let mut assets: Vec<BalanceSheetRow> = Vec::new();
    let mut liabilities: Vec<BalanceSheetRow> = Vec::new();
    let mut equity_accounts: Vec<BalanceSheetRow> = Vec::new();
    // Cumulative net income (credit minus debit over REVENUE, COGS,
    // EXPENSE) closes into equity — DATABASE.md §3.3.
    let mut net_income: i64 = 0;
    for item in rows {
        let (code, name, account_type, debit_minus_credit) = item?;
        match account_type.as_str() {
            "ASSET" => assets.push(BalanceSheetRow {
                account_code: code,
                account_name: name,
                balance: debit_minus_credit,
            }),
            "LIABILITY" => liabilities.push(BalanceSheetRow {
                account_code: code,
                account_name: name,
                balance: debit_minus_credit.saturating_neg(),
            }),
            "EQUITY" => equity_accounts.push(BalanceSheetRow {
                account_code: code,
                account_name: name,
                balance: debit_minus_credit.saturating_neg(),
            }),
            "REVENUE" | "COGS" | "EXPENSE" => {
                net_income = net_income.saturating_add(debit_minus_credit.saturating_neg());
            }
            _ => {}
        }
    }
    let total_assets: i64 = assets.iter().map(|r| r.balance).sum();
    let total_liabilities: i64 = liabilities.iter().map(|r| r.balance).sum();
    let equity_capital: i64 = equity_accounts.iter().map(|r| r.balance).sum();
    // Current period is the calendar month of the as-of date; retained
    // earnings are the cumulative net income before that month.
    let month_start = format!("{}01", &as_of_date[..8]);
    let current_period_profit = profit_loss(conn, &month_start, as_of_date)?.net_profit;
    let retained_earnings = net_income.saturating_sub(current_period_profit);
    let total_equity = equity_capital
        .saturating_add(retained_earnings)
        .saturating_add(current_period_profit);
    let total_liabilities_and_equity = total_liabilities.saturating_add(total_equity);
    let discrepancy = total_assets.saturating_sub(total_liabilities_and_equity);
    Ok(BalanceSheetReport {
        as_of_date: as_of_date.to_string(),
        assets,
        total_assets,
        liabilities,
        total_liabilities,
        equity_accounts,
        retained_earnings,
        current_period_profit,
        total_equity,
        total_liabilities_and_equity,
        // A nonzero discrepancy is a bug signal, not something to hide:
        // it is reported in the result instead of being forced to match.
        balanced: discrepancy == 0,
        discrepancy,
    })
}

// ---------------------------------------------------------------------------
// CSV export (FR-FIN-04, P1) — real RFC 4180 CSV, Rupiah as plain integers.
// PDF is NOT faked: the frontend offers a printable report view the user
// saves as PDF through the system print dialog (see ReportsPage.tsx).
// ---------------------------------------------------------------------------

fn csv_escape(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r')
    {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

fn csv_row(fields: &[String]) -> String {
    fields
        .iter()
        .map(|f| csv_escape(f))
        .collect::<Vec<_>>()
        .join(",")
}

fn profit_loss_csv(report: &ProfitLossReport) -> String {
    let mut lines = vec![csv_row(&[
        "Bagian".to_string(),
        "Akun".to_string(),
        "Jumlah (Rp)".to_string(),
    ])];
    lines.push(csv_row(&[
        "Penjualan Kotor".to_string(),
        "4101".to_string(),
        report.gross_sales.to_string(),
    ]));
    lines.push(csv_row(&[
        "Diskon Penjualan".to_string(),
        "4102".to_string(),
        report.discounts.saturating_neg().to_string(),
    ]));
    lines.push(csv_row(&[
        "Pendapatan Bersih".to_string(),
        "".to_string(),
        report.net_revenue.to_string(),
    ]));
    lines.push(csv_row(&[
        "HPP Terjual".to_string(),
        "5101".to_string(),
        report.cogs.saturating_neg().to_string(),
    ]));
    lines.push(csv_row(&[
        "Laba Kotor".to_string(),
        "".to_string(),
        report.gross_profit.to_string(),
    ]));
    for line in &report.overhead {
        lines.push(csv_row(&[
            "Biaya Operasional".to_string(),
            format!("{} {}", line.account_code, line.account_name),
            line.amount.saturating_neg().to_string(),
        ]));
    }
    lines.push(csv_row(&[
        "Total Biaya Operasional".to_string(),
        "".to_string(),
        report.total_overhead.saturating_neg().to_string(),
    ]));
    lines.push(csv_row(&[
        "Laba Bersih".to_string(),
        "".to_string(),
        report.net_profit.to_string(),
    ]));
    lines.push(String::new());
    lines.push(csv_row(&[
        "Periode".to_string(),
        format!("{} s.d. {}", report.start_date, report.end_date),
        "".to_string(),
    ]));
    lines.join("\r\n") + "\r\n"
}

fn cash_flow_csv(report: &CashFlowReport) -> String {
    let mut lines = vec![csv_row(&[
        "Kategori".to_string(),
        "Sumber".to_string(),
        "Masuk (Rp)".to_string(),
        "Keluar (Rp)".to_string(),
        "Bersih (Rp)".to_string(),
    ])];
    lines.push(csv_row(&[
        "".to_string(),
        "Saldo Awal".to_string(),
        report.opening_cash.to_string(),
        "0".to_string(),
        report.opening_cash.to_string(),
    ]));
    for row in &report.rows {
        lines.push(csv_row(&[
            row.category.clone(),
            row.source_label.clone(),
            row.inflow.to_string(),
            row.outflow.to_string(),
            row.net_flow.to_string(),
        ]));
    }
    lines.push(csv_row(&[
        "".to_string(),
        "Total".to_string(),
        report.total_inflow.to_string(),
        report.total_outflow.to_string(),
        report.net_flow.to_string(),
    ]));
    lines.push(csv_row(&[
        "".to_string(),
        "Saldo Akhir".to_string(),
        report.closing_cash.to_string(),
        "0".to_string(),
        report.closing_cash.to_string(),
    ]));
    lines.push(String::new());
    lines.push(csv_row(&[
        "Periode".to_string(),
        format!("{} s.d. {}", report.start_date, report.end_date),
        "".to_string(),
        "".to_string(),
        "".to_string(),
    ]));
    lines.join("\r\n") + "\r\n"
}

fn balance_sheet_csv(report: &BalanceSheetReport) -> String {
    let mut lines = vec![csv_row(&[
        "Bagian".to_string(),
        "Akun".to_string(),
        "Saldo (Rp)".to_string(),
    ])];
    for row in &report.assets {
        lines.push(csv_row(&[
            "Aset".to_string(),
            format!("{} {}", row.account_code, row.account_name),
            row.balance.to_string(),
        ]));
    }
    lines.push(csv_row(&[
        "Aset".to_string(),
        "Total Aset".to_string(),
        report.total_assets.to_string(),
    ]));
    for row in &report.liabilities {
        lines.push(csv_row(&[
            "Kewajiban".to_string(),
            format!("{} {}", row.account_code, row.account_name),
            row.balance.to_string(),
        ]));
    }
    lines.push(csv_row(&[
        "Kewajiban".to_string(),
        "Total Kewajiban".to_string(),
        report.total_liabilities.to_string(),
    ]));
    for row in &report.equity_accounts {
        lines.push(csv_row(&[
            "Ekuitas".to_string(),
            format!("{} {}", row.account_code, row.account_name),
            row.balance.to_string(),
        ]));
    }
    lines.push(csv_row(&[
        "Ekuitas".to_string(),
        "Laba Ditahan".to_string(),
        report.retained_earnings.to_string(),
    ]));
    lines.push(csv_row(&[
        "Ekuitas".to_string(),
        "Laba Periode Berjalan".to_string(),
        report.current_period_profit.to_string(),
    ]));
    lines.push(csv_row(&[
        "Ekuitas".to_string(),
        "Total Ekuitas".to_string(),
        report.total_equity.to_string(),
    ]));
    lines.push(csv_row(&[
        "Total".to_string(),
        "Total Kewajiban dan Ekuitas".to_string(),
        report.total_liabilities_and_equity.to_string(),
    ]));
    lines.push(csv_row(&[
        "Pemeriksaan".to_string(),
        if report.balanced {
            "Seimbang".to_string()
        } else {
            "Tidak Seimbang".to_string()
        },
        report.discrepancy.to_string(),
    ]));
    lines.push(String::new());
    lines.push(csv_row(&[
        "Per Tanggal".to_string(),
        report.as_of_date.clone(),
        "".to_string(),
    ]));
    lines.join("\r\n") + "\r\n"
}

pub fn export_csv(
    conn: &Connection,
    report_kind: &str,
    start_date: &str,
    end_date: &str,
    as_of_date: &str,
) -> Result<String, CoreError> {
    match report_kind {
        "profit_loss" => Ok(profit_loss_csv(&profit_loss(conn, start_date, end_date)?)),
        "cash_flow" => Ok(cash_flow_csv(&cash_flow(conn, start_date, end_date)?)),
        "balance_sheet" => Ok(balance_sheet_csv(&balance_sheet(conn, as_of_date)?)),
        _ => Err(invalid(
            "Jenis laporan harus profit_loss, cash_flow, atau balance_sheet.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{
        upsert_material, upsert_product_recipe, ProductRecipeInput, RawMaterialInput,
        RecipeIngredientInput,
    };
    use crate::ledger::{post_journal, JournalLine, JournalSource};
    use crate::migrate::{open_database, run_migrations};
    use crate::purchases::{create_expense, create_purchase_receipt, OperationalExpenseInput, PurchaseItemInput, PurchaseReceiptInput};
    use crate::sales::{commit_sale, SaleCheckoutInput, SaleItemInput};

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

    fn today(conn: &Connection) -> String {
        conn.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))
            .expect("today")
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

    // Same verified example as M2/M3/M4: Roti Bakar Cokelat, Rp 15.000
    // selling price, True HPP Rp 10.800, margin 28%.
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

    fn stock_roti_bakar(conn: &mut Connection, roti_id: &str, mentega_id: &str, cokelat_id: &str, date: &str) {
        for (material_id, qty, total) in [
            (roti_id, 10.0, 150_000),
            (mentega_id, 1.0, 120_000),
            (cokelat_id, 1.0, 200_000),
        ] {
            create_purchase_receipt(
                conn,
                &PurchaseReceiptInput {
                    supplier_name: "Toko Bahan Jaya".to_string(),
                    purchase_date: date.to_string(),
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

    /// One full day of activity, all dated `date` except the sale, which
    /// always lands on the shop's local today: modal awal Rp 1.500.000,
    /// stok bahan Rp 470.000 tunai, biaya gas Rp 22.000, penjualan 2 pcs
    /// Roti Bakar Cokelat tunai Rp 30.000.
    fn seed_day(conn: &mut Connection, date: &str) -> String {
        let (roti, mentega, cokelat, product) = seed_roti_bakar(conn);
        post_journal(
            conn,
            JournalSource::Onboarding,
            "onb-1",
            date,
            "Modal awal pemilik",
            "user-1",
            &[
                JournalLine::debit("1101", 1_500_000),
                JournalLine::credit("3101", 1_500_000),
            ],
        )
        .expect("onboarding journal");
        stock_roti_bakar(conn, &roti, &mentega, &cokelat, date);
        create_expense(
            conn,
            &OperationalExpenseInput {
                title: "Isi Ulang Gas LPG 3kg".to_string(),
                expense_account_code: "5201".to_string(),
                payment_account_code: "1101".to_string(),
                amount: 22_000,
                expense_date: date.to_string(),
                notes: None,
            },
            "user-1",
        )
        .expect("expense");
        let sale = commit_sale(
            conn,
            &SaleCheckoutInput {
                client_request_id: uuid::Uuid::new_v4().to_string(),
                items: vec![SaleItemInput {
                    product_id: product.clone(),
                    qty: 2,
                    unit_price: 15_000,
                }],
                discount_amount: 0,
                payment_method: "CASH".to_string(),
                amount_tendered: 30_000,
                auto_print_receipt: false,
            },
            "user-1",
        )
        .expect("sale");
        assert_eq!(sale.grand_total_amount, 30_000);
        date.to_string()
    }

    #[test]
    fn profit_loss_empty_db_is_all_zero() {
        let conn = test_db();
        let report = profit_loss(&conn, "2026-12-01", "2026-12-11").expect("p&l");
        assert_eq!(report.gross_sales, 0);
        assert_eq!(report.discounts, 0);
        assert_eq!(report.net_revenue, 0);
        assert_eq!(report.cogs, 0);
        assert_eq!(report.gross_profit, 0);
        assert_eq!(report.gross_margin_pct, 0);
        assert!(report.overhead.is_empty());
        assert_eq!(report.total_overhead, 0);
        assert_eq!(report.net_profit, 0);
        assert_eq!(report.net_margin_pct, 0);
        assert_eq!(report.journal_count, 0);
    }

    #[test]
    fn profit_loss_known_day() {
        let conn = test_db();
        let date = today(&conn);
        let mut conn = conn;
        seed_day(&mut conn, &date);
        let report = profit_loss(&conn, &date, &date).expect("p&l");
        assert_eq!(report.gross_sales, 30_000);
        assert_eq!(report.discounts, 0);
        assert_eq!(report.net_revenue, 30_000);
        assert_eq!(report.cogs, 21_600);
        assert_eq!(report.gross_profit, 8_400);
        assert_eq!(report.gross_margin_pct, 28);
        assert_eq!(report.overhead.len(), 1);
        assert_eq!(report.overhead[0].account_code, "5201");
        assert_eq!(report.overhead[0].amount, 22_000);
        assert_eq!(report.total_overhead, 22_000);
        // 8.400 - 22.000 = -13.600; margin -13.600 * 100 / 30.000 = -45.
        assert_eq!(report.net_profit, -13_600);
        assert_eq!(report.net_margin_pct, -45);
        assert_eq!(report.journal_count, 6);
    }

    #[test]
    fn date_range_excludes_other_days() {
        let mut conn = test_db();
        let date = today(&conn);
        seed_day(&mut conn, &date);
        // An old expense outside the range must not appear.
        create_expense(
            &mut conn,
            &OperationalExpenseInput {
                title: "Biaya lama".to_string(),
                expense_account_code: "5202".to_string(),
                payment_account_code: "1101".to_string(),
                amount: 50_000,
                expense_date: "2026-01-05".to_string(),
                notes: None,
            },
            "user-1",
        )
        .expect("old expense");
        let report = profit_loss(&conn, &date, &date).expect("p&l");
        assert_eq!(report.total_overhead, 22_000);
        assert_eq!(report.net_profit, -13_600);
        // The full range includes it.
        let wide = profit_loss(&conn, "2026-01-01", &date).expect("p&l wide");
        assert_eq!(wide.total_overhead, 72_000);
        assert_eq!(wide.net_profit, -63_600);
    }

    #[test]
    fn invalid_dates_are_rejected() {
        let conn = test_db();
        assert!(matches!(
            profit_loss(&conn, "2026-13-01", "2026-12-11"),
            Err(CoreError::InvalidInput(_))
        ));
        assert!(matches!(
            profit_loss(&conn, "2026/12/01", "2026-12-11"),
            Err(CoreError::InvalidInput(_))
        ));
        assert!(matches!(
            profit_loss(&conn, "2026-12-11", "2026-12-01"),
            Err(CoreError::InvalidInput(_))
        ));
        assert!(matches!(
            profit_loss(&conn, "2026-02-30", "2026-12-11"),
            Err(CoreError::InvalidInput(_))
        ));
        assert!(matches!(
            balance_sheet(&conn, "2026-02-29"),
            Err(CoreError::InvalidInput(_))
        ));
        // 2024 is a leap year, so 2024-02-29 is valid.
        assert!(is_valid_date("2024-02-29"));
        assert!(!is_valid_date("2023-02-29"));
        assert!(matches!(
            export_csv(&conn, "unknown_kind", "2026-12-01", "2026-12-11", "2026-12-11"),
            Err(CoreError::InvalidInput(_))
        ));
    }

    #[test]
    fn cash_flow_reconciles_opening_to_closing() {
        let mut conn = test_db();
        let date = today(&conn);
        seed_day(&mut conn, &date);
        let report = cash_flow(&conn, &date, &date).expect("cash flow");
        assert_eq!(report.opening_cash, 0);
        assert_eq!(report.total_inflow, 1_530_000);
        assert_eq!(report.total_outflow, 492_000);
        assert_eq!(report.net_flow, 1_038_000);
        assert_eq!(report.closing_cash, 1_038_000);
        // Per-source rows: onboarding in, sale in, purchase out, expense out.
        let by_source = |t: &str| {
            report
                .rows
                .iter()
                .find(|r| r.source_type == t)
                .unwrap_or_else(|| panic!("missing source {t}"))
        };
        assert_eq!(by_source("ONBOARDING").inflow, 1_500_000);
        assert_eq!(by_source("ONBOARDING").category, "FINANCING");
        assert_eq!(by_source("SALE").inflow, 30_000);
        assert_eq!(by_source("SALE").category, "OPERATING");
        assert_eq!(by_source("PURCHASE").outflow, 470_000);
        assert_eq!(by_source("EXPENSE").outflow, 22_000);
        // Cash account 1101 carries everything; 1102 stays zero.
        assert_eq!(report.accounts.len(), 2);
        assert_eq!(report.accounts[0].account_code, "1101");
        assert_eq!(report.accounts[0].closing, 1_038_000);
        assert_eq!(report.accounts[1].closing, 0);
    }

    #[test]
    fn cash_flow_opening_uses_prior_days() {
        let mut conn = test_db();
        let date = today(&conn);
        seed_day(&mut conn, &date);
        // A second day with no activity: opening equals yesterday's close.
        let next = "2999-01-02";
        let report = cash_flow(&conn, next, next).expect("cash flow");
        assert_eq!(report.opening_cash, 1_038_000);
        assert_eq!(report.closing_cash, 1_038_000);
        assert!(report.rows.is_empty());
    }

    #[test]
    fn balance_sheet_balances_on_known_day() {
        let mut conn = test_db();
        let date = today(&conn);
        seed_day(&mut conn, &date);
        let report = balance_sheet(&conn, &date).expect("neraca");
        // Assets: kas 1.038.000, bank 0, persediaan 470.000 - 21.600.
        let asset = |code: &str| {
            report
                .assets
                .iter()
                .find(|r| r.account_code == code)
                .unwrap_or_else(|| panic!("missing asset {code}"))
                .balance
        };
        assert_eq!(asset("1101"), 1_038_000);
        assert_eq!(asset("1102"), 0);
        assert_eq!(asset("1201"), 448_400);
        assert_eq!(report.total_assets, 1_486_400);
        assert!(report.liabilities.is_empty());
        assert_eq!(report.total_liabilities, 0);
        // Equity: modal 1.500.000; net income -13.600 lands in retained +
        // current period. The sale day is in the current month, so the
        // whole -13.600 is current-period profit and retained is 0.
        assert_eq!(report.equity_accounts.len(), 2);
        assert_eq!(report.current_period_profit, -13_600);
        assert_eq!(report.retained_earnings, 0);
        assert_eq!(report.total_equity, 1_486_400);
        assert_eq!(report.total_liabilities_and_equity, 1_486_400);
        assert!(report.balanced);
        assert_eq!(report.discrepancy, 0);
    }

    #[test]
    fn balance_sheet_as_of_cutoff_excludes_later_journals() {
        let mut conn = test_db();
        let date = today(&conn);
        seed_day(&mut conn, &date);
        // An old expense dated 2026-01-05, paid from an empty drawer.
        create_expense(
            &mut conn,
            &OperationalExpenseInput {
                title: "Biaya lama".to_string(),
                expense_account_code: "5202".to_string(),
                payment_account_code: "1101".to_string(),
                amount: 50_000,
                expense_date: "2026-01-05".to_string(),
                notes: None,
            },
            "user-1",
        )
        .expect("old expense");
        // As of the old expense date only: cash -50.000, no capital yet,
        // net income -50.000.
        let report = balance_sheet(&conn, "2026-01-05").expect("neraca");
        assert_eq!(report.total_assets, -50_000);
        assert_eq!(report.total_equity, -50_000);
        assert!(report.balanced);
        // As of a date before any activity: everything zero, balanced.
        let empty = balance_sheet(&conn, "2025-01-01").expect("neraca");
        assert_eq!(empty.total_assets, 0);
        assert_eq!(empty.total_equity, 0);
        assert!(empty.balanced);
    }

    #[test]
    fn balance_sheet_reports_a_forced_mismatch_honestly() {
        let mut conn = test_db();
        let date = today(&conn);
        seed_day(&mut conn, &date);
        // Bypass validation with raw SQL: an unbalanced journal that the
        // engine could never post. The report must surface it, not hide it.
        let header = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO journal_headers (id, entry_date, source_type, source_id, description, created_by) VALUES (?1, ?2, 'EXPENSE', 'x', 'rusak', 'user-1')",
            rusqlite::params![header, date],
        )
        .expect("bad header");
        conn.execute(
            "INSERT INTO journal_lines (id, journal_id, account_code, debit_amount, credit_amount) VALUES (?1, ?2, '5201', 1000, 0)",
            rusqlite::params![uuid::Uuid::new_v4().to_string(), header],
        )
        .expect("bad line");
        let report = balance_sheet(&conn, &date).expect("neraca");
        assert!(!report.balanced);
        // The extra 1.000 debit on 5201 reduces equity by 1.000, so
        // assets exceed liabilities+equity by 1.000.
        assert_eq!(report.discrepancy, 1_000);
    }

    #[test]
    fn csv_export_matches_known_output_and_quotes_fields() {
        let conn = test_db();
        let csv = export_csv(&conn, "profit_loss", "2026-12-01", "2026-12-11", "2026-12-11")
            .expect("csv");
        assert_eq!(
            csv,
            "Bagian,Akun,Jumlah (Rp)\r\n\
             Penjualan Kotor,4101,0\r\n\
             Diskon Penjualan,4102,0\r\n\
             Pendapatan Bersih,,0\r\n\
             HPP Terjual,5101,0\r\n\
             Laba Kotor,,0\r\n\
             Total Biaya Operasional,,0\r\n\
             Laba Bersih,,0\r\n\r\n\
             Periode,2026-12-01 s.d. 2026-12-11,\r\n"
        );
        assert_eq!(
            csv_escape("Biaya \"Gas\", LPG"),
            "\"Biaya \"\"Gas\"\", LPG\""
        );
        assert_eq!(csv_escape("sederhana"), "sederhana");
        assert_eq!(csv_escape("baris\nbaru"), "\"baris\nbaru\"");
        let flow = export_csv(&conn, "cash_flow", "2026-12-01", "2026-12-11", "2026-12-11")
            .expect("csv flow");
        assert!(flow.starts_with("Kategori,Sumber,Masuk (Rp),Keluar (Rp),Bersih (Rp)\r\n"));
        assert!(flow.contains(",Saldo Awal,0,0,0\r\n"));
        let sheet = export_csv(&conn, "balance_sheet", "2026-12-01", "2026-12-11", "2026-12-11")
            .expect("csv sheet");
        assert!(sheet.contains("Pemeriksaan,Seimbang,0\r\n"));
    }

    #[test]
    fn csv_export_known_day_matches_figures() {
        let mut conn = test_db();
        let date = today(&conn);
        seed_day(&mut conn, &date);
        let csv = export_csv(&conn, "profit_loss", &date, &date, &date).expect("csv");
        assert!(csv.contains("Penjualan Kotor,4101,30000\r\n"));
        assert!(csv.contains("HPP Terjual,5101,-21600\r\n"));
        assert!(csv.contains("Laba Kotor,,8400\r\n"));
        assert!(csv.contains("Biaya Operasional,5201 Biaya Gas LPG & Bahan Bakar,-22000\r\n"));
        assert!(csv.contains("Laba Bersih,,-13600\r\n"));
    }
}
