use std::collections::VecDeque;

use bandtotp_core::{
    Entry, MAX_ENTRIES, icons,
    sync::{ACK_DUPLICATE, ACK_OK},
    wire,
};

pub const TIMEOUT_PAYLOAD: &str = "bandauth-sync-ack";
const MAX_ATTEMPTS: u8 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    List(u8),
    Icon { index: u8, part: u8 },
    Ready,
    Entry(u8),
    Commit,
    Delete,
    Reorder,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    Read,
    Append(u8),
    Delete(u32),
    Reorder,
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
    Sending { early_ack: Option<Reply> },
    Waiting { timer_id: u64, send_failed: bool },
    Finishing,
}

enum Reply {
    Status(u8),
    Count { count: u8, snapshot: u64 },
    Issuer(String),
    Icon(u8),
}

pub struct Pending {
    pub addr: String,
    pub tx: u32,
    pub operation: Operation,
    pub snapshot: u64,
    step: Step,
    count: u8,
    pub labels: Vec<String>,
    pub duplicates: u8,
    pub custom_icons: crate::icons::CustomIcons,
    pub band_only_icons: std::collections::BTreeSet<String>,
    frame: Option<wire::Frame>,
    entries: VecDeque<wire::Frame>,
    icon_pixels: Vec<u8>,
    uploaded: u8,
    cached: u8,
    unmatched: u8,
    icon_error: Option<String>,
    phase: Phase,
    attempts: u8,
}

impl Pending {
    pub fn append(
        addr: String,
        tx: u32,
        snapshot: u64,
        entries: &[Entry],
    ) -> Result<Self, bandtotp_core::Error> {
        if entries.is_empty() || entries.len() > MAX_ENTRIES {
            return Err(bandtotp_core::Error::InvalidFrame);
        }
        let count = entries.len() as u8;
        let entries = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| wire::put(tx, index as u8, entry))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            count,
            entries,
            ..Self::new(
                addr,
                tx,
                Operation::Append(count),
                Step::Ready,
                wire::append(tx, snapshot, count),
            )
        })
    }

    pub fn read(addr: String, tx: u32) -> Self {
        Self::new(
            addr,
            tx,
            Operation::Read,
            Step::List(wire::LIST_HEAD),
            wire::list(tx, wire::LIST_HEAD),
        )
    }

    pub fn with_icons(mut self, custom_icons: crate::icons::CustomIcons) -> Self {
        self.custom_icons = custom_icons;
        self
    }

    pub fn delete(addr: String, tx: u32, snapshot: u64, mask: u32) -> Self {
        Self::new(
            addr,
            tx,
            Operation::Delete(mask.count_ones()),
            Step::Delete,
            wire::delete(tx, snapshot, mask),
        )
    }

    pub fn reorder(addr: String, tx: u32, snapshot: u64, order: &[u8]) -> Self {
        Self::new(
            addr,
            tx,
            Operation::Reorder,
            Step::Reorder,
            wire::reorder(tx, snapshot, order),
        )
    }

    fn new(addr: String, tx: u32, operation: Operation, step: Step, frame: wire::Frame) -> Self {
        Self {
            addr,
            tx,
            operation,
            snapshot: 0,
            step,
            count: 0,
            labels: Vec::new(),
            duplicates: 0,
            custom_icons: Default::default(),
            band_only_icons: Default::default(),
            frame: Some(frame),
            entries: VecDeque::new(),
            icon_pixels: Vec::new(),
            uploaded: 0,
            cached: 0,
            unmatched: 0,
            icon_error: None,
            phase: Phase::Ready,
            attempts: 0,
        }
    }

    #[cfg(test)]
    fn replacement(addr: String, tx: u32, entries: &[Entry]) -> Result<Self, bandtotp_core::Error> {
        let count = entries.len() as u8;
        let entries = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| wire::put(tx, index as u8, entry))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            count,
            entries,
            ..Self::new(
                addr,
                tx,
                Operation::Append(count),
                Step::Ready,
                wire::start(tx, count),
            )
        })
    }

    pub fn start_send<E>(
        &mut self,
        now: impl FnOnce() -> Result<u64, E>,
    ) -> Result<Option<wire::Frame>, E> {
        if !matches!(self.phase, Phase::Ready) {
            return Ok(None);
        }
        if self.step == Step::Commit {
            match now() {
                Ok(unix_ms) => {
                    self.frame = Some(wire::commit(self.tx, unix_ms));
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
        match std::mem::replace(&mut self.phase, Phase::Finishing) {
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
            phase => {
                self.phase = phase;
                Next::Wait
            }
        }
    }

    pub fn receive(&mut self, addr: &str, bytes: &[u8]) -> Option<(u64, Next)> {
        if let Some((tx, index, part, status)) = icons::read_reply(bytes) {
            if self.addr == addr && self.tx == tx && self.step == (Step::Icon { index, part }) {
                return self.accept(Reply::Icon(status));
            }
            return None;
        }
        self.acknowledge(addr, wire::decode(bytes).ok()?)
    }

    fn acknowledge(&mut self, addr: &str, message: wire::Message) -> Option<(u64, Next)> {
        if self.addr != addr {
            return None;
        }
        let reply = match (self.step, message) {
            (
                Step::List(wire::LIST_HEAD),
                wire::Message::ListHead {
                    tx,
                    count,
                    snapshot,
                },
            ) if self.tx == tx => Reply::Count { count, snapshot },
            (
                Step::List(expected),
                wire::Message::ListItem {
                    tx,
                    index,
                    issuer,
                    snapshot,
                },
            ) if self.tx == tx && expected == index => {
                if self.snapshot == snapshot {
                    Reply::Issuer(issuer.as_str().to_owned())
                } else {
                    Reply::Status(bandtotp_core::sync::ACK_STALE)
                }
            }
            (
                Step::Ready,
                wire::Message::Progress {
                    tx,
                    step: wire::READY_STEP,
                    status,
                },
            ) if self.tx == tx => Reply::Status(status),
            (Step::Entry(index), wire::Message::Progress { tx, step, status })
                if self.tx == tx && index == step =>
            {
                Reply::Status(status)
            }
            (Step::Commit | Step::Delete | Step::Reorder, wire::Message::Ack { tx, status })
                if self.tx == tx =>
            {
                Reply::Status(status)
            }
            (Step::List(_), wire::Message::Ack { tx, status })
                if self.tx == tx && status != ACK_OK =>
            {
                Reply::Status(status)
            }
            _ => return None,
        };
        self.accept(reply)
    }

    fn accept(&mut self, reply: Reply) -> Option<(u64, Next)> {
        match &mut self.phase {
            Phase::Sending { early_ack } => {
                early_ack.get_or_insert(reply);
                None
            }
            Phase::Waiting { timer_id, .. } => Some((*timer_id, self.advance(reply))),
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
        } else if let Step::Icon { index, part } = self.step {
            let reason = if send_failed {
                "发送失败"
            } else {
                "手环未确认"
            };
            self.icon_error = Some(format!(
                "第 {} 项图标第 {part} 包{reason}，已停止补发",
                index + 1
            ));
            self.finish(Ok(()))
        } else {
            self.finish(Err(Failure::Unconfirmed {
                step: self.step,
                send_failed,
            }))
        })
    }

    #[cfg(test)]
    fn step(&self) -> Step {
        self.step
    }

    pub fn progress(&self) -> String {
        match self.step {
            Step::List(wire::LIST_HEAD) => "正在读取手环数据…".to_string(),
            Step::List(index) => format!("正在读取服务 {}/{}…", index + 1, self.count),
            Step::Icon { index, .. } => format!("正在检查手环图标 {}/{}…", index + 1, self.count),
            Step::Ready => "正在等待手环模块就绪…".to_string(),
            Step::Entry(index) => format!("正在传输密钥 {}/{}…", index + 1, self.count),
            Step::Commit => "正在等待手环保存密钥…".to_string(),
            Step::Delete => "正在等待手环确认删除…".to_string(),
            Step::Reorder => "正在保存手环上的排序…".to_string(),
        }
    }

    fn advance(&mut self, reply: Reply) -> Next {
        let status = match reply {
            Reply::Count { count, snapshot } => {
                self.count = count;
                self.snapshot = snapshot;
                return self.advance_list();
            }
            Reply::Issuer(issuer) => {
                self.labels.push(issuer);
                return self.advance_list();
            }
            Reply::Status(status) => status,
            Reply::Icon(status) => return self.advance_icon(status),
        };
        if status == ACK_DUPLICATE && matches!(self.step, Step::Entry(_)) {
            self.duplicates += 1;
        } else if status != ACK_OK {
            return self.finish(Err(Failure::Device {
                step: self.step,
                status,
            }));
        }
        let next_index = match self.step {
            Step::Ready => 0,
            Step::Entry(index) => index + 1,
            Step::Commit | Step::Delete | Step::Reorder => return self.finish(Ok(())),
            Step::List(_) | Step::Icon { .. } => unreachable!(),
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

    fn advance_list(&mut self) -> Next {
        let index = self.labels.len() as u8;
        if index == self.count {
            return self.probe_icon(0);
        }
        self.step = Step::List(index);
        self.frame = Some(wire::list(self.tx, index));
        self.attempts = 0;
        self.phase = Phase::Ready;
        Next::Send
    }

    pub fn icon_notice(&self) -> (String, bool) {
        if self.count == 0 {
            return (String::new(), false);
        }
        let mut summary = format!(
            "图标：手环已保存 {}，已有 {}，未匹配 {}。",
            self.uploaded, self.cached, self.unmatched
        );
        if let Some(error) = &self.icon_error {
            summary.push_str(error);
        }
        (summary, self.icon_error.is_some())
    }

    fn probe_icon(&mut self, first: u8) -> Next {
        self.icon_pixels.clear();
        for index in first..self.count {
            let issuer = &self.labels[usize::from(index)];
            if self.labels[..usize::from(index)].contains(issuer) {
                continue;
            }
            if crate::icons::resolve(&self.custom_icons, issuer).is_none()
                && let Some(png) =
                    crate::icons::load_cached(crate::icons::CACHE.as_ref(), &self.addr, issuer)
            {
                self.custom_icons.insert(issuer.clone(), png);
            }
            return self.send_icon(index, 0, icons::request(self.tx, index, 0, &[]));
        }
        self.finish(Ok(()))
    }

    fn advance_icon(&mut self, status: u8) -> Next {
        let Step::Icon { index, part } = self.step else {
            unreachable!()
        };
        let issuer = &self.labels[usize::from(index)];
        if part == 0 && crate::icons::resolve(&self.custom_icons, issuer).is_none() {
            match status {
                icons::PRESENT => {
                    self.band_only_icons.insert(issuer.clone());
                    self.cached += 1;
                }
                icons::MISSING => self.unmatched += 1,
                _ => self.icon_error = Some(format!("第 {} 项图标查询失败", index + 1)),
            }
            return self.probe_icon(index + 1);
        }
        if status != icons::MISSING || part == icons::LAST {
            match (status, part) {
                (icons::PRESENT, 0) => self.cached += 1,
                (icons::PRESENT, _) => self.uploaded += 1,
                _ => {
                    self.icon_error = Some(format!("第 {} 项图标第 {part} 包被手环拒绝", index + 1))
                }
            }
            return self.probe_icon(index + 1);
        }
        if part == 0 {
            let icon = crate::icons::resolve(&self.custom_icons, &self.labels[usize::from(index)])
                .and_then(crate::icons::pixels);
            let Some(pixels) = icon else {
                self.icon_error = Some(format!("第 {} 项图标解码失败，未发送", index + 1));
                return self.probe_icon(index + 1);
            };
            self.icon_pixels = pixels;
        }
        let next = part + 1;
        let frame = icons::request(self.tx, index, next, &self.icon_pixels[icons::range(next)]);
        self.send_icon(index, next, frame)
    }

    fn send_icon(&mut self, index: u8, part: u8, frame: wire::Frame) -> Next {
        self.step = Step::Icon { index, part };
        self.frame = Some(frame);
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
    fn existing_band_icon_without_local_copy_is_remembered() {
        let mut pending = Pending::read("band".into(), 43);
        pending.labels = vec!["CustomExample".into(), "CustomExample".into()];
        pending.count = 2;
        assert_eq!(pending.probe_icon(0), Next::Send);
        assert_eq!(pending.advance_icon(icons::PRESENT), Next::Finish(Ok(())));
        assert!(pending.band_only_icons.contains("CustomExample"));
        assert_eq!(pending.cached, 1);
        assert_eq!(pending.unmatched, 0);
    }

    #[test]
    fn reading_uploads_only_missing_icons_and_keeps_the_read_on_timeout() {
        let mut input = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut input, 2, 1);
            encoder.set_color(png::ColorType::Rgb);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[255, 0, 0, 0, 0, 255]).unwrap();
            writer.finish().unwrap();
        }
        let custom_issuer = "BandAuth Test Service";
        assert!(crate::icons::icon(custom_issuer).is_none());
        let custom = crate::icons::import_png(&input).unwrap();
        let custom_pixels = crate::icons::pixels(&custom).unwrap();
        let start = 13 * icons::SIDE * 4;
        assert_eq!(&custom_pixels[..start], vec![0; start]);
        assert_eq!(&custom_pixels[start..start + 4], &[0, 0, 255, 255]);
        assert_eq!(
            &custom_pixels[start + 26 * 4..start + 27 * 4],
            &[255, 0, 0, 255]
        );
        assert!(crate::icons::import_png(b"invalid image").is_err());
        let custom_icons = [(custom_issuer.to_owned(), custom)].into_iter().collect();
        for issuer in ["Binance.com", custom_issuer] {
            assert_icon_sync(issuer, &custom_icons);
        }

        let mut pending = Pending::read("band".to_owned(), 42);
        pending.labels.push("Binance.com".to_owned());
        pending.count = 1;
        pending.probe_icon(0);
        for expected in [Next::Send, Next::Finish(Ok(()))] {
            pending.start_send(clock_time).unwrap().unwrap();
            pending.sent(false, || 7);
            assert_eq!(pending.timed_out(7), Some(expected));
        }
        assert_eq!(pending.labels, ["Binance.com"]);
    }

    fn assert_icon_sync(name: &str, custom_icons: &crate::icons::CustomIcons) {
        let issuer = heapless::String::try_from(name).unwrap();
        for cached in [false, true] {
            let mut pending = Pending::read("band".to_owned(), 41).with_icons(custom_icons.clone());
            let snapshot = 41;
            let accept = |pending: &mut Pending, reply: wire::Frame| {
                let sent = pending.start_send(clock_time).unwrap().unwrap();
                assert_eq!(pending.sent(false, || 7), Next::Wait);
                (sent, pending.receive("band", &reply).unwrap().1)
            };
            assert_eq!(
                accept(&mut pending, wire::list_head(41, 1, snapshot)).1,
                Next::Send
            );
            assert_eq!(
                accept(&mut pending, wire::list_item(41, 0, snapshot, &issuer)).1,
                Next::Send
            );
            let (probe, next) = accept(&mut pending, icons::reply(41, 0, 0, u8::from(cached)));
            assert_eq!(icons::read_request(&probe), Some((41, 0, 0, [].as_slice())));
            if cached {
                assert_eq!(next, Next::Finish(Ok(())));
                continue;
            }
            assert_eq!(next, Next::Send);
            let mut received = Vec::new();
            for part in 1..=icons::LAST {
                let final_part = part == icons::LAST;
                let (sent, next) = accept(
                    &mut pending,
                    icons::reply(41, 0, part, u8::from(final_part)),
                );
                let (_, _, actual_part, pixels) = icons::read_request(&sent).unwrap();
                assert_eq!(actual_part, part);
                received.extend_from_slice(pixels);
                assert_eq!(
                    next,
                    if final_part {
                        Next::Finish(Ok(()))
                    } else {
                        Next::Send
                    }
                );
            }
            assert_eq!(
                received,
                crate::icons::pixels(crate::icons::resolve(custom_icons, name).unwrap()).unwrap()
            );
        }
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
        let entry = crate::formats::auto_import(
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

    fn transfer(
        pending: &mut Pending,
        receiver: &mut SyncReceiver,
        monotonic: &mut u64,
        mut persist: impl FnMut(&Vault) -> bool,
    ) -> Result<(), Failure> {
        loop {
            *monotonic += 1;
            let frame = pending.start_send(clock_time).unwrap().unwrap();
            let response = if let Some((tx, index, part, _)) = icons::read_request(&frame) {
                assert_eq!(part, 0);
                icons::reply(tx, index, part, icons::MISSING)
            } else {
                receiver.receive(&frame, *monotonic, &mut persist).unwrap()
            };
            assert_eq!(pending.receive("band", &response), None);
            match pending.sent(false, || panic!("unexpected timer")) {
                Next::Send => {}
                Next::Finish(result) => return result,
                Next::Wait => panic!("the response must be handled"),
            }
        }
    }

    #[test]
    fn read_append_reorder_and_batch_delete_against_the_band_receiver() {
        let encoded = data_encoding::BASE32_NOPAD.encode(b"fixture entry seed");
        let other = data_encoding::BASE32_NOPAD.encode(b"other entry seed");
        let third = data_encoding::BASE32_NOPAD.encode(b"third entry seed");
        let text = format!(
            "otpauth://totp/Before%3Ademo?secret={encoded}\notpauth://totp/Two%3Ademo?secret={other}\notpauth://totp/Three%3Ademo?secret={third}"
        );
        let entries = crate::formats::auto_import(text.as_bytes())
            .unwrap()
            .entries;
        let mut receiver = SyncReceiver::new();
        assert!(receiver.load(|vault| vault.push(entries[0].clone()).is_ok()));
        let mut now = 0;

        let mut first = Pending::read("band".to_owned(), 90);
        assert_eq!(
            transfer(&mut first, &mut receiver, &mut now, no_write),
            Ok(())
        );
        assert_eq!(first.labels, ["Before"]);

        let mut incoming = entries.clone();
        let mut renamed = entries[1].clone();
        renamed.issuer = "Other label".try_into().unwrap();
        incoming.insert(2, renamed);
        let mut append = Pending::append("band".to_owned(), 91, first.snapshot, &incoming).unwrap();
        assert_eq!(
            transfer(&mut append, &mut receiver, &mut now, |vault| vault
                .as_slice()
                == entries),
            Ok(())
        );
        assert_eq!(append.duplicates, 2);
        let mut second = Pending::read("band".to_owned(), 92);
        assert_eq!(
            transfer(&mut second, &mut receiver, &mut now, no_write),
            Ok(())
        );
        assert_eq!(second.labels, ["Before", "Two", "Three"]);

        let mut reorder = Pending::reorder("band".to_owned(), 93, second.snapshot, &[2, 0, 1]);
        assert_eq!(
            transfer(&mut reorder, &mut receiver, &mut now, |vault| {
                vault[0] == entries[2] && vault[1] == entries[0] && vault[2] == entries[1]
            }),
            Ok(())
        );
        let mut reordered = Pending::read("band".to_owned(), 94);
        assert_eq!(
            transfer(&mut reordered, &mut receiver, &mut now, no_write),
            Ok(())
        );
        assert_eq!(reordered.labels, ["Three", "Before", "Two"]);

        let mut delete = Pending::delete("band".to_owned(), 95, reordered.snapshot, 0b101);
        assert_eq!(
            transfer(&mut delete, &mut receiver, &mut now, |vault| vault
                .as_slice()
                == &entries[..1]),
            Ok(())
        );
        let mut last = Pending::read("band".to_owned(), 96);
        assert_eq!(
            transfer(&mut last, &mut receiver, &mut now, no_write),
            Ok(())
        );
        assert_eq!(last.labels, ["Before"]);
    }
}
