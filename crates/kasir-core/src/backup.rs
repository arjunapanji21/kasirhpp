// Encrypted backup & restore (FR-BAK-01..03, DATABASE.md §4.2, DESIGN.md §5.1).
//
// Archive format (.khpp.bak):
//   magic "KHPPBAK1" (8 bytes) | salt (16) | nonce (12) | AES-256-GCM ciphertext
//   plaintext = ZIP archive containing `export_snapshot.db` + `manifest.json`
//     + `photos/<product_id>.jpg` for every product that has a photo (M9)
// manifest.json: {schema_version, app_version, exported_at, store_name,
//   sha256, record_counts, photo_count}
// The encryption key is 32 bytes from Argon2id over either the owner's
// custom backup password or, for the Standard 1-Tap Portable Backup, the
// built-in portable recovery seed below.
//
// PORTABLE RECOVERY SEED (production value embedded 2026-12-14):
// The portable mode is "an app-derived recovery key for seamless 1-tap
// restore across devices" (DATABASE.md §4.1,
// `com.kasirhpp.portable_backup_key`). The seed below is the vendor's
// production value, replacing the development placeholder. By design it
// lives inside the app, so a portable backup is only as secret as this
// string: anyone who extracts it from the app (or reads this source) can
// decrypt any portable backup. That is the documented trade-off of
// passwordless 1-tap restore; the Settings screen labels portable
// exports accordingly and the UI must keep warning that portable backups
// carry no password. Password-protected backups are NOT affected — their
// key comes only from the owner's password, which is never stored.
// Portable backups written by pre-release placeholder builds do not
// restore under this seed (no merchant build ever shipped the
// placeholder).
//
// Restore safety (DATABASE.md §4.2): the archive is decrypted and its
// manifest SHA-256 + schema version verified BEFORE the live database is
// touched; the current database is copied to `kasirhpp_pre_restore.db`
// first (DESIGN.md §5.1 calls the same file `pre_restore_rollback.db` —
// this module uses the DATABASE.md name); a failed restore copies the
// rollback back and reports the failure honestly.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use aes_gcm::aead::{Aead, AeadCore};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use argon2::Argon2;
use rand::rngs::OsRng;
use rand::RngCore;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::CoreError;

pub const BACKUP_MAGIC: &[u8; 8] = b"KHPPBAK1";
pub const CURRENT_SCHEMA_VERSION: i64 = 1;
pub const APP_VERSION: &str = "1.0.0";
/// FR-BAK-03: remind when no manual export has occurred in 7 days.
pub const BACKUP_REMINDER_DAYS: i64 = 7;

/// Production portable recovery seed (see the note at the top of this
/// file for the security trade-off of passwordless portable backups).
pub const PORTABLE_RECOVERY_SEED: &str = "khpp-portable-recovery-v1-32202c9f3ee0ad2432a9534f20090ed8463f809cbb96d2e0";

/// The 17 tables of the v1.0.0 schema, in creation order (DATABASE.md §3.1).
pub const BACKUP_TABLES: [&str; 17] = [
    "store_settings",
    "users",
    "accounts",
    "journal_headers",
    "journal_lines",
    "raw_materials",
    "product_categories",
    "products",
    "product_recipes",
    "purchase_receipts",
    "purchase_receipt_items",
    "expense_templates",
    "operational_expenses",
    "sales",
    "sale_items",
    "inventory_movements",
    "backup_history",
];

/// Integrity manifest stored inside every backup (DATABASE.md §4.2).
/// `sha256` covers the snapshot bytes only; `is_password_protected`
/// tells the UI whether to ask for a password before restoring.
/// `photo_count` (M9) is how many product photos are in the archive;
/// `#[serde(default)]` so backups written before M9 still parse (0).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifest {
    pub schema_version: i64,
    pub app_version: String,
    pub exported_at: String,
    pub store_name: String,
    pub sha256: String,
    pub record_counts: BTreeMap<String, i64>,
    pub is_password_protected: bool,
    #[serde(default)]
    pub photo_count: i64,
}

/// Result of a successful export (returned to the UI and to backup_history).
#[derive(Debug, Clone, Serialize)]
pub struct BackupExportInfo {
    pub file_name: String,
    pub sha256_checksum: String,
    pub is_password_protected: bool,
    pub exported_at: String,
    pub total_rows: i64,
    pub record_counts: BTreeMap<String, i64>,
    /// Product photos copied into the archive (M9). 0 for backups of
    /// products without photos, and for old archives.
    pub photo_count: i64,
}

/// Result of a successful restore (returned to the UI after verification).
/// `rollback_file` is the pre-restore copy kept on disk, so the user can
/// recover the previous database manually if anything looks wrong after
/// the restore.
#[derive(Debug, Clone, Serialize)]
pub struct BackupRestoreInfo {
    pub store_name: String,
    pub exported_at: String,
    pub restored_at: String,
    pub total_rows: i64,
    pub record_counts: BTreeMap<String, i64>,
    pub rollback_file: Option<String>,
    /// Product photos extracted back into the app data dir (M9).
    pub photo_count: i64,
}

fn now_iso(conn: &Connection) -> Result<String, CoreError> {
    let ts: String = conn.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
        [],
        |row| row.get(0),
    )?;
    Ok(ts)
}

/// Row counts for every schema table, from a live connection.
pub fn row_counts(conn: &Connection) -> Result<BTreeMap<String, i64>, CoreError> {
    let mut counts = BTreeMap::new();
    for table in BACKUP_TABLES {
        let n: i64 = conn.query_row(
            &format!("SELECT COUNT(*) FROM {table}"),
            [],
            |row| row.get(0),
        )?;
        counts.insert(table.to_string(), n);
    }
    Ok(counts)
}

fn total_rows(counts: &BTreeMap<String, i64>) -> i64 {
    counts.values().sum()
}

/// Argon2id key derivation (same parameters as the PIN hashes,
/// DESIGN.md §5.1). `secret` is the owner's password or the portable
/// recovery seed; `salt` is the random 16 bytes stored in the file.
fn derive_key(secret: &str, salt: &[u8; 16]) -> Result<[u8; 32], CoreError> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(secret.as_bytes(), salt, &mut key)
        .map_err(|err| CoreError::BackupFailed(format!("key derivation failed: {err}")))?;
    Ok(key)
}

/// Which key material an export/restore uses. `None` (or blank) means the
/// Standard 1-Tap Portable Backup; `Some(password)` means a
/// password-protected backup. A blank custom password is treated as
/// portable — the UI must not send one, this only keeps the core honest
/// about what it encrypted with.
fn key_secret(password: Option<&str>) -> (&str, bool) {
    match password {
        Some(p) if !p.trim().is_empty() => (p, true),
        _ => (PORTABLE_RECOVERY_SEED, false),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Open a database file read-only and verify it: `integrity_check` must
/// return exactly "ok", `user_version` must be the current schema, and
/// all 17 tables must be countable. Returns the row counts.
pub fn verify_database_file(path: &Path) -> Result<BTreeMap<String, i64>, CoreError> {
    if !path.exists() {
        return Err(CoreError::BackupCorrupt(
            "database file does not exist".to_string(),
        ));
    }
    let conn = Connection::open(path).map_err(|err| {
        CoreError::BackupCorrupt(format!("cannot open database file: {err}"))
    })?;
    conn.execute_batch("PRAGMA query_only = ON;").map_err(|err| {
        CoreError::BackupCorrupt(format!("cannot open database file read-only: {err}"))
    })?;
    let rows: Vec<String> = {
        let mut stmt = conn.prepare("PRAGMA integrity_check").map_err(|err| {
            CoreError::BackupCorrupt(format!("integrity check failed: {err}"))
        })?;
        let iter = stmt.query_map([], |row| row.get::<_, String>(0)).map_err(|err| {
            CoreError::BackupCorrupt(format!("integrity check failed: {err}"))
        })?;
        iter.collect::<Result<Vec<_>, _>>().map_err(|err| {
            CoreError::BackupCorrupt(format!("integrity check failed: {err}"))
        })?
    };
    if rows != ["ok".to_string()] {
        return Err(CoreError::BackupCorrupt(format!(
            "database integrity check failed: {}",
            rows.join("; ")
        )));
    }
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version != CURRENT_SCHEMA_VERSION {
        return Err(CoreError::BackupCorrupt(format!(
            "database schema version {version} is not supported (current: {CURRENT_SCHEMA_VERSION})"
        )));
    }
    row_counts(&conn)
}

/// Export the live database to a `.khpp.bak` file (FR-BAK-01).
/// The connection is checkpointed first so the snapshot has no pending
/// WAL frames, then `VACUUM INTO` produces the clean snapshot.
/// `photos_dir` (M9) is the app data dir's `photos/` folder: every
/// product photo it holds is copied into the archive (missing files are
/// skipped, never a failed export). Pass `None` only in tests that do
/// not exercise photos.
pub fn export_backup(
    conn: &Connection,
    out_path: &Path,
    password: Option<&str>,
    photos_dir: Option<&Path>,
) -> Result<BackupExportInfo, CoreError> {
    let (secret, is_password_protected) = key_secret(password);
    let exported_at = now_iso(conn)?;
    let store_name: String = conn.query_row(
        "SELECT store_name FROM store_settings WHERE id = 1",
        [],
        |row| row.get(0),
    )?;

    // Checkpoint so VACUUM INTO sees a clean database with no WAL frames.
    let _checkpointed: i64 = conn
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(2))
        .map_err(|err| CoreError::BackupFailed(format!("WAL checkpoint failed: {err}")))?;

    let tmp_dir = std::env::temp_dir()
        .join(format!("khpp-backup-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir).map_err(|err| {
        CoreError::BackupFailed(format!("cannot create temp directory: {err}"))
    })?;
    let result = export_backup_inner(
        conn,
        &tmp_dir,
        &store_name,
        &exported_at,
        is_password_protected,
        photos_dir,
    );
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let (zip_bytes, sha256, counts, photo_count) = result?;

    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let mut key = derive_key(secret, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|err| CoreError::BackupFailed(format!("encryption setup failed: {err}")))?;
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let ciphertext = cipher
        .encrypt(&nonce, zip_bytes.as_ref())
        .map_err(|err| CoreError::BackupFailed(format!("encryption failed: {err}")))?;
    key.zeroize();

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| {
                CoreError::BackupFailed(format!("cannot create output directory: {err}"))
            })?;
        }
    }
    let mut file_bytes = Vec::with_capacity(8 + 16 + 12 + ciphertext.len());
    file_bytes.extend_from_slice(BACKUP_MAGIC);
    file_bytes.extend_from_slice(&salt);
    file_bytes.extend_from_slice(&nonce);
    file_bytes.extend_from_slice(&ciphertext);
    std::fs::write(out_path, file_bytes)
        .map_err(|err| CoreError::BackupFailed(format!("cannot write backup file: {err}")))?;

    Ok(BackupExportInfo {
        file_name: out_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "KasirHPP_Backup.khpp.bak".to_string()),
        sha256_checksum: sha256,
        is_password_protected,
        exported_at,
        total_rows: total_rows(&counts),
        record_counts: counts,
        photo_count,
    })
}

fn export_backup_inner(
    conn: &Connection,
    tmp_dir: &Path,
    store_name: &str,
    exported_at: &str,
    is_password_protected: bool,
    photos_dir: Option<&Path>,
) -> Result<(Vec<u8>, String, BTreeMap<String, i64>, i64), CoreError> {
    let snapshot_path = tmp_dir.join("export_snapshot.db");
    let escaped = snapshot_path.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{escaped}'"))
        .map_err(|err| CoreError::BackupFailed(format!("VACUUM INTO failed: {err}")))?;
    let snapshot_bytes = std::fs::read(&snapshot_path).map_err(|err| {
        CoreError::BackupFailed(format!("cannot read snapshot file: {err}"))
    })?;
    let sha256 = sha256_hex(&snapshot_bytes);

    // Count rows from the snapshot itself, so the manifest describes the
    // file that is actually archived — not the live database.
    let counts = verify_database_file(&snapshot_path)?;

    // M9: collect product photos BEFORE the manifest is written, so the
    // manifest photo_count is exact. A photo file missing from disk
    // (deleted outside the app) is skipped, never a failed export.
    let mut photo_entries: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some(dir) = photos_dir {
        for (_product_id, file_name) in crate::photo::product_photo_paths(conn)? {
            if file_name.contains('/')
                || file_name.contains('\\')
                || file_name.contains("..")
            {
                continue;
            }
            if let Ok(bytes) = std::fs::read(dir.join(&file_name)) {
                photo_entries.push((file_name, bytes));
            }
        }
    }

    let manifest = BackupManifest {
        schema_version: CURRENT_SCHEMA_VERSION,
        app_version: APP_VERSION.to_string(),
        exported_at: exported_at.to_string(),
        store_name: store_name.to_string(),
        sha256: sha256.clone(),
        record_counts: counts.clone(),
        is_password_protected,
        photo_count: photo_entries.len() as i64,
    };
    let manifest_json = serde_json::to_vec(&manifest).map_err(|err| {
        CoreError::BackupFailed(format!("cannot serialize manifest: {err}"))
    })?;

    let mut zip_writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip_writer
        .start_file("export_snapshot.db", options)
        .map_err(|err| CoreError::BackupFailed(format!("cannot build archive: {err}")))?;
    zip_writer
        .write_all(&snapshot_bytes)
        .map_err(|err| CoreError::BackupFailed(format!("cannot build archive: {err}")))?;
    zip_writer
        .start_file("manifest.json", options)
        .map_err(|err| CoreError::BackupFailed(format!("cannot build archive: {err}")))?;
    zip_writer
        .write_all(&manifest_json)
        .map_err(|err| CoreError::BackupFailed(format!("cannot build archive: {err}")))?;
    for (file_name, bytes) in &photo_entries {
        zip_writer
            .start_file(format!("photos/{file_name}"), options)
            .map_err(|err| CoreError::BackupFailed(format!("cannot build archive: {err}")))?;
        zip_writer
            .write_all(bytes)
            .map_err(|err| CoreError::BackupFailed(format!("cannot build archive: {err}")))?;
    }
    let zip_bytes = zip_writer
        .finish()
        .map_err(|err| CoreError::BackupFailed(format!("cannot build archive: {err}")))?
        .into_inner();
    Ok((zip_bytes, sha256, counts, photo_entries.len() as i64))
}

/// Decrypt a backup file and validate its contents. Returns the raw
/// snapshot bytes, the manifest, and the product photo entries
/// (`photos/<file name>` → bytes, M9). Fails with BackupCorrupt — never
/// a partial result — when the file is not a backup, the password is
/// wrong, the manifest is missing, the SHA-256 does not match, or the
/// schema version is newer than this app understands. Photo entry names
/// are validated to plain file names; anything else is ignored, never
/// trusted as a path.
fn decrypt_backup(
    backup_path: &Path,
    password: Option<&str>,
) -> Result<(Vec<u8>, BackupManifest, Vec<(String, Vec<u8>)>), CoreError> {
    let corrupt = |msg: String| CoreError::BackupCorrupt(msg);
    let file_bytes = std::fs::read(backup_path).map_err(|_| {
        corrupt("backup file cannot be read".to_string())
    })?;
    if file_bytes.len() < 8 + 16 + 12 + 16 || file_bytes[..8] != *BACKUP_MAGIC {
        return Err(corrupt(
            "file is not a KasirHPP backup (.khpp.bak)".to_string(),
        ));
    }
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&file_bytes[8..24]);
    let nonce = Nonce::from_slice(&file_bytes[24..36]);
    let ciphertext = &file_bytes[36..];
    let (secret, _) = key_secret(password);
    let mut key = derive_key(secret, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| corrupt("backup is corrupt or the password is wrong".to_string()))?;
    let decrypted = cipher.decrypt(nonce, ciphertext);
    key.zeroize();
    let zip_bytes = decrypted
        .map_err(|_| corrupt("backup is corrupt or the password is wrong".to_string()))?;

    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(|_| {
        corrupt("backup archive is corrupt".to_string())
    })?;
    let manifest_json = {
        let mut file = archive.by_name("manifest.json").map_err(|_| {
            corrupt("backup archive has no manifest".to_string())
        })?;
        let mut buf = Vec::new();
        file.read_to_end(&mut buf).map_err(|_| {
            corrupt("backup manifest cannot be read".to_string())
        })?;
        buf
    };
    let manifest: BackupManifest = serde_json::from_slice(&manifest_json)
        .map_err(|_| corrupt("backup manifest is not valid".to_string()))?;
    if manifest.schema_version < 1 || manifest.schema_version > CURRENT_SCHEMA_VERSION {
        return Err(corrupt(format!(
            "backup schema version {} is not supported by this app (current: {})",
            manifest.schema_version, CURRENT_SCHEMA_VERSION
        )));
    }
    let snapshot_bytes = {
        let mut file = archive.by_name("export_snapshot.db").map_err(|_| {
            corrupt("backup archive has no database snapshot".to_string())
        })?;
        let mut buf = Vec::new();
        file.read_to_end(&mut buf).map_err(|_| {
            corrupt("backup snapshot cannot be read".to_string())
        })?;
        buf
    };
    if sha256_hex(&snapshot_bytes) != manifest.sha256 {
        return Err(corrupt(
            "backup snapshot does not match its manifest checksum".to_string(),
        ));
    }
    // M9: photo entries are optional — old backups have none, and a
    // tampered entry name (anything but a plain file name under
    // photos/) is skipped, never written to disk.
    let mut photos: Vec<(String, Vec<u8>)> = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).map_err(|_| {
            corrupt("backup archive is corrupt".to_string())
        })?;
        let name = file.name().to_string();
        let Some(file_name) = name.strip_prefix("photos/") else {
            continue;
        };
        if file_name.is_empty()
            || file_name.contains('/')
            || file_name.contains('\\')
            || file_name.contains("..")
        {
            continue;
        }
        let mut buf = Vec::new();
        file.read_to_end(&mut buf).map_err(|_| {
            corrupt("backup photo cannot be read".to_string())
        })?;
        photos.push((file_name.to_string(), buf));
    }
    Ok((snapshot_bytes, manifest, photos))
}

/// Read a backup's manifest without touching the live database
/// (FR-BAK-02 pre-check, FR-ONB-03 restore preview). The snapshot bytes
/// are verified against the manifest checksum, but the live database is
/// never opened or modified here.
pub fn inspect_backup(
    backup_path: &Path,
    password: Option<&str>,
) -> Result<BackupManifest, CoreError> {
    let (_snapshot, manifest, _photos) = decrypt_backup(backup_path, password)?;
    Ok(manifest)
}

/// Restore a backup over the live database file (FR-BAK-02).
///
/// The caller MUST have checkpointed and closed every live connection to
/// `db_path` first (the Tauri shell does this); this function only moves
/// files. Steps: decrypt + verify (manifest SHA-256, schema version),
/// verify the snapshot itself (integrity_check, version, row counts vs
/// manifest), copy the current database to `kasirhpp_pre_restore.db`,
/// replace the live file with the snapshot, verify the new live file. On
/// any failure after the rollback copy exists, the rollback is copied back
/// and the error is reported — the previous database is never lost.
pub fn restore_backup_file(
    db_path: &Path,
    backup_path: &Path,
    password: Option<&str>,
) -> Result<BackupRestoreInfo, CoreError> {
    let (snapshot_bytes, manifest, photos) = decrypt_backup(backup_path, password)?;

    let tmp_dir = std::env::temp_dir()
        .join(format!("khpp-restore-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir).map_err(|err| {
        CoreError::BackupFailed(format!("cannot create temp directory: {err}"))
    })?;
    let snapshot_path = tmp_dir.join("export_snapshot.db");
    std::fs::write(&snapshot_path, &snapshot_bytes).map_err(|err| {
        CoreError::BackupFailed(format!("cannot stage snapshot: {err}"))
    })?;
    // Full verification of the staged snapshot before touching live data.
    let counts = verify_database_file(&snapshot_path)?;
    if counts != manifest.record_counts {
        let _ = std::fs::remove_dir_all(&tmp_dir);
        return Err(CoreError::BackupCorrupt(
            "backup snapshot row counts do not match its manifest".to_string(),
        ));
    }
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let rollback_path = db_path.with_file_name("kasirhpp_pre_restore.db");
    let had_live_db = db_path.exists();
    if had_live_db {
        std::fs::copy(db_path, &rollback_path).map_err(|err| {
            CoreError::BackupFailed(format!("cannot save rollback copy: {err}"))
        })?;
        for suffix in ["-wal", "-shm"] {
            let sidecar = PathBuf::from(format!("{}{suffix}", db_path.display()));
            if sidecar.exists() {
                let _ = std::fs::copy(&sidecar, rollback_path.with_file_name(format!(
                    "kasirhpp_pre_restore.db{suffix}"
                )));
            }
        }
    }

    let swap_result = (|| -> Result<BTreeMap<String, i64>, CoreError> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|err| {
                    CoreError::BackupFailed(format!(
                        "cannot create database directory: {err}"
                    ))
                })?;
            }
        }
        for suffix in ["-wal", "-shm"] {
            let sidecar = PathBuf::from(format!("{}{suffix}", db_path.display()));
            let _ = std::fs::remove_file(&sidecar);
        }
        std::fs::write(db_path, &snapshot_bytes).map_err(|err| {
            CoreError::BackupFailed(format!("cannot replace database file: {err}"))
        })?;
        verify_database_file(db_path)
    })();

    match swap_result {
        Ok(new_counts) => {
            // M9: restore the photo files next to the new database.
            // Only after the swap succeeded — a failed restore must not
            // touch the photos of the database it leaves behind. Files
            // are merged (overwritten by name): a photo file from the
            // previous database that no restored product references is
            // left on disk, unreferenced and harmless, rather than
            // deleted — the rollback database copy cannot bring it back
            // if the user later restores the other way.
            let photos_dir = crate::photo::photos_dir_for(db_path);
            let mut photo_count: i64 = 0;
            if !photos.is_empty() {
                if std::fs::create_dir_all(&photos_dir).is_ok() {
                    for (file_name, bytes) in &photos {
                        if std::fs::write(photos_dir.join(file_name), bytes).is_ok() {
                            photo_count += 1;
                        }
                    }
                }
            }
            // strftime('now') needs a connection; an in-memory one is
            // enough for the timestamp.
            let mem = Connection::open_in_memory().map_err(|err| {
                CoreError::BackupFailed(format!("cannot compute restore time: {err}"))
            })?;
            let restored_at = now_iso(&mem)?;
            Ok(BackupRestoreInfo {
                store_name: manifest.store_name,
                exported_at: manifest.exported_at,
                restored_at,
                total_rows: total_rows(&new_counts),
                record_counts: new_counts,
                rollback_file: if had_live_db {
                    Some(rollback_path.to_string_lossy().into_owned())
                } else {
                    None
                },
                photo_count,
            })
        }
        Err(err) => {
            // Roll the live file back to the pre-restore copy; the
            // previous database must survive a failed restore.
            if had_live_db {
                let _ = std::fs::copy(&rollback_path, db_path);
                for suffix in ["-wal", "-shm"] {
                    let sidecar = PathBuf::from(format!("{}{suffix}", db_path.display()));
                    let _ = std::fs::remove_file(&sidecar);
                    let rollback_sidecar = rollback_path
                        .with_file_name(format!("kasirhpp_pre_restore.db{suffix}"));
                    if rollback_sidecar.exists() {
                        let _ = std::fs::copy(&rollback_sidecar, &sidecar);
                    }
                }
            }
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{upsert_material, RawMaterialInput};
    use crate::migrate::{open_database, run_migrations, user_version};
    use crate::purchases::{create_expense, OperationalExpenseInput};

    fn test_db() -> (tempfile::TempDir, rusqlite::Connection, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("kasirhpp.db");
        let mut conn = open_database(&path).expect("open database");
        assert_eq!(run_migrations(&mut conn).expect("run migrations"), 1);
        conn.execute(
            "INSERT INTO users (id, full_name, role, pin_hash, pin_salt) VALUES (?1, 'Owner', 'OWNER', 'hash', 'salt')",
            rusqlite::params!["user-1"],
        )
        .expect("insert test user");
        (dir, conn, path)
    }

    /// Populate the test DB with recognizable data across tables so a
    /// round-trip can prove parity (not just an empty schema).
    fn populate(conn: &mut rusqlite::Connection) {
        upsert_material(
            conn,
            &RawMaterialInput {
                material_id: None,
                sku: "ROTI".to_string(),
                name: "Roti Tawar".to_string(),
                purchase_unit_label: "lembar".to_string(),
                base_unit_label: "lembar".to_string(),
                conversion_factor: 1.0,
                min_stock_base_qty: 0.0,
                current_unit_cost: 1500,
            },
        )
        .expect("material");
        create_expense(
            conn,
            &OperationalExpenseInput {
                title: "Isi Ulang Gas LPG 3kg".to_string(),
                expense_account_code: "5201".to_string(),
                payment_account_code: "1101".to_string(),
                amount: 22_000,
                expense_date: "2026-12-11".to_string(),
                notes: None,
            },
            "user-1",
        )
        .expect("expense");
    }

    fn backup_path(dir: &tempfile::TempDir, name: &str) -> PathBuf {
        dir.path().join(name)
    }

    #[test]
    fn round_trip_password_protected_parity() {
        let (_dir, mut conn, db_path) = test_db();
        populate(&mut conn);
        let before = row_counts(&conn).expect("counts before");
        drop(conn);

        let out = backup_path(&_dir, "test.khpp.bak");
        let conn = open_database(&db_path).expect("reopen");
        let info = export_backup(&conn, &out, Some("rahasia-kuat"), None)
            .expect("export with password");
        assert!(info.is_password_protected);
        assert_eq!(info.total_rows, total_rows(&before));
        drop(conn);

        // Restore into a fresh database file and compare every table.
        let restore_dir = tempfile::tempdir().expect("restore dir");
        let restored_path = restore_dir.path().join("kasirhpp.db");
        let restored = restore_backup_file(&restored_path, &out, Some("rahasia-kuat"))
            .expect("restore with password");
        assert_eq!(restored.record_counts, before);
        assert_eq!(restored.store_name, "KasirHPP Store");
        let conn = open_database(&restored_path).expect("open restored");
        let integrity: String = conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .expect("integrity");
        assert_eq!(integrity, "ok");
        assert_eq!(user_version(&conn).expect("version"), 1);
        // The expense and its journal survived the round trip.
        let expense_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM operational_expenses", [], |row| {
                row.get(0)
            })
            .expect("count expenses");
        assert_eq!(expense_count, 1);
        let journal_ok: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM journal_lines WHERE account_code = '5201'",
                [],
                |row| row.get(0),
            )
            .expect("count journal lines");
        assert_eq!(journal_ok, 1);
    }

    #[test]
    fn round_trip_portable_mode_parity() {
        let (_dir, mut conn, db_path) = test_db();
        populate(&mut conn);
        let before = row_counts(&conn).expect("counts before");
        drop(conn);
        let out = backup_path(&_dir, "portable.khpp.bak");
        let conn = open_database(&db_path).expect("reopen");
        let info = export_backup(&conn, &out, None, None).expect("portable export");
        assert!(!info.is_password_protected);
        drop(conn);
        let restore_dir = tempfile::tempdir().expect("restore dir");
        let restored_path = restore_dir.path().join("kasirhpp.db");
        let restored =
            restore_backup_file(&restored_path, &out, None).expect("portable restore");
        assert_eq!(restored.record_counts, before);
    }

    #[test]
    fn wrong_password_rejected_and_live_db_untouched() {
        let (_dir, mut conn, db_path) = test_db();
        populate(&mut conn);
        let before = row_counts(&conn).expect("counts before");
        drop(conn);
        let out = backup_path(&_dir, "pw.khpp.bak");
        let conn = open_database(&db_path).expect("reopen");
        export_backup(&conn, &out, Some("kata-sandi-benar"), None).expect("export");
        drop(conn);

        assert!(matches!(
            inspect_backup(&out, Some("kata-sandi-salah")),
            Err(CoreError::BackupCorrupt(_))
        ));
        assert!(matches!(
            inspect_backup(&out, None),
            Err(CoreError::BackupCorrupt(_))
        ));
        // Restore must fail before touching the live file: same bytes after.
        let live_before = std::fs::read(&db_path).expect("read live db");
        assert!(matches!(
            restore_backup_file(&db_path, &out, Some("kata-sandi-salah")),
            Err(CoreError::BackupCorrupt(_))
        ));
        let live_after = std::fs::read(&db_path).expect("read live db again");
        assert_eq!(live_before, live_after);
        let conn = open_database(&db_path).expect("reopen live");
        assert_eq!(row_counts(&conn).expect("counts"), before);
    }

    #[test]
    fn corrupt_archive_rejected() {
        let (_dir, mut conn, db_path) = test_db();
        populate(&mut conn);
        drop(conn);
        let out = backup_path(&_dir, "corrupt.khpp.bak");
        let conn = open_database(&db_path).expect("reopen");
        export_backup(&conn, &out, Some("pw"), None).expect("export");
        drop(conn);

        // Flip bytes inside the ciphertext (not the header).
        let mut bytes = std::fs::read(&out).expect("read backup");
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xff;
        std::fs::write(&out, &bytes).expect("write corrupt backup");
        assert!(matches!(
            inspect_backup(&out, Some("pw")),
            Err(CoreError::BackupCorrupt(_))
        ));

        // Not a backup at all.
        let not_backup = backup_path(&_dir, "plain.txt");
        std::fs::write(&not_backup, b"hello, this is not a backup").expect("write");
        assert!(matches!(
            inspect_backup(&not_backup, Some("pw")),
            Err(CoreError::BackupCorrupt(_))
        ));
    }

    #[test]
    fn manifest_tamper_rejected() {
        let (_dir, mut conn, db_path) = test_db();
        populate(&mut conn);
        drop(conn);
        let out = backup_path(&_dir, "tamper.khpp.bak");
        let conn = open_database(&db_path).expect("reopen");
        export_backup(&conn, &out, None, None).expect("export");
        drop(conn);

        // Decrypt, rewrite the manifest with a wrong checksum, re-encrypt
        // with the same key material: the SHA-256 gate must catch it.
        let file_bytes = std::fs::read(&out).expect("read backup");
        let mut salt = [0u8; 16];
        salt.copy_from_slice(&file_bytes[8..24]);
        let nonce = Nonce::from_slice(&file_bytes[24..36]);
        let mut key = derive_key(PORTABLE_RECOVERY_SEED, &salt).expect("derive");
        let cipher = Aes256Gcm::new_from_slice(&key).expect("cipher");
        let zip_bytes = cipher
            .decrypt(nonce, &file_bytes[36..])
            .expect("decrypt original");
        let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes)).expect("zip");
        let mut manifest_json = Vec::new();
        archive
            .by_name("manifest.json")
            .expect("manifest")
            .read_to_end(&mut manifest_json)
            .expect("read manifest");
        let mut snapshot = Vec::new();
        archive
            .by_name("export_snapshot.db")
            .expect("snapshot")
            .read_to_end(&mut snapshot)
            .expect("read snapshot");
        let mut manifest: BackupManifest =
            serde_json::from_slice(&manifest_json).expect("parse manifest");
        manifest.sha256 = "0".repeat(64);
        let tampered_json = serde_json::to_vec(&manifest).expect("serialize");
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        writer.start_file("export_snapshot.db", options).expect("zip");
        writer.write_all(&snapshot).expect("zip");
        writer.start_file("manifest.json", options).expect("zip");
        writer.write_all(&tampered_json).expect("zip");
        let tampered_zip = writer.finish().expect("finish").into_inner();
        let tampered_ct = cipher
            .encrypt(nonce, tampered_zip.as_ref())
            .expect("encrypt");
        key.zeroize();
        let mut tampered_file = Vec::new();
        tampered_file.extend_from_slice(BACKUP_MAGIC);
        tampered_file.extend_from_slice(&salt);
        tampered_file.extend_from_slice(nonce.as_slice());
        tampered_file.extend_from_slice(&tampered_ct);
        std::fs::write(&out, &tampered_file).expect("write tampered");
        assert!(matches!(
            inspect_backup(&out, None),
            Err(CoreError::BackupCorrupt(_))
        ));
    }

    #[test]
    fn failed_restore_rolls_back_to_previous_database() {
        let (_dir, mut conn, db_path) = test_db();
        populate(&mut conn);
        let before = row_counts(&conn).expect("counts before");
        drop(conn);
        // A good backup exists, but restore with the wrong password must
        // leave the live database (and its rollback copy) intact.
        let out = backup_path(&_dir, "good.khpp.bak");
        let conn = open_database(&db_path).expect("reopen");
        export_backup(&conn, &out, Some("benar"), None).expect("export");
        drop(conn);
        let live_before = std::fs::read(&db_path).expect("read live db");
        assert!(matches!(
            restore_backup_file(&db_path, &out, Some("salah")),
            Err(CoreError::BackupCorrupt(_))
        ));
        assert_eq!(std::fs::read(&db_path).expect("read live db"), live_before);
        let conn = open_database(&db_path).expect("reopen live");
        assert_eq!(row_counts(&conn).expect("counts"), before);
        // No rollback file is created when validation fails first.
        assert!(!db_path.with_file_name("kasirhpp_pre_restore.db").exists());
    }

    #[test]
    fn inspect_shows_manifest_without_touching_live_db() {
        let (_dir, mut conn, db_path) = test_db();
        populate(&mut conn);
        drop(conn);
        let out = backup_path(&_dir, "inspect.khpp.bak");
        let conn = open_database(&db_path).expect("reopen");
        let info = export_backup(&conn, &out, Some("pw"), None).expect("export");
        drop(conn);
        let live_before = std::fs::read(&db_path).expect("read live db");
        let manifest = inspect_backup(&out, Some("pw")).expect("inspect");
        assert_eq!(manifest.schema_version, 1);
        assert_eq!(manifest.app_version, "1.0.0");
        assert_eq!(manifest.sha256, info.sha256_checksum);
        assert_eq!(manifest.store_name, "KasirHPP Store");
        assert_eq!(manifest.record_counts["operational_expenses"], 1);
        assert_eq!(std::fs::read(&db_path).expect("read live db"), live_before);
    }

    #[test]
    fn round_trip_includes_product_photos() {
        use crate::catalog::{upsert_product_recipe, ProductRecipeInput, RecipeIngredientInput};
        use crate::photo::{encode_base64_standard, photos_dir_for, set_product_photo};

        let (_dir, mut conn, db_path) = test_db();
        populate(&mut conn);
        let material_id = conn
            .query_row("SELECT id FROM raw_materials WHERE sku = 'ROTI'", [], |row| {
                row.get::<_, String>(0)
            })
            .expect("material id");
        let product = upsert_product_recipe(
            &mut conn,
            &ProductRecipeInput {
                product_id: None,
                sku: "RB-001".to_string(),
                name: "Roti Bakar Cokelat".to_string(),
                category_id: "cat-food-01".to_string(),
                selling_price: 15000,
                unit_production_cost: 1000,
                ingredients: vec![RecipeIngredientInput {
                    material_id,
                    usage_qty: 2.0,
                }],
            },
        )
        .expect("product");
        let photos_dir = photos_dir_for(&db_path);
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
        jpeg.extend_from_slice(b"photo-bytes-for-backup-test");
        let base64 = encode_base64_standard(&jpeg);
        set_product_photo(&mut conn, &photos_dir, &product.id, "image/jpeg", &base64)
            .expect("set photo");
        drop(conn);

        let out = backup_path(&_dir, "photos.khpp.bak");
        let conn = open_database(&db_path).expect("reopen");
        let info = export_backup(&conn, &out, Some("pw"), Some(&photos_dir)).expect("export");
        assert_eq!(info.photo_count, 1);
        drop(conn);
        let manifest = inspect_backup(&out, Some("pw")).expect("inspect");
        assert_eq!(manifest.photo_count, 1);

        // Restore into a fresh location: the photo file must come back
        // with the database, and the restored product must reference it.
        let restore_dir = tempfile::tempdir().expect("restore dir");
        let restored_path = restore_dir.path().join("kasirhpp.db");
        let restored = restore_backup_file(&restored_path, &out, Some("pw"))
            .expect("restore with photo");
        assert_eq!(restored.photo_count, 1);
        let restored_photos_dir = photos_dir_for(&restored_path);
        let restored_file = restored_photos_dir.join(format!("{}.jpg", product.id));
        assert!(restored_file.exists(), "photo file restored");
        assert_eq!(std::fs::read(&restored_file).expect("read photo"), jpeg);
        let conn = open_database(&restored_path).expect("reopen restored");
        let restored_product =
            crate::catalog::get_product_with_hpp(&conn, &product.id).expect("product");
        assert_eq!(
            restored_product.photo_path.as_deref(),
            Some(format!("{}.jpg", product.id).as_str())
        );
    }

    #[test]
    fn old_manifest_without_photo_count_still_parses() {
        // Backups written before M9 have no photo_count field; serde's
        // default must keep them readable (0 photos).
        let json = r#"{"schema_version":1,"app_version":"1.0.0","exported_at":"2026-12-11T00:00:00Z","store_name":"KasirHPP Store","sha256":"abc","record_counts":{},"is_password_protected":false}"#;
        let manifest: BackupManifest = serde_json::from_str(json).expect("parse old manifest");
        assert_eq!(manifest.photo_count, 0);
    }
}
