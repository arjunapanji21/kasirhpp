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
}
