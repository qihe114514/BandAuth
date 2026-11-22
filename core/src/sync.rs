use crate::{ClockAnchor, Vault, wire};

pub const ACK_OK: u8 = 0;
pub const ACK_NO_TRANSACTION: u8 = 1;
pub const ACK_INVALID: u8 = 2;
pub const ACK_STORAGE_FAILED: u8 = 3;

const TRANSACTION_TIMEOUT_MS: u64 = 60_000;

struct Transaction {
    id: u32,
    expected: usize,
    started_ms: u64,
}

pub struct SyncReceiver {
    slots: [Vault; 2],
    active: usize,
    revision: u32,
    transaction: Option<Transaction>,
    anchor: Option<ClockAnchor>,
}

impl SyncReceiver {
    pub const fn new() -> Self {
        Self {
            slots: [Vault::new(), Vault::new()],
            active: 0,
            revision: 0,
            transaction: None,
            anchor: None,
        }
    }

    pub fn vault(&self) -> &Vault {
        &self.slots[self.active]
    }

    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn remove_entry(&mut self, index: usize, persist: impl FnOnce(&Vault) -> bool) -> bool {
        if index >= self.vault().len() {
            return false;
        }
        self.cancel();
        let (current, staged) = if self.active == 0 {
            let (first, second) = self.slots.split_at_mut(1);
            (&first[0], &mut second[0])
        } else {
            let (first, second) = self.slots.split_at_mut(1);
            (&second[0], &mut first[0])
        };
        staged.clear();
        for (current_index, entry) in current.iter().enumerate() {
            if current_index != index && staged.push(entry.clone()).is_err() {
                staged.clear();
                return false;
            }
        }
        if !persist(staged) {
            staged.clear();
            return false;
        }
        self.publish();
        true
    }

    pub fn unix_ms(&self, monotonic_ms: u64) -> Option<u64> {
        self.anchor?.unix_ms(monotonic_ms)
    }

    pub fn load(&mut self, read: impl FnOnce(&mut Vault) -> bool) -> bool {
        self.cancel();
        let loaded = &mut self.slots[1 - self.active];
        if !read(loaded) || loaded.iter().any(|entry| entry.validate().is_err()) {
            loaded.clear();
            return false;
        }
        self.publish();
        true
    }

    pub fn receive(
        &mut self,
        bytes: &[u8],
        monotonic_ms: u64,
        persist: impl FnOnce(&Vault) -> bool,
    ) -> Option<wire::Frame> {
        if self.transaction.as_ref().is_some_and(|transaction| {
            !matches!(monotonic_ms.checked_sub(transaction.started_ms), Some(age) if age < TRANSACTION_TIMEOUT_MS)
        }) {
            self.cancel();
        }
        let message = wire::decode(bytes).ok()?;
        match message {
            wire::Message::Begin { tx, count } => {
                self.cancel();
                self.transaction = Some(Transaction {
                    id: tx,
                    expected: usize::from(count),
                    started_ms: monotonic_ms,
                });
                None
            }
            wire::Message::Put { tx, index, entry } => {
                let transaction = self
                    .transaction
                    .as_ref()
                    .filter(|current| current.id == tx)?;
                let staged = &mut self.slots[1 - self.active];
                let index = usize::from(index);
                if staged.get(index) == Some(&entry) {
                    return None;
                }
                if index != staged.len()
                    || index >= transaction.expected
                    || staged.push(entry).is_err()
                {
                    self.cancel();
                    return Some(wire::ack(tx, ACK_INVALID));
                }
                None
            }
            wire::Message::Commit { tx, unix_ms } => {
                let Some(transaction) =
                    self.transaction.as_ref().filter(|current| current.id == tx)
                else {
                    return Some(wire::ack(tx, ACK_NO_TRANSACTION));
                };
                let anchor = ClockAnchor::new(unix_ms, monotonic_ms);
                let staged = &self.slots[1 - self.active];
                let status = match anchor {
                    Ok(anchor) if staged.len() == transaction.expected => {
                        if persist(staged) {
                            self.publish();
                            self.anchor = Some(anchor);
                            ACK_OK
                        } else {
                            ACK_STORAGE_FAILED
                        }
                    }
                    _ => ACK_INVALID,
                };
                self.cancel();
                Some(wire::ack(tx, status))
            }
            wire::Message::Clock { tx, unix_ms } => {
                let status = match ClockAnchor::new(unix_ms, monotonic_ms) {
                    Ok(anchor) => {
                        self.anchor = Some(anchor);
                        ACK_OK
                    }
                    Err(_) => ACK_INVALID,
                };
                Some(wire::ack(tx, status))
            }
            wire::Message::Ack { .. } => None,
        }
    }

    fn publish(&mut self) {
        self.active = 1 - self.active;
        self.revision = self.revision.wrapping_add(1);
        self.slots[1 - self.active].clear();
    }

    fn cancel(&mut self) {
        self.transaction = None;
        self.slots[1 - self.active].clear();
    }
}

impl Default for SyncReceiver {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Algorithm, tests::entry};

    const NOW: u64 = 1_700_000_000_000;

    fn no_write(_: &Vault) -> bool {
        panic!("unexpected vault write")
    }

    #[test]
    fn complete_sync_publishes_only_after_storage_and_sets_time() {
        let mut receiver = SyncReceiver::new();
        let record = entry(Algorithm::Sha1, b"12345678901234567890", 6);
        let packet = wire::put(42, 0, &record).unwrap();
        assert_eq!(receiver.receive(&wire::begin(42, 1), 0, no_write), None);
        assert_eq!(receiver.receive(&packet, 1, no_write), None);
        assert_eq!(receiver.receive(&packet, 2, no_write), None);
        assert!(receiver.vault().is_empty());
        assert_eq!(receiver.unix_ms(2), None);
        let ack = receiver.receive(&wire::commit(42, NOW), 10, |staged| {
            assert_eq!(staged.as_slice(), core::slice::from_ref(&record));
            true
        });
        assert_eq!(ack, Some(wire::ack(42, ACK_OK)));
        assert_eq!(receiver.vault().as_slice(), &[record]);
        assert_eq!(receiver.unix_ms(130), Some(NOW + 120));
        assert_eq!(receiver.revision(), 1);
    }

    #[test]
    fn interrupted_invalid_and_unwritten_sync_preserve_prior_vault() {
        let mut receiver = SyncReceiver::new();
        let record = entry(Algorithm::Sha1, b"12345678901234567890", 6);
        assert!(receiver.load(|staged| staged.push(record.clone()).is_ok()));
        assert!(!receiver.load(|staged| {
            staged.push(record.clone()).unwrap();
            false
        }));
        receiver.receive(&wire::begin(21, 1), 1, no_write);
        assert_eq!(
            receiver.receive(&wire::commit(21, NOW), 2, no_write),
            Some(wire::ack(21, ACK_INVALID))
        );
        receiver.receive(&wire::begin(22, 2), 3, no_write);
        let misordered = wire::put(22, 1, &record).unwrap();
        assert_eq!(
            receiver.receive(&misordered, 4, no_write),
            Some(wire::ack(22, ACK_INVALID))
        );
        assert_eq!(
            receiver.receive(&wire::commit(22, NOW), 5, no_write),
            Some(wire::ack(22, ACK_NO_TRANSACTION))
        );
        receiver.receive(&wire::begin(23, 0), 6, no_write);
        assert_eq!(
            receiver.receive(&wire::commit(23, NOW), 7, |staged| {
                assert!(staged.is_empty());
                false
            }),
            Some(wire::ack(23, ACK_STORAGE_FAILED))
        );
        assert_eq!(receiver.vault().as_slice(), &[record]);
        assert_eq!(receiver.unix_ms(8), None);
        assert_eq!(receiver.revision(), 1);
    }

    #[test]
    fn stale_or_wrong_transaction_cannot_replace_vault_and_clock_is_independent() {
        let mut receiver = SyncReceiver::new();
        receiver.receive(&wire::begin(11, 0), 100, no_write);
        assert_eq!(
            receiver.receive(&wire::commit(19, NOW), 101, no_write),
            Some(wire::ack(19, ACK_NO_TRANSACTION))
        );
        assert_eq!(
            receiver.receive(&wire::clock(12, NOW), 102, no_write),
            Some(wire::ack(12, ACK_OK))
        );
        assert_eq!(
            receiver.receive(&wire::clock(13, 0), 103, no_write),
            Some(wire::ack(13, ACK_INVALID))
        );
        assert_eq!(
            receiver.receive(
                &wire::commit(11, NOW),
                100 + TRANSACTION_TIMEOUT_MS,
                no_write
            ),
            Some(wire::ack(11, ACK_NO_TRANSACTION))
        );
        assert_eq!(receiver.unix_ms(104), Some(NOW + 2));
        assert_eq!(receiver.revision(), 0);
    }

    #[test]
    fn removing_entry_publishes_only_after_persistence() {
        let first = entry(Algorithm::Sha1, b"first secret", 6);
        let second = entry(Algorithm::Sha256, b"second secret", 8);
        let mut receiver = SyncReceiver::new();
        assert!(receiver.load(|vault| {
            vault.push(first.clone()).is_ok() && vault.push(second.clone()).is_ok()
        }));

        assert!(receiver.remove_entry(0, |vault| {
            assert_eq!(vault.as_slice(), core::slice::from_ref(&second));
            true
        }));
        assert_eq!(receiver.vault().as_slice(), core::slice::from_ref(&second));
        assert_eq!(receiver.revision(), 2);
    }

    #[test]
    fn failed_or_invalid_removal_preserves_the_published_vault() {
        let record = entry(Algorithm::Sha1, b"first secret", 6);
        let mut receiver = SyncReceiver::new();
        assert!(receiver.load(|vault| vault.push(record.clone()).is_ok()));
        let revision = receiver.revision();

        assert!(!receiver.remove_entry(0, |vault| {
            assert!(vault.is_empty());
            false
        }));
        assert_eq!(receiver.vault().as_slice(), core::slice::from_ref(&record));
        assert_eq!(receiver.revision(), revision);
        assert!(!receiver.remove_entry(1, |_| panic!("invalid removal must not persist")));
        assert_eq!(receiver.vault().as_slice(), core::slice::from_ref(&record));
        assert_eq!(receiver.revision(), revision);
    }
}
