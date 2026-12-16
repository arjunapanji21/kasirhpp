// Cashier staff management (FR-LIC-03). Owner-only at the IPC boundary;
// this module only touches the users table. Cashiers log in with their
// own 6-digit PIN (same Argon2id hashing as the Owner, auth.rs) and are
// restricted by the RBAC guard to POS Checkout, Receipt Reprint, and
// Shift Summary — the guard lives in the Tauri shell, not here.
//
// Tier gating (how many cashiers may exist) is enforced by the Tauri
// shell, which knows the license tier; the core only caps the count via
// MAX_CASHIERS_PRO from license.rs when asked. A cashier row is never
// deleted — deactivation flips is_active, so past sales and journals
// keep their created_by reference.

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use crate::auth::{hash_pin, validate_pin_format};
use crate::{license, CoreError};

/// A staff account as the UI shows it. PIN hashes are never exposed.
/// camelCase is load-bearing: without it the login page read
/// `isActive` as undefined, filtered out every user, and dead-ended at
/// "Belum ada pengguna aktif" on Arjuna's phone (2026-12-16).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaffUser {
    pub id: String,
    pub full_name: String,
    pub role: String,
    pub is_active: bool,
    pub created_at: String,
}

fn row_to_staff(row: &rusqlite::Row) -> rusqlite::Result<StaffUser> {
    Ok(StaffUser {
        id: row.get(0)?,
        full_name: row.get(1)?,
        role: row.get(2)?,
        is_active: row.get::<_, i64>(3)? == 1,
        created_at: row.get(4)?,
    })
}

/// All active + inactive Cashier accounts, newest first.
pub fn list_cashiers(conn: &Connection) -> Result<Vec<StaffUser>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, full_name, role, is_active, created_at FROM users \
         WHERE role = 'CASHIER' ORDER BY created_at DESC",
    )?;
    let users = stmt
        .query_map([], row_to_staff)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(users)
}

/// Owner + cashiers, newest first (used by the session switcher).
pub fn list_staff(conn: &Connection) -> Result<Vec<StaffUser>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, full_name, role, is_active, created_at FROM users \
         ORDER BY role ASC, created_at DESC",
    )?;
    let users = stmt
        .query_map([], row_to_staff)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(users)
}

pub fn count_cashiers(conn: &Connection) -> Result<i64, CoreError> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM users WHERE role = 'CASHIER'",
        [],
        |row| row.get(0),
    )?;
    Ok(n)
}

/// Create a Cashier account. The caller (Tauri shell) enforces the tier:
/// Free has no cashiers at all, Pro allows up to MAX_CASHIERS_PRO.
pub fn create_cashier(
    conn: &mut Connection,
    full_name: &str,
    pin: &str,
) -> Result<StaffUser, CoreError> {
    let name = full_name.trim();
    if name.is_empty() {
        return Err(CoreError::InvalidInput(
            "cashier name must not be empty".to_string(),
        ));
    }
    if name.chars().count() > 100 {
        return Err(CoreError::InvalidInput(
            "cashier name is too long (max 100 characters)".to_string(),
        ));
    }
    validate_pin_format(pin)?;
    let (pin_hash, pin_salt) = hash_pin(pin)?;
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO users (id, full_name, role, pin_hash, pin_salt, biometric_enabled, is_active)
         VALUES (?1, ?2, 'CASHIER', ?3, ?4, 0, 1)",
        rusqlite::params![id, name, pin_hash, pin_salt],
    )?;
    get_staff_user(conn, &id)?.ok_or_else(|| {
        CoreError::Database(rusqlite::Error::QueryReturnedNoRows)
    })
}

pub fn get_staff_user(conn: &Connection, user_id: &str) -> Result<Option<StaffUser>, CoreError> {
    let found = conn
        .query_row(
            "SELECT id, full_name, role, is_active, created_at FROM users WHERE id = ?1",
            rusqlite::params![user_id],
            row_to_staff,
        )
        .optional()?;
    Ok(found)
}

/// Activate / deactivate a Cashier. The Owner account cannot be
/// deactivated through this path — that would lock the store out.
pub fn set_cashier_active(
    conn: &Connection,
    user_id: &str,
    is_active: bool,
) -> Result<StaffUser, CoreError> {
    let user = get_staff_user(conn, user_id)?.ok_or_else(|| {
        CoreError::InvalidInput("cashier account not found".to_string())
    })?;
    if user.role != "CASHIER" {
        return Err(CoreError::InvalidInput(
            "only cashier accounts can be activated or deactivated here".to_string(),
        ));
    }
    conn.execute(
        "UPDATE users SET is_active = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?2",
        rusqlite::params![if is_active { 1 } else { 0 }, user_id],
    )?;
    get_staff_user(conn, user_id)?.ok_or_else(|| {
        CoreError::Database(rusqlite::Error::QueryReturnedNoRows)
    })
}

/// Owner resets a Cashier's PIN (the cashier cannot change their own PIN
/// — there is no self-service PIN change in v1.0).
pub fn change_cashier_pin(
    conn: &Connection,
    user_id: &str,
    new_pin: &str,
) -> Result<StaffUser, CoreError> {
    let user = get_staff_user(conn, user_id)?.ok_or_else(|| {
        CoreError::InvalidInput("cashier account not found".to_string())
    })?;
    if user.role != "CASHIER" {
        return Err(CoreError::InvalidInput(
            "only cashier PINs can be reset here".to_string(),
        ));
    }
    validate_pin_format(new_pin)?;
    let (pin_hash, pin_salt) = hash_pin(new_pin)?;
    conn.execute(
        "UPDATE users SET pin_hash = ?1, pin_salt = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?3",
        rusqlite::params![pin_hash, pin_salt, user_id],
    )?;
    get_staff_user(conn, user_id)?.ok_or_else(|| {
        CoreError::Database(rusqlite::Error::QueryReturnedNoRows)
    })
}

/// Tier check helper for the Tauri shell: is there room for one more
/// cashier on the given tier? Free never has cashiers; Pro caps at
/// MAX_CASHIERS_PRO (license.rs).
pub fn can_add_cashier(conn: &Connection, is_pro: bool) -> Result<bool, CoreError> {
    if !is_pro {
        return Ok(false);
    }
    Ok(count_cashiers(conn)? < license::MAX_CASHIERS_PRO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrate::{open_database, run_migrations};

    fn test_db() -> rusqlite::Connection {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("kasirhpp.db");
        std::mem::forget(dir);
        let mut conn = open_database(&path).expect("open database");
        assert_eq!(run_migrations(&mut conn).expect("run migrations"), 1);
        conn.execute(
            "INSERT INTO users (id, full_name, role, pin_hash, pin_salt) VALUES (?1, 'Owner', 'OWNER', 'hash', 'salt')",
            rusqlite::params!["user-owner"],
        )
        .expect("insert owner");
        conn
    }

    #[test]
    fn create_and_list_cashiers() {
        let mut conn = test_db();
        assert_eq!(count_cashiers(&conn).expect("count"), 0);
        let cashier = create_cashier(&mut conn, "Rina", "112233").expect("create");
        assert_eq!(cashier.role, "CASHIER");
        assert!(cashier.is_active);
        assert_eq!(count_cashiers(&conn).expect("count"), 1);
        let listed = list_cashiers(&conn).expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].full_name, "Rina");
        // Owner is listed by list_staff but never by list_cashiers.
        let staff = list_staff(&conn).expect("staff");
        assert_eq!(staff.len(), 2);
    }

    #[test]
    fn create_rejects_bad_input() {
        let mut conn = test_db();
        assert!(create_cashier(&mut conn, "   ", "112233").is_err());
        assert!(create_cashier(&mut conn, "Rina", "12345").is_err());
        assert!(create_cashier(&mut conn, "Rina", "12345a").is_err());
        assert_eq!(count_cashiers(&conn).expect("count"), 0);
    }

    #[test]
    fn deactivate_and_reactivate() {
        let mut conn = test_db();
        let cashier = create_cashier(&mut conn, "Rina", "112233").expect("create");
        let off = set_cashier_active(&conn, &cashier.id, false).expect("deactivate");
        assert!(!off.is_active);
        // A deactivated cashier cannot log in (auth_login_pin filters
        // is_active = 1); the row itself survives for audit history.
        let on = set_cashier_active(&conn, &cashier.id, true).expect("reactivate");
        assert!(on.is_active);
    }

    #[test]
    fn owner_cannot_be_deactivated_or_have_pin_reset() {
        let conn = test_db();
        assert!(set_cashier_active(&conn, "user-owner", false).is_err());
        assert!(change_cashier_pin(&conn, "user-owner", "654321").is_err());
    }

    #[test]
    fn change_pin_rehashes() {
        let mut conn = test_db();
        let cashier = create_cashier(&mut conn, "Rina", "112233").expect("create");
        let old_hash: String = conn
            .query_row(
                "SELECT pin_hash FROM users WHERE id = ?1",
                rusqlite::params![cashier.id],
                |row| row.get(0),
            )
            .expect("hash");
        change_cashier_pin(&conn, &cashier.id, "654321").expect("reset");
        let new_hash: String = conn
            .query_row(
                "SELECT pin_hash FROM users WHERE id = ?1",
                rusqlite::params![cashier.id],
                |row| row.get(0),
            )
            .expect("hash");
        assert_ne!(old_hash, new_hash);
        assert!(crate::auth::verify_pin("654321", &new_hash));
        assert!(!crate::auth::verify_pin("112233", &new_hash));
        assert!(change_cashier_pin(&conn, &cashier.id, "123").is_err());
    }

    #[test]
    fn can_add_cashier_tier_rules() {
        let mut conn = test_db();
        assert!(!can_add_cashier(&conn, false).expect("free"));
        assert!(can_add_cashier(&conn, true).expect("pro"));
        for i in 0..10 {
            create_cashier(&mut conn, &format!("Kasir {i}"), "112233").expect("create");
        }
        assert!(!can_add_cashier(&conn, true).expect("pro full"));
    }

    #[test]
    fn staff_user_json_has_the_keys_the_frontend_reads() {
        // Regression (2026-12-16): StaffUser serialised snake_case, so
        // LoginPage's `u.isActive` filter removed every user and the
        // app dead-ended after onboarding. The frontend reads fullName,
        // isActive, createdAt.
        let user = StaffUser {
            id: "u1".to_string(),
            full_name: "Arjuna".to_string(),
            role: "OWNER".to_string(),
            is_active: true,
            created_at: "2026-12-16T00:00:00.000Z".to_string(),
        };
        let json = serde_json::to_string(&user).expect("serialise staff user");
        assert!(json.contains("\"fullName\":\"Arjuna\""), "{json}");
        assert!(json.contains("\"isActive\":true"), "{json}");
        assert!(json.contains("\"createdAt\":"), "{json}");
        assert!(!json.contains("is_active"), "{json}");
    }
}
