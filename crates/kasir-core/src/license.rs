// Offline Ed25519 Pro license verification (FR-LIC-02, DESIGN.md §5.1).
//
// Key format: `KHPP-PRO-<BASE64URL_PAYLOAD>.<BASE64URL_SIGNATURE>`
// Payload JSON: {"license_id":"LIC-2026-XXXX","holder":"Toko Sari",
// "tier":"PRO","issued_at":"2026-12-10","portable":true}
// The signature is Ed25519 over the raw payload JSON bytes (the bytes
// obtained by base64url-decoding the payload segment). The vendor signs
// with the production private key kept strictly offline; Rust Core
// verifies against the embedded public key and never touches the network.
//
// TEST KEY — READ BEFORE SHIPPING:
// `TEST_PUBLIC_KEY` below is a TEST keypair generated for development
// (public key dd23c1658b049bd0eacdea52b475339f913b374556aebf6411f007258b86e596).
// It is NOT a production key. The matching test private key lives only in
// the #[cfg(test)] fixtures of this file so tests can mint valid licenses.
// Before release the vendor MUST generate a production keypair offline,
// replace TEST_PUBLIC_KEY with the production public key, and sign real
// licenses with the production private key (never shipped, never committed).
// Until that happens, anyone who reads the test private key out of this
// file can forge a license that this build accepts as Pro — that is
// expected for a test build and must not ship to merchants.

use ed25519_dalek::{Signer, Verifier};
use serde::{Deserialize, Serialize};

use crate::CoreError;

/// Maximum Cashier accounts on the Pro tier (FR-LIC-03). Free stays a
/// single Owner (MAX_STAFF_FREE in the Tauri shell).
pub const MAX_CASHIERS_PRO: i64 = 10;

/// Embedded verification key for this build: the TEST public key (see the
/// warning at the top of this file). Replace with the production public
/// key before release.
pub const TEST_PUBLIC_KEY: [u8; 32] = [
    0xdd, 0x23, 0xc1, 0x65, 0x8b, 0x04, 0x9b, 0xd0, 0xea, 0xcd, 0xea, 0x52,
    0xb4, 0x75, 0x33, 0x9f, 0x91, 0x3b, 0x37, 0x45, 0x56, 0xae, 0xbf, 0x64,
    0x11, 0xf0, 0x07, 0x25, 0x8b, 0x86, 0xe5, 0x96,
];

/// Verified license payload (DESIGN.md §5.1). `tier` is always "PRO" for
/// a license that passes verification; anything else is rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicensePayload {
    pub license_id: String,
    pub holder: String,
    pub tier: String,
    pub issued_at: String,
    pub portable: bool,
}

const KEY_PREFIX: &str = "KHPP-PRO-";
const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64url without padding (RFC 4648 §5). Hand-rolled so the license
/// format needs no extra dependency.
pub fn base64url_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() * 4).div_ceil(3));
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(B64_ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(B64_ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[n as usize & 63] as char);
        }
    }
    out
}

fn b64_value(byte: u8) -> Option<u32> {
    match byte {
        b'A'..=b'Z' => Some((byte - b'A') as u32),
        b'a'..=b'z' => Some((byte - b'a' + 26) as u32),
        b'0'..=b'9' => Some((byte - b'0' + 52) as u32),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

pub fn base64url_decode(input: &str) -> Result<Vec<u8>, CoreError> {
    let bytes = input.as_bytes();
    if bytes.len() % 4 == 1 {
        return Err(CoreError::InvalidLicense(
            "license segment is not valid base64url".to_string(),
        ));
    }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut vals = [0u32; 4];
        for (i, &b) in chunk.iter().enumerate() {
            vals[i] = b64_value(b).ok_or_else(|| {
                CoreError::InvalidLicense(
                    "license segment contains a character outside base64url".to_string(),
                )
            })?;
        }
        let n = (vals[0] << 18) | (vals[1] << 12) | (vals[2] << 6) | vals[3];
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

/// Split a license key into (payload JSON bytes, signature bytes).
/// Format errors are reported as InvalidLicense, never as a panic.
pub fn parse_license_key(key: &str) -> Result<(Vec<u8>, [u8; 64]), CoreError> {
    let invalid = || CoreError::InvalidLicense(
        "license key must look like KHPP-PRO-<payload>.<signature>".to_string(),
    );
    let rest = key.strip_prefix(KEY_PREFIX).ok_or_else(invalid)?;
    let (payload_b64, sig_b64) = rest.split_once('.').ok_or_else(invalid)?;
    if payload_b64.is_empty() || sig_b64.is_empty() {
        return Err(invalid());
    }
    let payload = base64url_decode(payload_b64)?;
    let sig = base64url_decode(sig_b64)?;
    let sig_bytes: [u8; 64] = sig.try_into().map_err(|_| {
        CoreError::InvalidLicense("license signature must be 64 bytes".to_string())
    })?;
    Ok((payload, sig_bytes))
}

/// Verify a license key against one Ed25519 public key. Checks the
/// signature first, then the payload shape: valid JSON, tier "PRO",
/// non-empty license_id and holder, and a YYYY-MM-DD issued_at.
pub fn verify_license(key: &str, public_key: &[u8; 32]) -> Result<LicensePayload, CoreError> {
    let (payload_bytes, signature_bytes) = parse_license_key(key)?;
    let verifying_key = ed25519_dalek::VerifyingKey::from_bytes(public_key).map_err(|_| {
        CoreError::InvalidLicense("embedded license public key is not a valid Ed25519 key".to_string())
    })?;
    let signature = ed25519_dalek::Signature::from_bytes(&signature_bytes);
    verifying_key
        .verify(&payload_bytes, &signature)
        .map_err(|_| {
            CoreError::InvalidLicense(
                "license signature does not match the embedded public key".to_string(),
            )
        })?;
    let payload: LicensePayload = serde_json::from_slice(&payload_bytes).map_err(|_| {
        CoreError::InvalidLicense("license payload is not valid JSON".to_string())
    })?;
    validate_payload(&payload)?;
    Ok(payload)
}

/// Verify against the embedded test key (see the warning at the top of
/// this file). This is what the app uses until the production public key
/// is embedded at release time.
pub fn verify_license_test(key: &str) -> Result<LicensePayload, CoreError> {
    verify_license(key, &TEST_PUBLIC_KEY)
}

fn validate_payload(payload: &LicensePayload) -> Result<(), CoreError> {
    if payload.tier != "PRO" {
        return Err(CoreError::InvalidLicense(
            "license tier must be PRO".to_string(),
        ));
    }
    if payload.license_id.trim().is_empty() || payload.holder.trim().is_empty() {
        return Err(CoreError::InvalidLicense(
            "license_id and holder must not be empty".to_string(),
        ));
    }
    if !crate::reports::is_valid_date(&payload.issued_at) {
        return Err(CoreError::InvalidLicense(
            "issued_at must be a YYYY-MM-DD date".to_string(),
        ));
    }
    Ok(())
}

/// Mint a license key string from a payload + signing key. Production code
/// never calls this (the vendor signs offline); tests use it to build
/// valid and tampered fixtures.
pub fn mint_license_key(
    payload: &LicensePayload,
    signing_key: &ed25519_dalek::SigningKey,
) -> String {
    let payload_json = serde_json::to_vec(payload).expect("license payload serializes");
    let signature = signing_key.sign(&payload_json);
    format!(
        "{}{}.{}",
        KEY_PREFIX,
        base64url_encode(&payload_json),
        base64url_encode(&signature.to_bytes())
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::SigningKey;
    use rand::RngCore;

    /// Test-only private key matching TEST_PUBLIC_KEY above. Present only
    /// in test fixtures; never used by production code. See the warning
    /// at the top of this file.
    const TEST_PRIVATE_SEED: [u8; 32] = [
        0x41, 0x47, 0xb4, 0x0d, 0x52, 0x1e, 0xcf, 0x1a, 0xdc, 0x98, 0xef, 0x22,
        0xf7, 0x5f, 0x0e, 0x4f, 0x2d, 0xbe, 0x3f, 0xa1, 0xfc, 0x9c, 0xcb, 0x44,
        0xa8, 0x3c, 0x52, 0x05, 0xb4, 0xa3, 0x43, 0x4b,
    ];

    fn test_signing_key() -> SigningKey {
        SigningKey::from_bytes(&TEST_PRIVATE_SEED)
    }

    fn test_payload() -> LicensePayload {
        LicensePayload {
            license_id: "LIC-2026-0001".to_string(),
            holder: "Toko Sari".to_string(),
            tier: "PRO".to_string(),
            issued_at: "2026-12-10".to_string(),
            portable: true,
        }
    }

    #[test]
    fn test_keypair_matches_embedded_public_key() {
        // Guards the fixture: the test private key really is the pair of
        // the embedded TEST_PUBLIC_KEY. If this fails, the fixtures drifted.
        assert_eq!(
            test_signing_key().verifying_key().to_bytes(),
            TEST_PUBLIC_KEY
        );
    }

    #[test]
    fn base64url_round_trips() {
        for bytes in [
            vec![],
            vec![0],
            vec![0xff, 0x01, 0x80],
            b"hello license".to_vec(),
            (0u8..=255).collect::<Vec<u8>>(),
        ] {
            let encoded = base64url_encode(&bytes);
            assert!(!encoded.contains(['+', '/', '=']), "no standard/padding chars");
            assert_eq!(base64url_decode(&encoded).expect("decode"), bytes);
        }
        assert!(base64url_decode("AB!D").is_err());
        assert!(base64url_decode("A").is_err());
    }

    #[test]
    fn valid_test_license_verifies() {
        let key = mint_license_key(&test_payload(), &test_signing_key());
        assert!(key.starts_with("KHPP-PRO-"));
        let verified = verify_license_test(&key).expect("test license verifies");
        assert_eq!(verified, test_payload());
    }

    #[test]
    fn tampered_payload_fails() {
        let key = mint_license_key(&test_payload(), &test_signing_key());
        let (head, tail) = key.split_once('.').expect("dot");
        let mut tampered = head.to_string();
        // Flip one character inside the payload segment.
        let mut chars: Vec<char> = tampered.chars().collect();
        let idx = "KHPP-PRO-".len();
        chars[idx] = if chars[idx] == 'A' { 'B' } else { 'A' };
        tampered = chars.into_iter().collect();
        let tampered = format!("{tampered}.{tail}");
        assert!(verify_license_test(&tampered).is_err());
    }

    #[test]
    fn tampered_signature_fails() {
        let key = mint_license_key(&test_payload(), &test_signing_key());
        let (head, tail) = key.split_once('.').expect("dot");
        let mut sig: Vec<char> = tail.chars().collect();
        sig[0] = if sig[0] == 'A' { 'B' } else { 'A' };
        let tampered = format!("{head}.{}", sig.into_iter().collect::<String>());
        assert!(verify_license_test(&tampered).is_err());
    }

    #[test]
    fn wrong_key_fails() {
        let mut seed = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut seed);
        let other = SigningKey::from_bytes(&seed);
        let key = mint_license_key(&test_payload(), &other);
        assert!(verify_license_test(&key).is_err());
        // But it verifies against its own key.
        assert!(verify_license(&key, &other.verifying_key().to_bytes()).is_ok());
    }

    #[test]
    fn malformed_keys_rejected() {
        for bad in [
            "",
            "KHPP-PRO-",
            "KHPP-PRO-abc",
            "KHPP-PRO-abc.def.ghi",
            "khpp-pro-abc.def",
            "KHPP-FREE-abc.def",
            "KHPP-PRO-!!!.def",
        ] {
            assert!(verify_license_test(bad).is_err(), "{bad:?} must be rejected");
        }
    }

    #[test]
    fn non_pro_payload_rejected() {
        let payload = LicensePayload {
            tier: "FREE".to_string(),
            ..test_payload()
        };
        let key = mint_license_key(&payload, &test_signing_key());
        assert!(verify_license_test(&key).is_err());
    }

    #[test]
    fn bad_issued_at_rejected() {
        let payload = LicensePayload {
            issued_at: "10-12-2026".to_string(),
            ..test_payload()
        };
        let key = mint_license_key(&payload, &test_signing_key());
        assert!(verify_license_test(&key).is_err());
    }
}
