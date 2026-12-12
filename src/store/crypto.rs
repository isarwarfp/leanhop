//! Private text is authenticated against both the task and event identifiers.
use anyhow::{anyhow, ensure, Context, Result};
use chacha20poly1305::{
    aead::{Aead, OsRng, Payload},
    AeadCore, KeyInit, XChaCha20Poly1305, XNonce,
};
pub fn new_key() -> String {
    use chacha20poly1305::aead::rand_core::RngCore;
    let mut key = [0u8; 32];
    OsRng.fill_bytes(&mut key);
    crate::hex(&key)
}

fn cipher() -> Result<XChaCha20Poly1305> {
    let key = std::env::var("LEANHOP_KEY").context("private history requires LEANHOP_KEY")?;
    ensure!(
        key.len() == 64 && key.is_ascii(),
        "expected 64 hex characters"
    );
    let bytes = (0..64)
        .step_by(2)
        .map(|i| u8::from_str_radix(&key[i..i + 2], 16))
        .collect::<Result<Vec<_>, _>>()?;
    XChaCha20Poly1305::new_from_slice(&bytes).map_err(|_| anyhow!("invalid key length"))
}

pub(super) fn seal(text: &str, aad: &str) -> Result<Vec<u8>> {
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let mut result = nonce.to_vec();
    result.extend(
        cipher()?
            .encrypt(
                &nonce,
                Payload {
                    msg: text.as_bytes(),
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| anyhow!("unable to encrypt"))?,
    );
    Ok(result)
}

pub(super) fn open(bytes: &[u8], aad: &str) -> Result<String> {
    ensure!(bytes.len() >= 40, "invalid protected record");
    let body = cipher()?
        .decrypt(
            XNonce::from_slice(&bytes[..24]),
            Payload {
                msg: &bytes[24..],
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| anyhow!("unable to decrypt: check LEANHOP_KEY"))?;
    Ok(String::from_utf8(body)?)
}
