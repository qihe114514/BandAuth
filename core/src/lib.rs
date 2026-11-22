#![no_std]

use core::fmt;

use heapless::{String, Vec};
use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};

pub mod sync;
pub mod wire;

pub const MAX_ENTRIES: usize = 32;
pub type Vault = Vec<Entry, MAX_ENTRIES>;
#[allow(
    clippy::byte_char_slices,
    reason = "Keep the canonical Steam alphabet explicit"
)]
const STEAM_CHARS: &[u8] = &[
    b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'B', b'C', b'D', b'F', b'G', b'H', b'J', b'K',
    b'M', b'N', b'P', b'Q', b'R', b'T', b'V', b'W', b'X', b'Y',
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
    Steam,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidEntry,
    InvalidFrame,
    InvalidTime,
}

#[derive(Clone, Eq, PartialEq)]
pub struct Entry {
    pub issuer: String<64>,
    pub account: String<64>,
    pub secret: Vec<u8, 64>,
    pub algorithm: Algorithm,
    pub digits: u8,
    pub period: u16,
}

impl fmt::Debug for Entry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Entry")
            .field("issuer", &self.issuer)
            .field("account", &self.account)
            .field("algorithm", &self.algorithm)
            .finish_non_exhaustive()
    }
}

impl Entry {
    pub fn validate(&self) -> Result<(), Error> {
        let shape = match self.algorithm {
            Algorithm::Steam => self.digits == 5 && self.period == 30,
            _ => matches!(self.digits, 6 | 8) && (1..=300).contains(&self.period),
        };
        if !shape
            || self.secret.is_empty()
            || (self.issuer.trim().is_empty() && self.account.trim().is_empty())
            || self
                .issuer
                .chars()
                .chain(self.account.chars())
                .any(char::is_control)
        {
            return Err(Error::InvalidEntry);
        }
        Ok(())
    }

    pub fn code(&self, unix_seconds: u64) -> Result<String<8>, Error> {
        self.validate()?;
        let counter = (unix_seconds / u64::from(self.period)).to_be_bytes();
        let mut number = match self.algorithm {
            Algorithm::Sha1 | Algorithm::Steam => {
                truncate(&digest::<Hmac<Sha1>>(&self.secret, &counter)?)
            }
            Algorithm::Sha256 => truncate(&digest::<Hmac<Sha256>>(&self.secret, &counter)?),
            Algorithm::Sha512 => truncate(&digest::<Hmac<Sha512>>(&self.secret, &counter)?),
        };
        let mut code = String::new();
        if self.algorithm == Algorithm::Steam {
            let alphabet = STEAM_CHARS;
            for _ in 0..self.digits {
                let _ = code.push(char::from(alphabet[number as usize % alphabet.len()]));
                number /= alphabet.len() as u32;
            }
        } else {
            use fmt::Write;
            let width = usize::from(self.digits);
            let _ = write!(
                code,
                "{:0width$}",
                number % 10_u32.pow(u32::from(self.digits))
            );
        }
        Ok(code)
    }
}

fn digest<Hash: Mac + hmac::digest::KeyInit>(
    secret: &[u8],
    counter: &[u8; 8],
) -> Result<hmac::digest::Output<Hash>, Error> {
    let mut mac = <Hash as Mac>::new_from_slice(secret).map_err(|_| Error::InvalidEntry)?;
    mac.update(counter);
    Ok(mac.finalize().into_bytes())
}

fn truncate(digest: &[u8]) -> u32 {
    let offset = usize::from(digest[digest.len() - 1] & 0x0f);
    u32::from_be_bytes([
        digest[offset],
        digest[offset + 1],
        digest[offset + 2],
        digest[offset + 3],
    ]) & 0x7fff_ffff
}

pub const CLOCK_TTL_MS: u64 = 24 * 60 * 60 * 1_000;
pub const MIN_UNIX_MS: u64 = 946_684_800_000;
pub const MAX_UNIX_MS: u64 = 7_258_118_400_000;

#[derive(Clone, Copy)]
pub struct ClockAnchor {
    unix_ms: u64,
    monotonic_ms: u64,
}

impl ClockAnchor {
    pub fn new(unix_ms: u64, monotonic_ms: u64) -> Result<Self, Error> {
        if !(MIN_UNIX_MS..MAX_UNIX_MS).contains(&unix_ms) {
            return Err(Error::InvalidTime);
        }
        Ok(Self {
            unix_ms,
            monotonic_ms,
        })
    }

    pub fn unix_ms(self, monotonic_ms: u64) -> Option<u64> {
        let elapsed = monotonic_ms.checked_sub(self.monotonic_ms)?;
        (elapsed < CLOCK_TTL_MS).then_some(self.unix_ms + elapsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn entry(algorithm: Algorithm, secret: &[u8], digits: u8) -> Entry {
        Entry {
            issuer: String::try_from("Example").unwrap(),
            account: String::try_from("user").unwrap(),
            secret: Vec::from_slice(secret).unwrap(),
            algorithm,
            digits,
            period: 30,
        }
    }

    #[test]
    fn rfc_6238_appendix_b() {
        let inputs = [
            (59, "94287082", "46119246", "90693936"),
            (1_111_111_109, "07081804", "68084774", "25091201"),
            (1_111_111_111, "14050471", "67062674", "99943326"),
            (1_234_567_890, "89005924", "91819424", "93441116"),
            (2_000_000_000, "69279037", "90698825", "38618901"),
            (20_000_000_000, "65353130", "77737706", "47863826"),
        ];
        let sha1 = entry(Algorithm::Sha1, b"12345678901234567890", 8);
        let sha256 = entry(Algorithm::Sha256, b"12345678901234567890123456789012", 8);
        let sha512 = entry(
            Algorithm::Sha512,
            b"1234567890123456789012345678901234567890123456789012345678901234",
            8,
        );
        for (timestamp, a, b, c) in inputs {
            assert_eq!(sha1.code(timestamp).unwrap().as_str(), a);
            assert_eq!(sha256.code(timestamp).unwrap().as_str(), b);
            assert_eq!(sha512.code(timestamp).unwrap().as_str(), c);
        }
    }

    #[test]
    fn steam_and_custom_period() {
        let rfc_secret = concat!("1234567890", "1234567890");
        let steam = entry(Algorithm::Steam, rfc_secret.as_bytes(), 5);
        assert_eq!(steam.code(0).unwrap().as_str(), "GG5F5");
        assert_eq!(steam.code(29).unwrap().as_str(), "GG5F5");
        assert_eq!(steam.code(30).unwrap().as_str(), "PV9M4");
        assert_eq!(steam.code(59).unwrap().as_str(), "PV9M4");
        assert_eq!(steam.code(60).unwrap().as_str(), "B26KJ");
        let mut sixty = entry(Algorithm::Sha1, rfc_secret.as_bytes(), 6);
        sixty.period = 60;
        assert_eq!(sixty.code(59).unwrap().as_str(), "755224");
        assert_eq!(sixty.code(60).unwrap().as_str(), "287082");
    }

    #[test]
    fn clock_expires_and_does_not_survive_reboot() {
        let anchor = ClockAnchor::new(1_700_000_000_000, 400).unwrap();
        assert_eq!(anchor.unix_ms(399), None);
        assert_eq!(anchor.unix_ms(650), Some(1_700_000_000_250));
        assert_eq!(anchor.unix_ms(400 + CLOCK_TTL_MS), None);
        assert!(ClockAnchor::new(42_000, 400).is_err());
    }
}
