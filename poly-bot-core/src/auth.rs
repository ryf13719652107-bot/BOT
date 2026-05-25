use anyhow::{Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use hmac::{Hmac, Mac};
use poly_bot_common::config::PolymarketConfig;
use poly_bot_common::models::ApiCredentials;
use reqwest::Client;
use secp256k1::{Message, PublicKey, Secp256k1, SecretKey};
use sha2::Sha256;
use tracing::info;

type HmacSha256 = Hmac<Sha256>;

fn keccak256(data: &[u8]) -> [u8; 32] {
    use sha3::digest::Digest;
    use sha3::Keccak256;
    let mut hasher = Keccak256::new();
    hasher.update(data);
    let mut output = [0u8; 32];
    output.copy_from_slice(&hasher.finalize());
    output
}

fn derive_address(secret_key: &SecretKey, secp: &Secp256k1<secp256k1::All>) -> String {
    let pubkey = PublicKey::from_secret_key(secp, secret_key);
    let pubkey_bytes = pubkey.serialize_uncompressed();
    let hash = keccak256(&pubkey_bytes[1..]);
    let addr = &hash[12..];
    format!("0x{}", hex::encode(addr))
}

fn eip712_domain_separator(chain_id: u64) -> [u8; 32] {
    let type_hash = keccak256(
        b"EIP712Domain(string name,string version,uint256 chainId)",
    );

    let name_hash = keccak256(b"ClobAuthDomain");
    let version_hash = keccak256(b"1");

    let mut chain_id_bytes = [0u8; 32];
    chain_id_bytes[24..32].copy_from_slice(&chain_id.to_be_bytes());

    let mut prehash = Vec::with_capacity(128);
    prehash.extend_from_slice(&type_hash);
    prehash.extend_from_slice(&name_hash);
    prehash.extend_from_slice(&version_hash);
    prehash.extend_from_slice(&chain_id_bytes);

    keccak256(&prehash)
}

fn eip712_hash_struct(
    address: &str,
    timestamp: &str,
    nonce: u64,
    message: &str,
) -> [u8; 32] {
    let type_hash = keccak256(
        b"ClobAuth(address address,string timestamp,uint256 nonce,string message)",
    );

    let addr_bytes =
        hex::decode(address.trim_start_matches("0x")).expect("invalid address hex");

    let mut enc_address = [0u8; 32];
    enc_address[12..32].copy_from_slice(&addr_bytes);

    let enc_timestamp = keccak256(timestamp.as_bytes());

    let mut enc_nonce = [0u8; 32];
    enc_nonce[24..32].copy_from_slice(&nonce.to_be_bytes());

    let enc_message = keccak256(message.as_bytes());

    let mut prehash = Vec::with_capacity(160);
    prehash.extend_from_slice(&type_hash);
    prehash.extend_from_slice(&enc_address);
    prehash.extend_from_slice(&enc_timestamp);
    prehash.extend_from_slice(&enc_nonce);
    prehash.extend_from_slice(&enc_message);

    keccak256(&prehash)
}

fn eip712_sign(
    address: &str,
    timestamp: &str,
    nonce: u64,
    chain_id: u64,
    message: &str,
    secret_key: &SecretKey,
    secp: &Secp256k1<secp256k1::All>,
) -> String {
    let domain_separator = eip712_domain_separator(chain_id);
    let hash_struct = eip712_hash_struct(address, timestamp, nonce, message);

    let mut digest = [0u8; 66];
    digest[0] = 0x19;
    digest[1] = 0x01;
    digest[2..34].copy_from_slice(&domain_separator);
    digest[34..66].copy_from_slice(&hash_struct);
    let final_hash = keccak256(&digest);

    let msg = Message::from_digest(final_hash);
    let sig = secp.sign_ecdsa_recoverable(&msg, secret_key);
    let (rec_id, sig_bytes) = sig.serialize_compact();

    let mut sig_with_v = [0u8; 65];
    sig_with_v[..64].copy_from_slice(&sig_bytes);
    sig_with_v[64] = rec_id.to_i32() as u8 + 27;

    format!("0x{}", hex::encode(sig_with_v))
}

pub struct Authenticator {
    config: PolymarketConfig,
    http: Client,
    credentials: Option<ApiCredentials>,
    secp: Secp256k1<secp256k1::All>,
}

impl Authenticator {
    pub fn new(config: PolymarketConfig) -> Result<Self> {
        let mut builder = Client::builder().use_rustls_tls();
        if !config.clob_proxy_url.is_empty() {
            let proxy = reqwest::Proxy::all(&config.clob_proxy_url)
                .context("Invalid proxy URL")?;
            builder = builder.proxy(proxy);
        }
        let http = builder.build().context("Failed to build HTTP client")?;

        Ok(Self {
            config,
            http,
            credentials: None,
            secp: Secp256k1::new(),
        })
    }

    pub async fn derive_api_key(&mut self) -> Result<&ApiCredentials> {
        let private_key_hex = self.config.private_key.trim_start_matches("0x");
        if private_key_hex.is_empty() {
            anyhow::bail!("Private key is not configured. Set it in config.toml or POLY_PRIVATE_KEY env var");
        }
        let priv_bytes =
            hex::decode(private_key_hex).context("Invalid private key hex")?;

        let secret_key =
            SecretKey::from_slice(&priv_bytes).context("Invalid private key")?;

        let address = derive_address(&secret_key, &self.secp);
        info!(%address, "Derived signer address from private key");

        let timestamp = chrono::Utc::now().timestamp().to_string();
        let nonce: u64 = 0;
        let chain_id = self.config.chain_id;
        let message = "This message attests that I control the given wallet";

        let signature = eip712_sign(
            &address,
            &timestamp,
            nonce,
            chain_id,
            message,
            &secret_key,
            &self.secp,
        );

        let creds = match self
            .try_derive_api_key(&address, &timestamp, nonce, &signature)
            .await
        {
            Ok(creds) => creds,
            Err(e) => {
                info!("Derive failed: {}. Attempting create-api-key...", e);
                self.try_create_api_key(&address, &timestamp, nonce, &signature)
                    .await?
            }
        };

        info!("Successfully obtained L2 API key");
        self.credentials = Some(creds);
        Ok(self.credentials.as_ref().unwrap())
    }

    async fn try_derive_api_key(
        &self,
        address: &str,
        timestamp: &str,
        nonce: u64,
        signature: &str,
    ) -> Result<ApiCredentials> {
        info!("Trying GET /auth/derive-api-key");

        let url = format!("{}/auth/derive-api-key", self.config.clob_api_url);
        let resp = self
            .http
            .get(&url)
            .header("POLY_ADDRESS", address)
            .header("POLY_SIGNATURE", signature)
            .header("POLY_TIMESTAMP", timestamp)
            .header("POLY_NONCE", nonce.to_string())
            .send()
            .await
            .context("Failed to send derive-api-key request")?;

        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();

        if !status.is_success() {
            anyhow::bail!("derive-api-key: status={}, body={}", status, body);
        }

        let creds: ApiCredentials =
            serde_json::from_str(&body).context("Failed to parse credentials")?;
        Ok(creds)
    }

    async fn try_create_api_key(
        &self,
        address: &str,
        timestamp: &str,
        nonce: u64,
        signature: &str,
    ) -> Result<ApiCredentials> {
        info!("Trying POST /auth/api-key");

        let url = format!("{}/auth/api-key", self.config.clob_api_url);
        let resp = self
            .http
            .post(&url)
            .header("POLY_ADDRESS", address)
            .header("POLY_SIGNATURE", signature)
            .header("POLY_TIMESTAMP", timestamp)
            .header("POLY_NONCE", nonce.to_string())
            .send()
            .await
            .context("Failed to send create-api-key request")?;

        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();

        if !status.is_success() {
            anyhow::bail!("create-api-key: status={}, body={}", status, body);
        }

        let creds: ApiCredentials =
            serde_json::from_str(&body).context("Failed to parse credentials")?;
        Ok(creds)
    }

    pub fn credentials(&self) -> Option<&ApiCredentials> {
        self.credentials.as_ref()
    }

    pub fn sign_request(
        &self,
        method: &str,
        path: &str,
        body: &str,
    ) -> Result<(String, String)> {
        let creds = self
            .credentials
            .as_ref()
            .context("API credentials not derived yet")?;

        let timestamp = chrono::Utc::now().timestamp_millis().to_string();
        let message = format!("{}{}{}{}", timestamp, method, path, body);

        let mut mac =
            HmacSha256::new_from_slice(creds.secret.as_bytes())?;
        mac.update(message.as_bytes());
        let result = mac.finalize();
        let signature = BASE64.encode(result.into_bytes());

        Ok((timestamp, signature))
    }

    pub fn auth_headers(
        &self,
        method: &str,
        path: &str,
        body: &str,
    ) -> Result<Vec<(&str, String)>> {
        let creds = self
            .credentials
            .as_ref()
            .context("API credentials not derived yet")?;

        let (timestamp, signature) = self.sign_request(method, path, body)?;

        Ok(vec![
            ("POLY_API_KEY", creds.api_key.clone()),
            ("POLY_SIGNATURE", signature),
            ("POLY_PASSPHRASE", creds.passphrase.clone()),
            ("POLY_TIMESTAMP", timestamp),
        ])
    }

    pub fn ws_auth_payload(&self) -> Result<serde_json::Value> {
        let creds = self
            .credentials
            .as_ref()
            .context("API credentials not derived yet")?;

        Ok(serde_json::json!({
            "apikey": creds.api_key,
            "secret": creds.secret,
            "passphrase": creds.passphrase,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_derive_address() {
        let secp = Secp256k1::new();
        let secret_key = SecretKey::from_slice(&[1u8; 32]).unwrap();
        let addr = derive_address(&secret_key, &secp);
        assert!(addr.starts_with("0x"));
        assert_eq!(addr.len(), 42);
    }
}
