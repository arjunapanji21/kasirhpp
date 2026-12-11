use std::fmt;

#[derive(Debug)]
pub enum CoreError {
    UnbalancedJournal { debit_total: i64, credit_total: i64 },
    InvalidJournalLine(String),
    InvalidPin(String),
    InvalidInput(String),
    // Cash tendered at checkout is below the grand total (DESIGN.md §3.2
    // INSUFFICIENT_PAYMENT). Carries both sides so the IPC boundary can
    // report the shortfall instead of a generic constraint error.
    InsufficientPayment { required: i64, tendered: i64 },
    // Thermal printing has no delivery transport in this build (no
    // Bluetooth adapter, no native plugin), so a print attempt reports
    // the printer as unavailable instead of faking success.
    PrinterUnavailable(String),
    // A license key that fails format, signature, or payload checks
    // (DESIGN.md §3.2 INVALID_LICENSE_SIGNATURE).
    InvalidLicense(String),
    // A Pro-only action attempted on the Free tier (DESIGN.md §3.2
    // PRO_LICENSE_REQUIRED).
    ProLicenseRequired(String),
    // A backup file that is not a backup, decrypts wrong, or fails its
    // manifest SHA-256 / schema checks (DESIGN.md §3.2
    // BACKUP_CORRUPT_OR_WRONG_PASSWORD).
    BackupCorrupt(String),
    // A backup operation that fails for another reason (IO, ZIP, key
    // derivation). Mapped to DB_CONSTRAINT_ERROR at the IPC boundary,
    // following the codebase convention for operational failures.
    BackupFailed(String),
    Database(rusqlite::Error),
    Migration(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::UnbalancedJournal { debit_total, credit_total } => write!(
                f,
                "unbalanced journal: debit total {debit_total} does not equal credit total {credit_total}"
            ),
            CoreError::InvalidJournalLine(msg) => write!(f, "invalid journal line: {msg}"),
            CoreError::InvalidPin(msg) => write!(f, "invalid PIN: {msg}"),
            CoreError::InvalidInput(msg) => write!(f, "invalid input: {msg}"),
            CoreError::InsufficientPayment { required, tendered } => write!(
                f,
                "insufficient payment: tendered {tendered} is less than required {required}"
            ),
            CoreError::PrinterUnavailable(msg) => write!(f, "printer unavailable: {msg}"),
            CoreError::InvalidLicense(msg) => write!(f, "invalid license: {msg}"),
            CoreError::ProLicenseRequired(msg) => write!(f, "pro license required: {msg}"),
            CoreError::BackupCorrupt(msg) => write!(f, "backup corrupt or wrong password: {msg}"),
            CoreError::BackupFailed(msg) => write!(f, "backup failed: {msg}"),
            CoreError::Database(err) => write!(f, "database error: {err}"),
            CoreError::Migration(msg) => write!(f, "migration error: {msg}"),
        }
    }
}

impl std::error::Error for CoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CoreError::Database(err) => Some(err),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for CoreError {
    fn from(err: rusqlite::Error) -> Self {
        CoreError::Database(err)
    }
}
