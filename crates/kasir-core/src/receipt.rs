// Thermal receipt: plain-text layout + ESC/POS byte encoder —
// PRD FR-PRT-01..02, DESIGN.md §4.2 (58mm = 32 chars, 80mm = 48 chars).
//
// Pure and unit-testable: formatting never touches hardware. The only
// hardware touchpoint is deliver_receipt_bytes, which has no transport
// in this build (no Bluetooth adapter, no JNI/Kotlin plugin on this
// machine) and honestly reports PrinterUnavailable instead of faking a
// successful print. The digital share fallback is the formatted text
// itself (FR-PRT-02), returned by receipt_text_for_sale.
//
// ESC/POS bytes emitted: ESC @ init, ESC a n alignment, ESC E n bold,
// GS V 0 full cut. Text is UTF-8; a real printer must be set to a
// UTF-8-capable code page, otherwise non-ASCII bytes print as garbage —
// Indonesian copy here is ASCII except for store names/addresses the
// user enters, so that caveat is documented, not hidden.

use crate::sales::{get_sale, payment_label};
use crate::CoreError;
use rusqlite::Connection;

#[derive(Debug, Clone)]
pub struct ReceiptItemLine {
    pub name: String,
    pub qty: i64,
    pub unit_price: i64,
    pub line_total: i64,
}

#[derive(Debug, Clone)]
pub struct ReceiptData {
    pub store_name: String,
    pub store_address: String,
    pub store_phone: String,
    pub receipt_footer: String,
    pub paper_width_mm: i64,
    pub receipt_number: String,
    pub sale_date: String,
    pub created_at: String,
    pub cashier_name: String,
    pub items: Vec<ReceiptItemLine>,
    pub subtotal: i64,
    pub discount: i64,
    pub grand_total: i64,
    pub payment_method_label: String,
    pub amount_tendered: i64,
    pub change: i64,
    pub status: String,
    pub void_reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
}

#[derive(Debug, Clone)]
pub struct ReceiptLine {
    pub align: Align,
    pub bold: bool,
    pub text: String,
}

pub fn receipt_width_chars(paper_width_mm: i64) -> usize {
    match paper_width_mm {
        80 => 48,
        _ => 32,
    }
}

// Thousands separators, Indonesian style: 30000 -> "30.000".
pub fn format_amount(amount: i64) -> String {
    let negative = amount < 0;
    let digits = amount.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(c);
    }
    if negative {
        format!("-{grouped}")
    } else {
        grouped
    }
}

fn wrap_words(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
            continue;
        }
        if current.len() + 1 + word.len() <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn center(text: &str, width: usize) -> String {
    if text.len() >= width {
        return text.to_string();
    }
    let pad = (width - text.len()) / 2;
    format!("{}{}", " ".repeat(pad), text)
}

fn right_pair(label: &str, amount: i64, width: usize) -> String {
    let right = format_amount(amount);
    let gap = width.saturating_sub(label.len() + right.len());
    format!("{label}{}{right}", " ".repeat(gap.max(1)))
}

const ID_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
];

fn format_id_date(date: &str) -> String {
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() != 3 {
        return date.to_string();
    }
    let day: u32 = parts[2].parse().unwrap_or(0);
    let month: usize = parts[1].parse().unwrap_or(0);
    let year: u32 = parts[0].parse().unwrap_or(0);
    if day == 0 || !(1..=12).contains(&month) || year == 0 {
        return date.to_string();
    }
    format!("{day} {} {year}", ID_MONTHS[month - 1])
}

fn format_time(created_at: &str) -> Option<String> {
    // ISO timestamp "2026-12-11T10:15:23.123Z" -> "10:15".
    if created_at.len() >= 16 && created_at.as_bytes()[10] == b'T' {
        Some(created_at[11..16].to_string())
    } else {
        None
    }
}

pub fn format_receipt_lines(data: &ReceiptData) -> Vec<ReceiptLine> {
    let width = receipt_width_chars(data.paper_width_mm);
    let separator = "-".repeat(width);
    let mut lines: Vec<ReceiptLine> = Vec::new();
    let centered = |text: &str, bold: bool, lines: &mut Vec<ReceiptLine>| {
        for wrapped in wrap_words(text, width) {
            lines.push(ReceiptLine { align: Align::Center, bold, text: center(&wrapped, width) });
        }
    };
    let left = |text: String, bold: bool, lines: &mut Vec<ReceiptLine>| {
        lines.push(ReceiptLine { align: Align::Left, bold, text });
    };

    centered(&data.store_name, true, &mut lines);
    if !data.store_address.trim().is_empty() {
        centered(&data.store_address, false, &mut lines);
    }
    if !data.store_phone.trim().is_empty() {
        centered(&data.store_phone, false, &mut lines);
    }
    left(separator.clone(), false, &mut lines);
    left(data.receipt_number.clone(), false, &mut lines);
    let date_line = match format_time(&data.created_at) {
        Some(time) => format!("{} {}", format_id_date(&data.sale_date), time),
        None => format_id_date(&data.sale_date),
    };
    left(date_line, false, &mut lines);
    left(format!("Kasir: {}", data.cashier_name), false, &mut lines);
    if data.status == "VOIDED" {
        left(separator.clone(), false, &mut lines);
        centered("DIBATALKAN", true, &mut lines);
        if let Some(reason) = &data.void_reason {
            centered(&format!("Alasan: {reason}"), false, &mut lines);
        }
    }
    left(separator.clone(), false, &mut lines);
    for item in &data.items {
        for wrapped in wrap_words(&item.name, width) {
            left(wrapped, false, &mut lines);
        }
        let left_part = format!("  {} x {}", item.qty, format_amount(item.unit_price));
        let right = format_amount(item.line_total);
        if left_part.len() + 1 + right.len() <= width {
            let gap = width - left_part.len() - right.len();
            left(format!("{left_part}{}{right}", " ".repeat(gap)), false, &mut lines);
        } else {
            left(left_part, false, &mut lines);
            left(format!("{}{right}", " ".repeat(width - right.len())), false, &mut lines);
        }
    }
    left(separator.clone(), false, &mut lines);
    left(right_pair("Subtotal", data.subtotal, width), false, &mut lines);
    if data.discount > 0 {
        left(right_pair("Diskon", -data.discount, width), false, &mut lines);
    }
    left(right_pair("Total", data.grand_total, width), true, &mut lines);
    left(
        right_pair(&data.payment_method_label, data.amount_tendered, width),
        false,
        &mut lines,
    );
    if data.payment_method_label == "Tunai" {
        left(right_pair("Kembali", data.change, width), false, &mut lines);
    }
    left(separator.clone(), false, &mut lines);
    centered(&data.receipt_footer, false, &mut lines);
    lines
}

pub fn format_receipt_text(data: &ReceiptData) -> String {
    format_receipt_lines(data)
        .iter()
        .map(|line| line.text.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

// ESC/POS byte encoder. Alignment and bold commands are emitted only when
// the state changes, so the output is deterministic for a given receipt.
pub fn encode_escpos(lines: &[ReceiptLine]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&[0x1B, 0x40]); // ESC @ — initialize printer
    let mut align = Align::Left;
    let mut bold = false;
    for line in lines {
        if line.align != align {
            align = line.align;
            out.extend_from_slice(&[0x1B, 0x61, if align == Align::Center { 0x01 } else { 0x00 }]);
        }
        if line.bold != bold {
            bold = line.bold;
            out.extend_from_slice(&[0x1B, 0x45, if bold { 0x01 } else { 0x00 }]);
        }
        out.extend_from_slice(line.text.as_bytes());
        out.push(b'\n');
    }
    if bold {
        out.extend_from_slice(&[0x1B, 0x45, 0x00]);
    }
    out.extend_from_slice(b"\n\n\n");
    out.extend_from_slice(&[0x1D, 0x56, 0x00]); // GS V 0 — full cut
    out
}

pub fn build_receipt_data(conn: &Connection, sale_id: &str) -> Result<ReceiptData, CoreError> {
    let sale = get_sale(conn, sale_id)?;
    let (store_name, store_address, store_phone, receipt_footer, paper_width_mm): (
        String,
        String,
        String,
        String,
        i64,
    ) = conn.query_row(
        "SELECT store_name, store_address, store_phone, receipt_footer, paper_width_mm \
         FROM store_settings WHERE id = 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
    )?;
    Ok(ReceiptData {
        store_name,
        store_address,
        store_phone,
        receipt_footer,
        paper_width_mm,
        receipt_number: sale.receipt_number,
        sale_date: sale.sale_date,
        created_at: sale.created_at,
        cashier_name: sale.cashier_name,
        items: sale
            .items
            .iter()
            .map(|item| ReceiptItemLine {
                name: item.product_name.clone(),
                qty: item.qty,
                unit_price: item.unit_selling_price,
                line_total: item.line_revenue_total,
            })
            .collect(),
        subtotal: sale.subtotal_amount,
        discount: sale.discount_amount,
        grand_total: sale.grand_total_amount,
        payment_method_label: payment_label(&sale.payment_method).to_string(),
        amount_tendered: sale.amount_tendered,
        change: sale.change_amount,
        status: sale.status,
        void_reason: sale.void_reason,
    })
}

pub fn receipt_text_for_sale(conn: &Connection, sale_id: &str) -> Result<(ReceiptData, String), CoreError> {
    let data = build_receipt_data(conn, sale_id)?;
    let text = format_receipt_text(&data);
    Ok((data, text))
}

#[derive(Debug, Clone)]
pub struct PrinterConfig {
    pub mac_address: Option<String>,
    pub device_name: Option<String>,
}

pub fn read_printer_config(conn: &Connection) -> Result<PrinterConfig, CoreError> {
    let (mac_address, device_name): (Option<String>, Option<String>) = conn.query_row(
        "SELECT printer_mac_address, printer_device_name FROM store_settings WHERE id = 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(PrinterConfig {
        mac_address: mac_address.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()),
        device_name: device_name.map(|d| d.trim().to_string()).filter(|d| !d.is_empty()),
    })
}

// Attempt delivery through the configured printer transport. There is no
// transport in this build: no Bluetooth adapter on this machine and no
// native Android Bluetooth RFCOMM plugin (DESIGN.md §2 lists it as a
// custom JNI/Kotlin plugin). Both cases honestly report the printer as
// unavailable instead of pretending the bytes were printed.
pub fn deliver_receipt_bytes(_bytes: &[u8], config: &PrinterConfig) -> Result<(), CoreError> {
    match &config.mac_address {
        None => Err(CoreError::PrinterUnavailable(
            "Belum ada printer yang dipasangkan. Pasangkan printer di Pengaturan.".to_string(),
        )),
        Some(mac) => {
            let name = config.device_name.clone().unwrap_or_else(|| mac.clone());
            Err(CoreError::PrinterUnavailable(format!(
                "Printer {name} belum bisa dihubungi dari build ini — transport Bluetooth belum tersedia. Gunakan Bagikan Struk."
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{upsert_material, upsert_product_recipe, ProductRecipeInput, RawMaterialInput, RecipeIngredientInput};
    use crate::migrate::{open_database, run_migrations};
    use crate::sales::{commit_sale, SaleCheckoutInput, SaleItemInput};

    fn sample_data() -> ReceiptData {
        ReceiptData {
            store_name: "KasirHPP Store".to_string(),
            store_address: "Jl. Merdeka No. 1".to_string(),
            store_phone: "081234567890".to_string(),
            receipt_footer: "Terima kasih telah berbelanja".to_string(),
            paper_width_mm: 58,
            receipt_number: "TRX-20261211-001".to_string(),
            sale_date: "2026-12-11".to_string(),
            created_at: "2026-12-11T10:15:23.123Z".to_string(),
            cashier_name: "Budi".to_string(),
            items: vec![ReceiptItemLine {
                name: "Roti Bakar Cokelat".to_string(),
                qty: 2,
                unit_price: 15_000,
                line_total: 30_000,
            }],
            subtotal: 30_000,
            discount: 0,
            grand_total: 30_000,
            payment_method_label: "Tunai".to_string(),
            amount_tendered: 50_000,
            change: 20_000,
            status: "COMPLETED".to_string(),
            void_reason: None,
        }
    }

    #[test]
    fn receipt_text_58mm_matches_known_layout() {
        let text = format_receipt_text(&sample_data());
        let expected = [
            "         KasirHPP Store",
            "       Jl. Merdeka No. 1",
            "          081234567890",
            "--------------------------------",
            "TRX-20261211-001",
            "11 Des 2026 10:15",
            "Kasir: Budi",
            "--------------------------------",
            "Roti Bakar Cokelat",
            "  2 x 15.000              30.000",
            "--------------------------------",
            "Subtotal                  30.000",
            "Total                     30.000",
            "Tunai                     50.000",
            "Kembali                   20.000",
            "--------------------------------",
            " Terima kasih telah berbelanja",
        ]
        .join("\n");
        assert_eq!(text, expected);
    }

    #[test]
    fn receipt_text_80mm_uses_48_columns_and_shows_discount() {
        let mut data = sample_data();
        data.paper_width_mm = 80;
        data.discount = 5_000;
        data.grand_total = 25_000;
        data.amount_tendered = 25_000;
        data.payment_method_label = "QRIS".to_string();
        data.change = 0;
        let lines = format_receipt_lines(&data);
        for line in &lines {
            assert!(line.text.len() <= 48, "line too long: {}", line.text);
        }
        let text = format_receipt_text(&data);
        assert!(text.contains("Diskon                                    -5.000"));
        assert!(text.contains("QRIS                                      25.000"));
        assert!(!text.contains("Kembali"));
        assert!(text.lines().any(|l| l == "-".repeat(48)));
    }

    #[test]
    fn long_item_name_wraps_and_amounts_stay_right_aligned() {
        let mut data = sample_data();
        data.items[0].name = "Roti Bakar Cokelat Keju Susu Extra".to_string();
        let text = format_receipt_text(&data);
        for line in text.lines() {
            assert!(line.len() <= 32, "line too long: {line}");
        }
        assert!(text.contains("Roti Bakar Cokelat Keju Susu"));
        assert!(text.contains("Extra"));
        assert!(text.contains("  2 x 15.000              30.000"));
    }

    #[test]
    fn voided_receipt_marks_void_and_reason() {
        let mut data = sample_data();
        data.status = "VOIDED".to_string();
        data.void_reason = Some("Pelanggan membatalkan pesanan".to_string());
        let text = format_receipt_text(&data);
        assert!(text.contains("DIBATALKAN"));
        assert!(text.contains("Alasan: Pelanggan membatalkan"));
    }

    #[test]
    fn escpos_bytes_have_init_alignment_bold_and_cut() {
        let lines = format_receipt_lines(&sample_data());
        let bytes = encode_escpos(&lines);
        assert_eq!(&bytes[0..2], &[0x1B, 0x40]);
        assert_eq!(&bytes[bytes.len() - 3..], &[0x1D, 0x56, 0x00]);
        // Center alignment before the store name, bold on for it.
        let store_pos = bytes
            .windows("KasirHPP Store".len())
            .position(|w| w == b"KasirHPP Store")
            .expect("store name in bytes");
        assert!(bytes[..store_pos].contains(&0x01));
        assert!(bytes[..store_pos].windows(2).any(|w| w == [0x1B, 0x61]));
        assert!(bytes[..store_pos].windows(2).any(|w| w == [0x1B, 0x45]));
        // Total line is bold.
        let total_pos = bytes
            .windows(5)
            .position(|w| w == b"Total")
            .expect("Total in bytes");
        assert!(bytes[..total_pos].windows(2).any(|w| w == [0x1B, 0x45]));
    }

    #[test]
    fn format_amount_groups_thousands() {
        assert_eq!(format_amount(0), "0");
        assert_eq!(format_amount(500), "500");
        assert_eq!(format_amount(15_000), "15.000");
        assert_eq!(format_amount(1_250_000), "1.250.000");
        assert_eq!(format_amount(-5_000), "-5.000");
    }

    fn test_db() -> rusqlite::Connection {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("kasirhpp.db");
        std::mem::forget(dir);
        let mut conn = open_database(&path).expect("open database");
        assert_eq!(run_migrations(&mut conn).expect("run migrations"), 1);
        conn.execute(
            "INSERT INTO users (id, full_name, role, pin_hash, pin_salt) VALUES (?1, 'Budi', 'OWNER', 'hash', 'salt')",
            rusqlite::params!["user-1"],
        )
        .expect("insert test user");
        conn
    }

    #[test]
    fn receipt_data_built_from_stored_sale() {
        let mut conn = test_db();
        let roti = upsert_material(
            &mut conn,
            &RawMaterialInput {
                material_id: None,
                sku: "BR-001".to_string(),
                name: "Roti Tawar Kupas".to_string(),
                purchase_unit_label: "Pack".to_string(),
                base_unit_label: "lembar".to_string(),
                conversion_factor: 10.0,
                min_stock_base_qty: 0.0,
                current_unit_cost: 1500,
            },
        )
        .expect("seed roti");
        let product = upsert_product_recipe(
            &mut conn,
            &ProductRecipeInput {
                product_id: None,
                sku: "RB-001".to_string(),
                name: "Roti Bakar Cokelat".to_string(),
                category_id: "cat-food-01".to_string(),
                selling_price: 15_000,
                unit_production_cost: 1000,
                ingredients: vec![RecipeIngredientInput {
                    material_id: roti.id.clone(),
                    usage_qty: 2.0,
                }],
            },
        )
        .expect("seed product");
        let sale = commit_sale(
            &mut conn,
            &SaleCheckoutInput {
                client_request_id: uuid::Uuid::new_v4().to_string(),
                items: vec![SaleItemInput {
                    product_id: product.id.clone(),
                    qty: 2,
                    unit_price: 15_000,
                }],
                discount_amount: 0,
                payment_method: "CASH".to_string(),
                amount_tendered: 50_000,
                auto_print_receipt: false,
            },
            "user-1",
        )
        .expect("commit sale");
        let (data, text) = receipt_text_for_sale(&conn, &sale.id).expect("receipt text");
        assert_eq!(data.store_name, "KasirHPP Store");
        assert_eq!(data.paper_width_mm, 58);
        assert_eq!(data.cashier_name, "Budi");
        assert_eq!(data.items.len(), 1);
        assert_eq!(data.items[0].name, "Roti Bakar Cokelat");
        assert!(text.contains(&sale.receipt_number));
        assert!(text.contains("Kembali"));
    }

    #[test]
    fn delivery_without_printer_reports_unavailable() {
        let mut conn = test_db();
        let config = read_printer_config(&conn).expect("read config");
        assert!(config.mac_address.is_none());
        let err = deliver_receipt_bytes(b"test", &config).expect_err("no printer");
        assert!(matches!(err, CoreError::PrinterUnavailable(_)));
        conn.execute(
            "UPDATE store_settings SET printer_mac_address = 'AA:BB:CC:DD:EE:FF', printer_device_name = 'XPrinter' WHERE id = 1",
            [],
        )
        .expect("set printer");
        let config = read_printer_config(&conn).expect("read config again");
        assert_eq!(config.mac_address.as_deref(), Some("AA:BB:CC:DD:EE:FF"));
        let err = deliver_receipt_bytes(b"test", &config).expect_err("no transport");
        match err {
            CoreError::PrinterUnavailable(msg) => assert!(msg.contains("XPrinter")),
            other => panic!("expected PrinterUnavailable, got {other:?}"),
        }
    }
}
