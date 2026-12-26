pub mod js_bridge;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use alloy_primitives::keccak256;
use argon2::Argon2;
use bip39::{Language as Bip39Lang, Mnemonic};
use browser_storage::models::{Web3AccountRecord, Web3NetworkRecord};
use browser_storage::StorageManager;
use k256::ecdsa::SigningKey;
use k256::elliptic_curve::PrimeField;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use thiserror::Error;
use zeroize::Zeroizing;

#[derive(Debug, Error)]
pub enum Web3Error {
    #[error("Storage error: {0}")]
    Storage(#[from] browser_storage::StorageError),
    #[error("Mnemonic error: {0}")]
    Mnemonic(String),
    #[error("Crypto error: {0}")]
    Crypto(String),
    #[error("Wallet is locked")]
    Locked,
    #[error("RPC error: {0}")]
    Rpc(String),
    #[error("Network not found for chain_id {0}")]
    NetworkNotFound(i64),
    #[error("User rejected the request")]
    UserRejected,
}

pub type Result<T> = std::result::Result<T, Web3Error>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingWeb3Request {
    pub ipc_id: u64,
    pub origin: String,
    pub method: String,
    pub params: Value,
    pub to: Option<String>,
    pub value_wei: Option<String>,
    pub data_hex: Option<String>,
}

pub struct Web3WalletManager {
    storage: StorageManager,
    unlocked_key: Option<Zeroizing<[u8; 32]>>,
    active_address: Option<String>,
    active_chain_id: i64,
    http: reqwest::Client,
}

impl Web3WalletManager {
    pub fn new(storage: StorageManager) -> Self {
        let accounts = storage.list_web3_accounts().unwrap_or_default();
        let (active_address, active_chain_id) = if let Some(first) = accounts.first() {
            (Some(first.address.clone()), first.active_chain_id)
        } else {
            (None, 1)
        };
        Self {
            storage,
            unlocked_key: None,
            active_address,
            active_chain_id,
            http: reqwest::Client::new(),
        }
    }

    pub fn has_wallet(&self) -> bool {
        self.storage
            .list_web3_accounts()
            .map(|a| !a.is_empty())
            .unwrap_or(false)
    }

    pub fn is_unlocked(&self) -> bool {
        self.unlocked_key.is_some()
    }

    pub fn active_address(&self) -> Option<&str> {
        self.active_address.as_deref()
    }

    pub fn active_chain_id(&self) -> i64 {
        self.active_chain_id
    }

    pub fn lock(&mut self) {
        self.unlocked_key = None;
    }

    pub fn generate_mnemonic(word_count: usize) -> Result<String> {
        let entropy_bytes = match word_count {
            24 => 32,
            _ => 16, // 12 words
        };
        let mut entropy = Zeroizing::new(vec![0u8; entropy_bytes]);
        rand::thread_rng().fill_bytes(&mut entropy);
        let mnemonic = Mnemonic::from_entropy_in(Bip39Lang::English, &entropy)
            .map_err(|e| Web3Error::Mnemonic(e.to_string()))?;
        Ok(mnemonic.to_string())
    }

    pub fn create_or_import_wallet(
        &mut self,
        label: &str,
        mnemonic_phrase: &str,
        master_password: &str,
    ) -> Result<String> {
        let private_key = derive_eth_key_from_mnemonic(mnemonic_phrase)?;
        let address = eth_address_from_key(&private_key)?;

        let mut salt = [0u8; 16];
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut salt);
        rand::thread_rng().fill_bytes(&mut nonce_bytes);

        let enc_key = derive_argon2_key(master_password, &salt)?;
        let cipher = Aes256Gcm::new_from_slice(&*enc_key)
            .map_err(|e| Web3Error::Crypto(e.to_string()))?;
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), private_key.as_slice())
            .map_err(|e| Web3Error::Crypto(e.to_string()))?;

        self.storage.save_web3_account(
            label,
            &address,
            &ciphertext,
            &salt,
            &nonce_bytes,
            self.active_chain_id,
        )?;

        self.unlocked_key = Some(private_key);
        self.active_address = Some(address.clone());
        Ok(address)
    }

    pub fn unlock(&mut self, master_password: &str) -> Result<String> {
        let accounts = self.storage.list_web3_accounts()?;
        let account = accounts
            .into_iter()
            .next()
            .ok_or_else(|| Web3Error::Crypto("No wallet configured".into()))?;

        let enc_key = derive_argon2_key(master_password, &account.salt)?;
        let cipher = Aes256Gcm::new_from_slice(&*enc_key)
            .map_err(|e| Web3Error::Crypto(e.to_string()))?;
        let plaintext = cipher
            .decrypt(
                Nonce::from_slice(&account.nonce),
                account.encrypted_secret.as_slice(),
            )
            .map_err(|_| Web3Error::Crypto("Invalid master password".into()))?;

        if plaintext.len() != 32 {
            return Err(Web3Error::Crypto("Invalid decrypted key length".into()));
        }
        let mut key = Zeroizing::new([0u8; 32]);
        key.copy_from_slice(&plaintext);
        self.unlocked_key = Some(key);
        self.active_address = Some(account.address.clone());
        self.active_chain_id = account.active_chain_id;
        Ok(account.address)
    }

    pub fn switch_chain(&mut self, chain_id: i64) -> Result<()> {
        let nets = self.storage.list_web3_networks()?;
        if !nets.iter().any(|n| n.chain_id == chain_id) {
            return Err(Web3Error::NetworkNotFound(chain_id));
        }
        self.active_chain_id = chain_id;
        if let Some(addr) = &self.active_address {
            self.storage.update_web3_account_chain(addr, chain_id)?;
        }
        Ok(())
    }

    pub fn list_networks(&self) -> Result<Vec<Web3NetworkRecord>> {
        Ok(self.storage.list_web3_networks()?)
    }

    pub fn list_accounts(&self) -> Result<Vec<Web3AccountRecord>> {
        Ok(self.storage.list_web3_accounts()?)
    }

    /// Signs a message according to EIP-191 personal_sign.
    pub fn personal_sign(&self, message_bytes: &[u8]) -> Result<String> {
        let key = self.unlocked_key.as_ref().ok_or(Web3Error::Locked)?;
        let prefix = format!("\x19Ethereum Signed Message:\n{}", message_bytes.len());
        let mut payload = Vec::with_capacity(prefix.len() + message_bytes.len());
        payload.extend_from_slice(prefix.as_bytes());
        payload.extend_from_slice(message_bytes);
        let digest = keccak256(&payload);

        let signing_key = SigningKey::from_bytes((&**key).into())
            .map_err(|e| Web3Error::Crypto(e.to_string()))?;
        let (sig, recid) = signing_key
            .sign_prehash_recoverable(digest.as_slice())
            .map_err(|e| Web3Error::Crypto(e.to_string()))?;
        let mut out = [0u8; 65];
        out[..64].copy_from_slice(&sig.to_bytes());
        out[64] = recid.to_byte() + 27;
        Ok(format!("0x{}", hex::encode(out)))
    }

    /// Executes an EVM JSON-RPC call against the active network's RPC URL.
    pub async fn rpc_call(&self, chain_id: i64, method: &str, params: Value) -> Result<Value> {
        let nets = self.storage.list_web3_networks()?;
        let net = nets
            .into_iter()
            .find(|n| n.chain_id == chain_id)
            .ok_or(Web3Error::NetworkNotFound(chain_id))?;

        let body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params
        });
        let resp = self
            .http
            .post(&net.rpc_url)
            .json(&body)
            .send()
            .await
            .map_err(|e| Web3Error::Rpc(e.to_string()))?;
        let val: Value = resp
            .json()
            .await
            .map_err(|e| Web3Error::Rpc(e.to_string()))?;
        if let Some(err) = val.get("error") {
            return Err(Web3Error::Rpc(err.to_string()));
        }
        Ok(val.get("result").cloned().unwrap_or(Value::Null))
    }
}

fn derive_argon2_key(password: &str, salt: &[u8]) -> Result<Zeroizing<[u8; 32]>> {
    let mut out = Zeroizing::new([0u8; 32]);
    Argon2::default()
        .hash_password_into(password.as_bytes(), salt, &mut *out)
        .map_err(|e| Web3Error::Crypto(e.to_string()))?;
    Ok(out)
}

fn hmac_sha512(key: &[u8], data: &[u8]) -> [u8; 64] {
    let mut k_pad = [0u8; 128];
    if key.len() > 128 {
        let hashed = Sha512::digest(key);
        k_pad[..64].copy_from_slice(&hashed);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }
    let mut i_key_pad = [0x36u8; 128];
    let mut o_key_pad = [0x5cu8; 128];
    for i in 0..128 {
        i_key_pad[i] ^= k_pad[i];
        o_key_pad[i] ^= k_pad[i];
    }
    let mut inner = Sha512::new();
    inner.update(i_key_pad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha512::new();
    outer.update(o_key_pad);
    outer.update(inner_hash);
    let res = outer.finalize();
    let mut out = [0u8; 64];
    out.copy_from_slice(&res);
    out
}

/// Derives m/44'/60'/0'/0/0 Ethereum private key from BIP-39 mnemonic.
fn derive_eth_key_from_mnemonic(phrase: &str) -> Result<Zeroizing<[u8; 32]>> {
    let mnemonic = Mnemonic::parse_in_normalized(Bip39Lang::English, phrase)
        .map_err(|e| Web3Error::Mnemonic(e.to_string()))?;
    let seed = Zeroizing::new(mnemonic.to_seed(""));
    let master = hmac_sha512(b"Bitcoin seed", &*seed);
    let mut key = Zeroizing::new([0u8; 32]);
    let mut chain = Zeroizing::new([0u8; 32]);
    key.copy_from_slice(&master[..32]);
    chain.copy_from_slice(&master[32..]);

    // Standard Ethereum derivation path: m/44'/60'/0'/0/0
    let path: [u32; 5] = [
        44 | 0x8000_0000,
        60 | 0x8000_0000,
        0 | 0x8000_0000,
        0,
        0,
    ];
    for index in path {
        let mut data = Zeroizing::new(Vec::with_capacity(37));
        if index & 0x8000_0000 != 0 {
            data.push(0);
            data.extend_from_slice(&*key);
        } else {
            let sk = SigningKey::from_bytes((&*key).into())
                .map_err(|e| Web3Error::Crypto(e.to_string()))?;
            let pk = sk.verifying_key().to_encoded_point(true);
            data.extend_from_slice(pk.as_bytes());
        }
        data.extend_from_slice(&index.to_be_bytes());
        let child = hmac_sha512(&*chain, &data);

        let il = k256::Scalar::from_repr_vartime((*k256::FieldBytes::from_slice(&child[..32])).into())
            .ok_or_else(|| Web3Error::Crypto("Invalid child scalar".into()))?;
        let parent_sk = SigningKey::from_bytes((&*key).into())
            .map_err(|e| Web3Error::Crypto(e.to_string()))?;
        let parent_scalar = *parent_sk.as_nonzero_scalar();
        let next_scalar = il + parent_scalar.as_ref();
        let next_bytes: [u8; 32] = next_scalar.to_bytes().into();
        key.copy_from_slice(&next_bytes);
        chain.copy_from_slice(&child[32..]);
    }
    Ok(key)
}

pub fn eth_address_from_key(key: &[u8; 32]) -> Result<String> {
    let sk = SigningKey::from_bytes(key.into()).map_err(|e| Web3Error::Crypto(e.to_string()))?;
    let uncompressed = sk.verifying_key().to_encoded_point(false);
    let pub_bytes = &uncompressed.as_bytes()[1..65];
    let hash = keccak256(pub_bytes);
    let addr_hex = hex::encode(&hash[12..32]);
    Ok(to_checksum_address(&addr_hex))
}

fn to_checksum_address(addr_lower_no_prefix: &str) -> String {
    let hash = keccak256(addr_lower_no_prefix.as_bytes());
    let hash_hex = hex::encode(hash);
    let mut out = String::with_capacity(42);
    out.push_str("0x");
    for (i, c) in addr_lower_no_prefix.chars().enumerate() {
        let nibble = u8::from_str_radix(&hash_hex[i..i + 1], 16).unwrap_or(0);
        if nibble >= 8 {
            out.push(c.to_ascii_uppercase());
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bip39_and_aes_gcm_roundtrip() {
        let storage = StorageManager::open_in_memory().unwrap();
        let mut mgr = Web3WalletManager::new(storage);
        // Standard test mnemonic ("test test ... junk")
        let phrase = "test test test test test test test test test test test junk";
        let addr = mgr
            .create_or_import_wallet("Main", phrase, "StrongPass!123")
            .unwrap();
        assert_eq!(addr, "0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266");

        mgr.lock();
        assert!(!mgr.is_unlocked());
        assert!(mgr.unlock("WrongPass").is_err());

        let unlocked_addr = mgr.unlock("StrongPass!123").unwrap();
        assert_eq!(unlocked_addr, addr);
        assert!(mgr.is_unlocked());

        let sig = mgr.personal_sign(b"Hello Sparrow").unwrap();
        assert!(sig.starts_with("0x"));
        assert_eq!(sig.len(), 132);
    }
}
