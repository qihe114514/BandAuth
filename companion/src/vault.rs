use std::{fs, path::Path};

use bandtotp_core::{Algorithm, Entry, MAX_ENTRIES};
use serde::{Deserialize, Serialize};

const VAULT_PATH: &str = "keys.json";
const TEMP_PATH: &str = "keys.json.tmp";
const MAX_VAULT_BYTES: u64 = 128 * 1024;

#[derive(Deserialize, Serialize)]
struct StoredEntry {
    issuer: String,
    account: String,
    secret: String,
    algorithm: String,
    digits: u8,
    period: u16,
}

pub fn load() -> Result<Vec<Entry>, String> {
    let path = Path::new(VAULT_PATH);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let size = fs::metadata(path).map_err(|error| error.to_string())?.len();
    if size > MAX_VAULT_BYTES {
        return Err("Vault file is larger than expected".to_string());
    }
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let stored: Vec<StoredEntry> =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if stored.len() > MAX_ENTRIES {
        return Err("Vault exceeds the 32-entry limit".to_string());
    }
    stored.into_iter().map(decode_entry).collect()
}

pub fn save(entries: &[Entry]) -> Result<(), String> {
    if entries.len() > MAX_ENTRIES {
        return Err("Vault exceeds the 32-entry limit".to_string());
    }
    let stored = entries
        .iter()
        .map(encode_entry)
        .collect::<Result<Vec<_>, _>>()?;
    let bytes = serde_json::to_vec_pretty(&stored).map_err(|error| error.to_string())?;
    let mut temp = fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(TEMP_PATH)
        .map_err(|error| error.to_string())?;
    if let Err(error) = std::io::Write::write_all(&mut temp, &bytes).and_then(|()| temp.sync_all())
    {
        let _ = fs::remove_file(TEMP_PATH);
        return Err(error.to_string());
    }
    drop(temp);
    fs::rename(TEMP_PATH, VAULT_PATH).map_err(|error| {
        let _ = fs::remove_file(TEMP_PATH);
        error.to_string()
    })
}

fn encode_entry(entry: &Entry) -> Result<StoredEntry, String> {
    entry
        .validate()
        .map_err(|_| "Invalid TOTP entry".to_string())?;
    Ok(StoredEntry {
        issuer: entry.issuer.to_string(),
        account: entry.account.to_string(),
        secret: encode_hex(&entry.secret),
        algorithm: match entry.algorithm {
            Algorithm::Sha1 => "SHA1",
            Algorithm::Sha256 => "SHA256",
            Algorithm::Sha512 => "SHA512",
            Algorithm::Steam => "STEAM",
        }
        .to_string(),
        digits: entry.digits,
        period: entry.period,
    })
}

fn decode_entry(entry: StoredEntry) -> Result<Entry, String> {
    let secret = decode_hex(&entry.secret)?;
    let decoded = Entry {
        issuer: entry
            .issuer
            .as_str()
            .try_into()
            .map_err(|_| "Issuer is too long".to_string())?,
        account: entry
            .account
            .as_str()
            .try_into()
            .map_err(|_| "Account is too long".to_string())?,
        secret: secret
            .as_slice()
            .try_into()
            .map_err(|_| "Secret is too long".to_string())?,
        algorithm: match entry.algorithm.as_str() {
            "SHA1" => Algorithm::Sha1,
            "SHA256" => Algorithm::Sha256,
            "SHA512" => Algorithm::Sha512,
            "STEAM" => Algorithm::Steam,
            _ => return Err("Vault contains an unsupported algorithm".to_string()),
        },
        digits: entry.digits,
        period: entry.period,
    };
    decoded
        .validate()
        .map_err(|_| "Vault contains an invalid TOTP entry".to_string())?;
    Ok(decoded)
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(encoded, "{byte:02x}");
    }
    encoded
}

fn decode_hex(encoded: &str) -> Result<Vec<u8>, String> {
    if encoded.is_empty() || encoded.len() % 2 != 0 {
        return Err("Vault contains an invalid secret encoding".to_string());
    }
    encoded
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair)
                .map_err(|_| "Vault contains an invalid secret encoding".to_string())?;
            u8::from_str_radix(pair, 16)
                .map_err(|_| "Vault contains an invalid secret encoding".to_string())
        })
        .collect()
}
