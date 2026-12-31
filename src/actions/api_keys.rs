use laravel::str;
use sha2::{Digest, Sha256};

use crate::config::api_keys::ApiKeys;

pub fn hash_key(plain: &str) -> String {
    let digest = Sha256::digest(plain.as_bytes());

    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub struct NewKey {
    pub plain_text: String,
    pub key_hash: String,
}

pub async fn new_key() -> laravel::Result<NewKey> {
    let prefix = laravel::config().section::<ApiKeys>().prefix.clone();
    let plain_text = format!("{prefix}{}", str::random(64));
    let key_hash = hash_key(&plain_text);

    Ok(NewKey { plain_text, key_hash })
}
