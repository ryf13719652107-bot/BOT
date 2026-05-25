use anyhow::{Context, Result};
use poly_bot_common::config::PolymarketConfig;
use poly_bot_common::models::{Order, OrderSide, OrderStatus, OrderType};
use reqwest::Client;
use secp256k1::{Message, PublicKey, Secp256k1, SecretKey};
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

use crate::auth::Authenticator;

fn keccak256(data: &[u8]) -> [u8; 32] {
    use sha3::digest::Digest;
    use sha3::Keccak256;
    let mut hasher = Keccak256::new();
    hasher.update(data);
    let mut output = [0u8; 32];
    output.copy_from_slice(&hasher.finalize());
    output
}

fn to_checksummed_address(addr: &str) -> String {
    let addr = addr.trim_start_matches("0x").to_lowercase();
    if addr.len() != 40 {
        return format!("0x{}", addr);
    }
    let hash = hex::encode(keccak256(addr.as_bytes()));
    let mut result = String::from("0x");
    for (i, ch) in addr.chars().enumerate() {
        if ch >= 'a' && ch <= 'f' {
            let hash_byte = hash.as_bytes()[i];
            if hash_byte >= b'8' {
                result.push(ch.to_ascii_uppercase());
            } else {
                result.push(ch);
            }
        } else {
            result.push(ch);
        }
    }
    result
}

fn decimal_to_bytes32(s: &str) -> [u8; 32] {
    let mut result = [0u8; 32];
    for ch in s.chars() {
        let digit = match ch.to_digit(10) {
            Some(d) => d as u8,
            None => continue,
        };
        let mut carry = digit as u16;
        for i in (0..32).rev() {
            let val = result[i] as u16 * 10 + carry;
            result[i] = (val & 0xFF) as u8;
            carry = val >> 8;
        }
    }
    result
}

fn v2_domain_separator(chain_id: u64) -> [u8; 32] {
    let type_hash = keccak256(b"EIP712Domain(string name,string version,uint256 chainId)");
    let name_hash = keccak256(b"ClobAuthDomain");
    let version_hash = keccak256(b"2");

    let mut chain_id_bytes = [0u8; 32];
    chain_id_bytes[24..32].copy_from_slice(&chain_id.to_be_bytes());

    let mut prehash = Vec::with_capacity(128);
    prehash.extend_from_slice(&type_hash);
    prehash.extend_from_slice(&name_hash);
    prehash.extend_from_slice(&version_hash);
    prehash.extend_from_slice(&chain_id_bytes);

    keccak256(&prehash)
}

fn v2_order_struct_hash(
    salt: u64,
    maker: &str,
    signer: &str,
    token_id: &str,
    maker_amount: u64,
    taker_amount: u64,
    side: u8,
    signature_type: u8,
    metadata: u64,
    builder: u64,
    timestamp: u64,
) -> [u8; 32] {
    let type_hash = keccak256(
        b"Order(uint256 salt,address maker,address signer,uint256 tokenId,uint256 makerAmount,uint256 takerAmount,Side side,uint8 signatureType,uint256 metadata,uint256 builder,uint256 timestamp)Side(uint8)",
    );

    let mut enc_salt = [0u8; 32];
    enc_salt[24..32].copy_from_slice(&salt.to_be_bytes());

    let maker_bytes = hex::decode(maker.trim_start_matches("0x")).unwrap_or_default();
    let mut enc_maker = [0u8; 32];
    if maker_bytes.len() == 20 {
        enc_maker[12..32].copy_from_slice(&maker_bytes);
    }

    let signer_bytes = hex::decode(signer.trim_start_matches("0x")).unwrap_or_default();
    let mut enc_signer = [0u8; 32];
    if signer_bytes.len() == 20 {
        enc_signer[12..32].copy_from_slice(&signer_bytes);
    }

    let enc_token_id = decimal_to_bytes32(token_id);

    let mut enc_maker_amount = [0u8; 32];
    enc_maker_amount[24..32].copy_from_slice(&maker_amount.to_be_bytes());

    let mut enc_taker_amount = [0u8; 32];
    enc_taker_amount[24..32].copy_from_slice(&taker_amount.to_be_bytes());

    let mut enc_side = [0u8; 32];
    enc_side[31] = side;

    let mut enc_sig_type = [0u8; 32];
    enc_sig_type[31] = signature_type;

    let mut enc_metadata = [0u8; 32];
    enc_metadata[24..32].copy_from_slice(&metadata.to_be_bytes());

    let mut enc_builder = [0u8; 32];
    enc_builder[24..32].copy_from_slice(&builder.to_be_bytes());

    let mut enc_timestamp = [0u8; 32];
    enc_timestamp[24..32].copy_from_slice(&timestamp.to_be_bytes());

    let mut prehash = Vec::with_capacity(384);
    prehash.extend_from_slice(&type_hash);
    prehash.extend_from_slice(&enc_salt);
    prehash.extend_from_slice(&enc_maker);
    prehash.extend_from_slice(&enc_signer);
    prehash.extend_from_slice(&enc_token_id);
    prehash.extend_from_slice(&enc_maker_amount);
    prehash.extend_from_slice(&enc_taker_amount);
    prehash.extend_from_slice(&enc_side);
    prehash.extend_from_slice(&enc_sig_type);
    prehash.extend_from_slice(&enc_metadata);
    prehash.extend_from_slice(&enc_builder);
    prehash.extend_from_slice(&enc_timestamp);

    keccak256(&prehash)
}

fn sign_v2_order(
    salt: u64,
    maker: &str,
    signer: &str,
    token_id: &str,
    maker_amount: u64,
    taker_amount: u64,
    side: u8,
    signature_type: u8,
    chain_id: u64,
    secret_key: &SecretKey,
    secp: &Secp256k1<secp256k1::All>,
) -> String {
    let domain_sep = v2_domain_separator(chain_id);
    let struct_hash = v2_order_struct_hash(
        salt,
        maker,
        signer,
        token_id,
        maker_amount,
        taker_amount,
        side,
        signature_type,
        0,
        0,
        chrono::Utc::now().timestamp() as u64,
    );

    let mut digest = [0u8; 66];
    digest[0] = 0x19;
    digest[1] = 0x01;
    digest[2..34].copy_from_slice(&domain_sep);
    digest[34..66].copy_from_slice(&struct_hash);
    let final_hash = keccak256(&digest);

    let msg = Message::from_digest(final_hash);
    let sig = secp.sign_ecdsa_recoverable(&msg, secret_key);
    let (rec_id, sig_bytes) = sig.serialize_compact();

    let mut sig_with_v = [0u8; 65];
    sig_with_v[..64].copy_from_slice(&sig_bytes);
    sig_with_v[64] = rec_id.to_i32() as u8 + 27;

    format!("0x{}", hex::encode(sig_with_v))
}

pub struct ExecutionEngine {
    config: PolymarketConfig,
    http: Client,
    authenticator: Arc<RwLock<Authenticator>>,
    eoa_address: String,
    proxy_address: Arc<RwLock<Option<String>>>,
    secp: Secp256k1<secp256k1::All>,
    secret_key: SecretKey,
}

impl ExecutionEngine {
    pub fn new(
        config: PolymarketConfig,
        authenticator: Arc<RwLock<Authenticator>>,
    ) -> Result<Self> {
        let mut builder = Client::builder().use_rustls_tls();
        if !config.clob_proxy_url.is_empty() {
            let proxy = reqwest::Proxy::all(&config.clob_proxy_url)
                .context("Invalid proxy URL")?;
            builder = builder.proxy(proxy);
        }
        let http = builder
            .build()
            .context("Failed to build HTTP client for execution")?;

        let private_key_hex = config.private_key.trim_start_matches("0x");
        if private_key_hex.is_empty() {
            anyhow::bail!("Private key is not configured");
        }
        let priv_bytes = hex::decode(private_key_hex).context("Invalid private key hex")?;
        let secret_key = SecretKey::from_slice(&priv_bytes).context("Invalid private key")?;
        let secp = Secp256k1::new();

        let pubkey = PublicKey::from_secret_key(&secp, &secret_key);
        let pubkey_bytes = pubkey.serialize_uncompressed();
        let hash = keccak256(&pubkey_bytes[1..]);
        let raw_addr = format!("0x{}", hex::encode(&hash[12..]));
        let eoa_address = to_checksummed_address(&raw_addr);

        info!(eoa_address = %eoa_address, "Execution engine initialized");

        Ok(Self {
            config,
            http,
            authenticator,
            eoa_address,
            proxy_address: Arc::new(RwLock::new(None)),
            secp,
            secret_key,
        })
    }

    async fn resolve_proxy_address(&self) -> Result<String> {
        {
            let proxy = self.proxy_address.read().await;
            if let Some(addr) = proxy.as_ref() {
                return Ok(addr.clone());
            }
        }

        if !self.config.funder_address.is_empty() {
            let mut proxy = self.proxy_address.write().await;
            *proxy = Some(self.config.funder_address.clone());
            return Ok(self.config.funder_address.clone());
        }

        let (api_key, sig, pass, ts) = {
            let auth = self.authenticator.read().await;
            let headers = auth.auth_headers("GET", "/user", "")?;
            (
                headers[0].1.clone(),
                headers[1].1.clone(),
                headers[2].1.clone(),
                headers[3].1.clone(),
            )
        };

        let url = format!(
            "{}/user?address={}",
            self.config.clob_api_url, self.eoa_address
        );

        let resp = self
            .http
            .get(&url)
            .header("POLY_API_KEY", &api_key)
            .header("POLY_SIGNATURE", &sig)
            .header("POLY_PASSPHRASE", &pass)
            .header("POLY_TIMESTAMP", &ts)
            .send()
            .await
            .context("Failed to fetch user info")?;

        let body: serde_json::Value = resp.json().await?;

        let proxy_addr = body["proxyAddress"]
            .as_str()
            .or_else(|| body["proxy_wallet_address"].as_str())
            .unwrap_or(&self.eoa_address)
            .to_string();

        info!(proxy_address = %proxy_addr, "Resolved proxy wallet address");

        let mut proxy = self.proxy_address.write().await;
        *proxy = Some(proxy_addr.clone());

        Ok(proxy_addr)
    }

    async fn fetch_nonce(&self) -> Result<u64> {
        let (api_key, sig, pass, ts) = {
            let auth = self.authenticator.read().await;
            let headers = auth.auth_headers("GET", "/nonce", "")?;
            (
                headers[0].1.clone(),
                headers[1].1.clone(),
                headers[2].1.clone(),
                headers[3].1.clone(),
            )
        };

        let url = format!(
            "{}/nonce?address={}&signature_type={}",
            self.config.clob_api_url, self.eoa_address, self.config.signature_type
        );

        let resp = self
            .http
            .get(&url)
            .header("POLY_API_KEY", &api_key)
            .header("POLY_SIGNATURE", &sig)
            .header("POLY_PASSPHRASE", &pass)
            .header("POLY_TIMESTAMP", &ts)
            .send()
            .await
            .context("Failed to fetch nonce")?;

        let body: serde_json::Value = resp.json().await?;

        let nonce = body["nonce"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .or_else(|| body.as_str().and_then(|s| s.parse::<u64>().ok()))
            .unwrap_or_else(|| {
                chrono::Utc::now().timestamp_millis() as u64
            });

        Ok(nonce)
    }

    pub async fn place_order(
        &self,
        market: &str,
        asset_id: &str,
        side: OrderSide,
        price: f64,
        size: f64,
        order_type: OrderType,
    ) -> Result<Order> {
        let proxy_address = self.resolve_proxy_address().await?;
        let proxy_checksummed = to_checksummed_address(&proxy_address);
        let signer_checksummed = self.eoa_address.clone();
        let nonce = self.fetch_nonce().await.ok().unwrap_or(0);

        let salt = chrono::Utc::now().timestamp_millis() as u64;

        let side_u8: u8 = match side {
            OrderSide::Buy => 0,
            OrderSide::Sell => 1,
        };

        let maker_amount = if side == OrderSide::Buy {
            ((price * size * 1_000_000.0).ceil()) as u64
        } else {
            ((size * 1_000_000.0).ceil()) as u64
        };

        let taker_amount = if side == OrderSide::Buy {
            ((size * 1_000_000.0).ceil()) as u64
        } else {
            ((price * size * 1_000_000.0).ceil()) as u64
        };

        let timestamp = chrono::Utc::now().timestamp() as u64;

        let signature = sign_v2_order(
            salt,
            &proxy_checksummed,
            &signer_checksummed,
            asset_id,
            maker_amount,
            taker_amount,
            side_u8,
            self.config.signature_type,
            self.config.chain_id,
            &self.secret_key,
            &self.secp,
        );

        let side_str = match side {
            OrderSide::Buy => "BUY",
            OrderSide::Sell => "SELL",
        };

        let order_type_str = match order_type {
            OrderType::GTC => "GTC",
            OrderType::GTD => "GTD",
            OrderType::FOK => "FOK",
            OrderType::IOC => "IOC",
        };

        let body = serde_json::json!({
            "salt": salt.to_string(),
            "maker": proxy_checksummed,
            "signer": signer_checksummed,
            "taker": "0x0000000000000000000000000000000000000000",
            "tokenId": asset_id,
            "makerAmount": maker_amount.to_string(),
            "takerAmount": taker_amount.to_string(),
            "side": side_str,
            "signatureType": self.config.signature_type,
            "signature": signature,
            "expiration": "0",
            "nonce": nonce.to_string(),
            "feeRateBps": "0",
            "metadata": "0",
            "builder": "0",
            "timestamp": timestamp.to_string(),
            "orderType": order_type_str,
            "negRisk": false,
        });

        let body_str = serde_json::to_string(&body)?;
        let path = "/order";

        let auth = self.authenticator.read().await;
        let headers = auth.auth_headers("POST", path, &body_str)?;
        let api_key = headers[0].1.clone();
        let signature = headers[1].1.clone();
        let passphrase = headers[2].1.clone();
        let timestamp = headers[3].1.clone();
        drop(auth);

        let url = format!("{}{}", self.config.clob_api_url, path);
        info!(url = %url, "Placing order via");
        let resp = self
            .http
            .post(&url)
            .header("POLY_API_KEY", &api_key)
            .header("POLY_SIGNATURE", &signature)
            .header("POLY_PASSPHRASE", &passphrase)
            .header("POLY_TIMESTAMP", &timestamp)
            .header("Content-Type", "application/json")
            .body(body_str)
            .send()
            .await
            .context("Failed to send order request")?;

        let status = resp.status();
        if !status.is_success() {
            let resp_body = resp.text().await.unwrap_or_default();
            anyhow::bail!("Order placement failed: status={}, body={}", status, resp_body);
        }

        let resp_body: serde_json::Value = resp.json().await?;
        debug!(response = ?resp_body, "Order response received");

        let now_us = chrono::Utc::now().timestamp_micros();
        let order = Order {
            id: resp_body["orderID"]
                .as_str()
                .or_else(|| resp_body["orderId"].as_str())
                .unwrap_or("unknown")
                .to_string(),
            target_id: String::new(),
            market: market.to_string(),
            asset_id: asset_id.to_string(),
            side,
            price,
            size,
            order_type,
            status: OrderStatus::Sent,
            created_at: now_us,
            updated_at: now_us,
        };

        info!(
            order_id = %order.id,
            market = %market,
            side = ?side,
            price = price,
            size = size,
            "Order placed (v2 signed)"
        );

        Ok(order)
    }

    pub async fn cancel_order(&self, order_id: &str) -> Result<()> {
        let path = format!("/order/{}", order_id);

        let auth = self.authenticator.read().await;
        let headers = auth.auth_headers("DELETE", &path, "")?;
        let api_key = headers[0].1.clone();
        let signature = headers[1].1.clone();
        let passphrase = headers[2].1.clone();
        let timestamp = headers[3].1.clone();
        drop(auth);

        let url = format!("{}{}", self.config.clob_api_url, path);
        let resp = self
            .http
            .delete(&url)
            .header("POLY_API_KEY", &api_key)
            .header("POLY_SIGNATURE", &signature)
            .header("POLY_PASSPHRASE", &passphrase)
            .header("POLY_TIMESTAMP", &timestamp)
            .send()
            .await
            .context("Failed to send cancel request")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("Cancel order failed: status={}, body={}", status, body);
        }

        info!(order_id = %order_id, "Order cancelled");
        Ok(())
    }

    pub async fn get_order_book(
        &self,
        asset_id: &str,
    ) -> Result<poly_bot_common::models::OrderBookSnapshot> {
        let path = "/book";
        let query = format!("token_id={}", asset_id);

        let url = format!("{}{}?{}", self.config.clob_api_url, path, query);
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .context("Failed to get order book")?;

        let book: poly_bot_common::models::OrderBookSnapshot = resp.json().await?;
        Ok(book)
    }

    pub async fn emergency_close_all(&self, open_orders: &[Order]) -> Result<()> {
        warn!(count = open_orders.len(), "Emergency closing all positions");
        for order in open_orders {
            if let Err(e) = self.cancel_order(&order.id).await {
                warn!(order_id = %order.id, error = %e, "Failed to cancel order during emergency close");
            }
        }
        Ok(())
    }
}
