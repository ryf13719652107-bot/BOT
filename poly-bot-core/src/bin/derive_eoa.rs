use secp256k1::{PublicKey, Secp256k1, SecretKey};

fn keccak256(data: &[u8]) -> [u8; 32] {
    use sha3::digest::Digest;
    let mut hasher = sha3::Keccak256::new();
    hasher.update(data);
    let mut output = [0u8; 32];
    output.copy_from_slice(&hasher.finalize());
    output
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let pk_hex = args.get(1).expect("Usage: derive_eoa <private_key_hex>");
    let pk_hex = pk_hex.trim_start_matches("0x");
    let priv_bytes = hex::decode(pk_hex).expect("Invalid hex");
    let secret_key = SecretKey::from_slice(&priv_bytes).expect("Invalid private key");
    let secp = Secp256k1::new();
    let pubkey = PublicKey::from_secret_key(&secp, &secret_key);
    let pubkey_bytes = pubkey.serialize_uncompressed();
    let hash = keccak256(&pubkey_bytes[1..]);
    let eoa = format!("0x{}", hex::encode(&hash[12..]));

    println!("EOA 地址: {}", eoa);

    let checksummed = to_checksum(&eoa);
    println!("Checksummed: {}", checksummed);
}

fn to_checksum(addr: &str) -> String {
    let addr = addr.trim_start_matches("0x").to_lowercase();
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
