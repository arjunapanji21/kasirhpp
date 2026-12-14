// KasirHPP Tauri v2 app shell (M1) — library target.
// The binary (main.rs) is a thin wrapper calling run(). The lib target
// exists because `tauri android build` runs `cargo build --lib`: without
// src/lib.rs the Android build fails with "no library targets found".
// Owns the IPC boundary (DESIGN.md §3.2), the SQLite lifecycle, and the
// onboarding flow. Business rules live in kasir-core; this file only routes,
// validates input shape, and guards roles and tiers.
// M1 scope: database init and onboarding are real. M2 (HPP and recipes) is
// real as well, and so are M3 (purchase receipts and operational expenses),
// M4 (POS checkout, void, and thermal receipt printing), M5 (financial
// reports from journal lines), and M6 (backup & restore, licensing, staff
// PIN management). Nothing returns NOT_IMPLEMENTED except the onboarding
// sample-data toggle, which the docs never define.

use kasir_core::{
    auth, backup, catalog, ledger, license, migrate, pdf, purchases, receipt, reports, sales,
    staff, CoreError, BackupExportInfo, BackupManifest, BackupRestoreInfo, ExpenseAccount,
    ExpenseTemplate, JournalLine, JournalSource, LicensePayload, OperationalExpense,
    OperationalExpenseInput, PosProduct, PriceHistoryEntry, ProductRecipeInput, ProductWithHpp,
    PurchaseReceiptDetail, PurchaseReceiptInput, PurchaseReceiptSummary, RawMaterial,
    RawMaterialInput, SaleCheckoutInput, SaleDetail, SaleSummary, StaffUser,
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;
use tauri::Manager;

const MAX_STAFF_FREE: i64 = 1;
const MAX_STAFF_PRO: i64 = 10;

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
        CoreError::InsufficientPayment { required, tendered } => IpcError {
            code: IpcErrorCode::InsufficientPayment,
            message: format!(
                "Uang tunai kurang Rp {} dari total Rp {}.",
                required - tendered,
                required
            ),
        },
        CoreError::PrinterUnavailable(message) => IpcError {
            code: IpcErrorCode::PrinterDisconnected,
            message,
        },
        CoreError::InvalidLicense(message) => IpcError {
            code: IpcErrorCode::InvalidLicenseSignature,
            message,
        },
        CoreError::ProLicenseRequired(message) => IpcError {
            code: IpcErrorCode::ProLicenseRequired,
            message,
        },
        CoreError::BackupCorrupt(message) => IpcError {
            code: IpcErrorCode::BackupCorruptOrWrongPassword,
            message,
        },
        CoreError::BackupFailed(message) => db_error(message),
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
// OperationalExpenseInput from kasir-core (purchases.rs), and
// SaleCheckoutInput from kasir-core (sales.rs), so the IPC boundary and
// the engine share one shape.

/// Request body for voiding a sale (FR-POS-04, P1). A reason is mandatory
/// and is stored on the sale row; the sale is never deleted.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoidSaleRequest {
    pub sale_id: String,
    pub reason: String,
}

/// Result of a (re)print attempt. `printed` is true only when the bytes
/// were handed to a connected printer; with no printer configured or
/// reachable the command fails with PRINTER_DISCONNECTED instead.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintResult {
    pub printed: bool,
    pub receipt_number: String,
    pub byte_count: i64,
}

/// Shareable plain-text receipt (digital fallback when no printer is
/// available). The frontend shares this with navigator.share and falls
/// back to the clipboard.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptTextResult {
    pub sale_id: String,
    pub receipt_number: String,
    pub paper_width_mm: i64,
    pub text: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintReceiptRequest {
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
    pub destination_uri: String,
    pub custom_password: Option<String>,
    /// True = portable export (recovery-seed key, no password). False =
    /// password-protected export (default, recommended).
    #[serde(default)]
    pub is_portable: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupArchiveRequest {
    pub source_uri: String,
    pub custom_password: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupExportResult {
    pub file_name: String,
    pub sha256: String,
    pub exported_at: String,
    pub record_counts: std::collections::BTreeMap<String, i64>,
    pub is_portable: bool,
    /// Product photos copied into the archive (M9).
    pub photo_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifestInfo {
    pub schema_version: i64,
    pub app_version: String,
    pub exported_at: String,
    pub store_name: String,
    pub is_portable: bool,
    pub record_counts: std::collections::BTreeMap<String, i64>,
    /// Product photos stored in the archive (M9). 0 for old backups.
    pub photo_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRestoreResult {
    pub restored_at: String,
    pub store_name: String,
    pub record_counts: std::collections::BTreeMap<String, i64>,
    pub rollback_file: Option<String>,
    /// Product photos extracted back into the app data dir (M9).
    pub photo_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupHistoryRow {
    pub id: String,
    pub action_type: String,
    pub file_name: String,
    pub sha256_checksum: String,
    pub is_password_protected: bool,
    pub created_at: String,
    pub performed_by_name: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupStatus {
    pub last_backup_at: Option<String>,
    pub days_since_backup: Option<i64>,
    pub needs_reminder: bool,
    pub history: Vec<BackupHistoryRow>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaffCreateRequest {
    pub full_name: String,
    pub pin: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaffSetActiveRequest {
    pub user_id: String,
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaffChangePinRequest {
    pub user_id: String,
    pub new_pin: String,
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
    // allows it. Cashier sessions land in M6.
    pub session: Mutex<Option<SessionContext>>,
    // Full path of the live SQLite file. Needed by restore: the
    // connection is swapped for a placeholder while the file is
    // replaced on disk, then reopened.
    pub db_path: PathBuf,
    // The activated Pro license, if any (None = Free tier).
    pub license: Mutex<Option<StoredLicense>>,
    // Per-user PIN lockout counters (DESIGN.md §5.1). In-memory only —
    // a restart clears them; see auth.rs for the rationale.
    pub pin_lockouts: Mutex<HashMap<String, auth::PinLockout>>,
}

/// The license key as stored on this device, together with the verified
/// payload and the activation time. This file is the local stand-in for
/// the Android Keystore seal (FR-LIC-02): on a real device the license
/// would be sealed in the Keystore; the file lives in the app data dir
/// here. It contains the public key string, not a secret — but deleting
/// it deactivates Pro, so the file is treated as device state.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredLicense {
    pub key: String,
    pub payload: LicensePayload,
    pub activated_at: String,
}

/// "PRO" when a valid license is stored, otherwise "FREE".
fn current_tier(state: &AppState) -> &'static str {
    match state.license.lock() {
        Ok(guard) if guard.is_some() => "PRO",
        _ => "FREE",
    }
}

fn license_file_path(state: &AppState) -> PathBuf {
    state
        .db_path
        .parent()
        .map(|parent| parent.join("license.json"))
        .unwrap_or_else(|| PathBuf::from("license.json"))
}

/// Load the stored license at startup. Any problem (missing file,
/// tampered payload, bad signature) means Free — the app never refuses
/// to start over a license file.
fn load_stored_license(path: &PathBuf) -> Option<StoredLicense> {
    let text = std::fs::read_to_string(path).ok()?;
    let stored: StoredLicense = serde_json::from_str(&text).ok()?;
    match license::verify_license_embedded(&stored.key) {
        Ok(payload) if payload.license_id == stored.payload.license_id => {
            Some(StoredLicense { key: stored.key, payload, activated_at: stored.activated_at })
        }
        _ => None,
    }
}

fn save_stored_license(path: &PathBuf, stored: &StoredLicense) -> Result<(), CoreError> {
    let text = serde_json::to_string_pretty(stored)
        .map_err(|err| CoreError::BackupFailed(format!("license file encoding failed: {err}")))?;
    std::fs::write(path, text)
        .map_err(|err| CoreError::BackupFailed(format!("license file write failed: {err}")))?;
    Ok(())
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
// hpp_*, purchase_*, expense_*, report_*, backup_* and staff_* are
// Owner-only. The guard is real today for any stored session; the stored
// session itself only exists after onboarding or PIN login. There is
// still no mandatory login gate on app launch — that is a v1.0 gap,
// recorded in PROJECT_PLAN.md M6.
//
// The pos_* commands (pos_commit_sale, pos_list_products,
// pos_list_categories, pos_list_sales, pos_get_sale, printer_*) carry no
// guard: POS is the Cashier's job, and their payloads contain no cost
// data (pos_list_products returns PosProduct, which has no HPP field).
// The pure check below is unit-tested so a future edit that gates a
// pos_* command by mistake fails a test instead of breaking the
// cashier's POS silently.
// ---------------------------------------------------------------------------

/// Pure role check behind `require_owner`, kept free of Tauri types so
/// it can be unit-tested: a stored Cashier session is rejected, an
/// Owner session and a missing session (single-owner device, M1 flow)
/// are allowed.
fn check_owner_role(session: &Option<SessionContext>, area: &str) -> Result<(), IpcError> {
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

fn require_owner(state: &tauri::State<AppState>, area: &str) -> Result<(), IpcError> {
    let session = state
        .session
        .lock()
        .map_err(|_| db_error("Session lock is unavailable. Restart the app and try again."))?;
    check_owner_role(&session, area)
}

// Who a mutating command is recorded as: the logged-in session user, or —
// on a single-owner device with no session — the Owner account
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

fn clear_session(state: &tauri::State<AppState>) {
    if let Ok(mut session) = state.session.lock() {
        *session = None;
    }
}

#[tauri::command]
fn auth_login_pin(
    state: tauri::State<AppState>,
    req: LoginPinRequest,
) -> IpcResult<SessionContext> {
    // Lockout first, before any PIN check: a locked keypad never even
    // verifies, so a brute force cannot spend attempts during the window.
    let now = Instant::now();
    {
        let lockouts = state.pin_lockouts.lock().map_err(|_| {
            db_error("PIN lockout state is unavailable. Restart the app and try again.")
        })?;
        if let Some(lockout) = lockouts.get(&req.user_id) {
            if lockout.is_locked(now) {
                return Err(IpcError {
                    code: IpcErrorCode::UnauthorizedPin,
                    message: format!(
                        "Terlalu banyak percobaan PIN yang salah. Coba lagi dalam {} detik.",
                        lockout.remaining_lockout_secs(now)
                    ),
                });
            }
        }
    }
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
            // Unknown or deactivated account: same generic message as a
            // wrong PIN, so a caller cannot tell which one it is.
            return Err(IpcError {
                code: IpcErrorCode::UnauthorizedPin,
                message: "PIN is incorrect.".to_string(),
            })
        }
        Err(e) => return Err(db_error(e)),
    };
    if !auth::verify_pin(&req.pin, &pin_hash) {
        // 5 consecutive failures lock the keypad for 30 seconds
        // (DESIGN.md §5.1). Failures during a lockout do not extend it.
        if let Ok(mut lockouts) = state.pin_lockouts.lock() {
            lockouts.entry(user_id.clone()).or_default().record_failure(now);
        }
        return Err(IpcError {
            code: IpcErrorCode::UnauthorizedPin,
            message: "PIN is incorrect.".to_string(),
        });
    }
    if let Ok(mut lockouts) = state.pin_lockouts.lock() {
        lockouts.entry(user_id.clone()).or_default().record_success();
    }
    let session = SessionContext {
        user_id,
        full_name,
        role,
        tier: current_tier(&state).to_string(),
    };
    set_session(&state, session.clone());
    ok(session)
}

/// End the current session. Used by the Settings session section so a
/// Cashier can hand the device back to the Owner without restarting.
#[tauri::command]
fn auth_logout(state: tauri::State<AppState>) -> IpcResult<bool> {
    clear_session(&state);
    ok(true)
}

// ---------------------------------------------------------------------------
// Licensing (M6, real): offline Ed25519 activation (FR-LIC-01..03).
// Verification uses the TEST public key (license.rs) until the owner
// generates and embeds the production keypair at release time.
// ---------------------------------------------------------------------------

#[tauri::command]
fn license_get_status(state: tauri::State<AppState>) -> IpcResult<LicenseStatus> {
    let is_pro = current_tier(&state) == "PRO";
    let stored = state
        .license
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    match stored {
        Some(stored) if is_pro => ok(LicenseStatus {
            tier: "PRO".to_string(),
            license_id: Some(stored.payload.license_id),
            holder_name: Some(stored.payload.holder),
            activated_at: Some(stored.activated_at),
            max_staff_accounts: MAX_STAFF_PRO,
        }),
        _ => ok(LicenseStatus {
            tier: "FREE".to_string(),
            license_id: None,
            holder_name: None,
            activated_at: None,
            max_staff_accounts: MAX_STAFF_FREE,
        }),
    }
}

#[tauri::command]
fn license_activate_key(
    state: tauri::State<AppState>,
    req: LicenseActivateRequest,
) -> IpcResult<LicenseStatus> {
    require_owner(&state, "Aktivasi lisensi")?;
    let key = req.license_key.trim().to_string();
    let payload = license::verify_license_embedded(&key).map_err(core_error)?;
    let conn = lock_db(&state)?;
    let activated_at = now_iso(&conn)?;
    let stored = StoredLicense { key, payload, activated_at: activated_at.clone() };
    let path = license_file_path(&state);
    save_stored_license(&path, &stored).map_err(core_error)?;
    if let Ok(mut guard) = state.license.lock() {
        *guard = Some(stored.clone());
    }
    ok(LicenseStatus {
        tier: "PRO".to_string(),
        license_id: Some(stored.payload.license_id),
        holder_name: Some(stored.payload.holder),
        activated_at: Some(stored.activated_at),
        max_staff_accounts: MAX_STAFF_PRO,
    })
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
// Product photos (M9). Photos are Owner-managed: set/remove are
// Owner-only, but reading is open to every role — the photo is shown on
// the POS screen itself, so it is display data, not a secret. The
// cashier POS catalog gap flagged in M9 (cashier could read photos but
// not list products) is fixed in M10 by `pos_list_products`.
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductPhotoUploadRequest {
    pub product_id: String,
    pub mime_type: String,
    /// Base64 of the (frontend-downscaled) JPEG/PNG bytes, without any
    /// data-URL prefix.
    pub base64: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductPhotoData {
    pub mime_type: String,
    /// Ready to use as an <img> src.
    pub data_url: String,
}

#[tauri::command]
fn product_set_photo(
    state: tauri::State<AppState>,
    req: ProductPhotoUploadRequest,
) -> IpcResult<ProductWithHpp> {
    require_owner(&state, "HPP, bahan baku, dan resep")?;
    let mut conn = lock_db(&state)?;
    let photos_dir = kasir_core::photos_dir_for(&state.db_path);
    let product = kasir_core::set_product_photo(
        &mut conn,
        &photos_dir,
        &req.product_id,
        &req.mime_type,
        &req.base64,
    )
    .map_err(core_error)?;
    ok(product)
}

#[tauri::command]
fn product_remove_photo(
    state: tauri::State<AppState>,
    product_id: String,
) -> IpcResult<ProductWithHpp> {
    require_owner(&state, "HPP, bahan baku, dan resep")?;
    let mut conn = lock_db(&state)?;
    let photos_dir = kasir_core::photos_dir_for(&state.db_path);
    let product =
        kasir_core::remove_product_photo(&mut conn, &photos_dir, &product_id).map_err(core_error)?;
    ok(product)
}

#[tauri::command]
fn product_photo_data(
    state: tauri::State<AppState>,
    product_id: String,
) -> IpcResult<ProductPhotoData> {
    // No require_owner: cashiers must see photos on the POS screen.
    let conn = lock_db(&state)?;
    let photos_dir = kasir_core::photos_dir_for(&state.db_path);
    let (mime_type, base64) =
        kasir_core::product_photo_data(&conn, &photos_dir, &product_id).map_err(core_error)?;
    ok(ProductPhotoData {
        mime_type: mime_type.clone(),
        data_url: format!("data:{mime_type};base64,{base64}"),
    })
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

/// Commit a sale at the POS (FR-POS-01..03, M4). Both Owner and Cashier
/// sessions may sell — POS is the Cashier's job, so `require_owner` does
/// NOT apply here (DESIGN.md §1.2). The sale is atomic in kasir-core:
/// sale + items, recipe stock deduction, HPP snapshot, balanced journals,
/// and idempotency on `client_request_id`.
#[tauri::command]
fn pos_commit_sale(state: tauri::State<AppState>, req: SaleCheckoutInput) -> IpcResult<SaleDetail> {
    let mut conn = lock_db(&state)?;
    let cashier = resolve_actor(&state, &conn)?;
    let sale = sales::commit_sale(&mut conn, &req, &cashier).map_err(core_error)?;
    ok(sale)
}

/// Cashier-safe POS catalog (M10 fix for the latent M9 bug). The old
/// catalog call, `hpp_list_products`, is Owner-only, so a logged-in
/// cashier could not load the POS catalog at all. This command returns
/// `PosProduct` rows — id, name, selling price, availability, category,
/// photo — with no HPP, cost, recipe, or margin field anywhere in the
/// payload, so it carries no `require_owner` guard: Owner and Cashier
/// sessions may both call it. The Owner path keeps using the full
/// `hpp_list_products` list.
#[tauri::command]
fn pos_list_products(state: tauri::State<AppState>) -> IpcResult<Vec<PosProduct>> {
    let conn = lock_db(&state)?;
    let products = catalog::list_products_for_pos(&conn).map_err(core_error)?;
    ok(products)
}

/// Category chips for the POS catalog filter (M10). Categories carry no
/// cost data (id + name only), but the existing `hpp_list_categories`
/// is Owner-only, so the cashier catalog load failed on it too.
/// Same open pattern as `pos_list_products`.
#[tauri::command]
fn pos_list_categories(
    state: tauri::State<AppState>,
) -> IpcResult<Vec<catalog::ProductCategory>> {
    let conn = lock_db(&state)?;
    let categories = catalog::list_categories(&conn).map_err(core_error)?;
    ok(categories)
}

/// Void a sale (FR-POS-04, P1). Owner only in M4; the cashier-with-Owner-
/// PIN override was planned for M6 but is out of M6 scope — it is a v1.0
/// follow-up (PROJECT_PLAN.md M6). Stock and journals are reversed from
/// the recorded movements; the sale is never deleted.
#[tauri::command]
fn pos_void_sale(state: tauri::State<AppState>, req: VoidSaleRequest) -> IpcResult<SaleDetail> {
    require_owner(&state, "Penjualan")?;
    let mut conn = lock_db(&state)?;
    let cashier = resolve_actor(&state, &conn)?;
    let sale = sales::void_sale(&mut conn, &req.sale_id, &req.reason, &cashier).map_err(core_error)?;
    ok(sale)
}

/// List sales, newest first (POS history). Both Owner and Cashier may
/// read; `limit` caps the rows returned (default 100, max 500).
#[tauri::command]
fn pos_list_sales(state: tauri::State<AppState>, limit: Option<i64>) -> IpcResult<Vec<SaleSummary>> {
    let conn = lock_db(&state)?;
    let limit = limit.unwrap_or(100).clamp(1, 500);
    let sales_list = sales::list_sales(&conn, limit).map_err(core_error)?;
    ok(sales_list)
}

/// One sale with its items, for the history detail view and reprint.
#[tauri::command]
fn pos_get_sale(state: tauri::State<AppState>, sale_id: String) -> IpcResult<SaleDetail> {
    let conn = lock_db(&state)?;
    let sale = sales::get_sale(&conn, &sale_id).map_err(core_error)?;
    ok(sale)
}

/// Build the ESC/POS receipt bytes for a stored sale and hand them to the
/// configured printer transport (FR-PRT-01..02). With no printer paired
/// this build has no transport, so it fails with PRINTER_DISCONNECTED
/// (DESIGN.md §3.2) instead of reporting a success that never happened.
/// The frontend offers Bagikan (printer_receipt_text) as the fallback.
#[tauri::command]
fn printer_print_receipt(
    state: tauri::State<AppState>,
    req: PrintReceiptRequest,
) -> IpcResult<PrintResult> {
    let conn = lock_db(&state)?;
    let data = receipt::build_receipt_data(&conn, &req.sale_id).map_err(core_error)?;
    let bytes = receipt::encode_escpos(&receipt::format_receipt_lines(&data));
    let byte_count = bytes.len() as i64;
    let config = receipt::read_printer_config(&conn).map_err(core_error)?;
    receipt::deliver_receipt_bytes(&bytes, &config).map_err(core_error)?;
    ok(PrintResult { printed: true, receipt_number: data.receipt_number, byte_count })
}

/// Plain-text receipt for the digital share fallback (FR-PRT-02): the
/// frontend sends this with navigator.share, clipboard as fallback.
#[tauri::command]
fn printer_receipt_text(
    state: tauri::State<AppState>,
    req: PrintReceiptRequest,
) -> IpcResult<ReceiptTextResult> {
    let conn = lock_db(&state)?;
    let (data, text) = receipt::receipt_text_for_sale(&conn, &req.sale_id).map_err(core_error)?;
    ok(ReceiptTextResult {
        sale_id: req.sale_id,
        receipt_number: data.receipt_number,
        paper_width_mm: data.paper_width_mm,
        text,
    })
}

// ---------------------------------------------------------------------------
// Reports (M5, real). All report_* commands are Owner-only (DESIGN.md
// §1.2): a stored Cashier session is rejected at the boundary. Reports
// read journal lines only — the figures always reconcile with the ledger.
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportExportRequest {
    pub report_kind: String,
    pub start_date: String,
    pub end_date: String,
    pub as_of_date: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportExportResult {
    pub file_name: String,
    pub csv: String,
}

/// Request for a real PDF file (M7). The folder is a plain path the
/// Owner types in — same pattern as the backup destination (M6).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportPdfRequest {
    pub report_kind: String,
    pub start_date: String,
    pub end_date: String,
    pub as_of_date: String,
    pub destination_dir: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportPdfResult {
    pub file_name: String,
    pub file_path: String,
}

/// Store profile for the Settings "Toko" menu (M7). Read-only in this
/// build: editing the store profile has no command yet, and the UI says
/// so instead of faking an edit form.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreProfile {
    pub store_name: String,
    pub store_address: String,
    pub store_phone: String,
    pub receipt_footer: String,
    pub paper_width_mm: i64,
}

#[tauri::command]
fn report_get_profit_loss(
    state: tauri::State<AppState>,
    req: ReportRangeRequest,
) -> IpcResult<reports::ProfitLossReport> {
    require_owner(&state, "Laporan")?;
    let conn = lock_db(&state)?;
    let report = reports::profit_loss(&conn, &req.start_date, &req.end_date).map_err(core_error)?;
    ok(report)
}

#[tauri::command]
fn report_get_cash_flow(
    state: tauri::State<AppState>,
    req: ReportRangeRequest,
) -> IpcResult<reports::CashFlowReport> {
    require_owner(&state, "Laporan")?;
    let conn = lock_db(&state)?;
    let report = reports::cash_flow(&conn, &req.start_date, &req.end_date).map_err(core_error)?;
    ok(report)
}

#[tauri::command]
fn report_get_balance_sheet(
    state: tauri::State<AppState>,
    req: BalanceSheetRequest,
) -> IpcResult<reports::BalanceSheetReport> {
    require_owner(&state, "Laporan")?;
    let conn = lock_db(&state)?;
    let report = reports::balance_sheet(&conn, &req.as_of_date).map_err(core_error)?;
    ok(report)
}

#[tauri::command]
fn report_export_csv(
    state: tauri::State<AppState>,
    req: ReportExportRequest,
) -> IpcResult<ReportExportResult> {
    require_owner(&state, "Laporan")?;
    let conn = lock_db(&state)?;
    let csv = reports::export_csv(
        &conn,
        &req.report_kind,
        &req.start_date,
        &req.end_date,
        &req.as_of_date,
    )
    .map_err(core_error)?;
    // File name carries the period so the CSV stays tabular (no title
    // rows inside the file itself).
    let file_name = match req.report_kind.as_str() {
        "profit_loss" => format!(
            "kasirhpp-laba-rugi-{}_{}.csv",
            req.start_date, req.end_date
        ),
        "cash_flow" => format!(
            "kasirhpp-arus-kas-{}_{}.csv",
            req.start_date, req.end_date
        ),
        "balance_sheet" => format!("kasirhpp-neraca-{}.csv", req.as_of_date),
        _ => "kasirhpp-laporan.csv".to_string(),
    };
    ok(ReportExportResult { file_name, csv })
}

/// Write the current report as a real PDF file (M7, FR-FIN-04). The M5
/// "Cetak / Simpan PDF" button called window.print(), which does nothing
/// in the Android WebView — Arjuna reported it does not work. The PDF is
/// now hand-rolled in kasir-core (pdf.rs, no new crates) and written to
/// the folder the Owner chooses; the frontend shows the saved path.
#[tauri::command]
fn report_export_pdf(
    state: tauri::State<AppState>,
    req: ReportPdfRequest,
) -> IpcResult<ReportPdfResult> {
    require_owner(&state, "Laporan")?;
    let conn = lock_db(&state)?;
    let result = pdf::export_report_pdf(
        &conn,
        &req.report_kind,
        &req.start_date,
        &req.end_date,
        &req.as_of_date,
        &req.destination_dir,
    )
    .map_err(core_error)?;
    ok(ReportPdfResult {
        file_name: result.file_name,
        file_path: result.file_path,
    })
}

/// Store profile for the Settings "Toko" menu (M7). Owner-only.
#[tauri::command]
fn store_get_profile(state: tauri::State<AppState>) -> IpcResult<StoreProfile> {
    require_owner(&state, "Pengaturan")?;
    let conn = lock_db(&state)?;
    let profile = conn
        .query_row(
            "SELECT store_name, store_address, store_phone, receipt_footer, paper_width_mm \
             FROM store_settings WHERE id = 1",
            [],
            |row| {
                Ok(StoreProfile {
                    store_name: row.get(0)?,
                    store_address: row.get(1)?,
                    store_phone: row.get(2)?,
                    receipt_footer: row.get(3)?,
                    paper_width_mm: row.get(4)?,
                })
            },
        )
        .map_err(|e| db_error(e))?;
    ok(profile)
}

// ---------------------------------------------------------------------------
// Backup & restore (M6, real): AES-256-GCM .khpp.bak with SHA-256 manifest
// (FR-BAK-01..03). Restore verifies the manifest and the staged snapshot
// BEFORE touching the live database, and always keeps a pre-restore
// rollback copy (kasirhpp_pre_restore.db) — a failed restore leaves the
// current database untouched and reports the failure honestly.
// ---------------------------------------------------------------------------

/// Resolve the destination the user picked. A path ending in `.khpp.bak`
/// is used as the file name; anything else is treated as a directory and
/// a timestamped file name is generated inside it.
fn resolve_backup_destination(conn: &Connection, destination_uri: &str) -> Result<PathBuf, IpcError> {
    let raw = destination_uri.trim();
    if raw.is_empty() {
        return Err(db_error("Pilih lokasi tujuan untuk file backup."));
    }
    let path = PathBuf::from(raw);
    if path.extension().and_then(|ext| ext.to_str()) == Some("bak") {
        return Ok(path);
    }
    let stamp: String = conn
        .query_row("SELECT strftime('%Y%m%d_%H%M', 'now')", [], |row| row.get(0))
        .map_err(|e| db_error(e))?;
    Ok(path.join(format!("KasirHPP_Backup_{stamp}.khpp.bak")))
}

fn record_backup_history(
    conn: &Connection,
    action_type: &str,
    file_name: &str,
    sha256_checksum: &str,
    is_password_protected: bool,
    performed_by: &str,
) -> Result<(), IpcError> {
    conn.execute(
        "INSERT INTO backup_history (id, action_type, file_name, sha256_checksum, is_password_protected, performed_by)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            uuid::Uuid::new_v4().to_string(),
            action_type,
            file_name,
            sha256_checksum,
            if is_password_protected { 1 } else { 0 },
            performed_by,
        ],
    )
    .map_err(|e| db_error(e))?;
    Ok(())
}

#[tauri::command]
fn backup_export_archive(
    state: tauri::State<AppState>,
    req: BackupExportRequest,
) -> IpcResult<BackupExportResult> {
    require_owner(&state, "Backup & Restore")?;
    let mut conn = lock_db(&state)?;
    let dest = resolve_backup_destination(&conn, &req.destination_uri)?;
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| {
                db_error(format!("cannot create backup directory: {err}"))
            })?;
        }
    }
    let actor = resolve_actor(&state, &conn)?;
    // Portable means password-less by definition; a password-protected
    // export needs a real password, otherwise the archive would silently
    // fall back to the recovery seed.
    let password = if req.is_portable {
        None
    } else {
        match req.custom_password.as_deref() {
            Some(p) if !p.trim().is_empty() => Some(p),
            _ => {
                return Err(db_error(
                    "Masukkan kata sandi untuk backup, atau pilih ekspor portabel.",
                ))
            }
        }
    };
    let info: BackupExportInfo = backup::export_backup(
        &mut conn,
        &dest,
        password,
        Some(&kasir_core::photos_dir_for(&state.db_path)),
    )
    .map_err(core_error)?;
    let file_name = dest
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("backup.khpp.bak")
        .to_string();
    record_backup_history(
        &conn,
        "EXPORT",
        &file_name,
        &info.sha256_checksum,
        info.is_password_protected,
        &actor,
    )?;
    conn.execute(
        "UPDATE store_settings SET last_backup_at = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = 1",
        rusqlite::params![info.exported_at],
    )
    .map_err(|e| db_error(e))?;
    ok(BackupExportResult {
        file_name,
        sha256: info.sha256_checksum,
        exported_at: info.exported_at,
        record_counts: info.record_counts,
        is_portable: !info.is_password_protected,
        photo_count: info.photo_count,
    })
}

#[tauri::command]
fn backup_inspect_archive(
    state: tauri::State<AppState>,
    req: BackupArchiveRequest,
) -> IpcResult<BackupManifestInfo> {
    require_owner(&state, "Backup & Restore")?;
    let source = PathBuf::from(req.source_uri.trim());
    let manifest: BackupManifest =
        backup::inspect_backup(&source, req.custom_password.as_deref()).map_err(core_error)?;
    ok(BackupManifestInfo {
        schema_version: manifest.schema_version,
        app_version: manifest.app_version,
        exported_at: manifest.exported_at,
        store_name: manifest.store_name,
        is_portable: !manifest.is_password_protected,
        record_counts: manifest.record_counts,
        photo_count: manifest.photo_count,
    })
}

/// Reopen the live database after a restore (or after a failed restore
/// that rolled the file back). The connection is swapped in place, so
/// the app keeps working without a restart.
fn reopen_db(state: &tauri::State<AppState>) -> Result<(), IpcError> {
    let db_path = state.db_path.clone();
    let mut conn = migrate::open_database(&db_path).map_err(core_error)?;
    let version = migrate::run_migrations(&mut conn).map_err(core_error)?;
    if version != 1 {
        return Err(db_error(format!(
            "Restored database has schema version {version}, expected 1."
        )));
    }
    let mut guard = state.db.lock().map_err(|_| {
        db_error("Database lock is unavailable. Restart the app and try again.")
    })?;
    *guard = conn;
    Ok(())
}

#[tauri::command]
fn backup_restore_archive(
    state: tauri::State<AppState>,
    req: BackupArchiveRequest,
) -> IpcResult<BackupRestoreResult> {
    require_owner(&state, "Backup & Restore")?;
    let source = PathBuf::from(req.source_uri.trim());
    // 1. Verify manifest + integrity BEFORE touching the live database.
    //    A wrong password, a corrupt file, or a tampered manifest fails
    //    here and the live database is never even opened for writing.
    let manifest: BackupManifest =
        backup::inspect_backup(&source, req.custom_password.as_deref()).map_err(core_error)?;
    // 2. Checkpoint the WAL and park the live connection in memory, so
    //    the file on disk is free to be replaced.
    {
        let mut guard = state.db.lock().map_err(|_| {
            db_error("Database lock is unavailable. Restart the app and try again.")
        })?;
        let _ = guard.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            row.get::<_, i64>(2)
        });
        let parked = Connection::open_in_memory().map_err(|e| db_error(e))?;
        *guard = parked;
    }
    // 3. Swap the file (rollback copy first, inside the core).
    let db_path = state.db_path.clone();
    let outcome = backup::restore_backup_file(&db_path, &source, req.custom_password.as_deref());
    // 4. Reopen whatever is on disk now — the restored file on success,
    //    the rolled-back original on failure — so the app stays usable
    //    either way. The session is cleared: the restored database has
    //    its own users, and the previous session no longer applies.
    let reopened = reopen_db(&state);
    clear_session(&state);
    let info: BackupRestoreInfo = match outcome {
        Ok(info) => info,
        Err(err) => {
            let _ = reopened;
            return Err(core_error(err));
        }
    };
    reopened?;
    // 5. Record the import against the restored database's Owner, so
    //    the foreign key to users(id) holds.
    let file_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("backup.khpp.bak")
        .to_string();
    {
        let conn = lock_db(&state)?;
        let owner_id: Option<String> = conn
            .query_row(
                "SELECT id FROM users WHERE role = 'OWNER' ORDER BY created_at ASC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| db_error(e))?;
        if let Some(owner_id) = owner_id {
            record_backup_history(
                &conn,
                "IMPORT",
                &file_name,
                &manifest.sha256,
                manifest.is_password_protected,
                &owner_id,
            )?;
        }
    }
    ok(BackupRestoreResult {
        restored_at: info.restored_at,
        store_name: info.store_name,
        record_counts: info.record_counts,
        rollback_file: info.rollback_file,
        photo_count: info.photo_count,
    })
}

#[tauri::command]
fn backup_get_status(state: tauri::State<AppState>) -> IpcResult<BackupStatus> {
    require_owner(&state, "Backup & Restore")?;
    let conn = lock_db(&state)?;
    let last_backup_at: Option<String> = conn
        .query_row(
            "SELECT last_backup_at FROM store_settings WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| db_error(e))?
        .flatten();
    let days_since_backup: Option<i64> = match &last_backup_at {
        Some(at) => conn
            .query_row(
                "SELECT CAST(julianday('now') - julianday(?1) AS INTEGER)",
                rusqlite::params![at],
                |row| row.get(0),
            )
            .map_err(|e| db_error(e))?,
        None => None,
    };
    let needs_reminder = match days_since_backup {
        None => true,
        Some(days) => days >= backup::BACKUP_REMINDER_DAYS,
    };
    let mut stmt = conn.prepare(
        "SELECT bh.id, bh.action_type, bh.file_name, bh.sha256_checksum, bh.is_password_protected, bh.created_at, u.full_name
         FROM backup_history bh LEFT JOIN users u ON u.id = bh.performed_by
         ORDER BY bh.created_at DESC LIMIT 20",
    ).map_err(|e| db_error(e))?;
    let history = stmt
        .query_map([], |row| {
            Ok(BackupHistoryRow {
                id: row.get(0)?,
                action_type: row.get(1)?,
                file_name: row.get(2)?,
                sha256_checksum: row.get(3)?,
                is_password_protected: row.get::<_, i64>(4)? == 1,
                created_at: row.get(5)?,
                performed_by_name: row.get(6)?,
            })
        })
        .map_err(|e| db_error(e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| db_error(e))?;
    ok(BackupStatus {
        last_backup_at,
        days_since_backup,
        needs_reminder,
        history,
    })
}

// ---------------------------------------------------------------------------
// Staff (M6, real): Cashier accounts, Owner-only (FR-LIC-03). Free has no
// cashiers; Pro allows up to MAX_CASHIERS_PRO (10).
// ---------------------------------------------------------------------------

#[tauri::command]
fn staff_list_cashiers(state: tauri::State<AppState>) -> IpcResult<Vec<StaffUser>> {
    require_owner(&state, "Manajemen staf")?;
    let conn = lock_db(&state)?;
    let users = staff::list_cashiers(&conn).map_err(core_error)?;
    ok(users)
}

#[tauri::command]
fn staff_list_staff(state: tauri::State<AppState>) -> IpcResult<Vec<StaffUser>> {
    require_owner(&state, "Manajemen staf")?;
    let conn = lock_db(&state)?;
    let users = staff::list_staff(&conn).map_err(core_error)?;
    ok(users)
}

#[tauri::command]
fn staff_create_cashier(
    state: tauri::State<AppState>,
    req: StaffCreateRequest,
) -> IpcResult<StaffUser> {
    require_owner(&state, "Manajemen staf")?;
    let is_pro = current_tier(&state) == "PRO";
    if !is_pro {
        return Err(IpcError {
            code: IpcErrorCode::ProLicenseRequired,
            message: "Menambah kasir membutuhkan lisensi Pro. Aktifkan lisensi Pro terlebih dahulu.".to_string(),
        });
    }
    let mut conn = lock_db(&state)?;
    if !staff::can_add_cashier(&conn, true).map_err(core_error)? {
        return Err(db_error(format!(
            "Jumlah kasir sudah mencapai batas Pro ({} akun). Nonaktifkan akun kasir yang tidak dipakai sebelum menambah yang baru.",
            license::MAX_CASHIERS_PRO
        )));
    }
    let user = staff::create_cashier(&mut conn, &req.full_name, &req.pin).map_err(core_error)?;
    ok(user)
}

#[tauri::command]
fn staff_set_cashier_active(
    state: tauri::State<AppState>,
    req: StaffSetActiveRequest,
) -> IpcResult<StaffUser> {
    require_owner(&state, "Manajemen staf")?;
    let conn = lock_db(&state)?;
    let user = staff::set_cashier_active(&conn, &req.user_id, req.is_active).map_err(core_error)?;
    ok(user)
}

#[tauri::command]
fn staff_change_cashier_pin(
    state: tauri::State<AppState>,
    req: StaffChangePinRequest,
) -> IpcResult<StaffUser> {
    require_owner(&state, "Manajemen staf")?;
    let conn = lock_db(&state)?;
    let user = staff::change_cashier_pin(&conn, &req.user_id, &req.new_pin).map_err(core_error)?;
    ok(user)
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
            let license_path = db_path
                .parent()
                .map(|parent| parent.join("license.json"))
                .unwrap_or_else(|| PathBuf::from("license.json"));
            let stored_license = load_stored_license(&license_path);
            app.manage(AppState {
                db: Mutex::new(conn),
                session: Mutex::new(None),
                db_path,
                license: Mutex::new(stored_license),
                pin_lockouts: Mutex::new(HashMap::new()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            onboarding_get_status,
            onboarding_complete_setup,
            auth_login_pin,
            auth_logout,
            license_get_status,
            license_activate_key,
            hpp_list_materials,
            hpp_upsert_material,
            hpp_list_categories,
            hpp_list_products,
            hpp_get_product,
            hpp_upsert_product_recipe,
            product_set_photo,
            product_remove_photo,
            product_photo_data,
            purchase_create,
            purchase_list,
            purchase_get,
            purchase_material_price_history,
            expense_create,
            expense_list,
            expense_list_accounts,
            expense_templates_list,
            pos_commit_sale,
            pos_void_sale,
            pos_list_products,
            pos_list_categories,
            pos_list_sales,
            pos_get_sale,
            printer_print_receipt,
            printer_receipt_text,
            report_get_profit_loss,
            report_get_cash_flow,
            report_get_balance_sheet,
            report_export_csv,
            report_export_pdf,
            store_get_profile,
            backup_export_archive,
            backup_inspect_archive,
            backup_restore_archive,
            backup_get_status,
            staff_list_cashiers,
            staff_list_staff,
            staff_create_cashier,
            staff_set_cashier_active,
            staff_change_cashier_pin,
        ])
        .run(tauri::generate_context!())
        .expect("error while running KasirHPP");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(role: &str) -> Option<SessionContext> {
        Some(SessionContext {
            user_id: "user-1".to_string(),
            full_name: "Uji".to_string(),
            role: role.to_string(),
            tier: "FREE".to_string(),
        })
    }

    #[test]
    fn owner_session_passes_owner_guard() {
        assert!(check_owner_role(&session("OWNER"), "HPP, bahan baku, dan resep").is_ok());
    }

    #[test]
    fn cashier_session_is_rejected_by_owner_guard() {
        // M10: this is the guard that makes `hpp_list_products` fail
        // for a cashier — the bug was that POS used that command, not
        // that the guard itself was wrong.
        let err = check_owner_role(&session("CASHIER"), "HPP, bahan baku, dan resep")
            .expect_err("cashier must be rejected");
        assert!(matches!(err.code, IpcErrorCode::ForbiddenRole));
        assert!(err.message.contains("Kasir"));
    }

    #[test]
    fn missing_session_is_allowed_by_owner_guard() {
        // M1 single-owner-device behaviour, preserved: with no stored
        // session (app just launched, no login gate yet) the guard
        // allows the call instead of locking the Owner out.
        assert!(check_owner_role(&None, "HPP, bahan baku, dan resep").is_ok());
    }

    #[test]
    fn pos_catalog_commands_carry_no_owner_guard() {
        // The M10 fix only works if `pos_list_products` and
        // `pos_list_categories` never call `require_owner`. A Tauri
        // command cannot be invoked in a unit test (it needs a
        // `tauri::State`), so this test pins the wiring at the source
        // level: the two command bodies must not mention the guard.
        // The payload side is covered in kasir-core
        // (`pos_list_has_no_hpp_cost_or_margin_fields`).
        let source = include_str!("lib.rs");
        for command in ["fn pos_list_products", "fn pos_list_categories"] {
            let start = source.find(command).expect("pos command exists");
            let body = &source[start..source[start..].find("\n}\n").expect("command ends") + start];
            assert!(
                !body.contains("require_owner"),
                "{command} must not call require_owner, or a cashier cannot load the POS catalog"
            );
        }
    }
}
