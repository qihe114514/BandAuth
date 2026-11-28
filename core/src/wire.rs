use core::{fmt, ops::Deref};
use heapless::{String, Vec};

use crate::{Algorithm, Entry, Error, MAX_ENTRIES};

#[derive(Clone, Eq, PartialEq)]
pub struct Frame(Vec<u8, 480>);

impl Frame {
    pub fn into_bytes(self) -> Vec<u8, 480> {
        self.0
    }
}

impl Deref for Frame {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        self.0.as_slice()
    }
}

impl fmt::Debug for Frame {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Frame")
            .field("len", &self.0.len())
            .field("bytes", &"[REDACTED]")
            .finish()
    }
}

const MAGIC: &[u8; 3] = b"BT\x01";
const HEADER: usize = 8;
pub const READY_STEP: u8 = MAX_ENTRIES as u8;

#[derive(Debug, Eq, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "Firmware decodes frames without a heap"
)]
pub enum Message {
    Begin { tx: u32, count: u8 },
    Put { tx: u32, index: u8, entry: Entry },
    Commit { tx: u32, unix_ms: u64 },
    Clock { tx: u32, unix_ms: u64 },
    Ack { tx: u32, status: u8 },
    Start { tx: u32, count: u8 },
    Progress { tx: u32, step: u8, status: u8 },
}

fn frame(kind: u8, tx: u32, body: &[u8]) -> Frame {
    let mut bytes = Vec::new();
    let _ = bytes.extend_from_slice(MAGIC);
    let _ = bytes.push(kind);
    let _ = bytes.extend_from_slice(&tx.to_le_bytes());
    let _ = bytes.extend_from_slice(body);
    Frame(bytes)
}

pub fn begin(tx: u32, count: u8) -> Frame {
    frame(1, tx, &[count])
}

pub fn put(tx: u32, index: u8, entry: &Entry) -> Result<Frame, Error> {
    entry.validate()?;
    if usize::from(index) >= MAX_ENTRIES {
        return Err(Error::InvalidFrame);
    }
    let algorithm = match entry.algorithm {
        Algorithm::Sha1 => 1,
        Algorithm::Sha256 => 2,
        Algorithm::Sha512 => 3,
        Algorithm::Steam => 4,
    };
    let [lo, hi] = entry.period.to_le_bytes();
    let fields = [
        entry.issuer.as_bytes(),
        entry.account.as_bytes(),
        entry.secret.as_slice(),
    ];
    let mut bytes = frame(2, tx, &[index, algorithm, entry.digits, lo, hi]);
    for field in fields {
        bytes
            .0
            .push(field.len() as u8)
            .map_err(|_| Error::InvalidFrame)?;
        bytes
            .0
            .extend_from_slice(field)
            .map_err(|_| Error::InvalidFrame)?;
    }
    Ok(bytes)
}

pub fn commit(tx: u32, unix_ms: u64) -> Frame {
    frame(3, tx, &unix_ms.to_le_bytes())
}

pub fn clock(tx: u32, unix_ms: u64) -> Frame {
    frame(4, tx, &unix_ms.to_le_bytes())
}

pub fn ack(tx: u32, status: u8) -> Frame {
    frame(5, tx, &[status])
}

pub fn start(tx: u32, count: u8) -> Frame {
    frame(6, tx, &[count])
}

pub fn progress(tx: u32, step: u8, status: u8) -> Frame {
    frame(7, tx, &[step, status])
}

pub fn decode(bytes: &[u8]) -> Result<Message, Error> {
    let invalid = Error::InvalidFrame;
    let (header, body) = bytes.split_at_checked(HEADER).ok_or(invalid)?;
    if &header[..3] != MAGIC || bytes.len() > 480 {
        return Err(invalid);
    }
    let tx = u32::from_le_bytes(header[4..].try_into().map_err(|_| invalid)?);
    match (header[3], body) {
        (1, &[count]) if usize::from(count) <= MAX_ENTRIES => Ok(Message::Begin { tx, count }),
        (2, [index, algorithm, digits, lo, hi, rest @ ..]) if usize::from(*index) < MAX_ENTRIES => {
            let algorithm = match algorithm {
                1 => Algorithm::Sha1,
                2 => Algorithm::Sha256,
                3 => Algorithm::Sha512,
                4 => Algorithm::Steam,
                _ => return Err(invalid),
            };
            let (issuer, rest) = field(rest)?;
            let (account, rest) = field(rest)?;
            let (secret, rest) = field(rest)?;
            if !rest.is_empty() {
                return Err(invalid);
            }
            let entry = Entry {
                issuer: String::try_from(core::str::from_utf8(issuer).map_err(|_| invalid)?)
                    .map_err(|_| invalid)?,
                account: String::try_from(core::str::from_utf8(account).map_err(|_| invalid)?)
                    .map_err(|_| invalid)?,
                secret: Vec::from_slice(secret).map_err(|_| invalid)?,
                algorithm,
                digits: *digits,
                period: u16::from_le_bytes([*lo, *hi]),
            };
            entry.validate()?;
            Ok(Message::Put {
                tx,
                index: *index,
                entry,
            })
        }
        (kind @ (3 | 4), body) if body.len() == 8 => {
            let unix_ms = u64::from_le_bytes(body.try_into().map_err(|_| invalid)?);
            Ok(if kind == 3 {
                Message::Commit { tx, unix_ms }
            } else {
                Message::Clock { tx, unix_ms }
            })
        }
        (5, &[status @ 0..=3]) => Ok(Message::Ack { tx, status }),
        (6, &[count]) if usize::from(count) <= MAX_ENTRIES => Ok(Message::Start { tx, count }),
        (7, &[step, status @ 0..=3]) if step <= READY_STEP => {
            Ok(Message::Progress { tx, step, status })
        }
        _ => Err(invalid),
    }
}

fn field(bytes: &[u8]) -> Result<(&[u8], &[u8]), Error> {
    let (&len, rest) = bytes.split_first().ok_or(Error::InvalidFrame)?;
    rest.split_at_checked(usize::from(len))
        .ok_or(Error::InvalidFrame)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::fmt::Write;

    #[test]
    fn unicode_round_trip_and_all_truncations_rejected() {
        let mut entry = crate::tests::entry(Algorithm::Sha512, &[55; 64], 8);
        entry.account = String::try_from("账户 café").unwrap();
        let encoded = put(823, 14, &entry).unwrap();
        assert_eq!(
            decode(&encoded),
            Ok(Message::Put {
                tx: 823,
                index: 14,
                entry
            })
        );
        for length in 0..encoded.len() {
            assert!(decode(&encoded[..length]).is_err());
        }
    }

    #[test]
    fn exact_framing_and_small_transactions() {
        assert_eq!(
            decode(&begin(41, 0)),
            Ok(Message::Begin { tx: 41, count: 0 })
        );
        assert!(decode(&begin(41, MAX_ENTRIES as u8 + 1)).is_err());
        assert_eq!(
            decode(&commit(41, 1_700_000_000_000)),
            Ok(Message::Commit {
                tx: 41,
                unix_ms: 1_700_000_000_000
            })
        );
        assert_eq!(decode(&ack(41, 2)), Ok(Message::Ack { tx: 41, status: 2 }));
        assert!(decode(&ack(41, 4)).is_err());
        let mut malformed = clock(41, 1_700_000_000_000);
        malformed.0.push(0).unwrap();
        assert!(decode(&malformed).is_err());
        assert_eq!(
            decode(&start(41, 0)),
            Ok(Message::Start { tx: 41, count: 0 })
        );
        assert!(decode(&start(41, READY_STEP + 1)).is_err());
        assert_eq!(
            decode(&progress(41, READY_STEP, 0)),
            Ok(Message::Progress {
                tx: 41,
                step: READY_STEP,
                status: 0
            })
        );
        assert!(decode(&progress(41, READY_STEP + 1, 0)).is_err());
        assert!(decode(&progress(41, 0, 4)).is_err());
    }

    #[test]
    fn frame_debug_redacts_serialized_secret() {
        let record = crate::tests::entry(Algorithm::Sha1, b"secret-test", 6);
        let frame = put(51, 0, &record).unwrap();
        let mut debug = heapless::String::<128>::new();
        write!(&mut debug, "{frame:?}").unwrap();

        assert!(debug.contains("[REDACTED]"));
        assert!(!debug.contains("115, 101, 99, 114, 101, 116, 45, 116, 101, 115, 116"));
    }
}
