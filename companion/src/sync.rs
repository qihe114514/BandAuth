use std::collections::VecDeque;

use bandtotp_core::{Entry, MAX_ENTRIES, sync::ACK_OK, wire};

pub const TIMEOUT_PAYLOAD: &str = "bandtotp-sync-ack";
const MAX_ATTEMPTS: u8 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Ready,
    Entry(u8),
    Commit,
    Clock,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Failure {
    Device { step: Step, status: u8 },
    Unconfirmed { step: Step, send_failed: bool },
}

#[derive(Debug, Eq, PartialEq)]
pub enum Next {
    Send,
    Wait,
    Finish(Result<(), Failure>),
}

enum Phase {
    Ready,
    Sending { early_ack: Option<u8> },
    Waiting { timer_id: u64, send_failed: bool },
    Finishing,
}

pub struct Pending {
    pub addr: String,
    pub tx: u32,
    step: Step,
    count: u8,
    frame: Option<wire::Frame>,
    entries: VecDeque<wire::Frame>,
    phase: Phase,
    attempts: u8,
}

impl Pending {
    pub fn replacement(
        addr: String,
        tx: u32,
        entries: &[Entry],
    ) -> Result<Self, bandtotp_core::Error> {
        if entries.len() > MAX_ENTRIES {
            return Err(bandtotp_core::Error::InvalidFrame);
        }
        let count = entries.len() as u8;
        let entries = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| wire::put(tx, index as u8, entry))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            addr,
            tx,
            step: Step::Ready,
            count,
            frame: Some(wire::start(tx, count)),
            entries,
            phase: Phase::Ready,
            attempts: 0,
        })
    }

    pub fn clock(addr: String, tx: u32) -> Self {
        Self {
            addr,
            tx,
            step: Step::Clock,
            count: 0,
            frame: None,
            entries: VecDeque::new(),
            phase: Phase::Ready,
            attempts: 0,
        }
    }

    pub fn start_send<E>(
        &mut self,
        now: impl FnOnce() -> Result<u64, E>,
    ) -> Result<Option<wire::Frame>, E> {
        if !matches!(self.phase, Phase::Ready) {
            return Ok(None);
        }
        if matches!(self.step, Step::Commit | Step::Clock) {
            match now() {
                Ok(unix_ms) => {
                    self.frame = Some(if self.step == Step::Commit {
                        wire::commit(self.tx, unix_ms)
                    } else {
                        wire::clock(self.tx, unix_ms)
                    });
                }
                Err(error) if self.frame.is_none() => return Err(error),
                Err(_) => {}
            }
        }
        self.attempts += 1;
        self.phase = Phase::Sending { early_ack: None };
        Ok(self.frame.clone())
    }

    pub fn sent(&mut self, send_failed: bool, start_timeout: impl FnOnce() -> u64) -> Next {
        match self.phase {
            Phase::Sending {
                early_ack: Some(status),
            } => self.advance(status),
            Phase::Sending { early_ack: None } => {
                self.phase = Phase::Waiting {
                    timer_id: start_timeout(),
                    send_failed,
                };
                Next::Wait
            }
            _ => Next::Wait,
        }
    }

    pub fn acknowledge(&mut self, addr: &str, message: wire::Message) -> Option<(u64, Next)> {
        if self.addr != addr {
            return None;
        }
        let status = match (&self.step, message) {
            (
                Step::Ready,
                wire::Message::Progress {
                    tx,
                    step: wire::READY_STEP,
                    status,
                },
            ) if self.tx == tx => status,
            (Step::Entry(index), wire::Message::Progress { tx, step, status })
                if self.tx == tx && *index == step =>
            {
                status
            }
            (Step::Commit | Step::Clock, wire::Message::Ack { tx, status }) if self.tx == tx => {
                status
            }
            _ => return None,
        };
        match &mut self.phase {
            Phase::Sending { early_ack } => {
                early_ack.get_or_insert(status);
                None
            }
            Phase::Waiting { timer_id, .. } => Some((*timer_id, self.advance(status))),
            _ => None,
        }
    }

    pub fn timed_out(&mut self, expired_id: u64) -> Option<Next> {
        let Phase::Waiting {
            timer_id,
            send_failed,
        } = self.phase
        else {
            return None;
        };
        if expired_id != timer_id {
            return None;
        }
        Some(if self.attempts < MAX_ATTEMPTS {
            self.phase = Phase::Ready;
            Next::Send
        } else {
            self.finish(Err(Failure::Unconfirmed {
                step: self.step,
                send_failed,
            }))
        })
    }

    pub fn step(&self) -> Step {
        self.step
    }

    pub fn progress(&self) -> String {
        match self.step {
            Step::Ready => "正在等待手环模块就绪…".to_string(),
            Step::Entry(index) => format!("正在传输密钥 {}/{}…", index + 1, self.count),
            Step::Commit => "正在等待手环保存密钥…".to_string(),
            Step::Clock => "正在等待手环确认校时…".to_string(),
        }
    }

    fn advance(&mut self, status: u8) -> Next {
        if status != ACK_OK {
            return self.finish(Err(Failure::Device {
                step: self.step,
                status,
            }));
        }
        let next_index = match self.step {
            Step::Ready => 0,
            Step::Entry(index) => index + 1,
            Step::Commit | Step::Clock => return self.finish(Ok(())),
        };
        self.frame = self.entries.pop_front();
        self.step = if self.frame.is_some() {
            Step::Entry(next_index)
        } else {
            Step::Commit
        };
        self.attempts = 0;
        self.phase = Phase::Ready;
        Next::Send
    }

    fn finish(&mut self, result: Result<(), Failure>) -> Next {
        self.entries.clear();
        self.frame = None;
        self.phase = Phase::Finishing;
        Next::Finish(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bandtotp_core::{Vault, sync::SyncReceiver};

    const NOW: u64 = 1_700_000_000_000;

    fn no_write(_: &Vault) -> bool {
        panic!("unexpected vault write")
    }

    fn clock_time() -> Result<u64, ()> {
        Ok(NOW)
    }

    fn reply(frame: wire::Frame) -> wire::Message {
        wire::decode(&frame).unwrap()
    }

    #[test]
    fn retries_the_same_step_and_ignores_other_replies_and_timers() {
        let mut pending = Pending::replacement("band".to_string(), 7, &[]).unwrap();
        assert_eq!(
            pending.acknowledge("band", reply(wire::progress(7, wire::READY_STEP, 0))),
            None
        );
        let first = pending.start_send(clock_time).unwrap().unwrap();
        assert_eq!(pending.sent(false, || 42), Next::Wait);
        assert_eq!(
            pending.acknowledge("other", reply(wire::progress(7, wire::READY_STEP, 0))),
            None
        );
        assert_eq!(
            pending.acknowledge("band", reply(wire::progress(8, wire::READY_STEP, 0))),
            None
        );
        assert_eq!(pending.acknowledge("band", reply(wire::ack(7, 0))), None);
        assert_eq!(pending.timed_out(41), None);
        assert_eq!(pending.timed_out(42), Some(Next::Send));
        assert_eq!(pending.start_send(clock_time), Ok(Some(first)));
        assert_eq!(
            pending.acknowledge("band", reply(wire::progress(7, wire::READY_STEP, 0))),
            None
        );
        assert_eq!(
            pending.sent(true, || panic!("unexpected timer")),
            Next::Send
        );
        assert_eq!(pending.step(), Step::Commit);
    }

    #[test]
    fn never_sends_commit_when_the_module_does_not_confirm_readiness() {
        let mut pending = Pending::replacement("band".to_string(), 7, &[]).unwrap();
        for timer_id in [41, 42] {
            assert!(matches!(
                reply(pending.start_send(clock_time).unwrap().unwrap()),
                wire::Message::Start { .. }
            ));
            assert_eq!(pending.sent(false, || timer_id), Next::Wait);
            if timer_id == 41 {
                assert_eq!(pending.timed_out(timer_id), Some(Next::Send));
            } else {
                assert_eq!(
                    pending.timed_out(timer_id),
                    Some(Next::Finish(Err(Failure::Unconfirmed {
                        step: Step::Ready,
                        send_failed: false
                    })))
                );
            }
        }
        assert_eq!(pending.start_send(clock_time), Ok(None));
    }

    #[test]
    fn lost_entry_and_commit_replies_retry_without_duplicate_write() {
        let entry = crate::formats::import(
            crate::formats::Format::OtpauthUri,
            b"otpauth://totp/Test:alice?secret=JBSWY3DPEHPK3PXP&issuer=Test",
        )
        .unwrap()
        .entries
        .remove(0);
        let mut pending =
            Pending::replacement("band".to_string(), 7, std::slice::from_ref(&entry)).unwrap();
        let mut receiver = SyncReceiver::new();

        let ready = pending.start_send(clock_time).unwrap().unwrap();
        assert_eq!(pending.sent(false, || 1), Next::Wait);
        let ack = receiver.receive(&ready, 0, no_write).unwrap();
        assert_eq!(
            pending.acknowledge("band", reply(ack)),
            Some((1, Next::Send))
        );

        let put = pending.start_send(clock_time).unwrap().unwrap();
        assert_eq!(pending.sent(false, || 2), Next::Wait);
        assert!(receiver.receive(&put, 1, no_write).is_some());
        assert_eq!(pending.timed_out(2), Some(Next::Send));
        assert_eq!(pending.start_send(clock_time), Ok(Some(put.clone())));
        assert_eq!(pending.sent(false, || 3), Next::Wait);
        let ack = receiver.receive(&put, 4_001, no_write).unwrap();
        assert_eq!(
            pending.acknowledge("band", reply(ack)),
            Some((3, Next::Send))
        );
        assert!(receiver.vault().is_empty());

        let commit = pending.start_send(clock_time).unwrap().unwrap();
        assert_eq!(pending.sent(false, || 4), Next::Wait);
        assert!(
            receiver
                .receive(&commit, 4_002, |vault| vault.as_slice()
                    == std::slice::from_ref(&entry))
                .is_some()
        );
        assert_eq!(pending.timed_out(4), Some(Next::Send));
        let retry = pending
            .start_send(|| Ok::<_, ()>(NOW + 3_997))
            .unwrap()
            .unwrap();
        assert_eq!(retry, wire::commit(7, NOW + 3_997));
        assert_eq!(pending.sent(false, || 5), Next::Wait);
        let ack = receiver.receive(&retry, 8_002, no_write).unwrap();
        assert_eq!(
            pending.acknowledge("band", reply(ack)),
            Some((5, Next::Finish(Ok(()))))
        );
        assert_eq!(receiver.vault().as_slice(), &[entry]);
        assert_eq!(receiver.revision(), 1);
        assert_eq!(receiver.unix_ms(8_002), Some(NOW + 4_000));
    }

    #[test]
    fn clock_retry_uses_fresh_time_if_the_first_request_never_reached_the_band() {
        let mut pending = Pending::clock("band".to_string(), 7);
        let mut receiver = SyncReceiver::new();
        assert_eq!(
            pending.start_send(clock_time),
            Ok(Some(wire::clock(7, NOW)))
        );
        assert_eq!(pending.sent(true, || 1), Next::Wait);
        assert_eq!(pending.timed_out(1), Some(Next::Send));
        let retry = pending
            .start_send(|| Ok::<_, ()>(NOW + 5_000))
            .unwrap()
            .unwrap();
        let ack = receiver.receive(&retry, 5_000, no_write).unwrap();
        assert_eq!(pending.sent(false, || 2), Next::Wait);
        assert_eq!(
            pending.acknowledge("band", reply(ack)),
            Some((2, Next::Finish(Ok(()))))
        );
        assert_eq!(receiver.unix_ms(5_000), Some(NOW + 5_000));
    }
}
