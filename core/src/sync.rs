use crate::{ClockAnchor, Vault, wire};
use heapless::Deque;

pub const ACK_OK: u8 = 0;
pub const ACK_NO_TRANSACTION: u8 = 1;
pub const ACK_INVALID: u8 = 2;
pub const ACK_STORAGE_FAILED: u8 = 3;

pub const TRANSACTION_TIMEOUT_MS: u64 = 60_000;

struct Transaction {
    id: u32,
    expected: usize,
    activity_ms: u64,
    reliable: bool,
}

struct Receipt {
    tx: u32,
    accepted_ms: u64,
    kind: ReplyKind,
    status: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReplyKind {
    Commit,
    Clock,
}

fn expired(activity_ms: u64, monotonic_ms: u64) -> bool {
    !matches!(monotonic_ms.checked_sub(activity_ms), Some(age) if age < TRANSACTION_TIMEOUT_MS)
}

pub struct SyncReceiver {
    slots: [Vault; 2],
    active: usize,
    revision: u32,
    transaction: Option<Transaction>,
    anchor: Option<ClockAnchor>,
    receipts: Deque<Receipt, 16>,
}

impl SyncReceiver {
    pub const fn new() -> Self {
        Self {
            slots: [Vault::new(), Vault::new()],
            active: 0,
            revision: 0,
            transaction: None,
            anchor: None,
            receipts: Deque::new(),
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

    pub fn reset_session(&mut self) {
        self.cancel();
        self.anchor = None;
        self.receipts.clear();
    }

    pub fn transaction_activity_ms(&self) -> Option<u64> {
        self.transaction
            .as_ref()
            .map(|transaction| transaction.activity_ms)
    }

    pub fn expire(&mut self, monotonic_ms: u64) {
        if self
            .transaction
            .as_ref()
            .is_some_and(|transaction| expired(transaction.activity_ms, monotonic_ms))
        {
            self.cancel();
        }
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
        self.expire(monotonic_ms);
        let message = wire::decode(bytes).ok()?;
        match message {
            wire::Message::Begin { tx, count } => {
                self.start(tx, count, monotonic_ms, false);
                None
            }
            wire::Message::Start { tx, count } => {
                let status = match self.transaction.as_mut().filter(|active| active.id == tx) {
                    Some(active) if active.reliable && active.expected == usize::from(count) => {
                        active.activity_ms = monotonic_ms;
                        ACK_OK
                    }
                    Some(_) => ACK_INVALID,
                    None => {
                        self.start(tx, count, monotonic_ms, true);
                        ACK_OK
                    }
                };
                Some(wire::progress(tx, wire::READY_STEP, status))
            }
            wire::Message::Put { tx, index, entry } => {
                let transaction = self
                    .transaction
                    .as_mut()
                    .filter(|current| current.id == tx)?;
                let reliable = transaction.reliable;
                let staged = &mut self.slots[1 - self.active];
                let position = usize::from(index);
                if staged.get(position) != Some(&entry)
                    && (position != staged.len()
                        || position >= transaction.expected
                        || staged.push(entry).is_err())
                {
                    self.cancel();
                    return Some(if reliable {
                        wire::progress(tx, index, ACK_INVALID)
                    } else {
                        wire::ack(tx, ACK_INVALID)
                    });
                }
                transaction.activity_ms = monotonic_ms;
                reliable.then(|| wire::progress(tx, index, ACK_OK))
            }
            wire::Message::Commit { tx, unix_ms } => {
                let transaction = self.transaction.as_ref().filter(|current| current.id == tx);
                if transaction.is_none_or(|current| current.reliable)
                    && let Some(reply) = self.replay(ReplyKind::Commit, tx, monotonic_ms)
                {
                    return Some(reply);
                }
                let Some(transaction) = transaction else {
                    return Some(wire::ack(tx, ACK_NO_TRANSACTION));
                };
                let reliable = transaction.reliable;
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
                if reliable {
                    self.remember(ReplyKind::Commit, tx, status, monotonic_ms);
                }
                Some(wire::ack(tx, status))
            }
            wire::Message::Clock { tx, unix_ms } => {
                if let Some(reply) = self.replay(ReplyKind::Clock, tx, monotonic_ms) {
                    return Some(reply);
                }
                let status = match ClockAnchor::new(unix_ms, monotonic_ms) {
                    Ok(anchor) => {
                        self.anchor = Some(anchor);
                        ACK_OK
                    }
                    Err(_) => ACK_INVALID,
                };
                self.remember(ReplyKind::Clock, tx, status, monotonic_ms);
                Some(wire::ack(tx, status))
            }
            wire::Message::Ack { .. } | wire::Message::Progress { .. } => None,
        }
    }

    fn replay(&self, kind: ReplyKind, tx: u32, monotonic_ms: u64) -> Option<wire::Frame> {
        self.receipts
            .iter()
            .rev()
            .find(|receipt| {
                receipt.kind == kind
                    && receipt.tx == tx
                    && !expired(receipt.accepted_ms, monotonic_ms)
            })
            .map(|receipt| wire::ack(tx, receipt.status))
    }

    fn remember(&mut self, kind: ReplyKind, tx: u32, status: u8, accepted_ms: u64) {
        if self.receipts.is_full() {
            self.receipts.pop_front();
        }
        let _ = self.receipts.push_back(Receipt {
            tx,
            accepted_ms,
            kind,
            status,
        });
    }

    fn start(&mut self, tx: u32, count: u8, monotonic_ms: u64, reliable: bool) {
        self.cancel();
        self.transaction = Some(Transaction {
            id: tx,
            expected: usize::from(count),
            activity_ms: monotonic_ms,
            reliable,
        });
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
    fn reliable_start_retries_keep_staged_records_and_activity_extends_the_deadline() {
        let mut receiver = SyncReceiver::new();
        let record = entry(Algorithm::Sha1, b"test secret", 6);
        let ready = wire::progress(44, wire::READY_STEP, ACK_OK);
        assert_eq!(
            receiver.receive(&wire::start(44, 2), 0, no_write),
            Some(ready.clone())
        );
        let first = wire::put(44, 0, &record).unwrap();
        assert_eq!(
            receiver.receive(&first, 50_000, no_write),
            Some(wire::progress(44, 0, ACK_OK))
        );
        assert_eq!(
            receiver.receive(&wire::start(44, 2), 70_000, no_write),
            Some(ready)
        );
        let second = wire::put(44, 1, &record).unwrap();
        assert_eq!(
            receiver.receive(&second, 90_000, no_write),
            Some(wire::progress(44, 1, ACK_OK))
        );
        assert_eq!(
            receiver.receive(&wire::commit(44, NOW), 91_000, |vault| vault.len() == 2),
            Some(wire::ack(44, ACK_OK))
        );
    }

    #[test]
    fn invalid_or_expired_reliable_transfer_does_not_publish() {
        let mut receiver = SyncReceiver::new();
        let record = entry(Algorithm::Sha1, b"test secret", 6);
        receiver.load(|vault| vault.push(record.clone()).is_ok());
        receiver.receive(&wire::start(45, 2), 0, no_write);
        let misordered = wire::put(45, 1, &record).unwrap();
        assert_eq!(
            receiver.receive(&misordered, 1, no_write),
            Some(wire::progress(45, 1, ACK_INVALID))
        );
        assert_eq!(
            receiver.receive(&wire::commit(45, NOW), 2, no_write),
            Some(wire::ack(45, ACK_NO_TRANSACTION))
        );
        receiver.receive(&wire::start(46, 0), 3, no_write);
        receiver.expire(3 + TRANSACTION_TIMEOUT_MS);
        assert_eq!(receiver.transaction_activity_ms(), None);
        assert_eq!(
            receiver.receive(&wire::commit(46, NOW), 4 + TRANSACTION_TIMEOUT_MS, no_write),
            Some(wire::ack(46, ACK_NO_TRANSACTION))
        );
        assert_eq!(receiver.vault().as_slice(), &[record]);
        assert_eq!(receiver.revision(), 1);
    }

    #[test]
    fn retransmitted_clock_does_not_move_time_back_or_touch_storage() {
        let mut receiver = SyncReceiver::new();
        let clock = wire::clock(47, NOW);
        assert_eq!(
            receiver.receive(&clock, 100, no_write),
            Some(wire::ack(47, ACK_OK))
        );
        assert_eq!(
            receiver.receive(&wire::clock(47, NOW + 4_995), 5_100, no_write),
            Some(wire::ack(47, ACK_OK))
        );
        assert_eq!(receiver.unix_ms(5_100), Some(NOW + 5_000));
        assert_eq!(receiver.revision(), 0);
        receiver.reset_session();
        assert_eq!(receiver.unix_ms(0), None);
    }

    #[test]
    fn interleaved_clock_and_commit_retries_replay_their_original_outcomes() {
        let mut receiver = SyncReceiver::new();
        receiver.receive(&wire::clock(47, NOW), 10, no_write);
        receiver.receive(&wire::clock(48, NOW + 500), 20, no_write);
        assert_eq!(
            receiver.receive(&wire::clock(47, NOW + 5_000), 30, no_write),
            Some(wire::ack(47, ACK_OK))
        );
        assert_eq!(receiver.unix_ms(30), Some(NOW + 510));

        receiver.receive(&wire::start(49, 0), 40, no_write);
        assert_eq!(
            receiver.receive(&wire::commit(49, NOW + 520), 41, |_| false),
            Some(wire::ack(49, ACK_STORAGE_FAILED))
        );
        receiver.receive(&wire::start(50, 0), 50, no_write);
        assert_eq!(
            receiver.receive(&wire::commit(50, NOW + 530), 51, |_| true),
            Some(wire::ack(50, ACK_OK))
        );
        assert_eq!(
            receiver.receive(&wire::commit(49, NOW + 5_100), 60, no_write),
            Some(wire::ack(49, ACK_STORAGE_FAILED))
        );
        assert_eq!(receiver.unix_ms(60), Some(NOW + 539));
        assert_eq!(receiver.revision(), 1);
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
