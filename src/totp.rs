use base64::Engine;
use hmac::{Hmac, Mac};
use qrcode::{render::svg, QrCode};
use rand::RngCore;
use sha1::Sha1;
use std::time::{SystemTime, UNIX_EPOCH};

type HmacSha1 = Hmac<Sha1>;

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

pub fn generate_base32_secret() -> String {
    let mut bytes = [0u8; 20];
    rand::thread_rng().fill_bytes(&mut bytes);
    base32_encode(&bytes)
}

pub fn base32_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() * 8 + 4) / 5);
    let mut buffer: u32 = 0;
    let mut bits_left = 0;
    for &b in data {
        buffer = (buffer << 8) | u32::from(b);
        bits_left += 8;
        while bits_left >= 5 {
            bits_left -= 5;
            let idx = ((buffer >> bits_left) & 0x1f) as usize;
            out.push(BASE32_ALPHABET[idx] as char);
        }
    }
    if bits_left > 0 {
        let idx = ((buffer << (5 - bits_left)) & 0x1f) as usize;
        out.push(BASE32_ALPHABET[idx] as char);
    }
    out
}

pub fn base32_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut buffer: u32 = 0;
    let mut bits_left = 0;
    let mut out = Vec::with_capacity(input.len() * 5 / 8);

    for ch in input.chars() {
        if ch == '=' || ch.is_whitespace() || ch == '-' {
            continue;
        }
        let upper = ch.to_ascii_uppercase();
        let val = match upper {
            'A'..='Z' => (upper as u8 - b'A') as u32,
            '2'..='7' => (upper as u8 - b'2' + 26) as u32,
            _ => return Err("Caractère Base32 invalide".to_string()),
        };
        buffer = (buffer << 5) | val;
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xff) as u8);
        }
    }
    Ok(out)
}

pub fn totp_code_at_step(secret_bytes: &[u8], step: u64) -> String {
    let mut mac = HmacSha1::new_from_slice(secret_bytes).expect("HMAC accepts any key size");
    mac.update(&step.to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let offset = (hash[hash.len() - 1] & 0x0f) as usize;
    let bin_code = (u32::from(hash[offset] & 0x7f) << 24)
        | (u32::from(hash[offset + 1]) << 16)
        | (u32::from(hash[offset + 2]) << 8)
        | u32::from(hash[offset + 3]);
    format!("{:06}", bin_code % 1_000_000)
}

#[cfg(test)]
pub fn totp_code_at(secret_bytes: &[u8], unix_secs: u64) -> String {
    totp_code_at_step(secret_bytes, unix_secs / 30)
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn verify_totp_at(secret_b32: &str, user_code: &str, unix_secs: u64) -> bool {
    let clean: String = user_code.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.len() != 6 || user_code.chars().any(|c| !c.is_ascii_digit() && !c.is_whitespace() && c != '-') {
        return false;
    }
    let Ok(secret_bytes) = base32_decode(secret_b32) else {
        return false;
    };
    if secret_bytes.is_empty() {
        return false;
    }
    let step = unix_secs / 30;
    let mut matched = false;
    for offset in [-1i64, 0, 1] {
        let candidate_step = if offset < 0 {
            step.saturating_sub(1)
        } else {
            step.saturating_add(offset as u64)
        };
        let expected = totp_code_at_step(&secret_bytes, candidate_step);
        if constant_time_eq(&expected, &clean) {
            matched = true;
        }
    }
    matched
}

pub fn verify_totp(secret_b32: &str, user_code: &str) -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    verify_totp_at(secret_b32, user_code, now)
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn build_otpauth_uri(issuer: &str, username: &str, secret_b32: &str) -> String {
    let iss = pct_encode(issuer);
    let user = pct_encode(username);
    format!(
        "otpauth://totp/{iss}:{user}?secret={secret_b32}&issuer={iss}&algorithm=SHA1&digits=6&period=30"
    )
}

pub fn qr_svg_data_uri(uri: &str) -> Result<String, String> {
    let code = QrCode::new(uri.as_bytes()).map_err(|e| format!("QR TOTP impossible: {e}"))?;
    let svg_xml = code
        .render::<svg::Color>()
        .min_dimensions(200, 200)
        .quiet_zone(true)
        .dark_color(svg::Color("#22182e"))
        .light_color(svg::Color("#ffffff"))
        .build();
    let encoded = base64::engine::general_purpose::STANDARD.encode(svg_xml.as_bytes());
    Ok(format!("data:image/svg+xml;base64,{encoded}"))
}

pub fn generate_recovery_codes(count: usize) -> Vec<String> {
    (0..count)
        .map(|_| {
            let mut bytes = [0u8; 4];
            rand::thread_rng().fill_bytes(&mut bytes);
            let h = hex::encode_upper(bytes);
            format!("{}-{}", &h[..4], &h[4..])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base32_round_trip_and_rfc6238_vector() {
        // RFC 6238 SHA1 test vector: secret ASCII "12345678901234567890"
        let raw = b"12345678901234567890";
        let b32 = base32_encode(raw);
        assert_eq!(b32, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(base32_decode(&b32).unwrap(), raw);

        // At t = 59s, step = 1, RFC 6238 SHA1 8-digit = 94287082 -> 6-digit = 287082
        assert_eq!(totp_code_at(raw, 59), "287082");
        assert!(verify_totp_at(&b32, "287082", 59));
        assert!(verify_totp_at(&b32, "287 082", 60)); // step tolerance
        assert!(!verify_totp_at(&b32, "000000", 59));
    }

    #[test]
    fn generates_qr_svg_and_recovery_codes() {
        let secret = generate_base32_secret();
        assert_eq!(base32_decode(&secret).unwrap().len(), 20);
        let uri = build_otpauth_uri("GitNook", "jessica", &secret);
        assert!(uri.starts_with("otpauth://totp/GitNook:jessica?secret="));
        let data_uri = qr_svg_data_uri(&uri).unwrap();
        assert!(data_uri.starts_with("data:image/svg+xml;base64,"));
        let codes = generate_recovery_codes(8);
        assert_eq!(codes.len(), 8);
        assert_eq!(codes[0].len(), 9);
        assert_eq!(&codes[0][4..5], "-");
    }
}
