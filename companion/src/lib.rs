use std::{
    sync::{
        LazyLock, Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use bandtotp_core::{MAX_ENTRIES, MAX_UNIX_MS, MIN_UNIX_MS};
use serde_json::Value;

mod about;
mod formats;
mod icons;
mod screen;
mod sync;

wit_bindgen::generate!({
    path: "wit",
    world: "psys-world-v4-canopusconnect",
    generate_all,
});

use astrobox::psys_host_v4::{canopusconnect as host_connect, device, dialog, timer, ui};
use exports::astrobox::psys_plugin_v4::{canopusconnect, event, lifecycle};
use sync::{Failure, Next, Operation, Pending, Step};

const MODULE_NAME: &str = "bandauth";
const SYNC_TIMEOUT_MS: u64 = 5_000;

static NEXT_TX: LazyLock<AtomicU32> = LazyLock::new(|| {
    use std::hash::{BuildHasher, RandomState};

    AtomicU32::new(RandomState::new().hash_one(MODULE_NAME) as u32)
});
static STATE: LazyLock<Mutex<AppState>> = LazyLock::new(|| Mutex::new(AppState::default()));

#[derive(Clone)]
struct Target {
    addr: String,
    name: String,
}

#[derive(Clone)]
struct Snapshot {
    id: u64,
    labels: Vec<String>,
    band_only_icons: std::collections::BTreeSet<String>,
}

#[derive(Default)]
struct AppState {
    target: Option<Target>,
    choices: Vec<Target>,
    selected_device: String,
    snapshot: Option<Snapshot>,
    selecting: bool,
    selection: u32,
    order: Option<Vec<u8>>,
    draft: String,
    draft_epoch: u32,
    draft_too_large: bool,
    message: String,
    read_notice: String,
    clear_draft_on_success: bool,
    icon_device: String,
    custom_icons: icons::CustomIcons,
    error: bool,
    busy: bool,
    pending: Option<Pending>,
    render_id: String,
}

impl AppState {
    fn read_band(&mut self, addr: String, tx: u32) -> Pending {
        if self.icon_device != addr {
            self.custom_icons.clear();
            self.icon_device.clone_from(&addr);
        }
        Pending::read(addr, tx).with_icons(self.custom_icons.clone())
    }

    fn clear_list(&mut self) {
        self.snapshot = None;
        self.selecting = false;
        self.selection = 0;
        self.order = None;
    }

    fn set_status(&mut self, message: impl Into<String>, error: bool) {
        self.message = message.into();
        self.error = error;
    }
}

struct Plugin;

#[test]
fn custom_icons_stay_on_the_selected_band() {
    let mut state = AppState::default();
    state.read_band("first".into(), 1);
    state.custom_icons.insert("Example".into(), vec![1].into());
    assert_eq!(state.read_band("first".into(), 2).custom_icons.len(), 1);
    assert!(state.read_band("second".into(), 3).custom_icons.is_empty());
    assert!(state.custom_icons.is_empty());
}

impl lifecycle::Guest for Plugin {
    async fn on_load() {}
}

impl event::Guest for Plugin {
    async fn on_event(event_type: event::EventType, payload: String) -> String {
        if event_type == event::EventType::Timer {
            handle_timer_event(&payload).await;
        }
        String::new()
    }

    async fn on_ui_event(id: String, event: ui::Event, payload: String) -> String {
        if matches!(event, ui::Event::Input | ui::Event::Change) {
            if let Some(value) = input_value(&payload) {
                let mut state = lock_state();
                if !state.busy {
                    match id.as_str() {
                        "import-text" => {
                            state.draft_too_large = value.len() > formats::MAX_IMPORT_BYTES;
                            state.draft = if state.draft_too_large {
                                String::new()
                            } else {
                                value
                            };
                        }
                        "select-device" if state.choices.iter().any(|item| item.addr == value) => {
                            state.selected_device = value;
                        }
                        _ => {}
                    }
                }
            }
        } else if event == ui::Event::Click {
            handle_click(&id).await;
        }
        String::new()
    }

    async fn on_ui_render(element_id: String) {
        lock_state().render_id = element_id.clone();
        render(&element_id);
    }

    async fn on_card_render(card_id: String) {
        render(&card_id);
    }
}

impl canopusconnect::Guest for Plugin {
    async fn on_message(addr: String, module: String, payload: canopusconnect::Payload) {
        if module != MODULE_NAME {
            return;
        }
        let canopusconnect::Payload::Binary(bytes) = payload else {
            return;
        };
        let action = lock_state().pending.as_mut().and_then(|pending| {
            pending
                .receive(&addr, &bytes)
                .map(|(timer, next)| (pending.tx, timer, next))
        });
        if let Some((tx, timer_id, next)) = action {
            timer::clear_timer(timer_id);
            drive_sync(tx, next).await;
        }
    }
}

async fn handle_click(id: &str) {
    if id == about::OPEN_EVENT {
        about::show().await;
        return;
    }
    let action = {
        let mut state = lock_state();
        if state.busy {
            return;
        }
        let (action, message) = match id {
            "read" | "read-selected" => (true, "正在检查手环连接…"),
            "import-submit" | "import-file"
                if state.snapshot.is_some() && !state.selecting && state.order.is_none() =>
            {
                (true, "")
            }
            "delete-selected" if state.selecting && state.selection != 0 => (true, ""),
            "reorder-start" if !state.selecting && state.order.is_none() => {
                let Some(list) = &state.snapshot else {
                    return;
                };
                if list.labels.len() < 2 {
                    return;
                }
                state.order = Some((0..list.labels.len() as u8).collect());
                (false, "")
            }
            "reorder-cancel" if state.order.is_some() => {
                state.order = None;
                (false, "")
            }
            "reorder-save" if state.order.as_deref().is_some_and(order_changed) => {
                (true, "正在保存手环排序…")
            }
            _ if state.order.is_some() => {
                let Some((snapshot, index, up)) = move_request(id) else {
                    return;
                };
                if !state.snapshot.as_ref().is_some_and(|list| list.id == snapshot) {
                    return;
                }
                let order = state.order.as_mut().unwrap();
                let Some(position) = order.iter().position(|&item| item == index) else {
                    return;
                };
                let adjacent = if up {
                    position.checked_sub(1)
                } else {
                    Some(position + 1)
                };
                let Some(adjacent) = adjacent.filter(|&item| item < order.len()) else {
                    return;
                };
                order.swap(position, adjacent);
                (false, "")
            }
            "select-mode"
                if state
                    .snapshot
                    .as_ref()
                    .is_some_and(|list| !list.labels.is_empty()) =>
            {
                state.selecting = !state.selecting;
                state.selection = 0;
                (false, "")
            }
            "select-all" if state.selecting => {
                if let Some(list) = &state.snapshot {
                    let mask = all_entries(list.labels.len());
                    state.selection = if state.selection == mask { 0 } else { mask };
                }
                (false, "")
            }
            "cancel-device" => {
                state.choices.clear();
                state.selected_device.clear();
                state.set_status("", false);
                (false, "")
            }
            _ if state.selecting => {
                if let Some((snapshot, index)) = card_selection(id)
                    && state
                        .snapshot
                        .as_ref()
                        .is_some_and(|list| snapshot == list.id && index < list.labels.len())
                {
                    state.selection ^= 1 << index;
                }
                (false, "")
            }
            _ => return,
        };
        if action {
            state.busy = true;
            state.set_status(message, false);
        }
        action
    };
    if !action {
        rerender();
        return;
    }
    rerender();
    let result = match id {
        "read" | "read-selected" => read_device(id == "read-selected").await,
        "import-submit" | "import-file" => append_entries(id == "import-file").await,
        "delete-selected" => delete_entries().await,
        "reorder-save" => reorder_entries().await,
        _ => unreachable!(),
    };
    match result {
        Ok(Some(operation)) => start_sync(operation).await,
        Ok(None) => {
            lock_state().busy = false;
            rerender();
        }
        Err(error) => fail_local(error),
    }
}

fn input_value(payload: &str) -> Option<String> {
    let json: Value = serde_json::from_str(payload).ok()?;
    json.get("value")
        .or_else(|| json.get("target")?.get("value"))
        .and_then(Value::as_str)
        .or_else(|| json.as_str())
        .map(str::to_owned)
}

fn card_selection(id: &str) -> Option<(u64, usize)> {
    let (snapshot, index) = id.strip_prefix("entry-")?.split_once('-')?;
    Some((snapshot.parse().ok()?, index.parse().ok()?))
}

fn move_request(id: &str) -> Option<(u64, u8, bool)> {
    let (direction, rest) = id.strip_prefix("reorder-")?.split_once('-')?;
    let up = match direction {
        "up" => true,
        "down" => false,
        _ => return None,
    };
    let (snapshot, index) = rest.split_once('-')?;
    Some((snapshot.parse().ok()?, index.parse().ok()?, up))
}

fn order_changed(order: &[u8]) -> bool {
    order.iter().copied().ne(0..order.len() as u8)
}

fn all_entries(count: usize) -> u32 {
    u32::MAX
        .checked_shr((MAX_ENTRIES - count) as u32)
        .unwrap_or(0)
}

fn next_tx() -> u32 {
    NEXT_TX.fetch_add(1, Ordering::Relaxed)
}

async fn read_device(chosen: bool) -> Result<Option<Pending>, String> {
    let devices: Vec<_> = device::get_connected_device_list()
        .await
        .into_iter()
        .filter(|item| !item.addr.is_empty())
        .map(|item| Target {
            addr: item.addr,
            name: item.name,
        })
        .collect();
    let mut state = lock_state();
    state.clear_list();
    state.target = None;
    let target = match devices.as_slice() {
        [] => {
            state.choices.clear();
            return Err("没有已连接的手环。请在 AstroBox 连接后重试。".to_owned());
        }
        _ if chosen => {
            let target = devices
                .iter()
                .find(|item| item.addr == state.selected_device)
                .cloned();
            if target.is_none() {
                state.selected_device = devices[0].addr.clone();
                state.choices = devices;
                return Err("所选设备已断开，请重新选择。".to_owned());
            }
            target.unwrap()
        }
        [only] => only.clone(),
        [first, ..] => {
            if !devices
                .iter()
                .any(|item| item.addr == state.selected_device)
            {
                state.selected_device = first.addr.clone();
            }
            state.choices = devices;
            state.set_status("", false);
            return Ok(None);
        }
    };
    state.selected_device.clone_from(&target.addr);
    state.choices.clear();
    let addr = target.addr.clone();
    state.target = Some(target);
    Ok(Some(state.read_band(addr, next_tx())))
}

fn current_band() -> Result<(Target, Snapshot), String> {
    let state = lock_state();
    state
        .target
        .clone()
        .zip(state.snapshot.clone())
        .ok_or_else(|| "请先读取手环数据。".to_owned())
}

async fn require_connection(addr: &str) -> Result<(), String> {
    if device::get_connected_device_list()
        .await
        .iter()
        .any(|item| item.addr == addr)
    {
        Ok(())
    } else {
        let mut state = lock_state();
        state.clear_list();
        state.target = None;
        Err("手环已断开。重新连接后请读取手环数据。".to_owned())
    }
}

async fn append_entries(from_file: bool) -> Result<Option<Pending>, String> {
    let (target, list) = current_band()?;
    let bytes = if from_file {
        match dialog::pick_file(
            dialog::PickConfig {
                read: true,
                copy_to: None,
            },
            dialog::FilterConfig {
                multiple: false,
                extensions: Vec::new(),
                default_directory: String::new(),
                default_file_name: String::new(),
            },
        )
        .await
        {
            Ok(file) if !file.name.is_empty() => file.data,
            Ok(_) => return Ok(None),
            Err(_) => return Err("未导入文件。请检查所选文件后重试。".to_owned()),
        }
    } else {
        let state = lock_state();
        if state.draft_too_large {
            return Err("粘贴内容超过 512 KiB。".to_owned());
        }
        if state.draft.trim().is_empty() {
            return Err("请先粘贴 TOTP 链接或备份文本。".to_owned());
        }
        state.draft.as_bytes().to_vec()
    };
    let imported = formats::auto_import(&bytes)?;
    let custom_icons = if imported.is_otpauth {
        choose_import_icons(&imported.entries, &list).await
    } else {
        icons::CustomIcons::new()
    };
    unix_time_ms()?;
    require_connection(&target.addr).await?;
    let pending = Pending::append(target.addr, next_tx(), list.id, &imported.entries)
        .map_err(|_| "无法编码导入数据。".to_owned())?
        .with_icons(custom_icons);
    lock_state().clear_draft_on_success = !from_file;
    Ok(Some(pending))
}

async fn choose_import_icons(entries: &[bandtotp_core::Entry], list: &Snapshot) -> icons::CustomIcons {
    let existing = lock_state().custom_icons.clone();
    let mut seen = std::collections::BTreeSet::new();
    let mut custom = icons::CustomIcons::new();
    for entry in entries {
        let issuer = entry.issuer.as_str();
        if !seen.insert(issuer) || list.band_only_icons.contains(issuer)
            || icons::resolve(&existing, issuer).is_some()
        {
            continue;
        }
        if let Some(png) = icons::load_cached(icons::CACHE.as_ref(), &lock_state().icon_device, issuer) {
            custom.insert(issuer.to_owned(), png);
            continue;
        }
        let name = if issuer.is_empty() { "未命名服务" } else { issuer };
        let mut content = format!("「{name}」没有匹配的图标。可以选择 PNG 图片，或跳过。");
        loop {
            let result = dialog::show_dialog(
                dialog::DialogType::Alert,
                dialog::DialogStyle::System,
                dialog::DialogInfo {
                    title: "导入自定义图标".to_owned(),
                    content,
                    buttons: vec![
                        dialog::DialogButton {
                            id: "skip-all".to_owned(),
                            primary: false,
                            content: "跳过其余图标".to_owned(),
                        },
                        dialog::DialogButton {
                            id: "skip".to_owned(),
                            primary: false,
                            content: "跳过此图标".to_owned(),
                        },
                        dialog::DialogButton {
                            id: "choose".to_owned(),
                            primary: true,
                            content: "选择 PNG".to_owned(),
                        },
                    ],
                },
            )
            .await;
            match result.clicked_btn_id.as_str() {
                "choose" => {}
                "skip" => break,
                _ => return custom,
            }
            let file = dialog::pick_file(
                dialog::PickConfig { read: true, copy_to: None },
                dialog::FilterConfig {
                    multiple: false,
                    extensions: vec!["png".to_owned()],
                    default_directory: String::new(),
                    default_file_name: String::new(),
                },
            )
            .await;
            let error = match file {
                Ok(file) if file.name.is_empty() => "已取消选择。",
                Ok(file) => match icons::import_png(&file.data) {
                    Ok(png) => {
                        custom.insert(issuer.to_owned(), png);
                        break;
                    }
                    Err(error) => error,
                },
                Err(_) => "未能读取所选图标。",
            };
            content = format!("「{name}」：{error} 可以重新选择，或跳过。");
        }
    }
    custom
}

async fn delete_entries() -> Result<Option<Pending>, String> {
    let (target, list) = current_band()?;
    let mask = lock_state().selection;
    if mask == 0 || mask & !all_entries(list.labels.len()) != 0 {
        return Err("没有可删除的选中项。".to_owned());
    }
    let result = dialog::show_dialog(
        dialog::DialogType::Alert,
        dialog::DialogStyle::System,
        dialog::DialogInfo {
            title: "删除选中的 TOTP？".to_owned(),
            content: format!(
                "将从 {} 删除 {} 项。删除后无法从手环恢复。",
                target.name,
                mask.count_ones()
            ),
            buttons: vec![
                dialog::DialogButton {
                    id: "cancel".to_owned(),
                    primary: false,
                    content: "取消".to_owned(),
                },
                dialog::DialogButton {
                    id: "delete".to_owned(),
                    primary: true,
                    content: "确认删除".to_owned(),
                },
            ],
        },
    )
    .await;
    if result.clicked_btn_id != "delete" {
        return Ok(None);
    }
    require_connection(&target.addr).await?;
    Ok(Some(Pending::delete(target.addr, next_tx(), list.id, mask)))
}

async fn reorder_entries() -> Result<Option<Pending>, String> {
    let (target, list) = current_band()?;
    let order = lock_state().order.clone().ok_or("没有待保存的排序。")?;
    require_connection(&target.addr).await?;
    Ok(Some(Pending::reorder(target.addr, next_tx(), list.id, &order)))
}

fn fail_local(error: String) {
    {
        let mut state = lock_state();
        state.busy = false;
        state.set_status(error, true);
    }
    rerender();
}

async fn start_sync(pending: Pending) {
    let addr = pending.addr.clone();
    let tx = pending.tx;
    lock_state().pending = Some(pending);
    if host_connect::listen(addr, MODULE_NAME.to_owned())
        .await
        .is_err()
    {
        let message = {
            let mut state = lock_state();
            state.pending = None;
            state.clear_draft_on_success = false;
            "无法连接手环模块，请重试。".to_owned()
        };
        fail_local(message);
        return;
    }
    drive_sync(tx, Next::Send).await;
}

async fn drive_sync(mut tx: u32, mut next: Next) {
    loop {
        match next {
            Next::Wait => return,
            Next::Send => {
                let (addr, frame) = {
                    let mut state = lock_state();
                    let Some(pending) = state.pending.as_mut().filter(|item| item.tx == tx) else {
                        return;
                    };
                    let frame = pending.start_send(unix_time_ms);
                    let addr = pending.addr.clone();
                    let progress = pending.progress();
                    state.set_status(progress, false);
                    (addr, frame)
                };
                let frame = match frame {
                    Ok(Some(frame)) => frame,
                    Ok(None) => return,
                    Err(message) => {
                        let _ = finish_sync(tx, Err(message)).await;
                        return;
                    }
                };
                rerender();
                let failed = host_connect::send(
                    addr,
                    MODULE_NAME.to_owned(),
                    host_connect::Payload::Binary(frame.to_vec()),
                )
                .await
                .is_err();
                let mut state = lock_state();
                let Some(pending) = state.pending.as_mut().filter(|item| item.tx == tx) else {
                    return;
                };
                next = pending.sent(failed, || {
                    timer::set_timeout(SYNC_TIMEOUT_MS, sync::TIMEOUT_PAYLOAD)
                });
            }
            Next::Finish(result) => {
                if let Some(read_tx) = finish_sync(tx, result.map_err(sync_error)).await {
                    tx = read_tx;
                    next = Next::Send;
                } else {
                    return;
                }
            }
        }
    }
}

async fn finish_sync(tx: u32, result: Result<(), String>) -> Option<u32> {
    let addr = {
        let mut state = lock_state();
        if state.pending.as_ref().is_none_or(|item| item.tx != tx) {
            return None;
        }
        let pending = state.pending.take().unwrap();
        let notice = std::mem::take(&mut state.read_notice);
        let clear_draft = std::mem::take(&mut state.clear_draft_on_success);
        match (pending.operation, result) {
            (Operation::Read, Ok(())) => {
                let (icons, warning) = pending.icon_notice();
                state.custom_icons = pending.custom_icons;
                state.custom_icons.retain(|issuer, _| pending.labels.contains(issuer));
                let mut message = notice + &icons;
                if !pending.band_only_icons.is_empty() {
                    message.push_str("部分图标仅保存在手环上，插件无法预览。");
                }
                state.set_status(message, warning);
                state.snapshot = Some(Snapshot {
                    id: pending.snapshot,
                    labels: pending.labels,
                    band_only_icons: pending.band_only_icons,
                });
            }
            (Operation::Read, Err(error)) => {
                state.clear_list();
                state.set_status(
                    if notice.is_empty() {
                        error
                    } else {
                        format!("{notice} {error}")
                    },
                    true,
                );
            }
            (operation, Ok(())) => {
                state.clear_list();
                state.read_notice = match operation {
                    Operation::Append(count) => {
                        let mut cache_failed = false;
                        for (issuer, png) in pending.custom_icons {
                            if icons::save_cached(icons::CACHE.as_ref(), &pending.addr, &issuer, &png).is_err() {
                                cache_failed = true;
                            }
                            state.custom_icons.insert(issuer, png);
                        }
                        if clear_draft {
                            state.draft.clear();
                            state.draft_epoch = state.draft_epoch.wrapping_add(1);
                        }
                        let skipped = pending.duplicates;
                        let added = count - skipped;
                        let mut message = if skipped == 0 {
                            format!("已添加 {added} 项。")
                        } else {
                            format!("已添加 {added} 项，已跳过 {skipped} 项重复验证码。")
                        };
                        if cache_failed {
                            message.push_str("自定义图标未能写入本地缓存。");
                        }
                        message
                    }
                    Operation::Delete(count) => format!("已删除 {count} 项。"),
                    Operation::Reorder => "已保存手环上的排序。".to_owned(),
                    Operation::Read => unreachable!(),
                };
                let read_tx = next_tx();
                state.pending = Some(state.read_band(pending.addr, read_tx));
                return Some(read_tx);
            }
            (_, Err(error)) => {
                state.clear_list();
                state.set_status(error, true);
            }
        }
        pending.addr
    };
    let _ = host_connect::unlisten(addr, MODULE_NAME.to_owned()).await;
    lock_state().busy = false;
    rerender();
    None
}

async fn handle_timer_event(payload: &str) {
    let Ok(value) = serde_json::from_str::<Value>(payload) else {
        return;
    };
    if value.get("kind").and_then(Value::as_str) != Some("timeout")
        || value.get("payload").and_then(Value::as_str) != Some(sync::TIMEOUT_PAYLOAD)
    {
        return;
    }
    let Some(timer_id) = value.get("timerId").and_then(Value::as_u64) else {
        return;
    };
    let action = lock_state()
        .pending
        .as_mut()
        .and_then(|pending| pending.timed_out(timer_id).map(|next| (pending.tx, next)));
    if let Some((tx, next)) = action {
        drive_sync(tx, next).await;
    }
}

fn sync_error(error: Failure) -> String {
    use bandtotp_core::sync::{ACK_FULL, ACK_NO_TRANSACTION, ACK_STALE, ACK_STORAGE_FAILED};

    match error {
        Failure::Unconfirmed {
            step: Step::Reorder, ..
        } => "手环未确认排序。请重新读取列表；如果仍不生效，请更新手环模块。",
        Failure::Device {
            status: ACK_STALE | ACK_NO_TRANSACTION,
            ..
        } => "手环列表或连接状态已变化，请重新读取后再操作。",
        Failure::Device {
            status: ACK_FULL, ..
        } => "手环容量不足，请重新读取列表。",
        Failure::Device {
            status: ACK_STORAGE_FAILED,
            step: Step::List(_),
        } => "手环无法读取密钥存储。请检查手环后重试。",
        Failure::Device {
            status: ACK_STORAGE_FAILED,
            ..
        } => "手环保存失败，原有条目未改变。请重新读取列表。",
        Failure::Device { .. } => "手环拒绝了请求，请重新读取列表后再试。",
        Failure::Unconfirmed {
            step: Step::List(_),
            ..
        } => "未能读取手环列表。请检查连接，并确认已安装模块 ID 为 bandauth 的手环包。",
        Failure::Unconfirmed {
            step: Step::Commit | Step::Delete,
            ..
        } => "手环未确认是否保存成功。请先重新读取列表，再决定是否重试。",
        Failure::Unconfirmed { .. } => "导入没有提交。请检查连接并重新读取手环数据。",
    }
    .to_owned()
}

fn unix_time_ms() -> Result<u64, String> {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "系统时间无效。".to_owned())?
        .as_millis() as u64;
    (MIN_UNIX_MS..MAX_UNIX_MS)
        .contains(&millis)
        .then_some(millis)
        .ok_or_else(|| "系统 UTC 时间须在 2000 至 2200 年之间。".to_owned())
}

fn lock_state() -> MutexGuard<'static, AppState> {
    STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn rerender() {
    let id = lock_state().render_id.clone();
    if !id.is_empty() {
        render(&id);
    }
}

fn render(id: &str) {
    let view = screen::View::from(&*lock_state());
    ui::render(id, screen::render(view));
}

export!(Plugin);
