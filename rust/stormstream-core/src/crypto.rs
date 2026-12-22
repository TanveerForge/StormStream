use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit, StreamCipher};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;
type Aes128CbcEnc = cbc::Encryptor<aes::Aes128>;
type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;
type Aes256CbcEnc = cbc::Encryptor<aes::Aes256>;
type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;
type Aes128Ctr = ctr::Ctr128BE<aes::Aes128>;
type Aes256Ctr = ctr::Ctr128BE<aes::Aes256>;

pub fn base64_encode(input: &str) -> String {
    STANDARD.encode(input.as_bytes())
}

pub fn base64_decode(input: &str) -> Result<String, String> {
    let bytes = STANDARD
        .decode(input.trim())
        .map_err(|e| format!("Invalid base64: {e}"))?;
    String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8: {e}"))
}

pub fn sha256_bytes(input: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(input);
    hasher.finalize().into()
}

pub fn sha256_hex(input: &str) -> String {
    hex::encode(sha256_bytes(input.as_bytes()))
}

pub fn hmac_sha256_hex(key: &str, message: &str) -> Result<String, String> {
    let mut mac = HmacSha256::new_from_slice(key.as_bytes())
        .map_err(|e| format!("HMAC key error: {e}"))?;
    mac.update(message.as_bytes());
    Ok(hex::encode(mac.finalize().into_bytes()))
}

pub fn pbkdf2_sha256_hex(
    password: &str,
    salt: &str,
    iterations: u32,
    key_len_bytes: usize,
) -> Result<String, String> {
    if iterations == 0 || iterations > 1_000_000 {
        return Err("PBKDF2 iterations must be in 1..=1_000_000".into());
    }
    if key_len_bytes == 0 || key_len_bytes > 1024 {
        return Err("PBKDF2 key length must be in 1..=1024 bytes".into());
    }
    let mut out = vec![0u8; key_len_bytes];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), salt.as_bytes(), iterations, &mut out);
    Ok(hex::encode(out))
}

pub fn aes_cbc_encrypt_hex(key_hex: &str, iv_hex: &str, plaintext: &str) -> Result<String, String> {
    let key = hex::decode(key_hex).map_err(|e| format!("Invalid key hex: {e}"))?;
    let iv = hex::decode(iv_hex).map_err(|e| format!("Invalid IV hex: {e}"))?;
    if iv.len() != 16 {
        return Err("AES-CBC IV must be 16 bytes".into());
    }
    let pt = plaintext.as_bytes();
    let out = match key.len() {
        16 => Aes128CbcEnc::new_from_slices(&key, &iv)
            .map_err(|e| e.to_string())?
            .encrypt_padded_vec_mut::<Pkcs7>(pt),
        32 => Aes256CbcEnc::new_from_slices(&key, &iv)
            .map_err(|e| e.to_string())?
            .encrypt_padded_vec_mut::<Pkcs7>(pt),
        other => return Err(format!("AES-CBC key must be 16 or 32 bytes (got {other})")),
    };
    Ok(hex::encode(out))
}

pub fn aes_cbc_decrypt_utf8(
    key_hex: &str,
    iv_hex: &str,
    ciphertext_hex: &str,
) -> Result<String, String> {
    let key = hex::decode(key_hex).map_err(|e| format!("Invalid key hex: {e}"))?;
    let iv = hex::decode(iv_hex).map_err(|e| format!("Invalid IV hex: {e}"))?;
    let ct = hex::decode(ciphertext_hex).map_err(|e| format!("Invalid ciphertext hex: {e}"))?;
    if iv.len() != 16 {
        return Err("AES-CBC IV must be 16 bytes".into());
    }
    let pt = match key.len() {
        16 => Aes128CbcDec::new_from_slices(&key, &iv)
            .map_err(|e| e.to_string())?
            .decrypt_padded_vec_mut::<Pkcs7>(&ct)
            .map_err(|_| "AES-CBC decryption failed (bad padding or key)".to_string())?,
        32 => Aes256CbcDec::new_from_slices(&key, &iv)
            .map_err(|e| e.to_string())?
            .decrypt_padded_vec_mut::<Pkcs7>(&ct)
            .map_err(|_| "AES-CBC decryption failed (bad padding or key)".to_string())?,
        other => return Err(format!("AES-CBC key must be 16 or 32 bytes (got {other})")),
    };
    String::from_utf8(pt).map_err(|e| format!("Decrypted output is not valid UTF-8: {e}"))
}

pub fn aes_ctr_crypt_hex(key_hex: &str, counter_hex: &str, input: &[u8]) -> Result<Vec<u8>, String> {
    let key = hex::decode(key_hex).map_err(|e| format!("Invalid key hex: {e}"))?;
    let ctr = hex::decode(counter_hex).map_err(|e| format!("Invalid counter hex: {e}"))?;
    if ctr.len() != 16 {
        return Err("AES-CTR counter must be 16 bytes".into());
    }
    let mut buf = input.to_vec();
    match key.len() {
        16 => {
            let mut cipher = Aes128Ctr::new_from_slices(&key, &ctr).map_err(|e| e.to_string())?;
            cipher.apply_keystream(&mut buf);
        }
        32 => {
            let mut cipher = Aes256Ctr::new_from_slices(&key, &ctr).map_err(|e| e.to_string())?;
            cipher.apply_keystream(&mut buf);
        }
        other => return Err(format!("AES-CTR key must be 16 or 32 bytes (got {other})")),
    }
    Ok(buf)
}

pub fn aes_ctr_encrypt_hex(key_hex: &str, counter_hex: &str, plaintext: &str) -> Result<String, String> {
    Ok(hex::encode(aes_ctr_crypt_hex(
        key_hex,
        counter_hex,
        plaintext.as_bytes(),
    )?))
}

pub fn aes_ctr_decrypt_utf8(
    key_hex: &str,
    counter_hex: &str,
    ciphertext_hex: &str,
) -> Result<String, String> {
    let ct = hex::decode(ciphertext_hex).map_err(|e| format!("Invalid ciphertext hex: {e}"))?;
    let pt = aes_ctr_crypt_hex(key_hex, counter_hex, &ct)?;
    String::from_utf8(pt).map_err(|e| format!("Decrypted output is not valid UTF-8: {e}"))
}
