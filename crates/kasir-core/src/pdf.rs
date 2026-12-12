// Minimal hand-rolled PDF 1.4 writer (M7) + real report PDF export.
//
// No new crates: the PDF is built from raw bytes using the standard 14
// PDF fonts (Helvetica / Helvetica-Bold), so no font embedding is needed
// and nothing new has to be verified against the offline cargo cache —
// the same hand-rolled approach as receipt.rs (ESC/POS).
//
// Why this exists: the M5 "Cetak / Simpan PDF" button called
// window.print(), which does nothing in the Android WebView — Arjuna
// reported it does not work. The report is now a real .pdf file written
// to a folder the Owner chooses, and the frontend shows the saved path.
//
// Text is sanitised to printable ASCII before it is written: the
// standard fonts only cover WinAnsi, so an en/em dash becomes '-', and
// any other non-ASCII character becomes '?'. Rupiah figures are plain
// ASCII ("Rp 10.000", "-Rp 22.000"), so they always survive intact.

use crate::reports::{balance_sheet, cash_flow, profit_loss};
use crate::CoreError;
use rusqlite::Connection;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Rupiah formatting (display edge only; money stays i64 everywhere else).
// Negatives render as "-Rp 22.000", matching the frontend formatRupiah
// fix in M7 — never "Rp -22.000".
// ---------------------------------------------------------------------------

pub fn format_rupiah(amount: i64) -> String {
    let sign = if amount < 0 { "-" } else { "" };
    let digits = amount.unsigned_abs().to_string();
    let grouped = digits
        .as_bytes()
        .rchunks(3)
        .rev()
        .map(|chunk| std::str::from_utf8(chunk).expect("digits are ASCII"))
        .collect::<Vec<_>>()
        .join(".");
    format!("{sign}Rp {grouped}")
}

/// Make text safe for a PDF literal string: dashes become '-', every
/// other character outside printable ASCII becomes '?'.
pub fn sanitize_pdf_text(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{2013}' | '\u{2014}' => '-',
            c if (' '..='~').contains(&c) => c,
            _ => '?',
        })
        .collect()
}

/// Escape the three characters that are special inside a PDF literal
/// string: backslash, '(' and ')'.
pub fn escape_pdf_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            _ => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Document model: a title plus styled lines. Sizes: 18 title, 14
// section, 11 body. `indent` shifts a line right (used for sub-rows).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct PdfLine {
    pub text: String,
    pub size: f32,
    pub bold: bool,
    pub indent: f32,
}

impl PdfLine {
    pub fn title(text: impl Into<String>) -> Self {
        PdfLine { text: text.into(), size: 18.0, bold: true, indent: 0.0 }
    }

    pub fn section(text: impl Into<String>) -> Self {
        PdfLine { text: text.into(), size: 14.0, bold: true, indent: 0.0 }
    }

    pub fn body(text: impl Into<String>) -> Self {
        PdfLine { text: text.into(), size: 11.0, bold: false, indent: 0.0 }
    }

    pub fn body_bold(text: impl Into<String>) -> Self {
        PdfLine { text: text.into(), size: 11.0, bold: true, indent: 0.0 }
    }

    pub fn sub(text: impl Into<String>) -> Self {
        PdfLine { text: text.into(), size: 11.0, bold: false, indent: 16.0 }
    }
}

const PAGE_WIDTH: f32 = 595.0; // A4
const PAGE_HEIGHT: f32 = 842.0; // A4
const MARGIN_LEFT: f32 = 48.0;
const MARGIN_TOP: f32 = 48.0;
const MARGIN_BOTTOM: f32 = 56.0;

fn line_leading(line: &PdfLine) -> f32 {
    line.size + 6.0
}

/// Build a complete PDF document from a title and lines. Pages are
/// added as needed; the title is printed at the top of the first page
/// only, and every page gets a page number in the footer.
pub fn build_pdf(title: &str, lines: &[PdfLine]) -> Vec<u8> {
    // Split the lines into pages first: each page is a list of
    // (line, y-baseline) pairs.
    let mut pages: Vec<Vec<(PdfLine, f32)>> = Vec::new();
    let mut current: Vec<(PdfLine, f32)> = Vec::new();
    let mut y = PAGE_HEIGHT - MARGIN_TOP;
    // Title on page one.
    let title_line = PdfLine::title(title);
    let title_leading = line_leading(&title_line);
    current.push((title_line, y));
    y -= title_leading;
    y -= 8.0; // gap under the title
    for line in lines {
        let leading = line_leading(line);
        if y - leading < MARGIN_BOTTOM {
            pages.push(std::mem::take(&mut current));
            y = PAGE_HEIGHT - MARGIN_TOP;
        }
        current.push((line.clone(), y));
        y -= leading;
    }
    if !current.is_empty() || pages.is_empty() {
        pages.push(current);
    }
    let page_count = pages.len();

    // Object layout: 1 Catalog, 2 Pages, 3 Helvetica, 4 Helvetica-Bold,
    // then two objects per page (Page, Contents).
    let mut objects: Vec<(u32, Vec<u8>)> = Vec::new();
    let kids: Vec<String> = (0..page_count)
        .map(|i| format!("{} 0 R", 5 + i as u32 * 2))
        .collect();
    objects.push((
        1,
        format!(
            "<< /Type /Catalog /Pages 2 0 R >>"
        )
        .into_bytes(),
    ));
    objects.push((
        2,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            page_count
        )
        .into_bytes(),
    ));
    objects.push((
        3,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ));
    objects.push((
        4,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_vec(),
    ));
    for (index, page_lines) in pages.iter().enumerate() {
        let page_obj = 5 + index as u32 * 2;
        let contents_obj = page_obj + 1;
        objects.push((
            page_obj,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] \
                 /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> \
                 /Contents {} 0 R >>",
                PAGE_WIDTH as i64, PAGE_HEIGHT as i64, contents_obj
            )
            .into_bytes(),
        ));
        let mut stream = String::new();
        for (line, baseline) in page_lines {
            let font = if line.bold { "F2" } else { "F1" };
            let size = if line.size.fract() == 0.0 {
                format!("{}", line.size as i64)
            } else {
                format!("{:.1}", line.size)
            };
            let x = MARGIN_LEFT + line.indent;
            let y_text = if baseline.fract() == 0.0 {
                format!("{}", *baseline as i64)
            } else {
                format!("{baseline:.1}")
            };
            let x_text = if x.fract() == 0.0 {
                format!("{}", x as i64)
            } else {
                format!("{x:.1}")
            };
            stream.push_str(&format!(
                "BT /{font} {size} Tf {x_text} {y_text} Td ({}) Tj ET\n",
                escape_pdf_string(&sanitize_pdf_text(&line.text))
            ));
        }
        // Footer: page number, bottom right.
        let footer = format!("Halaman {} dari {}", index + 1, page_count);
        stream.push_str(&format!(
            "BT /F1 9 Tf 480 24 Td ({}) Tj ET\n",
            escape_pdf_string(&footer)
        ));
        objects.push((contents_obj, format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()).into_bytes()));
    }

    // Serialise with a real xref table: record the byte offset of every
    // "N 0 obj" line, then write the table and trailer.
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets: Vec<(u32, usize)> = Vec::new();
    for (number, body) in &objects {
        offsets.push((*number, out.len()));
        out.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_pos = out.len();
    let size = objects.len() as u32 + 1;
    out.extend_from_slice(format!("xref\n0 {size}\n").as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for (number, offset) in &offsets {
        let _ = number;
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n").as_bytes(),
    );
    out
}

// ---------------------------------------------------------------------------
// Report PDF: build the lines for one report kind from the same report
// functions the screen uses, then write the bytes to a file.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfExportResult {
    pub file_name: String,
    pub file_path: String,
}

fn report_file_name(kind: &str, start_date: &str, end_date: &str, as_of_date: &str) -> String {
    match kind {
        "profit_loss" => format!("kasirhpp-laba-rugi-{start_date}_{end_date}.pdf"),
        "cash_flow" => format!("kasirhpp-arus-kas-{start_date}_{end_date}.pdf"),
        "balance_sheet" => format!("kasirhpp-neraca-{as_of_date}.pdf"),
        _ => "kasirhpp-laporan.pdf".to_string(),
    }
}

fn money_row(label: &str, amount: i64) -> PdfLine {
    PdfLine::body(format!("{label}: {}", format_rupiah(amount)))
}

fn money_row_bold(label: &str, amount: i64) -> PdfLine {
    PdfLine::body_bold(format!("{label}: {}", format_rupiah(amount)))
}

/// Build the PDF bytes for one report. The lines mirror the on-screen
/// report (M5) and the CSV export (FR-FIN-04) — same source data, same
/// numbers, only the rendering differs.
pub fn report_pdf_bytes(
    conn: &Connection,
    report_kind: &str,
    start_date: &str,
    end_date: &str,
    as_of_date: &str,
) -> Result<(String, Vec<u8>), CoreError> {
    let store_name: String = conn
        .query_row(
            "SELECT store_name FROM store_settings WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap_or_else(|_| "KasirHPP".to_string());
    let (title, lines) = match report_kind {
        "profit_loss" => {
            let report = profit_loss(conn, start_date, end_date)?;
            let mut lines = vec![
                PdfLine::body(format!("Toko: {store_name}")),
                PdfLine::body(format!("Periode: {start_date} s.d. {end_date}")),
                PdfLine::body(String::new()),
                PdfLine::section("Pendapatan"),
                money_row("Penjualan Kotor", report.gross_sales),
                money_row("Diskon Penjualan", -report.discounts),
                money_row_bold("Pendapatan Bersih", report.net_revenue),
                PdfLine::section("HPP dan Laba Kotor"),
                money_row("HPP Terjual", -report.cogs),
                money_row_bold(
                    &format!("Laba Kotor (margin {}%)", report.gross_margin_pct),
                    report.gross_profit,
                ),
                PdfLine::section("Biaya Operasional"),
            ];
            if report.overhead.is_empty() {
                lines.push(PdfLine::sub("Tidak ada biaya operasional pada periode ini."));
            } else {
                for line in &report.overhead {
                    lines.push(PdfLine::sub(format!(
                        "{} ({}): {}",
                        line.account_name,
                        line.account_code,
                        format_rupiah(-line.amount)
                    )));
                }
            }
            lines.push(money_row_bold("Total Biaya Operasional", -report.total_overhead));
            lines.push(PdfLine::section("Hasil"));
            lines.push(money_row_bold(
                &format!("Laba Bersih (margin {}%)", report.net_margin_pct),
                report.net_profit,
            ));
            lines.push(PdfLine::body(format!(
                "{} jurnal pada periode ini.",
                report.journal_count
            )));
            ("Laporan Laba Rugi".to_string(), lines)
        }
        "cash_flow" => {
            let report = cash_flow(conn, start_date, end_date)?;
            let mut lines = vec![
                PdfLine::body(format!("Toko: {store_name}")),
                PdfLine::body(format!("Periode: {start_date} s.d. {end_date}")),
                PdfLine::body(String::new()),
                money_row("Saldo Awal", report.opening_cash),
                money_row_bold("Saldo Akhir", report.closing_cash),
                PdfLine::section("Saldo per Akun Kas"),
            ];
            for account in &report.accounts {
                lines.push(PdfLine::sub(format!(
                    "{} ({}): awal {} | masuk {} | keluar {} | akhir {}",
                    account.account_name,
                    account.account_code,
                    format_rupiah(account.opening),
                    format_rupiah(account.inflow),
                    format_rupiah(account.outflow),
                    format_rupiah(account.closing),
                )));
            }
            lines.push(PdfLine::section("Arus Kas Operasional"));
            let operating: Vec<_> = report
                .rows
                .iter()
                .filter(|row| row.category == "OPERATING")
                .collect();
            if operating.is_empty() {
                lines.push(PdfLine::sub("Tidak ada arus kas operasional pada periode ini."));
            } else {
                for row in operating {
                    lines.push(money_row(&row.source_label, row.net_flow));
                }
            }
            lines.push(PdfLine::section("Arus Kas Permodalan"));
            let financing: Vec<_> = report
                .rows
                .iter()
                .filter(|row| row.category == "FINANCING")
                .collect();
            if financing.is_empty() {
                lines.push(PdfLine::sub("Tidak ada arus kas permodalan pada periode ini."));
            } else {
                for row in financing {
                    lines.push(money_row(&row.source_label, row.net_flow));
                }
            }
            lines.push(PdfLine::section("Hasil"));
            lines.push(money_row("Total Masuk", report.total_inflow));
            lines.push(money_row("Total Keluar", -report.total_outflow));
            lines.push(money_row_bold("Arus Kas Bersih", report.net_flow));
            ("Laporan Arus Kas".to_string(), lines)
        }
        "balance_sheet" => {
            let report = balance_sheet(conn, as_of_date)?;
            let mut lines = vec![
                PdfLine::body(format!("Toko: {store_name}")),
                PdfLine::body(format!("Per {as_of_date}")),
                PdfLine::body(String::new()),
                PdfLine::body_bold(if report.balanced {
                    "Seimbang".to_string()
                } else {
                    format!("Tidak Seimbang - selisih {}", format_rupiah(report.discrepancy))
                }),
                PdfLine::section("Aset"),
            ];
            for row in &report.assets {
                lines.push(money_row(&row.account_name, row.balance));
            }
            lines.push(money_row_bold("Total Aset", report.total_assets));
            lines.push(PdfLine::section("Kewajiban"));
            if report.liabilities.is_empty() {
                lines.push(PdfLine::sub("Tidak ada kewajiban tercatat."));
            } else {
                for row in &report.liabilities {
                    lines.push(money_row(&row.account_name, row.balance));
                }
            }
            lines.push(money_row_bold("Total Kewajiban", report.total_liabilities));
            lines.push(PdfLine::section("Ekuitas"));
            for row in &report.equity_accounts {
                lines.push(money_row(&row.account_name, row.balance));
            }
            lines.push(money_row("Laba Ditahan", report.retained_earnings));
            lines.push(money_row("Laba Periode Berjalan", report.current_period_profit));
            lines.push(money_row_bold("Total Ekuitas", report.total_equity));
            lines.push(PdfLine::section("Hasil"));
            lines.push(money_row_bold(
                "Total Kewajiban dan Ekuitas",
                report.total_liabilities_and_equity,
            ));
            ("Neraca".to_string(), lines)
        }
        _ => {
            return Err(CoreError::InvalidInput(format!(
                "Jenis laporan tidak dikenal: {report_kind}."
            )))
        }
    };
    let bytes = build_pdf(&title, &lines);
    Ok((title, bytes))
}

/// Write the report PDF into the chosen folder (created if needed) and
/// return the file name and full path. The folder is a plain path the
/// Owner types in — the same pattern as the backup destination (M6),
/// because this build has no system file picker.
pub fn export_report_pdf(
    conn: &Connection,
    report_kind: &str,
    start_date: &str,
    end_date: &str,
    as_of_date: &str,
    destination_dir: &str,
) -> Result<PdfExportResult, CoreError> {
    let dir = destination_dir.trim();
    if dir.is_empty() {
        return Err(CoreError::InvalidInput(
            "Pilih folder tujuan untuk file PDF.".to_string(),
        ));
    }
    let (title, bytes) = report_pdf_bytes(conn, report_kind, start_date, end_date, as_of_date)?;
    let _ = title;
    let file_name = report_file_name(report_kind, start_date, end_date, as_of_date);
    let dir_path = Path::new(dir);
    std::fs::create_dir_all(dir_path).map_err(|err| {
        CoreError::BackupFailed(format!("tidak dapat membuat folder tujuan: {err}"))
    })?;
    let file_path: PathBuf = dir_path.join(&file_name);
    std::fs::write(&file_path, &bytes).map_err(|err| {
        CoreError::BackupFailed(format!("tidak dapat menulis file PDF: {err}"))
    })?;
    Ok(PdfExportResult {
        file_name,
        file_path: file_path.to_string_lossy().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::{insert_journal, JournalLine, JournalSource};
    use crate::migrate::{open_database, run_migrations};
    use rusqlite::params;

    fn test_db() -> rusqlite::Connection {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("kasirhpp.db");
        std::mem::forget(dir);
        let mut conn = open_database(&path).expect("open database");
        assert_eq!(run_migrations(&mut conn).expect("run migrations"), 1);
        conn.execute(
            "INSERT INTO users (id, full_name, role, pin_hash, pin_salt) VALUES (?1, 'Owner', 'OWNER', 'hash', 'salt')",
            params!["user-1"],
        )
        .expect("insert test user");
        conn
    }

    fn known_day(conn: &mut Connection) {
        // One known day (same scenario as the M5 report tests): sale
        // Rp 30.000, COGS Rp 21.600, expense Rp 22.000 -> net -13.600.
        let tx = conn.transaction().expect("begin tx");
        insert_journal(
            &tx,
            JournalSource::Sale,
            "sale-1",
            "2026-12-11",
            "Penjualan tunai",
            "user-1",
            &[
                JournalLine::debit("1101", 30_000),
                JournalLine::credit("4101", 30_000),
            ],
        )
        .expect("sale journal");
        insert_journal(
            &tx,
            JournalSource::Sale,
            "sale-1",
            "2026-12-11",
            "HPP penjualan",
            "user-1",
            &[
                JournalLine::debit("5101", 21_600),
                JournalLine::credit("1201", 21_600),
            ],
        )
        .expect("cogs journal");
        insert_journal(
            &tx,
            JournalSource::Expense,
            "exp-1",
            "2026-12-11",
            "Biaya gas",
            "user-1",
            &[
                JournalLine::debit("5201", 22_000),
                JournalLine::credit("1101", 22_000),
            ],
        )
        .expect("expense journal");
        tx.commit().expect("commit journals");
    }

    /// Parse the xref table and check every offset points at the
    /// "N 0 obj" header it claims.
    fn assert_xref_valid(bytes: &[u8]) {
        let text = String::from_utf8_lossy(bytes);
        let xref_at = text.find("\nxref\n").expect("xref marker");
        let trailer_at = text[xref_at..].find("\ntrailer\n").expect("trailer marker") + xref_at;
        let xref_section = &text[xref_at + 6..trailer_at];
        let mut lines = xref_section.lines();
        let header = lines.next().expect("xref header");
        let mut header_parts = header.split_whitespace();
        let _first: usize = header_parts.next().expect("first").parse().expect("first num");
        let count: usize = header_parts.next().expect("count").parse().expect("count num");
        // First entry is the free object 0.
        let free = lines.next().expect("free entry");
        assert!(free.starts_with("0000000000"), "free entry must be zeros");
        for expected_obj in 1..count {
            let entry = lines.next().expect("xref entry");
            let offset: usize = entry[..10].parse().expect("offset is numeric");
            let at = &bytes[offset..];
            let head = format!("{expected_obj} 0 obj");
            assert!(
                at.starts_with(head.as_bytes()),
                "xref offset for object {expected_obj} must point at '{head}'"
            );
        }
    }

    #[test]
    fn rupiah_negative_sign_leads() {
        assert_eq!(format_rupiah(0), "Rp 0");
        assert_eq!(format_rupiah(10_000), "Rp 10.000");
        assert_eq!(format_rupiah(2_300_000), "Rp 2.300.000");
        assert_eq!(format_rupiah(-22_000), "-Rp 22.000");
        assert_eq!(format_rupiah(-2_290_000), "-Rp 2.290.000");
        assert_eq!(format_rupiah(-13_600), "-Rp 13.600");
    }

    #[test]
    fn sanitize_and_escape_pdf_text() {
        assert_eq!(sanitize_pdf_text("Laba-Rugi"), "Laba-Rugi");
        assert_eq!(sanitize_pdf_text("Laba\u{2013}Rugi"), "Laba-Rugi");
        assert_eq!(sanitize_pdf_text("A \u{00b7} B"), "A ? B");
        assert_eq!(escape_pdf_string("a(b)\\c"), "a\\(b\\)\\\\c");
    }

    #[test]
    fn build_pdf_has_valid_structure() {
        let bytes = build_pdf(
            "Laporan Laba Rugi",
            &[
                PdfLine::body("Toko: Toko Uji"),
                PdfLine::body("Penjualan Kotor: Rp 30.000".to_string()),
                PdfLine::body_bold("Laba Bersih: -Rp 13.600".to_string()),
            ],
        );
        assert!(bytes.starts_with(b"%PDF-1.4\n"), "PDF header");
        assert!(bytes.ends_with(b"%%EOF\n"), "PDF trailer");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("(Laporan Laba Rugi)"), "title text present");
        assert!(text.contains("(Laba Bersih: -Rp 13.600)"), "negative Rupiah present");
        assert!(text.contains("/BaseFont /Helvetica"), "Helvetica font");
        assert!(text.contains("/BaseFont /Helvetica-Bold"), "Helvetica-Bold font");
        assert_xref_valid(&bytes);
    }

    #[test]
    fn build_pdf_paginates_long_reports() {
        let lines: Vec<PdfLine> = (0..200)
            .map(|i| PdfLine::body(format!("Baris {i}")))
            .collect();
        let bytes = build_pdf("Laporan Panjang", &lines);
        let text = String::from_utf8_lossy(&bytes);
        // "/Type /Page " (with trailing space) counts page objects only;
        // "/Type /Pages" is the tree node and must not be counted.
        let page_objects = text.matches("/Type /Page ").count();
        assert!(page_objects > 1, "200 lines must span more than one page, got {page_objects}");
        assert!(text.contains("(Halaman 2 dari"), "footer shows page 2");
        assert_xref_valid(&bytes);
    }

    #[test]
    fn report_pdf_profit_loss_contains_known_day() {
        let mut conn = test_db();
        known_day(&mut conn);
        let (title, bytes) =
            report_pdf_bytes(&conn, "profit_loss", "2026-12-11", "2026-12-11", "2026-12-11")
                .expect("build profit loss pdf");
        assert_eq!(title, "Laporan Laba Rugi");
        assert!(bytes.starts_with(b"%PDF-1.4\n"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("(Penjualan Kotor: Rp 30.000)"), "gross sales line");
        // Parentheses are escaped in PDF literal strings, so the
        // assertion must use the escaped form.
        assert!(
            text.contains("(Laba Bersih \\(margin -45%\\): -Rp 13.600)"),
            "net profit line"
        );
        assert!(text.contains("(3 jurnal pada periode ini.)"), "journal count line");
        assert_xref_valid(&bytes);
    }

    #[test]
    fn report_pdf_rejects_unknown_kind() {
        let conn = test_db();
        let result = report_pdf_bytes(&conn, "tidak-ada", "2026-12-11", "2026-12-11", "2026-12-11");
        assert!(matches!(result, Err(CoreError::InvalidInput(_))));
    }

    #[test]
    fn export_report_pdf_writes_a_real_file() {
        let mut conn = test_db();
        known_day(&mut conn);
        let dir = tempfile::tempdir().expect("tempdir");
        let result = export_report_pdf(
            &conn,
            "balance_sheet",
            "2026-12-11",
            "2026-12-11",
            "2026-12-11",
            dir.path().to_str().expect("tempdir path"),
        )
        .expect("export pdf");
        assert_eq!(result.file_name, "kasirhpp-neraca-2026-12-11.pdf");
        let written = std::fs::read(&result.file_path).expect("written file exists");
        assert!(written.starts_with(b"%PDF-1.4\n"), "written file is a PDF");
        assert!(written.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&written);
        assert!(text.contains("(Neraca)"), "title in written file");
        assert_xref_valid(&written);
    }
}
