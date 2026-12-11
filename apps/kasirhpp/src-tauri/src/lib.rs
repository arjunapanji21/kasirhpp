// KasirHPP Tauri v2 app shell (M1) — library target.
// The binary (main.rs) is a thin wrapper calling run(). The lib target
// exists because `tauri android build` runs `cargo build --lib`: without
// src/lib.rs the Android build fails with "no library targets found".
// Owns the IPC boundary (DESIGN.md §3.2), the SQLite lifecycle, and the
// onboarding flow. Business rules live in kasir-core; this file only routes,
// validates input shape, and guards roles and tiers.
// M1 scope: database init and onboarding are real. M2 (HPP and recipes) is
// real as well, and so is M3 (purchase receipts and operational expenses).
// Commands whose engines land in M4-M6 return NOT_IMPLEMENTED with the
// milestone named, never fabricated results.

use kasir_core::{
    auth, catalog, ledger, migrate, purchases, CoreError, ExpenseAccount, ExpenseTemplate,
    JournalLine, JournalSource, OperationalExpense, OperationalExpenseInput,
    PriceHistoryEntry, ProductRecipeInput, ProductWithHpp, PurchaseReceiptDetail,
    PurchaseReceiptInput, PurchaseReceiptSummary, RawMaterial, RawMaterialInput,
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::Manager;

const MAX_STAFF_FREE: i64 = 1;

// ---------------------------------------------------------------------------
// IPC envelope (DESIGN.md §3.2)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum IpcErrorCode {
    UnauthorizedPin,
    ForbiddenRole,
    ProLicenseRequired,
    InvalidLicenseSignature,
    InsufficientPayment,
    UnbalancedJournal,
    BackupCorruptOrWrongPassword,
    PrinterDisconnected,
    DbConstraintError,
    // Temporary M1 code for commands whose logic lands in M2-M6.
    NotImplemented,
}

#[derive(Debug, Serialize)]
pub struct IpcError {
    pub code: IpcErrorCode,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct IpcResponse<T: Serialize> {
    pub data: T,
}

type IpcResult<T> = Result<IpcResponse<T>, IpcError>;

fn ok<T: Serialize>(data: T) -> IpcResult<T> {
    Ok(IpcResponse { data })
}

fn not_implemented(command: &str, milestone: &str) -> IpcError {
    IpcError {
        code: IpcErrorCode::NotImplemented,
        message: format!("{command} lands in {milestone}; no result is faked before then."),
    }
}

fn db_error(message: impl std::fmt::Display) -> IpcError {
    IpcError {
        code: IpcErrorCode::DbConstraintError,
        message: message.to_string(),
    }
}

fn core_error(e: CoreError) -> IpcError {
    match e {
        CoreError::UnbalancedJournal {
            debit_total,
            credit_total,
        } => IpcError {
            code: IpcErrorCode::UnbalancedJournal,
            message: format!(
                "Journal is not balanced: debit {debit_total} != credit {credit_total}."
            ),
        },
        CoreError::InvalidInput(message) => IpcError {
            code: IpcErrorCode::DbConstraintError,
            message,
        },
        CoreError::InvalidPin(message) => IpcError {
            code: IpcErrorCode::UnauthorizedPin,
            message,
        },
        CoreError::Database(err) => db_error(err),
        other => db_error(other),
    }
}

// ---------------------------------------------------------------------------
// Shared payloads (mirror packages/shared/src/index.ts)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionContext {
    pub user_id: String,
    pub full_name: String,
    pub role: String,
    pub tier: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingPayload {
    pub store_name: String,
    pub store_address: String,
    pub store_phone: String,
    pub receipt_footer: String,
    pub paper_width_mm: u16,
    pub initial_cash_balance: i64,
    pub initial_bank_balance: i64,
    pub owner_name: String,
    pub owner_pin: String,
    pub seed_sample_data: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingStatus {
    pub onboarding_completed: bool,
    pub store_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginPinRequest {
    pub user_id: String,
    pub pin: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseStatus {
    pub tier: String,
    pub license_id: Option<String>,
    pub holder_name: Option<String>,
    pub activated_at: Option<String>,
    pub max_staff_accounts: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseActivateRequest {
    pub license_key: String,
}

// ProductRecipeInput and RecipeIngredientInput come from kasir-core
// (catalog.rs), PurchaseReceiptInput / PurchaseItemInput /
// OperationalExpenseInput from kasir-core (purchases.rs), so the IPC
// boundary and the engine share one shape.

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PosCheckoutInput {
    #[allow(dead_code)]
    pub items: Vec<PosCheckoutItem>,
    #[allow(dead_code)]
    pub discount_amount: i64,
    #[allow(dead_code)]
    pub payment_method: String,
    #[allow(dead_code)]
    pub amount_tendered: i64,
    #[allow(dead_code)]
    pub auto_print_receipt: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PosCheckoutItem {
    #[allow(dead_code)]
    pub product_id: String,
    #[allow(dead_code)]
    pub qty: i64,
    #[allow(dead_code)]
    pub unit_price: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintReceiptRequest {
    #[allow(dead_code)]
    pub sale_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportRangeRequest {
    #[allow(dead_code)]
    pub start_date: String,
    #[allow(dead_code)]
    pub end_date: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceSheetRequest {
    #[allow(dead_code)]
    pub as_of_date: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupExportRequest {
    #[allow(dead_code)]
    pub destination_uri: String,
    #[allow(dead_code)]
    pub custom_password: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupArchiveRequest {
    #[allow(dead_code)]
    pub source_uri: String,
    #[allow(dead_code)]
    pub custom_password: Option<String>,
}

// ---------------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------------

pub struct AppState {
    // One mutex serializes every database access, so a double tap on
    // "Confirm Payment" cannot create duplicate sales or race stock
    // quantities (DESIGN.md §3.3). Reads and writes share the lock in M1;
    // splitting reads out is a later optimisation, not a correctness gap.
    pub db: Mutex<Connection>,
    // In-memory session set by onboarding and by PIN login. The RBAC guard
    // reads it; a missing session means the app was just launched on a
    // single-owner device with no login gate yet (M1 flow), so the guard
    // allows it. Mandatory login and cashier sessions land in M6.
    pub session: Mutex<Option<SessionContext>>,
}

fn lock_db<'a>(
    state: &'a tauri::State<'_, AppState>,
) -> Result<std::sync::MutexGuard<'a, Connection>, IpcError> {
    state.db.lock().map_err(|_| {
        db_error("Database lock is unavailable. Restart the app and try again.")
    })
}

fn now_iso(conn: &Connection) -> Result<String, IpcError> {
    conn.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
        [],
        |row| row.get::<_, String>(0),
    )
    .map_err(|e| db_error(e))
}

// ---------------------------------------------------------------------------
// Onboarding and auth (real in M1)
// ---------------------------------------------------------------------------

#[tauri::command]
fn onboarding_get_status(state: tauri::State<AppState>) -> IpcResult<OnboardingStatus> {
    let conn = lock_db(&state)?;
    let (completed, store_name): (i64, String) = conn
        .query_row(
            "SELECT onboarding_completed, store_name FROM store_settings WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|e| db_error(e))?;
    ok(OnboardingStatus {
        onboarding_completed: completed == 1,
        store_name: Some(store_name),
    })
}

#[tauri::command]
fn onboarding_complete_setup(
    state: tauri::State<AppState>,
    req: OnboardingPayload,
) -> IpcResult<SessionContext> {
    if req.store_name.trim().is_empty() {
        return Err(db_error("Store name must not be empty."));
    }
    if req.owner_name.trim().is_empty() {
        return Err(db_error("Owner name must not be empty."));
    }
    if req.paper_width_mm != 58 && req.paper_width_mm != 80 {
        return Err(db_error("Paper width must be 58 or 80 mm."));
    }
    if req.initial_cash_balance < 0 || req.initial_bank_balance < 0 {
        return Err(db_error("Opening balances must not be negative."));
    }
    auth::validate_pin_format(&req.owner_pin).map_err(core_error)?;
    if req.seed_sample_data {
        // PRD FR-ONB-01 promises optional sample data, but docs v1.0.0 never
        // define its contents. Refusing is honest; inventing a dataset is not.
        return Err(not_implemented(
            "onboarding sample data",
            "a follow-up once the sample dataset is defined",
        ));
    }

    let mut conn = lock_db(&state)?;
    let already_done: i64 = conn
        .query_row(
            "SELECT onboarding_completed FROM store_settings WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .map_err(|e| db_error(e))?;
    if already_done == 1 {
        return Err(db_error("Onboarding is already completed for this store."));
    }

    let (pin_hash, pin_salt) = auth::hash_pin(&req.owner_pin).map_err(core_error)?;
    let owner_id = uuid::Uuid::new_v4().to_string();
    let owner_name = req.owner_name.trim().to_string();
    let entry_date = now_iso(&conn)?;

    let tx = conn
        .transaction()
        .map_err(|e| db_error(format!("Could not start onboarding transaction: {e}")))?;
    let result: Result<(), CoreError> = (|| {
        tx.execute(
            "INSERT INTO users (id, full_name, role, pin_hash, pin_salt, biometric_enabled, is_active)
             VALUES (?1, ?2, 'OWNER', ?3, ?4, 0, 1)",
            rusqlite::params![owner_id, owner_name, pin_hash, pin_salt],
        )?;
        tx.execute(
            "UPDATE store_settings
             SET store_name = ?1, store_address = ?2, store_phone = ?3,
                 receipt_footer = ?4, paper_width_mm = ?5, onboarding_completed = 1,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE id = 1",
            rusqlite::params![
                req.store_name.trim(),
                req.store_address.trim(),
                req.store_phone.trim(),
                req.receipt_footer.trim(),
                req.paper_width_mm,
            ],
        )?;
        let total_opening = req.initial_cash_balance + req.initial_bank_balance;
        if total_opening > 0 {
            let mut lines = Vec::new();
            if req.initial_cash_balance > 0 {
                lines.push(JournalLine::debit("1101", req.initial_cash_balance));
            }
            if req.initial_bank_balance > 0 {
                lines.push(JournalLine::debit("1102", req.initial_bank_balance));
            }
            lines.push(JournalLine::credit("3101", total_opening));
            ledger::insert_journal(
                &tx,
                JournalSource::Onboarding,
                &owner_id,
                &entry_date,
                "Saldo awal modal pemilik",
                &owner_id,
                &lines,
            )?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => tx.commit().map_err(|e| db_error(e))?,
        Err(e) => {
            drop(tx);
            return Err(core_error(e));
        }
    }

    let session = SessionContext {
        user_id: owner_id,
        full_name: owner_name,
        role: "OWNER".to_string(),
        tier: "FREE".to_string(),
    };
    set_session(&state, session.clone());
    ok(session)
}

// ---------------------------------------------------------------------------
// RBAC guard (DESIGN.md §1.2, §3.2). Cashier sessions may only use POS;
// hpp_*, purchase_*, expense_*, report_* and backup_* are Owner-only.
// The guard is real today for any stored session; the stored session
// itself only exists after onboarding or PIN login, and mandatory login
// gating plus cashier accounts land in M6.
// ---------------------------------------------------------------------------

fn require_owner(state: &tauri::State<AppState>, area: &str) -> Result<(), IpcError> {
    let session = state
        .session
        .lock()
        .map_err(|_| db_error("Session lock is unavailable. Restart the app and try again."))?;
    if let Some(ctx) = session.as_ref() {
        if ctx.role != "OWNER" {
            return Err(IpcError {
                code: IpcErrorCode::ForbiddenRole,
                message: format!("Akun Kasir tidak dapat mengakses {area}."),
            });
        }
    }
    Ok(())
}

// Who a mutating command is recorded as: the logged-in session user, or —
// on a single-owner device before the M6 login gate — the Owner account
// from the users table. Journals and receipts always need a created_by.
fn resolve_actor(state: &tauri::State<AppState>, conn: &Connection) -> Result<String, IpcError> {
    if let Ok(session) = state.session.lock() {
        if let Some(ctx) = session.as_ref() {
            return Ok(ctx.user_id.clone());
        }
    }
    let owner: Option<String> = conn
        .query_row(
            "SELECT id FROM users WHERE role = 'OWNER' AND is_active = 1 ORDER BY created_at LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| db_error(e))?;
    owner.ok_or_else(|| db_error("Selesaikan onboarding terlebih dahulu."))
}

fn set_session(state: &tauri::State<AppState>, ctx: SessionContext) {
    if let Ok(mut session) = state.session.lock() {
        *session = Some(ctx);
    }
}

#[tauri::command]
fn auth_login_pin(
    state: tauri::State<AppState>,
    req: LoginPinRequest,
) -> IpcResult<SessionContext> {
    let conn = lock_db(&state)?;
    let found: Result<(String, String, String, String), rusqlite::Error> = conn.query_row(
        "SELECT id, full_name, role, pin_hash FROM users WHERE id = ?1 AND is_active = 1",
        rusqlite::params![req.user_id],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        },
    );
    let (user_id, full_name, role, pin_hash) = match found {
        Ok(row) => row,
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            return Err(IpcError {
                code: IpcErrorCode::UnauthorizedPin,
                message: "PIN is incorrect.".to_string(),
            })
        }
        Err(e) => return Err(db_error(e)),
    };
    if !auth::verify_pin(&req.pin, &pin_hash) {
        // 5-attempt lockout with 30s cooldown (DESIGN.md §2.1) lands with
        // staff management in M6; until then a wrong PIN simply fails.
        return Err(IpcError {
            code: IpcErrorCode::UnauthorizedPin,
            message: "PIN is incorrect.".to_string(),
        });
    }
    let session = SessionContext {
        user_id,
        full_name,
        role,
        tier: "FREE".to_string(),
    };
    set_session(&state, session.clone());
    ok(session)
}

// ---------------------------------------------------------------------------
// Licensing (M6; status default is real, activation is a stub)
// ---------------------------------------------------------------------------

#[tauri::command]
fn license_get_status() -> IpcResult<LicenseStatus> {
    ok(LicenseStatus {
        tier: "FREE".to_string(),
        license_id: None,
        holder_name: None,
        activated_at: None,
        max_staff_accounts: MAX_STAFF_FREE,
    })
}

#[tauri::command]
fn license_activate_key(
    #[allow(unused_variables)] req: LicenseActivateRequest,
) -> IpcResult<LicenseStatus> {
    Err(not_implemented("license_activate_key", "M6"))
}

// ---------------------------------------------------------------------------
// HPP and recipes (M2, real). All hpp_* commands are Owner-only
// (DESIGN.md §1.2): a stored Cashier session is rejected at the boundary.
// ---------------------------------------------------------------------------

#[tauri::command]
fn hpp_list_materials(state: tauri::State<AppState>) -> IpcResult<Vec<RawMaterial>> {
    require_owner(&state, "HPP, bahan baku, dan resep")?;
    let conn = lock_db(&state)?;
    let materials = catalog::list_materials(&conn).map_err(core_error)?;
    ok(materials)
}

#[tauri::command]
fn hpp_upsert_material(
    state: tauri::State<AppState>,
    req: RawMaterialInput,
) -> IpcResult<RawMaterial> {
    require_owner(&state, "HPP, bahan baku, dan resep")?;
    let mut conn = lock_db(&state)?;
    let material = catalog::upsert_material(&mut conn, &req).map_err(core_error)?;
    ok(material)
}

#[tauri::command]
fn hpp_list_categories(
    state: tauri::State<AppState>,
) -> IpcResult<Vec<catalog::ProductCategory>> {
    require_owner(&state, "HPP, bahan baku, dan resep")?;
    let conn = lock_db(&state)?;
    let categories = catalog::list_categories(&conn).map_err(core_error)?;
    ok(categories)
}

#[tauri::command]
fn hpp_list_products(state: tauri::State<AppState>) -> IpcResult<Vec<ProductWithHpp>> {
    require_owner(&state, "HPP, bahan baku, dan resep")?;
    let conn = lock_db(&state)?;
    let products = catalog::list_products_with_hpp(&conn).map_err(core_error)?;
    ok(products)
}

#[tauri::command]
fn hpp_get_product(
    state: tauri::State<AppState>,
    product_id: String,
) -> IpcResult<ProductWithHpp> {
    require_owner(&state, "HPP, bahan baku, dan resep")?;
    let conn = lock_db(&state)?;
    let product = catalog::get_product_with_hpp(&conn, &product_id).map_err(core_error)?;
    ok(product)
}

#[tauri::command]
fn hpp_upsert_product_recipe(
    state: tauri::State<AppState>,
    req: ProductRecipeInput,
) -> IpcResult<ProductWithHpp> {
    require_owner(&state, "HPP, bahan baku, dan resep")?;
    let mut conn = lock_db(&state)?;
    let product = catalog::upsert_product_recipe(&mut conn, &req).map_err(core_error)?;
    ok(product)
}

// ---------------------------------------------------------------------------
// Purchases & expenses (M3, real). All purchase_* and expense_* commands
// are Owner-only (DESIGN.md §1.2): a stored Cashier session is rejected
// at the boundary.
// ---------------------------------------------------------------------------

#[tauri::command]
fn purchase_create(
    state: tauri::State<AppState>,
    req: PurchaseReceiptInput,
) -> IpcResult<PurchaseReceiptDetail> {
    require_owner(&state, "Belanja & Biaya")?;
    let mut conn = lock_db(&state)?;
    let actor = resolve_actor(&state, &conn)?;
    let receipt = purchases::create_purchase_receipt(&mut conn, &req, &actor).map_err(core_error)?;
    ok(receipt)
}

#[tauri::command]
fn purchase_list(state: tauri::State<AppState>) -> IpcResult<Vec<PurchaseReceiptSummary>> {
    require_owner(&state, "Belanja & Biaya")?;
    let conn = lock_db(&state)?;
    let receipts = purchases::list_purchases(&conn).map_err(core_error)?;
    ok(receipts)
}

#[tauri::command]
fn purchase_get(
    state: tauri::State<AppState>,
    purchase_id: String,
) -> IpcResult<PurchaseReceiptDetail> {
    require_owner(&state, "Belanja & Biaya")?;
    let conn = lock_db(&state)?;
    let receipt = purchases::get_purchase(&conn, &purchase_id).map_err(core_error)?;
    ok(receipt)
}

#[tauri::command]
fn purchase_material_price_history(
    state: tauri::State<AppState>,
    material_id: String,
) -> IpcResult<Vec<PriceHistoryEntry>> {
    require_owner(&state, "Belanja & Biaya")?;
    let conn = lock_db(&state)?;
    let history = purchases::list_material_price_history(&conn, &material_id).map_err(core_error)?;
    ok(history)
}

#[tauri::command]
fn expense_create(
    state: tauri::State<AppState>,
    req: OperationalExpenseInput,
) -> IpcResult<OperationalExpense> {
    require_owner(&state, "Belanja & Biaya")?;
    let mut conn = lock_db(&state)?;
    let actor = resolve_actor(&state, &conn)?;
    let expense = purchases::create_expense(&mut conn, &req, &actor).map_err(core_error)?;
    ok(expense)
}

#[tauri::command]
fn expense_list(state: tauri::State<AppState>) -> IpcResult<Vec<OperationalExpense>> {
    require_owner(&state, "Belanja & Biaya")?;
    let conn = lock_db(&state)?;
    let expenses = purchases::list_expenses(&conn).map_err(core_error)?;
    ok(expenses)
}

#[tauri::command]
fn expense_list_accounts(state: tauri::State<AppState>) -> IpcResult<Vec<ExpenseAccount>> {
    require_owner(&state, "Belanja & Biaya")?;
    let conn = lock_db(&state)?;
    let accounts = purchases::list_expense_accounts(&conn).map_err(core_error)?;
    ok(accounts)
}

#[tauri::command]
fn expense_templates_list(state: tauri::State<AppState>) -> IpcResult<Vec<ExpenseTemplate>> {
    require_owner(&state, "Belanja & Biaya")?;
    let conn = lock_db(&state)?;
    let templates = purchases::list_expense_templates(&conn).map_err(core_error)?;
    ok(templates)
}

#[tauri::command]
fn pos_commit_sale(
    #[allow(unused_variables)] req: PosCheckoutInput,
) -> IpcResult<serde_json::Value> {
    Err(not_implemented("pos_commit_sale", "M4"))
}

#[tauri::command]
fn printer_print_receipt(
    #[allow(unused_variables)] req: PrintReceiptRequest,
) -> IpcResult<serde_json::Value> {
    Err(not_implemented("printer_print_receipt", "M4"))
}

#[tauri::command]
fn report_get_profit_loss(
    #[allow(unused_variables)] req: ReportRangeRequest,
) -> IpcResult<serde_json::Value> {
    Err(not_implemented("report_get_profit_loss", "M5"))
}

#[tauri::command]
fn report_get_cash_flow(
    #[allow(unused_variables)] req: ReportRangeRequest,
) -> IpcResult<serde_json::Value> {
    Err(not_implemented("report_get_cash_flow", "M5"))
}

#[tauri::command]
fn report_get_balance_sheet(
    #[allow(unused_variables)] req: BalanceSheetRequest,
) -> IpcResult<serde_json::Value> {
    Err(not_implemented("report_get_balance_sheet", "M5"))
}

#[tauri::command]
fn backup_export_archive(
    #[allow(unused_variables)] req: BackupExportRequest,
) -> IpcResult<serde_json::Value> {
    Err(not_implemented("backup_export_archive", "M6"))
}

#[tauri::command]
fn backup_inspect_archive(
    #[allow(unused_variables)] req: BackupArchiveRequest,
) -> IpcResult<serde_json::Value> {
    Err(not_implemented("backup_inspect_archive", "M6"))
}

#[tauri::command]
fn backup_restore_archive(
    #[allow(unused_variables)] req: BackupArchiveRequest,
) -> IpcResult<serde_json::Value> {
    Err(not_implemented("backup_restore_archive", "M6"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("KasirHPP needs an app data directory");
            std::fs::create_dir_all(&data_dir)?;
            let db_path = data_dir.join("kasirhpp.db");
            let mut conn = migrate::open_database(&db_path)?;
            let version = migrate::run_migrations(&mut conn)?;
            assert_eq!(version, 1, "KasirHPP schema version must be 1 in M1");
            app.manage(AppState {
                db: Mutex::new(conn),
                session: Mutex::new(None),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            onboarding_get_status,
            onboarding_complete_setup,
            auth_login_pin,
            license_get_status,
            license_activate_key,
            hpp_list_materials,
            hpp_upsert_material,
            hpp_list_categories,
            hpp_list_products,
            hpp_get_product,
            hpp_upsert_product_recipe,
            purchase_create,
            purchase_list,
            purchase_get,
            purchase_material_price_history,
            expense_create,
            expense_list,
            expense_list_accounts,
            expense_templates_list,
            pos_commit_sale,
            printer_print_receipt,
            report_get_profit_loss,
            report_get_cash_flow,
            report_get_balance_sheet,
            backup_export_archive,
            backup_inspect_archive,
            backup_restore_archive,
        ])
        .run(tauri::generate_context!())
        .expect("error while running KasirHPP");
}
