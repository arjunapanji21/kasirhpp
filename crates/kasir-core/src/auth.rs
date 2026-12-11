// Owner/cashier PINs. Argon2id parameters match DESIGN.md section 5.1
// (m=19456, t=2, p=1, 16-byte random salt); the PHC string returned as
// pin_hash already embeds the parameters and salt, while pin_salt is kept
// separately because the users table stores both columns.

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rand::rngs::OsRng;

use crate::CoreError;

pub fn validate_pin_format(pin: &str) -> Result<(), CoreError> {
    if pin.len() == 6 && pin.bytes().all(|b| b.is_ascii_digit()) {
        Ok(())
    } else {
        Err(CoreError::InvalidPin(
            "PIN must be exactly 6 ASCII digits".to_string(),
        ))
    }
}

pub fn hash_pin(pin: &str) -> Result<(String, String), CoreError> {
    validate_pin_format(pin)?;
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(pin.as_bytes(), &salt)
        .map_err(|err| CoreError::InvalidPin(format!("PIN hashing failed: {err}")))?;
    Ok((hash.to_string(), salt.to_string()))
}

pub fn verify_pin(pin: &str, pin_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(pin_hash) else {
        return false;
    };
    Argon2::default().verify_password(pin.as_bytes(), &parsed).is_ok()
}

// ---------------------------------------------------------------------------
// PIN lockout (DESIGN.md §5.1): after 5 consecutive failed PIN attempts
// the keypad locks for 30 seconds. The state machine is pure — the Tauri
// shell keeps one per user_id in memory — so tests can drive it with an
// explicit clock. DESIGN.md calls the cooldown "exponential"; the docs
// never define the growth, so this build implements the flat 30-second
// lockout the M1 notes record, and documents the choice here instead of
// inventing a doubling schedule.
//
// Known limitation: the counters live in memory, so an app restart clears
// them. Persisting lockouts would need a schema change (migration 003);
// the 30-second window makes that an acceptable v1.0 trade-off, and it is
// recorded in PROJECT_PLAN.md M6.
// ---------------------------------------------------------------------------

/// Failed attempts before the keypad locks.
pub const MAX_PIN_FAILURES: u32 = 5;
/// Lockout length after MAX_PIN_FAILURES consecutive failures.
pub const PIN_LOCKOUT_SECS: u64 = 30;

#[derive(Debug, Clone, Default)]
pub struct PinLockout {
    pub consecutive_failures: u32,
    pub locked_until: Option<std::time::Instant>,
}

impl PinLockout {
    pub fn is_locked(&self, now: std::time::Instant) -> bool {
        self.locked_until
            .map(|until| now < until)
            .unwrap_or(false)
    }

    /// Seconds left on the lockout, 0 when not locked.
    pub fn remaining_lockout_secs(&self, now: std::time::Instant) -> u64 {
        match self.locked_until {
            Some(until) if now < until => (until - now).as_secs().max(1),
            _ => 0,
        }
    }

    /// A correct PIN clears the counter and any lockout.
    pub fn record_success(&mut self) {
        self.consecutive_failures = 0;
        self.locked_until = None;
    }

    /// A wrong PIN counts up; the 5th consecutive failure locks the
    /// keypad for PIN_LOCKOUT_SECS and resets the counter, so the next
    /// window starts fresh once the lockout expires. Failures recorded
    /// while already locked change nothing.
    pub fn record_failure(&mut self, now: std::time::Instant) {
        if self.is_locked(now) {
            return;
        }
        self.consecutive_failures += 1;
        if self.consecutive_failures >= MAX_PIN_FAILURES {
            self.locked_until =
                Some(now + std::time::Duration::from_secs(PIN_LOCKOUT_SECS));
            self.consecutive_failures = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_pin_hashes_and_verifies() {
        let (hash, salt) = hash_pin("123456").expect("hash valid PIN");
        assert!(hash.starts_with("$argon2id$"));
        assert!(!salt.is_empty());
        assert!(verify_pin("123456", &hash));
        assert!(!verify_pin("123457", &hash));
        assert!(!verify_pin("123456", "not-a-hash"));
    }

    #[test]
    fn invalid_pins_rejected() {
        for pin in ["12345", "1234567", "12345a", "", "123 56", "１２３４５６"] {
            assert!(validate_pin_format(pin).is_err(), "PIN {pin:?} must be rejected");
            assert!(hash_pin(pin).is_err(), "PIN {pin:?} must not hash");
        }
    }

    #[test]
    fn lockout_after_five_failures_then_expires() {
        let mut lockout = PinLockout::default();
        let start = std::time::Instant::now();
        for attempt in 1..=4 {
            lockout.record_failure(start);
            assert!(!lockout.is_locked(start), "attempt {attempt} must not lock yet");
            assert_eq!(lockout.remaining_lockout_secs(start), 0);
        }
        lockout.record_failure(start);
        assert!(lockout.is_locked(start));
        assert_eq!(lockout.remaining_lockout_secs(start), 30);
        // Failures during the lockout do not extend it.
        lockout.record_failure(start + std::time::Duration::from_secs(10));
        assert_eq!(lockout.remaining_lockout_secs(start), 30);
        // Still locked at 29s, free at 30s, with a fresh counter.
        assert!(lockout.is_locked(start + std::time::Duration::from_secs(29)));
        assert!(!lockout.is_locked(start + std::time::Duration::from_secs(30)));
        assert_eq!(lockout.remaining_lockout_secs(start + std::time::Duration::from_secs(30)), 0);
        lockout.record_failure(start + std::time::Duration::from_secs(31));
        assert!(!lockout.is_locked(start + std::time::Duration::from_secs(31)));
    }

    #[test]
    fn success_clears_failures() {
        let mut lockout = PinLockout::default();
        let now = std::time::Instant::now();
        lockout.record_failure(now);
        lockout.record_failure(now);
        lockout.record_success();
        assert_eq!(lockout.consecutive_failures, 0);
        assert!(!lockout.is_locked(now));
    }
}
