// SQLite setup: connection pragmas from DATABASE.md section 1.1, then the
// verbatim migration files. Migrations run through execute_batch so the
// PRAGMA user_version = 1 line inside 001 applies as part of the script.

use crate::CoreError;

pub fn open_database(path: &std::path::Path) -> Result<rusqlite::Connection, CoreError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| {
                CoreError::Migration(format!("cannot create database directory: {err}"))
            })?;
        }
    }
    let conn = rusqlite::Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; \
         PRAGMA foreign_keys = ON; \
         PRAGMA busy_timeout = 5000; \
         PRAGMA synchronous = FULL; \
         PRAGMA temp_store = MEMORY; \
         PRAGMA cache_size = -16000;",
    )?;
    Ok(conn)
}

pub fn run_migrations(conn: &mut rusqlite::Connection) -> Result<i64, CoreError> {
    // 001+002 are idempotent (CREATE TABLE IF NOT EXISTS / INSERT OR
    // IGNORE) and 001 ends with PRAGMA user_version = 1, so they are
    // safe to re-run on every launch.
    conn.execute_batch(include_str!("../../../migrations/001_initial_schema.sql"))?;
    conn.execute_batch(include_str!("../../../migrations/002_seed_defaults.sql"))?;
    // 003 (M9, product photos) is additive and idempotent: ALTER TABLE
    // ADD COLUMN fails on a second run, so it is applied only when the
    // column is missing. user_version stays 1 on purpose — the column
    // is nullable and additive, so old .khpp.bak files (schema 1) keep
    // restoring and gain the column on reopen (see backup.rs).
    let has_photo_column: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('products') WHERE name = 'photo_path'",
        [],
        |row| row.get(0),
    )?;
    if has_photo_column == 0 {
        conn.execute_batch(include_str!("../../../migrations/003_product_photos.sql"))?;
    }
    let version = user_version(conn)?;
    if version != 1 {
        return Err(CoreError::Migration(format!(
            "expected PRAGMA user_version = 1 after migrations, got {version}"
        )));
    }
    Ok(version)
}

pub fn user_version(conn: &rusqlite::Connection) -> Result<i64, CoreError> {
    let version = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_and_seed_on_temp_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("kasirhpp.db");
        let mut conn = open_database(&path).expect("open database");
        assert_eq!(run_migrations(&mut conn).expect("run migrations"), 1);
        assert_eq!(user_version(&conn).expect("user version"), 1);

        let table_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
                [],
                |row| row.get(0),
            )
            .expect("count tables");
        assert_eq!(table_count, 17);

        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))
                .expect("count rows")
        };
        assert_eq!(count("accounts"), 15);
        assert_eq!(count("product_categories"), 3);
        assert_eq!(count("expense_templates"), 3);

        let integrity: String = conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .expect("integrity check");
        assert_eq!(integrity, "ok");

        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .expect("journal mode");
        assert_eq!(journal_mode, "wal");
    }

    #[test]
    fn migration_003_photo_column_is_additive_and_idempotent() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("kasirhpp.db");
        let mut conn = open_database(&path).expect("open database");
        // First run creates the column; user_version stays 1 on purpose
        // (M9: old backups keep restoring).
        assert_eq!(run_migrations(&mut conn).expect("run migrations"), 1);
        let has_photo: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('products') WHERE name = 'photo_path'",
                [],
                |row| row.get(0),
            )
            .expect("photo column check");
        assert_eq!(has_photo, 1);
        // Second run must not fail (ALTER TABLE ADD COLUMN would).
        assert_eq!(run_migrations(&mut conn).expect("run migrations again"), 1);
        assert_eq!(user_version(&conn).expect("user version"), 1);
    }
}
