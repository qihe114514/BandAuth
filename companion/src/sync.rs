use serde::Deserialize;

pub const TIMEOUT_PAYLOAD: &str = "bandtotp-sync-ack";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Preparing,
    SendingFinal { early_ack: Option<u8> },
    AwaitingAck { timer_id: u64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ack {
    Ignored,
    Deferred,
    Complete { timer_id: u64 },
}

pub struct Pending {
    pub addr: String,
    pub tx: u32,
    phase: Phase,
}

impl Pending {
    pub fn new(addr: String, tx: u32) -> Self {
        Self {
            addr,
            tx,
            phase: Phase::Preparing,
        }
    }

    pub fn send_final(&mut self) {
        self.phase = Phase::SendingFinal { early_ack: None };
    }

    pub fn finalize_send(&mut self, start_timeout: impl FnOnce() -> u64) -> Option<u8> {
        let Phase::SendingFinal { early_ack } = self.phase else {
            unreachable!("finalizing before sending final frame");
        };
        if early_ack.is_none() {
            self.phase = Phase::AwaitingAck {
                timer_id: start_timeout(),
            };
        }
        early_ack
    }

    pub fn abort_final(&self) -> Option<u8> {
        match self.phase {
            Phase::SendingFinal { early_ack } => early_ack,
            _ => None,
        }
    }

    pub fn acknowledge(&mut self, addr: &str, tx: u32, status: u8) -> Ack {
        if self.addr != addr || self.tx != tx {
            return Ack::Ignored;
        }
        match &mut self.phase {
            Phase::Preparing => Ack::Ignored,
            Phase::SendingFinal { early_ack } => {
                early_ack.get_or_insert(status);
                Ack::Deferred
            }
            Phase::AwaitingAck { timer_id } => Ack::Complete {
                timer_id: *timer_id,
            },
        }
    }

    pub fn timed_out(&self, event: &str) -> bool {
        let Phase::AwaitingAck { timer_id } = self.phase else {
            return false;
        };
        serde_json::from_str::<TimerEvent<'_>>(event).is_ok_and(|event| {
            event.timer_id == timer_id
                && event.kind == "timeout"
                && event.payload == TIMEOUT_PAYLOAD
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TimerEvent<'a> {
    timer_id: u64,
    kind: &'a str,
    payload: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_a_matching_ack_once_the_last_frame_is_sent() {
        let mut pending = Pending::new("band".to_string(), 7);
        assert_eq!(pending.acknowledge("band", 7, 0), Ack::Ignored);
        pending.send_final();
        assert_eq!(pending.acknowledge("other", 7, 0), Ack::Ignored);
        assert_eq!(pending.acknowledge("band", 6, 0), Ack::Ignored);
        assert_eq!(pending.acknowledge("band", 7, 2), Ack::Deferred);
        assert_eq!(
            pending.finalize_send(|| panic!("unexpected timer")),
            Some(2)
        );
    }

    #[test]
    fn only_concludes_on_the_real_host_timeout_after_all_frames() {
        let event = r#"{"timerId":123,"kind":"timeout","payload":"bandtotp-sync-ack"}"#;
        let mut pending = Pending::new("band".to_string(), 7);
        assert!(!pending.timed_out(event));
        pending.send_final();
        assert!(!pending.timed_out(event));
        assert_eq!(pending.finalize_send(|| 123), None);
        assert!(
            !pending
                .timed_out(r#"{"timerId":123,"kind":"interval","payload":"bandtotp-sync-ack"}"#)
        );
        assert!(
            !pending.timed_out(r#"{"timerId":122,"kind":"timeout","payload":"bandtotp-sync-ack"}"#)
        );
        assert!(!pending.timed_out(r#"{"timerId":123,"kind":"timeout","payload":"other"}"#));
        assert!(pending.timed_out(event));
    }

    #[test]
    fn preserves_an_ack_if_the_final_send_reports_an_error() {
        let mut pending = Pending::new("band".to_string(), 7);
        pending.send_final();
        assert_eq!(pending.acknowledge("band", 7, 0), Ack::Deferred);
        assert_eq!(pending.abort_final(), Some(0));
    }
}
