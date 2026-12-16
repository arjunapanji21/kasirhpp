// KasirHPP Rust Core: integer-money HPP engine, double-entry ledger,
// SQLite migrations, and Argon2id PIN auth. See docs/DESIGN.md section 3
// for the formulas and docs/DATABASE.md for the schema and pragmas.

pub mod auth;
pub mod backup;
pub mod catalog;
pub mod error;
pub mod hpp;
pub mod ledger;
pub mod license;
pub mod migrate;
pub mod pdf;
pub mod photo;
pub mod purchases;
pub mod receipt;
pub mod reports;
pub mod sales;
pub mod staff;

pub use auth::{hash_pin, validate_pin_format, verify_pin};
pub use backup::{
    export_backup, inspect_backup, restore_backup_file, row_counts, verify_database_file,
    BACKUP_REMINDER_DAYS, BACKUP_TABLES, CURRENT_SCHEMA_VERSION,
    BackupExportInfo, BackupManifest, BackupRestoreInfo,
};
pub use license::{
    base64url_decode, base64url_encode, mint_license_key, parse_license_key, verify_license,
    verify_license_embedded, LicensePayload, MAX_CASHIERS_PRO, PRODUCTION_PUBLIC_KEY,
};
pub use catalog::{
    get_product_with_hpp, list_categories, list_materials, list_products_for_pos,
    list_products_with_hpp, low_margin_threshold, recalculate_product_hpp,
    recalculate_products_for_materials, upsert_material, upsert_product_recipe, PosProduct,
    ProductCategory, ProductRecipeInput, ProductWithHpp, RawMaterial, RawMaterialInput,
    RecipeIngredientInput, RecipeLine,
};
pub use error::CoreError;
pub use hpp::{derived_unit_cost, gross_profit, is_low_margin, margin_pct, recipe_line_cost, true_unit_hpp, weighted_average_purchase_price};
pub use ledger::{insert_journal, post_journal, validate_balanced, JournalLine, JournalSource};
pub use migrate::{open_database, run_migrations, user_version};
pub use pdf::{build_pdf, export_report_pdf, format_rupiah, report_pdf_bytes, PdfExportResult, PdfLine};
pub use photo::{
    decode_base64_standard, detect_photo_mime, encode_base64_standard, photos_dir_for,
    product_photo_data, product_photo_paths, remove_product_photo, set_product_photo,
    MAX_PHOTO_BYTES, PHOTOS_DIR_NAME,
};
pub use purchases::{
    create_expense, create_purchase_receipt, get_purchase, list_expense_accounts,
    list_expense_templates, list_expenses, list_material_price_history, list_purchases,
    ExpenseAccount, ExpenseTemplate, OperationalExpense, OperationalExpenseInput,
    PriceHistoryEntry, PurchaseItemDetail, PurchaseItemInput, PurchaseReceiptDetail,
    PurchaseReceiptInput, PurchaseReceiptSummary,
};
pub use receipt::{
    build_receipt_data, deliver_receipt_bytes, encode_escpos, format_amount,
    format_receipt_lines, format_receipt_text, read_printer_config, receipt_text_for_sale,
    receipt_width_chars, Align, PrinterConfig, ReceiptData, ReceiptItemLine, ReceiptLine,
};
pub use reports::{
    balance_sheet, cash_flow, export_csv, is_valid_date, profit_loss, BalanceSheetReport,
    BalanceSheetRow, CashAccountBalance, CashFlowReport, CashFlowRow, ExpenseLine,
    ProfitLossReport,
};
pub use sales::{
    commit_sale, get_sale, list_sales, payment_label, void_sale, SaleCheckoutInput,
    SaleDetail, SaleItemDetail, SaleItemInput, SaleSummary,
};
pub use staff::{
    can_add_cashier, change_cashier_pin, count_cashiers, create_cashier, get_staff_user,
    list_cashiers, list_staff, set_cashier_active, StaffUser,
};
