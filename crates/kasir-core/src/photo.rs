// Product photos (M9): one optional photo per product.
//
// Storage decision (investigated first, then built): the photo is a file
// in `<app data dir>/photos/<product_id>.jpg`, and the database keeps
// only the file name (`products.photo_path`, migration 003). Files keep
// the database small and the encrypted backup sane — the backup archive
// carries the photo files (see backup.rs), so a restore brings them back.
//
// Picker decision: a plain WebView `<input type="file"
// accept="image/*">`. The DESIGN.md stack lists `tauri-plugin-dialog`
// and `tauri-plugin-fs`, but neither Rust crate is in the offline cargo
// cache on this machine (only `tauri-plugin` and `tauri-plugin-opener`
// are cached), so adding them would break `cargo check` offline. The
// asset protocol is no fallback either: its scope is empty by default
// and the `protocol-asset` feature needs the `http-range` crate, which
// is also not cached. The file input needs no new dependency, and the
// bytes arrive here as base64 through a normal IPC command. The frontend
// downscales to max 512px JPEG before sending, so stored files stay
// small; bytes are written to disk only after magic-byte + size
// validation here. Display goes back out as a base64 data URL through
// `product_photo_data` (the CSP allows `data:` images, see
// tauri.conf.json) — no asset-protocol scope is needed.
//
// What is NOT verified here: the file picker itself on a real phone
// (no Android device on this machine) — the picker, the canvas
// downscale, and the photo display in the running app all need Arjuna's
// device screenshots as verification.

use crate::catalog::get_product_with_hpp;
use crate::CoreError;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};

/// Largest accepted photo after the frontend downscale (512px JPEG at
/// quality 0.8 is typically 30–100 KB; 1 MB leaves ample headroom while
/// still rejecting a full-size camera original sent by mistake).
pub const MAX_PHOTO_BYTES: usize = 1_000_000;

/// Subdirectory of the app data dir that holds product photo files.
pub const PHOTOS_DIR_NAME: &str = "photos";

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::InvalidInput(message.into())
}

/// Photos live next to kasirhpp.db: `<app data dir>/photos`.
pub fn photos_dir_for(db_path: &Path) -> PathBuf {
    db_path
        .parent()
        .map(|parent| parent.join(PHOTOS_DIR_NAME))
        .unwrap_or_else(|| PathBuf::from(PHOTOS_DIR_NAME))
}

/// File name for a product photo. Product ids are UUIDs minted by the
/// app; anything that is not a plain file name is rejected so a crafted
/// id or stored path can never escape the photos directory.
fn photo_file_name(product_id: &str, extension: &str) -> Result<String, CoreError> {
    if product_id.is_empty()
        || product_id.contains('/')
        || product_id.contains('\\')
        || product_id.contains("..")
    {
        return Err(invalid("ID produk tidak valid untuk foto."));
    }
    Ok(format!("{product_id}.{extension}"))
}

/// A stored photo_path must be a plain file name (no directory, no
/// traversal) — anything else is refused instead of read.
fn validated_stored_file_name(stored: &str) -> Result<&str, CoreError> {
    if stored.is_empty()
        || stored.contains('/')
        || stored.contains('\\')
        || stored.contains("..")
    {
        return Err(invalid("Lokasi foto produk tidak valid."));
    }
    Ok(stored)
}

/// Image type from magic bytes. JPEG (FF D8 FF) and PNG (89 50 4E 47…)
/// only — anything else (GIF, WebP, a renamed text file) is rejected.
/// The frontend always sends JPEG after its canvas downscale; PNG is
/// accepted so a direct JPEG/PNG file still works if the downscale is
/// ever bypassed.
pub fn detect_photo_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        Some("image/jpeg")
    } else if bytes.len() >= 8 && bytes[..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
        Some("image/png")
    } else {
        None
    }
}

const BASE64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 encode (no line breaks). Hand-rolled: the `base64`
/// crate is not in the lockfile (same reason license.rs hand-rolls
/// base64url).
pub fn encode_base64_standard(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64_ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(BASE64_ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            BASE64_ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64_ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn base64_value(byte: u8) -> Result<u32, CoreError> {
    match byte {
        b'A'..=b'Z' => Ok((byte - b'A') as u32),
        b'a'..=b'z' => Ok((byte - b'a' + 26) as u32),
        b'0'..=b'9' => Ok((byte - b'0' + 52) as u32),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(invalid("Data foto bukan base64 yang valid.")),
    }
}

/// Standard base64 decode. Strict: no whitespace, length a multiple of
/// 4, at most two `=` padding chars at the end, and every other char in
/// the alphabet.
pub fn decode_base64_standard(input: &str) -> Result<Vec<u8>, CoreError> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.len() % 4 != 0 {
        return Err(invalid("Data foto bukan base64 yang valid."));
    }
    let padding = bytes.iter().rev().take_while(|b| **b == b'=').count();
    if padding > 2 {
        return Err(invalid("Data foto bukan base64 yang valid."));
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let chunks: Vec<&[u8]> = bytes.chunks(4).collect();
    for (index, chunk) in chunks.iter().enumerate() {
        let is_last = index == chunks.len() - 1;
        let pad = if is_last { padding } else { 0 };
        let mut n: u32 = 0;
        for (i, &b) in chunk.iter().enumerate() {
            if b == b'=' {
                if !is_last || i < 4 - padding {
                    return Err(invalid("Data foto bukan base64 yang valid."));
                }
            } else {
                if is_last && i >= 4 - padding {
                    return Err(invalid("Data foto bukan base64 yang valid."));
                }
                n |= base64_value(b)? << (18 - 6 * i);
            }
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

/// All products that currently have a photo: (product id, stored file
/// name). Used by the backup export to copy the photo files into the
/// archive.
pub fn product_photo_paths(conn: &Connection) -> Result<Vec<(String, String)>, CoreError> {
    let mut stmt = conn.prepare(
        "SELECT id, photo_path FROM products WHERE photo_path IS NOT NULL ORDER BY id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Store a photo for a product (Owner-only at the IPC boundary).
/// Validates the product exists, the size, and the magic bytes against
/// the claimed MIME type; writes the file, then records the file name.
/// The file is removed again if the database update fails, so a failed
/// save never leaves an orphaned file behind.
pub fn set_product_photo(
    conn: &mut Connection,
    photos_dir: &Path,
    product_id: &str,
    mime_type: &str,
    base64: &str,
) -> Result<crate::catalog::ProductWithHpp, CoreError> {
    // The product must exist before anything is written.
    get_product_with_hpp(conn, product_id)?;
    let bytes = decode_base64_standard(base64)?;
    if bytes.len() > MAX_PHOTO_BYTES {
        return Err(invalid(format!(
            "Foto terlalu besar (maksimal {} KB).",
            MAX_PHOTO_BYTES / 1000
        )));
    }
    let detected = detect_photo_mime(&bytes)
        .ok_or_else(|| invalid("File bukan foto JPEG atau PNG yang valid."))?;
    if detected != mime_type {
        return Err(invalid(
            "Jenis file foto tidak sesuai dengan yang dinyatakan.",
        ));
    }
    let extension = if detected == "image/png" { "png" } else { "jpg" };
    let file_name = photo_file_name(product_id, extension)?;
    std::fs::create_dir_all(photos_dir).map_err(|err| {
        CoreError::InvalidInput(format!("Tidak dapat membuat folder foto: {err}"))
    })?;
    let path = photos_dir.join(&file_name);
    if let Err(err) = std::fs::write(&path, &bytes) {
        return Err(invalid(format!("Tidak dapat menyimpan foto: {err}")));
    }
    let updated = conn.execute(
        "UPDATE products SET photo_path = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?2",
        params![file_name, product_id],
    );
    if let Err(err) = updated {
        let _ = std::fs::remove_file(&path);
        return Err(err.into());
    }
    get_product_with_hpp(conn, product_id)
}

/// Remove a product photo (Owner-only at the IPC boundary). The file is
/// deleted best-effort (a missing file is not an error — it may have
/// been deleted outside the app); the column is always cleared.
pub fn remove_product_photo(
    conn: &mut Connection,
    photos_dir: &Path,
    product_id: &str,
) -> Result<crate::catalog::ProductWithHpp, CoreError> {
    let product = get_product_with_hpp(conn, product_id)?;
    if let Some(stored) = product.photo_path.as_deref() {
        if let Ok(file_name) = validated_stored_file_name(stored) {
            let _ = std::fs::remove_file(photos_dir.join(file_name));
        }
    }
    conn.execute(
        "UPDATE products SET photo_path = NULL, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
        params![product_id],
    )?;
    get_product_with_hpp(conn, product_id)
}

/// Read a product photo for display: (MIME type, base64 bytes). Any role
/// may call it at the IPC boundary — the photo is shown on the POS
/// screen itself, so it is display data, not a secret.
pub fn product_photo_data(
    conn: &Connection,
    photos_dir: &Path,
    product_id: &str,
) -> Result<(String, String), CoreError> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT photo_path FROM products WHERE id = ?1",
            params![product_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    let stored = stored
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("Produk ini belum punya foto."))?;
    let file_name = validated_stored_file_name(&stored)?;
    let bytes = std::fs::read(photos_dir.join(file_name)).map_err(|_| {
        invalid("File foto tidak ditemukan di perangkat.")
    })?;
    let mime = detect_photo_mime(&bytes)
        .ok_or_else(|| invalid("File foto di perangkat rusak."))?;
    Ok((mime.to_string(), encode_base64_standard(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{upsert_material, upsert_product_recipe, RawMaterialInput};
    use crate::migrate::{open_database, run_migrations};
    use std::collections::HashMap;

    fn jpeg_bytes(size: usize) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
        bytes.resize(size, 0x41);
        bytes
    }

    fn png_bytes() -> Vec<u8> {
        let mut bytes = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        bytes.extend_from_slice(b"fake-png-payload");
        bytes
    }

    fn test_db_with_product() -> (tempfile::TempDir, Connection, PathBuf, String) {
        let dir = tempfile::tempdir().expect("tempdir");
        let db_path = dir.path().join("kasirhpp.db");
        let mut conn = open_database(&db_path).expect("open database");
        run_migrations(&mut conn).expect("run migrations");
        let photos_dir = dir.path().join("photos");
        let material = upsert_material(
            &mut conn,
            &RawMaterialInput {
                material_id: None,
                sku: "KOPI-001".to_string(),
                name: "Kopi".to_string(),
                purchase_unit_label: "Pack".to_string(),
                base_unit_label: "g".to_string(),
                conversion_factor: 1000.0,
                min_stock_base_qty: 0.0,
                purchase_price: 100_000,
            },
        )
        .expect("material");
        let product = crate::catalog::upsert_product_recipe(
            &mut conn,
            &crate::catalog::ProductRecipeInput {
                product_id: None,
                sku: "RB-001".to_string(),
                name: "Roti Bakar Cokelat".to_string(),
                category_id: "cat-food-01".to_string(),
                selling_price: 15000,
                unit_production_cost: 1000,
                ingredients: vec![crate::catalog::RecipeIngredientInput {
                    material_id: material.id,
                    usage_qty: 2.0,
                }],
            },
        )
        .expect("product");
        (dir, conn, photos_dir, product.id)
    }

    #[test]
    fn base64_round_trip_and_rejections() {
        for bytes in [vec![], vec![0], vec![0, 1], vec![0, 1, 2], jpeg_bytes(100)] {
            let encoded = encode_base64_standard(&bytes);
            assert_eq!(decode_base64_standard(&encoded).expect("decode"), bytes);
        }
        assert_eq!(encode_base64_standard(b"Man"), "TWFu");
        assert_eq!(decode_base64_standard("TWFu").expect("decode"), b"Man");
        assert_eq!(decode_base64_standard("TW==").expect("decode"), b"M");
        // Strictness: bad length, bad chars, bad padding placement.
        assert!(decode_base64_standard("TWF").is_err());
        assert!(decode_base64_standard("TW=u").is_err());
        assert!(decode_base64_standard("TQ====").is_err());
        assert!(decode_base64_standard("T W Fu").is_err());
        assert_eq!(decode_base64_standard("").expect("empty"), Vec::<u8>::new());
    }

    #[test]
    fn magic_bytes_detect_jpeg_png_and_reject_others() {
        assert_eq!(detect_photo_mime(&jpeg_bytes(10)), Some("image/jpeg"));
        assert_eq!(detect_photo_mime(&png_bytes()), Some("image/png"));
        assert_eq!(detect_photo_mime(b"GIF89a........"), None);
        assert_eq!(detect_photo_mime(b"hello world"), None);
        assert_eq!(detect_photo_mime(&[]), None);
    }

    #[test]
    fn set_and_remove_photo_round_trip() {
        let (_dir, mut conn, photos_dir, product_id) = test_db_with_product();
        let base64 = encode_base64_standard(&jpeg_bytes(512));
        let updated =
            set_product_photo(&mut conn, &photos_dir, &product_id, "image/jpeg", &base64)
                .expect("set photo");
        assert_eq!(updated.photo_path.as_deref(), Some(format!("{product_id}.jpg").as_str()));
        assert!(photos_dir.join(format!("{product_id}.jpg")).exists());
        let (mime, back) =
            product_photo_data(&conn, &photos_dir, &product_id).expect("read photo");
        assert_eq!(mime, "image/jpeg");
        assert_eq!(back, base64);
        let removed = remove_product_photo(&mut conn, &photos_dir, &product_id)
            .expect("remove photo");
        assert_eq!(removed.photo_path, None);
        assert!(!photos_dir.join(format!("{product_id}.jpg")).exists());
        assert!(product_photo_data(&conn, &photos_dir, &product_id).is_err());
    }

    #[test]
    fn set_photo_rejects_bad_inputs() {
        let (_dir, mut conn, photos_dir, product_id) = test_db_with_product();
        // Unknown product.
        assert!(set_product_photo(
            &mut conn,
            &photos_dir,
            "no-such-product",
            "image/jpeg",
            &encode_base64_standard(&jpeg_bytes(10))
        )
        .is_err());
        // Non-image bytes.
        assert!(set_product_photo(
            &mut conn,
            &photos_dir,
            &product_id,
            "image/jpeg",
            &encode_base64_standard(b"this is not an image at all, really")
        )
        .is_err());
        // Claimed MIME does not match the bytes (PNG bytes, JPEG claim).
        assert!(set_product_photo(
            &mut conn,
            &photos_dir,
            &product_id,
            "image/jpeg",
            &encode_base64_standard(&png_bytes())
        )
        .is_err());
        // Oversize (1 MB + 1 byte of JPEG).
        assert!(set_product_photo(
            &mut conn,
            &photos_dir,
            &product_id,
            "image/jpeg",
            &encode_base64_standard(&jpeg_bytes(MAX_PHOTO_BYTES + 1))
        )
        .is_err());
        // Invalid base64.
        assert!(set_product_photo(&mut conn, &photos_dir, &product_id, "image/jpeg", "%%%")
            .is_err());
        // Nothing was written on any failure.
        assert_eq!(
            product_photo_paths(&conn).expect("list photos").len(),
            0
        );
    }

    #[test]
    fn photo_paths_are_plain_file_names_only() {
        assert!(photo_file_name("../evil", "jpg").is_err());
        assert!(photo_file_name("a/b", "jpg").is_err());
        assert!(photo_file_name("a\\b", "jpg").is_err());
        assert!(photo_file_name("", "jpg").is_err());
        assert_eq!(
            photo_file_name("abc-123", "jpg").expect("ok"),
            "abc-123.jpg"
        );
        assert!(validated_stored_file_name("photos/abc.jpg").is_err());
        assert!(validated_stored_file_name("../abc.jpg").is_err());
        assert_eq!(
            validated_stored_file_name("abc.jpg").expect("ok"),
            "abc.jpg"
        );
    }

    #[test]
    fn photo_paths_list_only_products_with_photos() {
        let (_dir, mut conn, photos_dir, product_id) = test_db_with_product();
        assert_eq!(
            product_photo_paths(&conn).expect("list photos").len(),
            0
        );
        set_product_photo(
            &mut conn,
            &photos_dir,
            &product_id,
            "image/png",
            &encode_base64_standard(&png_bytes()),
        )
        .expect("set png photo");
        let mut seen = HashMap::new();
        for (id, path) in product_photo_paths(&conn).expect("list photos") {
            seen.insert(id, path);
        }
        assert_eq!(seen.len(), 1);
        assert_eq!(
            seen.get(&product_id).map(String::as_str),
            Some(format!("{product_id}.png").as_str())
        );
    }
}
