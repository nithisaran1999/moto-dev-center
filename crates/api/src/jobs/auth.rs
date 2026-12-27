//! Argon2id PHC validation, bounded verification, and CSPRNG token helpers.

use std::io::Read;
use std::time::Duration;

use argon2::{Algorithm, Argon2, Params, Version};
use moto_dev_center_core::{
    JOB_TOKEN_BYTES, MAX_JOB_ARGON2_MEMORY_KIB, MIN_JOB_ARGON2_MEMORY_KIB, sha256_hex,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Validated operator-generated Argon2id PHC configuration.
#[derive(Debug, Clone)]
pub struct PhcConfig {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
    pub salt: Vec<u8>,
    pub hash: Vec<u8>,
    pub credential_hash_digest: String,
}

/// Bounded Argon2id verification outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyError {
    Busy,
    Internal,
}

/// Parse a strict `argon2id$v=19$m=...,t=...,p=...$<salt>$<hash>` PHC string.
///
/// Rejects plaintext, non-Argon2id algorithms, unknown versions, duplicate or
/// extra parameters, over-budget memory costs, weak salts/hashes, and padding.
pub fn parse_argon2id_phc(raw: &str, max_memory_kib: u32) -> Result<PhcConfig, String> {
    if raw.is_empty() || raw.len() > 1024 || raw.chars().any(char::is_control) {
        return Err("invalid passphrase hash configuration".to_owned());
    }
    let parts: Vec<&str> = raw.split('$').collect();
    if parts.len() != 6 || !parts[0].is_empty() || parts[1] != "argon2id" || parts[2] != "v=19" {
        return Err("passphrase hash must be an Argon2id v19 PHC string".to_owned());
    }
    let mut memory_kib: Option<u32> = None;
    let mut iterations: Option<u32> = None;
    let mut parallelism: Option<u32> = None;
    for part in parts[3].split(',') {
        let Some((key, value)) = part.split_once('=') else {
            return Err("malformed PHC parameters".to_owned());
        };
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err("malformed PHC parameter value".to_owned());
        }
        let parsed: u32 = value
            .parse()
            .map_err(|_| "PHC parameter out of range".to_owned())?;
        match key {
            "m" if memory_kib.is_none() => memory_kib = Some(parsed),
            "t" if iterations.is_none() => iterations = Some(parsed),
            "p" if parallelism.is_none() => parallelism = Some(parsed),
            _ => return Err("duplicate or unknown PHC parameter".to_owned()),
        }
    }
    let memory_kib = memory_kib.ok_or_else(|| "missing PHC memory parameter".to_owned())?;
    let iterations = iterations.ok_or_else(|| "missing PHC iteration parameter".to_owned())?;
    let parallelism = parallelism.ok_or_else(|| "missing PHC parallelism parameter".to_owned())?;
    let effective_max = max_memory_kib.min(MAX_JOB_ARGON2_MEMORY_KIB);
    if !(MIN_JOB_ARGON2_MEMORY_KIB..=effective_max).contains(&memory_kib) {
        return Err("PHC memory cost is outside configured bounds".to_owned());
    }
    if !(1..=10).contains(&iterations) || !(1..=4).contains(&parallelism) {
        return Err("PHC time or parallelism cost is outside bounds".to_owned());
    }
    let salt = decode_base64_strict(parts[4]).map_err(|_| "malformed PHC salt".to_owned())?;
    let hash = decode_base64_strict(parts[5]).map_err(|_| "malformed PHC hash".to_owned())?;
    if !(16..=64).contains(&salt.len()) || !(32..=128).contains(&hash.len()) {
        return Err("PHC salt or hash length is outside bounds".to_owned());
    }
    Ok(PhcConfig {
        memory_kib,
        iterations,
        parallelism,
        salt,
        hash,
        credential_hash_digest: sha256_hex(raw.as_bytes()),
    })
}

/// Strict unpadded standard base64 decoder (PHC alphabet).
fn decode_base64_strict(input: &str) -> Result<Vec<u8>, ()> {
    if input.is_empty() || input.len() % 4 == 1 || input.contains('=') || input.len() > 256 {
        return Err(());
    }
    let mut accumulator: u32 = 0;
    let mut bits = 0u32;
    let mut output = Vec::with_capacity(input.len() * 3 / 4);
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(()),
        };
        accumulator = (accumulator << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push(((accumulator >> bits) & 0xff) as u8);
        }
    }
    // Trailing bits must be zero (canonical encoding).
    if bits > 0 && (accumulator & ((1 << bits) - 1)) != 0 {
        return Err(());
    }
    Ok(output)
}

/// Encode bytes as unpadded URL-safe base64.
fn encode_base64url(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut output = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let combined = (u32::from(chunk[0]) << 16)
            | (chunk.get(1).map_or(0, |b| u32::from(*b)) << 8)
            | chunk.get(2).map_or(0, |b| u32::from(*b));
        output.push(char::from(ALPHABET[((combined >> 18) & 63) as usize]));
        output.push(char::from(ALPHABET[((combined >> 12) & 63) as usize]));
        if chunk.len() > 1 {
            output.push(char::from(ALPHABET[((combined >> 6) & 63) as usize]));
        }
        if chunk.len() > 2 {
            output.push(char::from(ALPHABET[(combined & 63) as usize]));
        }
    }
    output
}

/// Generate a 32-byte CSPRNG token from the OS random device.
pub fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; JOB_TOKEN_BYTES];
    let mut file = std::fs::File::open("/dev/urandom")
        .map_err(|_| "system entropy source unavailable".to_owned())?;
    file.read_exact(&mut bytes)
        .map_err(|_| "system entropy source unavailable".to_owned())?;
    Ok(encode_base64url(&bytes))
}

/// Constant-time equality for fixed-length byte slices.
pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        difference |= a ^ b;
    }
    difference == 0
}

/// Acquire a bounded verification slot, then verify a credential in `spawn_blocking`.
pub async fn verify_passphrase(
    config: &PhcConfig,
    credential: &str,
    timeout: Duration,
    semaphore: &std::sync::Arc<Semaphore>,
) -> Result<bool, VerifyError> {
    let _permit: OwnedSemaphorePermit =
        tokio::time::timeout(timeout, semaphore.clone().acquire_owned())
            .await
            .map_err(|_| VerifyError::Busy)?
            .map_err(|_| VerifyError::Internal)?;

    let owned_config = config.clone();
    let owned_credential = credential.to_owned();
    let result = tokio::time::timeout(
        timeout,
        tokio::task::spawn_blocking(move || {
            let params = Params::new(
                owned_config.memory_kib,
                owned_config.iterations,
                owned_config.parallelism,
                Some(owned_config.hash.len()),
            )
            .map_err(|_| VerifyError::Internal)?;
            let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
            let mut computed = vec![0u8; owned_config.hash.len()];
            argon2
                .hash_password_into(
                    owned_credential.as_bytes(),
                    &owned_config.salt,
                    &mut computed,
                )
                .map_err(|_| VerifyError::Internal)?;
            Ok(constant_time_eq(&computed, &owned_config.hash))
        }),
    )
    .await;
    match result {
        Ok(Ok(inner)) => inner,
        Ok(Err(_)) => Err(VerifyError::Internal),
        Err(_) => Err(VerifyError::Busy),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn encode_base64_standard(input: &[u8]) -> String {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut output = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let combined = (u32::from(chunk[0]) << 16)
                | (chunk.get(1).map_or(0, |b| u32::from(*b)) << 8)
                | chunk.get(2).map_or(0, |b| u32::from(*b));
            output.push(char::from(ALPHABET[((combined >> 18) & 63) as usize]));
            output.push(char::from(ALPHABET[((combined >> 12) & 63) as usize]));
            if chunk.len() > 1 {
                output.push(char::from(ALPHABET[((combined >> 6) & 63) as usize]));
            }
            if chunk.len() > 2 {
                output.push(char::from(ALPHABET[(combined & 63) as usize]));
            }
        }
        output
    }

    #[test]
    fn parses_valid_argon2id_phc_and_rejects_unsafe_variants() {
        let salt = encode_base64_standard(&[7u8; 16]);
        let hash = encode_base64_standard(&[9u8; 32]);
        let valid = format!("$argon2id$v=19$m=32768,t=1,p=1${salt}${hash}");
        let parsed = parse_argon2id_phc(&valid, 65536).expect("valid PHC");
        assert_eq!(parsed.memory_kib, 32768);
        assert_eq!(parsed.iterations, 1);
        assert_eq!(parsed.salt.len(), 16);
        assert_eq!(parsed.hash.len(), 32);
        assert_eq!(parsed.credential_hash_digest.len(), 64);

        for invalid in [
            "plaintext-password",
            format!("$argon2i$v=19$m=32768,t=1,p=1${salt}${hash}").as_str(),
            format!("$argon2id$v=16$m=32768,t=1,p=1${salt}${hash}").as_str(),
            format!("$argon2id$v=19$m=131072,t=1,p=1${salt}${hash}").as_str(),
            format!("$argon2id$v=19$m=32768,t=1,p=1,m=32768${salt}${hash}").as_str(),
            format!("$argon2id$v=19$m=32768,t=11,p=1${salt}${hash}").as_str(),
            &format!("$argon2id$v=19$m=32768,t=1,p=1$A${hash}"),
            &format!("$argon2id$v=19$m=32768,t=1,p=1${salt}$AA=="),
        ] {
            assert!(
                parse_argon2id_phc(invalid, 65536).is_err(),
                "expected rejection for {invalid:?}"
            );
        }
    }

    #[tokio::test]
    async fn verification_is_bounded_by_concurrency_permit() {
        let salt = encode_base64_standard(&[7u8; 16]);
        let hash = encode_base64_standard(&[9u8; 32]);
        let phc = parse_argon2id_phc(
            &format!("$argon2id$v=19$m=32768,t=1,p=1${salt}${hash}"),
            65536,
        )
        .expect("valid PHC");
        let semaphore = Arc::new(Semaphore::new(1));
        let permit = semaphore.clone().acquire_owned().await.expect("permit");
        let outcome = verify_passphrase(
            &phc,
            "any-credential",
            Duration::from_millis(20),
            &semaphore,
        )
        .await;
        assert_eq!(outcome, Err(VerifyError::Busy));
        drop(permit);
    }

    #[test]
    fn tokens_are_random_and_constant_time_comparison_is_symmetric() {
        let first = random_token().expect("urandom");
        let second = random_token().expect("urandom");
        assert_ne!(first, second);
        assert_eq!(first.len(), 43);
        assert!(constant_time_eq(first.as_bytes(), first.as_bytes()));
        assert!(!constant_time_eq(first.as_bytes(), second.as_bytes()));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }
}
