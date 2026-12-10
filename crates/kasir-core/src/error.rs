use std::fmt;

#[derive(Debug)]
pub enum CoreError {
    UnbalancedJournal { debit_total: i64, credit_total: i64 },
    InvalidJournalLine(String),
    InvalidPin(String),
    InvalidInput(String),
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
