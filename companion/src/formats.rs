//! Automatic TOTP import for common authenticator formats.

use std::fmt;

use bandtotp_core::{Algorithm, Entry, MAX_ENTRIES};
use keyroost_import::{BulkError, ImportEntry, ImportFile, OtpKind, Unusable};

pub const MAX_IMPORT_BYTES: usize = 512 * 1024;

pub fn auto_import(bytes: &[u8]) -> Result<ImportedEntries, String> {
    let imported = import(bytes).map_err(|error| error.to_string())?;
    if let Some((index, count)) = imported.migration_batch {
        return Err(format!(
            "这是 Google Authenticator 导出的第 {} / {count} 批；请使用单批次导出。",
            index + 1
        ));
    }
    Ok(imported)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FormatError(String);

impl FormatError {
    fn invalid() -> Self {
        Self("导入文件无效或格式不受支持。".to_string())
    }

    fn too_many_entries() -> Self {
        Self("文件包含的条目超过设备支持的数量。".to_string())
    }
}

impl fmt::Display for FormatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for FormatError {}

#[derive(Debug)]
pub struct ImportedEntries {
    pub entries: Vec<Entry>,
    pub is_otpauth: bool,
    /// `(zero-based batch index, total batch count)` for split Google exports.
    pub migration_batch: Option<(u32, u32)>,
}

fn import(bytes: &[u8]) -> Result<ImportedEntries, FormatError> {
    if bytes.is_empty() || bytes.len() > MAX_IMPORT_BYTES {
        return Err(FormatError("导入文件为空或大于 512 KiB。".to_string()));
    }

    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let try_binary =
        || keyroost_import::migration::parse_payload_wide(bytes).map_err(map_bulk_error);
    let Ok(text) = std::str::from_utf8(bytes) else {
        return convert_import(try_binary()?);
    };
    let text = text.trim_start();
    let is_uri = text.starts_with("otpauth://") || text.starts_with("otpauth-migration://");
    if bytes.first() == Some(&0x0a) && !is_uri && !text.starts_with(['{', '#']) {
        return convert_import(try_binary()?);
    }
    let normalized;
    let text = if is_uri && text.contains('\\') {
        normalized = text.replace('\\', "\n");
        &normalized
    } else {
        text
    };
    let mut file = keyroost_import::parse_any_wide(text).map_err(map_bulk_error)?;
    if file.format == keyroost_import::Format::OtpauthList {
        let lines: Vec<_> = text.lines().collect();
        for item in &mut file.items {
            if let Some(entry) = explicit_steam_uri(lines[item.index].trim()) {
                item.entry = entry;
            }
        }
    }
    convert_import(file)
}

fn explicit_steam_uri(uri: &str) -> Option<Result<ImportEntry, Unusable>> {
    let (label, query) = uri.split_once('?')?;
    let (label, steam_scheme) = if let Some(label) = label.strip_prefix("otpauth://steam/") {
        (label, true)
    } else {
        (label.strip_prefix("otpauth://totp/")?, false)
    };
    let steam_marker = |pair: &str| {
        pair.split_once('=').is_some_and(|(key, value)| {
            matches!(key, "algorithm" | "encoder") && value.eq_ignore_ascii_case("steam")
        })
    };
    if !steam_scheme && !query.split('&').any(steam_marker) {
        return None;
    }
    let query = query
        .split('&')
        .filter(|pair| !steam_marker(pair))
        .collect::<Vec<_>>()
        .join("&");
    Some(keyroost_import::otpauth::parse_entry(&format!(
        "otpauth://totp/{label}?{query}&issuer=Steam&digits=5&algorithm=SHA1&period=30"
    )))
}

fn convert_import(file: ImportFile) -> Result<ImportedEntries, FormatError> {
    if file.items.is_empty() {
        return Err(FormatError("导入文件不包含可用条目。".to_string()));
    }
    if file.items.len() > MAX_ENTRIES {
        return Err(FormatError::too_many_entries());
    }

    let mut entries = Vec::with_capacity(file.items.len());
    for item in file.items {
        let imported = item
            .entry
            .map_err(|reason| import_item_error(item.index, reason))?;
        entries.push(convert_entry(imported, item.index)?);
    }
    Ok(ImportedEntries {
        is_otpauth: file.format == keyroost_import::Format::OtpauthList,
        entries,
        migration_batch: file.batch,
    })
}

fn import_item_error(index: usize, reason: Unusable) -> FormatError {
    let description = match reason {
        Unusable::BadSecret => "Base32 密钥缺失或无效",
        Unusable::Hash(_) => "散列算法不受支持",
        Unusable::Type(_) => "只支持标准 TOTP 条目",
        Unusable::Digits(_) | Unusable::Period(_) => "验证码参数无效",
        _ => "记录无效",
    };
    FormatError(format!("第 {} 个条目无法导入：{description}。", index + 1))
}

fn convert_entry(imported: ImportEntry, index: usize) -> Result<Entry, FormatError> {
    let period = match imported.kind {
        OtpKind::Totp { period } => period,
        OtpKind::Hotp { .. } => {
            return Err(FormatError(format!(
                "第 {} 个条目是 HOTP；目前只支持 TOTP。",
                index + 1
            )));
        }
    };
    let steam = imported.hash == keyroost_import::HashAlg::Sha1
        && period == 30
        && matches!(imported.digits, 5 | 6)
        && imported
            .issuer
            .as_deref()
            .is_some_and(|issuer| issuer.eq_ignore_ascii_case("steam"));
    let algorithm = match imported.hash {
        keyroost_import::HashAlg::Sha1 if steam => Algorithm::Steam,
        keyroost_import::HashAlg::Sha1 => Algorithm::Sha1,
        keyroost_import::HashAlg::Sha256 => Algorithm::Sha256,
        keyroost_import::HashAlg::Sha512 => Algorithm::Sha512,
    };
    let entry = Entry {
        issuer: imported
            .issuer
            .as_deref()
            .unwrap_or_default()
            .try_into()
            .map_err(|_| FormatError(format!("第 {} 个条目的服务名称超过 64 字节。", index + 1)))?,
        account: imported
            .account
            .as_deref()
            .unwrap_or_default()
            .try_into()
            .map_err(|_| FormatError(format!("第 {} 个条目的账号名称超过 64 字节。", index + 1)))?,
        secret: imported
            .secret
            .as_slice()
            .try_into()
            .map_err(|_| FormatError(format!("第 {} 个条目的密钥超过设备限制。", index + 1)))?,
        algorithm,
        digits: if steam { 5 } else { imported.digits },
        period: u16::try_from(period)
            .map_err(|_| FormatError(format!("第 {} 个条目的周期超过设备限制。", index + 1)))?,
    };
    entry
        .validate()
        .map_err(|_| FormatError(format!("第 {} 个条目超出设备 TOTP 参数范围。", index + 1)))?;
    Ok(entry)
}

fn map_bulk_error(error: BulkError) -> FormatError {
    match error {
        BulkError::Encrypted(_) => {
            FormatError("该备份已加密；请在来源应用中导出明文文件。".to_string())
        }
        BulkError::TooManyEntries => FormatError::too_many_entries(),
        BulkError::EmptyFile => FormatError("文件中没有可导入的 TOTP 条目。".to_string()),
        BulkError::EntryRejected { index, .. } => {
            FormatError(format!("第 {} 行不是有效的 authenticator URI。", index + 1))
        }
        _ => FormatError::invalid(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bandtotp_core::Vault;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use data_encoding::BASE32_NOPAD;
    use heapless::{String as HeapString, Vec as HeapVec};
    use serde_json::{Value, json};

    fn export_otpauth(entry: &Entry) -> String {
        let label = format!("{}:{}", entry.issuer, entry.account);
        format!(
            "otpauth://totp/{}?secret={}&issuer={}&algorithm={}&digits={}&period={}",
            urlencoding::encode(&label),
            BASE32_NOPAD.encode(&entry.secret),
            urlencoding::encode(entry.issuer.as_str()),
            algorithm_name(entry.algorithm),
            entry.digits,
            entry.period,
        )
    }

    fn export_google_migration(entries: &[Entry]) -> Result<String, FormatError> {
        if entries.is_empty() {
            return Err(FormatError(
                "Google Authenticator 迁移不支持空密钥库。".to_string(),
            ));
        }
        let mut payload = Vec::new();
        for entry in entries {
            if entry.period != 30 {
                return Err(FormatError(
                    "Google Authenticator 迁移不保存自定义 TOTP 周期，未导出密钥。".to_string(),
                ));
            }
            let mut account = Vec::new();
            proto_bytes(&mut account, 1, entry.secret.as_slice());
            let name = format!("{}:{}", entry.issuer, entry.account);
            proto_bytes(&mut account, 2, name.as_bytes());
            proto_bytes(&mut account, 3, entry.issuer.as_bytes());
            proto_varint(&mut account, 4, algorithm_to_proto(entry.algorithm));
            proto_varint(&mut account, 5, u64::from(entry.digits == 8) + 1);
            proto_varint(&mut account, 6, 2);
            proto_bytes(&mut payload, 1, &account);
        }
        proto_varint(&mut payload, 2, 1);
        proto_varint(&mut payload, 3, 1);
        proto_varint(&mut payload, 4, 0);
        proto_varint(&mut payload, 5, 1);
        Ok(format!(
            "otpauth-migration://offline?data={}",
            STANDARD.encode(payload)
        ))
    }

    fn export_aegis(entries: &[Entry]) -> Result<String, FormatError> {
        let values = entries
            .iter()
            .map(|entry| {
                json!({
                    "type": "totp",
                    "name": entry.account.as_str(),
                    "issuer": entry.issuer.as_str(),
                    "info": {
                        "secret": BASE32_NOPAD.encode(&entry.secret),
                        "algo": algorithm_name(entry.algorithm),
                        "digits": entry.digits,
                        "period": entry.period
                    }
                })
            })
            .collect::<Vec<_>>();
        serde_json::to_string_pretty(&json!({
            "version": 1,
            "header": {"slots": null},
            "db": {"version": 1, "entries": values}
        }))
        .map_err(|_| FormatError::invalid())
    }

    fn export_twofas(entries: &[Entry]) -> Result<String, FormatError> {
        let services = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let name = if entry.issuer.is_empty() {
                    entry.account.as_str()
                } else {
                    entry.issuer.as_str()
                };
                json!({
                    "name": name,
                    "secret": BASE32_NOPAD.encode(&entry.secret),
                    "updatedAt": 0,
                    "serviceTypeID": null,
                    "otp": {
                        "link": null,
                        "label": null,
                        "account": entry.account.as_str(),
                        "issuer": entry.issuer.as_str(),
                        "digits": entry.digits,
                        "period": entry.period,
                        "algorithm": algorithm_name(entry.algorithm),
                        "counter": null,
                        "tokenType": "TOTP",
                        "source": null
                    },
                    "icon": null,
                    "badge": null,
                    "order": {"position": index},
                    "groupId": null
                })
            })
            .collect::<Vec<_>>();
        serde_json::to_string_pretty(&json!({
            "schemaVersion": 4,
            "appVersionCode": 1,
            "appVersionName": "BandAuth",
            "services": services
        }))
        .map_err(|_| FormatError::invalid())
    }

    fn algorithm_name(algorithm: Algorithm) -> &'static str {
        match algorithm {
            Algorithm::Sha1 => "SHA1",
            Algorithm::Sha256 => "SHA256",
            Algorithm::Sha512 => "SHA512",
            Algorithm::Steam => "STEAM",
        }
    }

    fn algorithm_to_proto(algorithm: Algorithm) -> u64 {
        match algorithm {
            Algorithm::Sha1 => 1,
            Algorithm::Sha256 => 2,
            Algorithm::Sha512 => 3,
            Algorithm::Steam => 1,
        }
    }

    fn proto_varint(output: &mut Vec<u8>, field: u32, value: u64) {
        write_varint(output, u64::from(field) << 3);
        write_varint(output, value);
    }

    fn proto_bytes(output: &mut Vec<u8>, field: u32, bytes: &[u8]) {
        write_varint(output, (u64::from(field) << 3) | 2);
        write_varint(output, bytes.len() as u64);
        output.extend_from_slice(bytes);
    }

    fn write_varint(output: &mut Vec<u8>, mut value: u64) {
        while value >= 0x80 {
            output.push((value as u8) | 0x80);
            value >>= 7;
        }
        output.push(value as u8);
    }

    fn sample() -> Entry {
        Entry {
            issuer: HeapString::try_from("Example").unwrap(),
            account: HeapString::try_from("alice@example.com").unwrap(),
            secret: HeapVec::from_slice(b"12345678901234567890").unwrap(),
            algorithm: Algorithm::Sha256,
            digits: 8,
            period: 30,
        }
    }

    fn one_entry_import(file: ImportedEntries) -> Entry {
        assert_eq!(file.entries.len(), 1);
        assert!(file.migration_batch.is_none());
        file.entries.into_iter().next().unwrap()
    }

    #[test]
    fn common_formats_round_trip_and_aegis_is_nested() {
        let source = sample();
        for data in [
            export_otpauth(&source),
            export_aegis(std::slice::from_ref(&source)).unwrap(),
            export_twofas(std::slice::from_ref(&source)).unwrap(),
        ] {
            assert_eq!(one_entry_import(import(data.as_bytes()).unwrap()), source);
        }

        let aegis = export_aegis(&[source]).unwrap();
        let aegis: Value = serde_json::from_str(&aegis).unwrap();
        assert!(aegis["db"]["entries"][0]["info"].get("secret").is_some());
        assert!(aegis["db"]["entries"][0].get("secret").is_none());
    }

    #[test]
    fn detects_google_migration_uri_and_binary_payloads() {
        let mut vault = Vault::new();
        vault.push(sample()).unwrap();
        let uri = export_google_migration(&vault).unwrap();
        let file = import(uri.as_bytes()).unwrap();
        assert_eq!(file.entries.as_slice(), vault.as_slice());

        let padded_uri = format!("\n{uri}");
        let file = import(padded_uri.as_bytes()).unwrap();
        assert_eq!(file.entries.as_slice(), vault.as_slice());

        let encoded = uri.split_once("data=").unwrap().1;
        let payload = STANDARD.decode(encoded).unwrap();
        assert!(std::str::from_utf8(&payload).is_ok());
        let file = import(&payload).unwrap();
        assert_eq!(file.entries.as_slice(), vault.as_slice());
    }

    #[test]
    fn rejects_hotp_encrypted_vaults_and_oversize_files() {
        let sample_seed = BASE32_NOPAD.encode(&sample().secret);
        let hotp = format!("otpauth://hotp/Example:alice?secret={sample_seed}");
        assert!(
            import(hotp.as_bytes())
                .unwrap_err()
                .to_string()
                .contains("HOTP")
        );

        let aegis = br#"{"db":"YWJj"}"#;
        assert!(import(aegis).unwrap_err().to_string().contains("已加密"));

        let too_large = vec![b'a'; MAX_IMPORT_BYTES + 1];
        assert!(import(&too_large).is_err());
    }

    #[test]
    fn rejects_entries_that_exceed_the_device_constraints() {
        let long_issuer = format!(
            "otpauth://totp/{}:alice?secret={}",
            "x".repeat(65),
            BASE32_NOPAD.encode(&sample().secret)
        );
        assert!(
            import(long_issuer.as_bytes())
                .unwrap_err()
                .to_string()
                .contains("超过 64 字节")
        );

        let mut custom = sample();
        custom.period = 60;
        let mut vault = Vault::new();
        vault.push(custom.clone()).unwrap();
        let exported = export_twofas(&vault).unwrap();
        assert_eq!(
            one_entry_import(import(exported.as_bytes()).unwrap()),
            custom
        );
    }

    #[test]
    fn imports_encoded_labels_with_backslash_and_newline_separators() {
        let secret = BASE32_NOPAD.encode(b"fixture for import");
        let text = format!(
            "otpauth://totp/GitHub%3Ademo?secret={secret}\\\r\n\
             otpauth://totp/Google%3Ademo%40example.com?secret={secret}\\\
             otpauth://totp/Steam%3Ademo?secret={secret}\n\
             otpauth://totp/Binance.com%3Ademo?secret={secret}\\\n\
             otpauth://totp/%E9%9B%A8%E4%BA%91%3Ademo?secret={secret}\\"
        );
        let imported = auto_import(text.as_bytes()).unwrap();
        assert!(imported.is_otpauth);
        let entries = imported.entries;
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.issuer.as_str())
                .collect::<Vec<_>>(),
            ["GitHub", "Google", "Steam", "Binance.com", "雨云"]
        );
        assert_eq!(entries[1].account, "demo@example.com");
        assert_eq!(entries[1].algorithm, Algorithm::Sha1);
        assert_eq!((entries[1].digits, entries[1].period), (6, 30));
        assert_eq!(entries[2].algorithm, Algorithm::Steam);
        assert_eq!((entries[2].digits, entries[2].period), (5, 30));
        assert!(auto_import(format!("{text}\notpauth://totp/Broken").as_bytes()).is_err());
    }

    #[test]
    fn imports_explicit_steam_links_as_steam_guard_codes() {
        let secret = BASE32_NOPAD.encode(b"12345678901234567890");
        for uri in [
            format!("otpauth://steam/alice?secret={secret}"),
            format!("otpauth://totp/alice?encoder=steam&secret={secret}"),
            format!("otpauth://totp/alice?secret={secret}&algorithm=STEAM&digits=5"),
        ] {
            let entry = one_entry_import(import(uri.as_bytes()).unwrap());
            assert_eq!(entry.account, "alice");
            assert_eq!(entry.code(30).unwrap().as_str(), "PV9M4");
        }
    }
}
