// Double-entry ledger. Validation runs before any write, and posting runs
// inside one transaction, so a journal is either fully recorded or absent.

use crate::CoreError;

pub struct JournalLine {
    pub account_code: String,
    pub debit: i64,
    pub credit: i64,
    pub memo: Option<String>,
}

impl JournalLine {
    pub fn debit(account_code: &str, amount: i64) -> Self {
        Self { account_code: account_code.to_string(), debit: amount, credit: 0, memo: None }
    }

    pub fn credit(account_code: &str, amount: i64) -> Self {
        Self { account_code: account_code.to_string(), debit: 0, credit: amount, memo: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalSource {
    Onboarding,
    Purchase,
    Expense,
    Sale,
    SaleVoid,
    CapitalTransfer,
}

impl JournalSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            JournalSource::Onboarding => "ONBOARDING",
            JournalSource::Purchase => "PURCHASE",
            JournalSource::Expense => "EXPENSE",
            JournalSource::Sale => "SALE",
            JournalSource::SaleVoid => "SALE_VOID",
            JournalSource::CapitalTransfer => "CAPITAL_TRANSFER",
        }
    }
}

pub fn validate_balanced(lines: &[JournalLine]) -> Result<(), CoreError> {
    if lines.is_empty() {
        return Err(CoreError::InvalidJournalLine(
            "journal must contain at least one line".to_string(),
        ));
    }
    let mut debit_total: i64 = 0;
    let mut credit_total: i64 = 0;
    for line in lines {
        if line.account_code.trim().is_empty() {
            return Err(CoreError::InvalidJournalLine(
                "journal line account code must not be empty".to_string(),
            ));
        }
        if line.debit < 0 || line.credit < 0 {
            return Err(CoreError::InvalidJournalLine(format!(
                "journal line for account {} has a negative amount",
                line.account_code
            )));
        }
        // The schema CHECK enforces the same rule; rejecting here keeps the
        // error typed instead of surfacing a raw constraint failure.
        if !(line.debit > 0 && line.credit == 0 || line.credit > 0 && line.debit == 0) {
            return Err(CoreError::InvalidJournalLine(format!(
                "journal line for account {} must have exactly one side greater than zero",
                line.account_code
            )));
        }
        debit_total = debit_total.saturating_add(line.debit);
        credit_total = credit_total.saturating_add(line.credit);
    }
    if debit_total == 0 || credit_total == 0 || debit_total != credit_total {
        return Err(CoreError::UnbalancedJournal { debit_total, credit_total });
    }
    Ok(())
}

pub fn insert_journal(
    tx: &rusqlite::Transaction,
    source: JournalSource,
    source_id: &str,
    entry_date: &str,
    description: &str,
    created_by: &str,
    lines: &[JournalLine],
) -> Result<String, CoreError> {
    validate_balanced(lines)?;
    let header_id = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO journal_headers (id, entry_date, source_type, source_id, description, created_by) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![header_id, entry_date, source.as_str(), source_id, description, created_by],
    )?;
    for line in lines {
        tx.execute(
            "INSERT INTO journal_lines (id, journal_id, account_code, debit_amount, credit_amount, memo) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                uuid::Uuid::new_v4().to_string(),
                header_id,
                line.account_code,
                line.debit,
                line.credit,
                line.memo,
            ],
        )?;
    }
    Ok(header_id)
}

pub fn post_journal(
    conn: &mut rusqlite::Connection,
    source: JournalSource,
    source_id: &str,
    entry_date: &str,
    description: &str,
    created_by: &str,
    lines: &[JournalLine],
) -> Result<String, CoreError> {
    let tx = conn.transaction()?;
    let header_id = insert_journal(&tx, source, source_id, entry_date, description, created_by, lines)?;
    tx.commit()?;
    Ok(header_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrate::{open_database, run_migrations};

    fn test_db() -> rusqlite::Connection {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("kasirhpp.db");
        // Keep the tempdir alive for the life of the test by leaking it; the
        // OS reclaims the temp directory and the file is test-only either way.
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

    #[test]
    fn balanced_journal_posts_and_reads_back() {
        let mut conn = test_db();
        let lines = vec![JournalLine::debit("1101", 50_000), JournalLine::credit("3101", 50_000)];
        let header_id = post_journal(
            &mut conn,
            JournalSource::Onboarding,
            "onb-1",
            "2026-12-10",
            "Opening balance",
            "user-1",
            &lines,
        )
        .expect("post balanced journal");
        assert_eq!(count(&conn, "journal_headers"), 1);
        assert_eq!(count(&conn, "journal_lines"), 2);
        let (source_type, source_id): (String, String) = conn
            .query_row(
                "SELECT source_type, source_id FROM journal_headers WHERE id = ?1",
                rusqlite::params![header_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("read header back");
        assert_eq!(source_type, "ONBOARDING");
        assert_eq!(source_id, "onb-1");
        let debit_total: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(debit_amount), 0) FROM journal_lines WHERE journal_id = ?1",
                rusqlite::params![header_id],
                |row| row.get(0),
            )
            .expect("read debit total");
        assert_eq!(debit_total, 50_000);
    }

    #[test]
    fn unbalanced_journal_rejected_and_writes_nothing() {
        let mut conn = test_db();
        let lines = vec![JournalLine::debit("1101", 50_000), JournalLine::credit("3101", 40_000)];
        let err = post_journal(
            &mut conn,
            JournalSource::Purchase,
            "pur-1",
            "2026-12-10",
            "Unbalanced",
            "user-1",
            &lines,
        )
        .expect_err("unbalanced journal must be rejected");
        match err {
            CoreError::UnbalancedJournal { debit_total, credit_total } => {
                assert_eq!(debit_total, 50_000);
                assert_eq!(credit_total, 40_000);
            }
            other => panic!("expected UnbalancedJournal, got {other:?}"),
        }
        assert_eq!(count(&conn, "journal_headers"), 0);
        assert_eq!(count(&conn, "journal_lines"), 0);
    }

    #[test]
    fn invalid_lines_rejected() {
        let mut conn = test_db();
        let both_sides = vec![
            JournalLine { account_code: "1101".to_string(), debit: 1000, credit: 1000, memo: None },
            JournalLine::credit("3101", 1000),
        ];
        assert!(matches!(
            post_journal(&mut conn, JournalSource::Expense, "exp-1", "2026-12-10", "Both sides", "user-1", &both_sides),
            Err(CoreError::InvalidJournalLine(_))
        ));
        let both_zero = vec![
            JournalLine { account_code: "1101".to_string(), debit: 0, credit: 0, memo: None },
            JournalLine::credit("3101", 1000),
        ];
        assert!(matches!(
            post_journal(&mut conn, JournalSource::Expense, "exp-2", "2026-12-10", "Both zero", "user-1", &both_zero),
            Err(CoreError::InvalidJournalLine(_))
        ));
        let negative = vec![JournalLine::debit("1101", -1000), JournalLine::credit("3101", 1000)];
        assert!(matches!(
            post_journal(&mut conn, JournalSource::Expense, "exp-3", "2026-12-10", "Negative", "user-1", &negative),
            Err(CoreError::InvalidJournalLine(_))
        ));
        assert_eq!(count(&conn, "journal_headers"), 0);
        assert_eq!(count(&conn, "journal_lines"), 0);
    }

    #[test]
    fn insert_journal_rolled_back_writes_nothing() {
        let mut conn = test_db();
        {
            let tx = conn.transaction().expect("open transaction");
            let lines = vec![JournalLine::debit("1101", 50_000), JournalLine::credit("3101", 50_000)];
            insert_journal(
                &tx,
                JournalSource::Onboarding,
                "onb-rollback",
                "2026-12-10",
                "Rolled back onboarding",
                "user-1",
                &lines,
            )
            .expect("insert journal inside transaction");
            // No commit: dropping the transaction rolls it back, which is how
            // a failed onboarding step must leave no partial journal behind.
        }
        assert_eq!(count(&conn, "journal_headers"), 0);
        assert_eq!(count(&conn, "journal_lines"), 0);
    }

    #[test]
    fn insert_journal_committed_writes_rows() {
        let mut conn = test_db();
        {
            let tx = conn.transaction().expect("open transaction");
            let lines = vec![JournalLine::debit("1101", 25_000), JournalLine::credit("3101", 25_000)];
            insert_journal(
                &tx,
                JournalSource::CapitalTransfer,
                "cap-1",
                "2026-12-10",
                "Capital",
                "user-1",
                &lines,
            )
            .expect("insert journal inside transaction");
            tx.commit().expect("commit transaction");
        }
        assert_eq!(count(&conn, "journal_headers"), 1);
        assert_eq!(count(&conn, "journal_lines"), 2);
    }
}
