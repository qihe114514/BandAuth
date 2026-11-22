use std::{
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use bandtotp_core::{Entry, MAX_ENTRIES, MAX_UNIX_MS, MIN_UNIX_MS, wire};
use base64::Engine;
use serde_json::Value;

mod formats;
mod sync;
mod vault;

wit_bindgen::generate!({
    path: "wit",
    world: "psys-world-v4-canopusconnect",
    generate_all,
});

use astrobox::psys_host_v4::{
    canopusconnect as host_canopusconnect, clipboard, device, dialog, timer, ui,
};
use exports::astrobox::psys_plugin_v4::{canopusconnect, event, lifecycle};

const MODULE_NAME: &str = "bandtotp";
const SYNC_TIMEOUT_MS: u64 = 20_000;
const REFRESH_INTERVAL_MS: u64 = 1_000;
const REFRESH_PAYLOAD: &str = "bandtotp-refresh";
const MAX_TEXT_INPUT_BYTES: usize = 256;

static NEXT_TX: AtomicU32 = AtomicU32::new(1);
static STATE: Mutex<AppState> = Mutex::new(AppState::new());

#[derive(Clone, Default)]
struct Form {
    issuer: String,
    account: String,
    secret: String,
    algorithm: String,
    digits: String,
    period: String,
}

struct PendingSync {
    protocol: sync::Pending,
}

struct AppState {
    form: Form,
    editing: bool,
    selected_device: String,
    selected_format: String,
    message: String,
    pending: Option<PendingSync>,
    refresh_timer: Option<u64>,
    render_id: String,
}

impl AppState {
    const fn new() -> Self {
        Self {
            form: Form {
                issuer: String::new(),
                account: String::new(),
                secret: String::new(),
                algorithm: String::new(),
                digits: String::new(),
                period: String::new(),
            },
            editing: false,
            selected_device: String::new(),
            selected_format: String::new(),
            message: String::new(),
            pending: None,
            refresh_timer: None,
            render_id: String::new(),
        }
    }
}

struct Plugin;

impl lifecycle::Guest for Plugin {
    async fn on_load() {
        if let Err(error) = vault::load() {
            set_message(format!("本地密钥文件无法读取：{error}"));
        }
        let timer_id = timer::set_interval(REFRESH_INTERVAL_MS, REFRESH_PAYLOAD);
        lock_state().refresh_timer = Some(timer_id);
    }
}

impl event::Guest for Plugin {
    async fn on_event(event_type: event::EventType, event_payload: String) -> String {
        if event_type == event::EventType::Timer {
            handle_timer_event(&event_payload).await;
        }
        String::new()
    }

    async fn on_ui_event(event_id: String, ui_event: ui::Event, event_payload: String) -> String {
        let edits_entry = handle_input_event(&event_id, ui_event, &event_payload);
        if edits_entry {
            return String::new();
        }
        let result = match event_id.as_str() {
            "entry-save" => add_entry(),
            "entry-form-cancel" => cancel_entry_form(),
            "import" => import_file().await,
            "export" => export_file().await,
            "sync" => sync_selected_device().await,
            id if id.starts_with("entry-delete-") => delete_entry(id).await,
            id if id.starts_with("entry-copy-") => copy_entry_code(id).await,
            _ => Ok(()),
        };
        if let Err(error) = result {
            set_message(error);
        }
        rerender().await;
        String::new()
    }

    async fn on_ui_render(element_id: String) {
        {
            let mut state = lock_state();
            state.render_id = element_id.clone();
        }
        render(&element_id).await;
    }

    async fn on_card_render(card_id: String) {
        render(&card_id).await;
    }
}

impl canopusconnect::Guest for Plugin {
    async fn on_message(device_addr: String, module: String, payload: canopusconnect::Payload) {
        if module != MODULE_NAME {
            return;
        }
        let canopusconnect::Payload::Binary(bytes) = payload else {
            return;
        };
        let Ok(wire::Message::Ack { tx, status }) = wire::decode(&bytes) else {
            return;
        };
        let completed = {
            let mut state = lock_state();
            let action = state
                .pending
                .as_mut()
                .map_or(sync::Ack::Ignored, |pending| {
                    pending.protocol.acknowledge(&device_addr, tx, status)
                });
            let sync::Ack::Complete { timer_id } = action else {
                return;
            };
            let pending = state.pending.take().expect("matched pending sync");
            state.message = ack_message(tx, status);
            (timer_id, pending.protocol.addr)
        };
        timer::clear_timer(completed.0);
        let _ = host_canopusconnect::unlisten(completed.1, MODULE_NAME.to_string()).await;
        rerender().await;
    }
}

fn lock_state() -> std::sync::MutexGuard<'static, AppState> {
    STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn set_message(message: String) {
    lock_state().message = message;
}

fn parse_value(payload: &str) -> Option<String> {
    let json: Value = serde_json::from_str(payload).ok()?;
    json.get("value")
        .or_else(|| json.get("target")?.get("value"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| json.as_str().map(str::to_owned))
}

fn handle_input_event(event_id: &str, event: ui::Event, payload: &str) -> bool {
    let is_form_input = matches!(
        event_id,
        "input-issuer"
            | "input-account"
            | "input-secret"
            | "input-algorithm"
            | "input-digits"
            | "input-period"
    );
    if !is_form_input {
        if event_id == "entry-save" {
            return false;
        }
        let Some(value) = parse_value(payload) else {
            return false;
        };
        let mut state = lock_state();
        match event_id {
            "select-device" => state.selected_device = value,
            "select-format" => state.selected_format = value,
            _ => {}
        }
        return false;
    }

    if event != ui::Event::Input && event != ui::Event::Change {
        return true;
    }
    let Some(value) = parse_value(payload) else {
        return true;
    };
    if value.len() > MAX_TEXT_INPUT_BYTES {
        return true;
    }
    let mut state = lock_state();
    state.editing = true;
    match event_id {
        "input-issuer" => state.form.issuer = value,
        "input-account" => state.form.account = value,
        "input-secret" => state.form.secret = value,
        "input-algorithm" => state.form.algorithm = value,
        "input-digits" => state.form.digits = value,
        "input-period" => state.form.period = value,
        _ => {}
    }
    true
}

fn cancel_entry_form() -> Result<(), String> {
    let mut state = lock_state();
    state.form = Form::default();
    state.editing = false;
    state.message = "已取消输入。".to_string();
    Ok(())
}

fn add_entry() -> Result<(), String> {
    let form = {
        let mut state = lock_state();
        state.editing = false;
        std::mem::take(&mut state.form)
    };
    let issuer = form.issuer.trim();
    let account = form.account.trim();
    let secret = form.secret.trim().replace([' ', '-'], "");
    if secret.is_empty() {
        return Err("请填写 Base32 密钥。".to_string());
    }
    if issuer.is_empty() && account.is_empty() {
        return Err("请填写服务名称或账号名称。".to_string());
    }
    let algorithm = match form.algorithm.as_str() {
        "" | "SHA1" => "SHA1",
        "SHA256" => "SHA256",
        "SHA512" => "SHA512",
        _ => return Err("请选择 SHA-1、SHA-256 或 SHA-512 算法。".to_string()),
    };
    let digits = if form.digits.trim().is_empty() {
        6
    } else {
        form.digits
            .trim()
            .parse::<u8>()
            .map_err(|_| "验证码位数必须为 6 或 8。".to_string())?
    };
    if !matches!(digits, 6 | 8) {
        return Err("验证码位数必须为 6 或 8。".to_string());
    }
    let period = if form.period.trim().is_empty() {
        30
    } else {
        form.period
            .trim()
            .parse::<u16>()
            .map_err(|_| "TOTP 周期须为 1 至 300 秒。".to_string())?
    };
    if !(1..=300).contains(&period) {
        return Err("TOTP 周期须为 1 至 300 秒。".to_string());
    }
    let uri = format!(
        "otpauth://totp/{}:{}?secret={}&issuer={}&algorithm={}&digits={}&period={}",
        urlencoding::encode(issuer),
        urlencoding::encode(account),
        secret,
        urlencoding::encode(issuer),
        algorithm,
        digits,
        period,
    );
    let imported = formats::import(formats::Format::OtpauthUri, uri.as_bytes())
        .map_err(|error| format!("密钥格式无效：{error}"))?;
    insert_entries(imported.entries)
}

async fn import_file() -> Result<(), String> {
    let selected = selected_format();
    let picked = dialog::pick_file(
        dialog::PickConfig {
            read: true,
            copy_to: None,
        },
        dialog::FilterConfig {
            multiple: false,
            extensions: vec!["txt".to_string(), "json".to_string(), "bin".to_string()],
            default_directory: String::new(),
            default_file_name: String::new(),
        },
    )
    .await
    .map_err(|error| format!("无法打开导入文件：{error}"))?;
    let imported =
        formats::import(selected, &picked.data).map_err(|error| format!("导入失败：{error}"))?;
    if let Some((batch_index, batch_size)) = imported.migration_batch {
        return Err(format!(
            "Google Authenticator 导出共有 {batch_size} 批，目前文件是第 {} 批；当前只能导入单批次导出，未保存不完整的数据。",
            batch_index + 1,
        ));
    }
    insert_entries(imported.entries)
}

async fn export_file() -> Result<(), String> {
    let selected = selected_format();
    let entries = vault::load()?;
    let output =
        formats::export(selected, &entries).map_err(|error| format!("导出失败：{error}"))?;
    let (extension, bytes) = if selected == formats::Format::GoogleMigration {
        let encoded = output
            .split_once("data=")
            .map(|(_, data)| data)
            .ok_or_else(|| "迁移数据编码无效。".to_string())?;
        (
            "bin",
            base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|_| "迁移数据编码无效。".to_string())?,
        )
    } else {
        let extension = match selected {
            formats::Format::AegisJson | formats::Format::TwoFasJson => "json",
            formats::Format::Auto | formats::Format::OtpauthUri => "txt",
            formats::Format::GoogleMigration => unreachable!(),
        };
        (extension, output.into_bytes())
    };
    let session = dialog::save_file_start(dialog::FilterConfig {
        multiple: false,
        extensions: vec![extension.to_string()],
        default_directory: String::new(),
        default_file_name: format!("bandtotp-export.{extension}"),
    })
    .await
    .map_err(|error| format!("无法创建导出文件：{error}"))?;
    if let Err(error) = dialog::save_file_write_chunk(session.session_id, bytes).await {
        dialog::save_file_abort(session.session_id).await;
        return Err(format!("写入导出文件失败：{error}"));
    }
    dialog::save_file_finish(session.session_id)
        .await
        .map_err(|error| format!("完成导出失败：{error}"))?;
    set_message(format!("已导出 {} 条密钥。导出文件为明文。", entries.len()));
    Ok(())
}

async fn sync_selected_device() -> Result<(), String> {
    let (device_addr, is_pending) = {
        let state = lock_state();
        (state.selected_device.clone(), state.pending.is_some())
    };
    if is_pending {
        return Err("当前仍有一次设备同步等待确认，请等待结果后再试。".to_string());
    }
    if device_addr.is_empty() {
        return Err("请先选择一台已连接的设备。".to_string());
    }
    let devices = device::get_connected_device_list().await;
    let selected = devices
        .iter()
        .find(|item| item.addr == device_addr)
        .ok_or_else(|| "所选设备已经断开连接。".to_string())?;
    let entries = vault::load()?;
    if entries.len() > MAX_ENTRIES {
        return Err("密钥数量超过设备支持的 32 条上限。".to_string());
    }
    let confirmation = dialog::show_dialog(
        dialog::DialogType::Alert,
        dialog::DialogStyle::System,
        dialog::DialogInfo {
            title: "替换设备 TOTP 密钥".to_string(),
            content: format!(
                "将用 AstroBox 本地的 {} 条明文密钥替换 {} 上现有密钥{}。\n密钥与当前 UTC 时间会发送至所选设备；其他设备不会改变。",
                entries.len(),
                selected.name,
                if entries.is_empty() { "并清空设备密钥" } else { "" },
            ),
            buttons: vec![
                dialog::DialogButton { id: "cancel".to_string(), primary: false, content: "取消".to_string() },
                dialog::DialogButton { id: "replace".to_string(), primary: true, content: "替换并同步".to_string() },
            ],
        },
    )
    .await;
    if confirmation.clicked_btn_id != "replace" {
        return Ok(());
    }
    let now_ms = unix_time_ms()?;
    let tx = NEXT_TX.fetch_add(1, Ordering::Relaxed);
    {
        let mut state = lock_state();
        if state.pending.is_some() {
            return Err("另一台设备的同步刚刚开始，请稍后再试。".to_string());
        }
        state.pending = Some(PendingSync {
            protocol: sync::Pending::new(device_addr.clone(), tx),
        });
        state.message = format!("正在向 {} 发送 {} 条密钥……", selected.name, entries.len());
    }
    if let Err(error) =
        host_canopusconnect::listen(device_addr.clone(), MODULE_NAME.to_string()).await
    {
        clear_pending(&device_addr, tx);
        return Err(format!("无法监听设备确认消息：{error}"));
    }

    if let Err(error) = send_replacement_prefix(&device_addr, tx, &entries).await {
        clear_pending(&device_addr, tx);
        let _ = host_canopusconnect::unlisten(device_addr, MODULE_NAME.to_string()).await;
        return Err(format!(
            "同步发送失败：{error}。设备可能已收到部分数据，请检查设备后再重试。"
        ));
    }

    {
        let mut state = lock_state();
        let pending = state.pending.as_mut().expect("reserved sync");
        pending.protocol.send_final();
    }
    if let Err(error) = send_frame(&device_addr, wire::commit(tx, now_ms)).await {
        let early_ack = {
            let mut state = lock_state();
            let pending = state.pending.take().expect("reserved sync");
            let early_ack = pending.protocol.abort_final();
            state.message = if let Some(status) = early_ack {
                ack_message(tx, status)
            } else {
                format!("同步提交发送失败：{error}。设备状态不确定，请检查设备后再重试。")
            };
            early_ack
        };
        let _ = host_canopusconnect::unlisten(device_addr, MODULE_NAME.to_string()).await;
        if early_ack.is_some() {
            return Ok(());
        }
        return Err(format!(
            "同步提交发送失败：{error}。设备状态不确定，请检查设备后再重试。"
        ));
    }

    let early_ack = {
        let mut state = lock_state();
        let pending = state.pending.as_mut().expect("reserved sync");
        let early_ack = pending
            .protocol
            .finalize_send(|| timer::set_timeout(SYNC_TIMEOUT_MS, sync::TIMEOUT_PAYLOAD));
        if early_ack.is_none() {
            state.message = format!("密钥已发送，正在等待 {} 确认……", selected.name);
        }
        early_ack
    };
    if let Some(status) = early_ack {
        let addr = {
            let mut state = lock_state();
            let pending = state.pending.take().expect("early acknowledgement");
            state.message = ack_message(tx, status);
            pending.protocol.addr
        };
        let _ = host_canopusconnect::unlisten(addr, MODULE_NAME.to_string()).await;
    }
    Ok(())
}

async fn send_replacement_prefix(
    device_addr: &str,
    tx: u32,
    entries: &[Entry],
) -> Result<(), String> {
    send_frame(device_addr, wire::begin(tx, entries.len() as u8)).await?;
    for (index, entry) in entries.iter().enumerate() {
        let frame = wire::put(tx, index as u8, entry)
            .map_err(|_| "密钥无法编码为设备消息。".to_string())?;
        send_frame(device_addr, frame).await?;
    }
    Ok(())
}

async fn send_frame(device_addr: &str, frame: wire::Frame) -> Result<(), String> {
    host_canopusconnect::send(
        device_addr.to_string(),
        MODULE_NAME.to_string(),
        host_canopusconnect::Payload::Binary(frame.iter().copied().collect()),
    )
    .await
    .map_err(|error| format!("CanopusConnect 发送失败：{error}"))
}

async fn handle_timer_event(payload: &str) {
    let Ok(value) = serde_json::from_str::<Value>(payload) else {
        return;
    };
    let Some(timer_id) = value.get("timerId").and_then(Value::as_u64) else {
        return;
    };
    let Some(kind) = value.get("kind").and_then(Value::as_str) else {
        return;
    };
    let Some(timer_payload) = value.get("payload").and_then(Value::as_str) else {
        return;
    };

    if kind == "interval" && timer_payload == REFRESH_PAYLOAD {
        if lock_state().refresh_timer == Some(timer_id) {
            rerender().await;
        }
        return;
    }

    let timed_out = {
        let mut state = lock_state();
        let Some(pending) = state.pending.as_ref() else {
            return;
        };
        if !pending.protocol.timed_out(payload) {
            return;
        }
        let pending = state.pending.take().expect("matched sync timeout");
        let tx = pending.protocol.tx;
        state.message =
            format!("设备未在期限内确认事务 {tx}；可检查连接后重试。设备可能已收到部分数据。");
        pending.protocol.addr
    };
    let _ = host_canopusconnect::unlisten(timed_out, MODULE_NAME.to_string()).await;
    rerender().await;
}

fn clear_pending(device_addr: &str, tx: u32) {
    let mut state = lock_state();
    if state
        .pending
        .as_ref()
        .is_some_and(|pending| pending.protocol.addr == device_addr && pending.protocol.tx == tx)
    {
        state.pending = None;
    }
}

fn ack_message(tx: u32, status: u8) -> String {
    match status {
        0 => format!("同步成功，设备已确认事务 {tx}。"),
        1 => format!("设备拒绝事务 {tx}，密钥未能同步。"),
        2 => format!("设备事务 {tx} 校验失败。"),
        _ => format!("设备返回事务 {tx} 错误状态。"),
    }
}

async fn delete_entry(id: &str) -> Result<(), String> {
    let index = id
        .strip_prefix("entry-delete-")
        .and_then(|index| index.parse::<usize>().ok())
        .ok_or_else(|| "无效的密钥索引。".to_string())?;
    let mut entries = vault::load()?;
    if index >= entries.len() {
        return Err("该密钥已不存在。".to_string());
    }
    entries.remove(index);
    vault::save(&entries)?;
    set_message("已从本地密钥库删除该密钥。".to_string());
    Ok(())
}

async fn copy_entry_code(id: &str) -> Result<(), String> {
    let index = id
        .strip_prefix("entry-copy-")
        .and_then(|index| index.parse::<usize>().ok())
        .ok_or_else(|| "无效的密钥索引。".to_string())?;
    let entries = vault::load()?;
    let entry = entries
        .get(index)
        .ok_or_else(|| "该密钥已不存在。".to_string())?;
    let code = entry
        .code(unix_time_ms()? / 1_000)
        .map_err(|_| "无法生成当前一次性验证码。".to_string())?;
    clipboard::write_text(code.as_str().to_string())
        .await
        .map_err(|error| format!("复制验证码失败：{error}"))?;
    set_message("验证码已复制到剪贴板。".to_string());
    Ok(())
}

fn insert_entries(new_entries: Vec<Entry>) -> Result<(), String> {
    let mut entries = vault::load()?;
    if entries.len() + new_entries.len() > MAX_ENTRIES {
        return Err(format!(
            "此操作会超过 32 条密钥上限。当前 {} 条，准备添加 {} 条。",
            entries.len(),
            new_entries.len()
        ));
    }
    for entry in new_entries {
        entry
            .validate()
            .map_err(|_| "导入包含无效密钥。".to_string())?;
        entries.push(entry);
    }
    vault::save(&entries)?;
    set_message(format!("已保存到本地明文密钥库，共 {} 条。", entries.len()));
    Ok(())
}

fn selected_format() -> formats::Format {
    match lock_state().selected_format.as_str() {
        "auto" => formats::Format::Auto,
        "migration" => formats::Format::GoogleMigration,
        "aegis" => formats::Format::AegisJson,
        "2fas" => formats::Format::TwoFasJson,
        "otpauth" => formats::Format::OtpauthUri,
        _ => formats::Format::Auto,
    }
}

fn unix_time_ms() -> Result<u64, String> {
    let unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "系统时间无效。".to_string())?
        .as_millis() as u64;
    if !(MIN_UNIX_MS..MAX_UNIX_MS).contains(&unix_ms) {
        return Err("系统 UTC 时间须在 2000 至 2200 年之间。".to_string());
    }
    Ok(unix_ms)
}

fn render_id() -> String {
    lock_state().render_id.clone()
}

async fn rerender() {
    let id = render_id();
    if !id.is_empty() {
        render(&id).await;
    }
}

async fn render(id: &str) {
    let (form, selected_device, selected_format, message, pending) = {
        let state = lock_state();
        (
            state.form.clone(),
            state.selected_device.clone(),
            state.selected_format.clone(),
            state.message.clone(),
            state.pending.is_some(),
        )
    };
    let entries = vault::load().unwrap_or_default();
    let devices = device::get_connected_device_list().await;
    let viewport = ui::get_render_size().await;
    let compact = viewport.width != 0 && viewport.width < 520;
    let root_style = if compact {
        "box-sizing:border-box;width:100%;padding:14px;font:14px system-ui,sans-serif;color:#192327;background:#f1f5f3;"
    } else {
        "box-sizing:border-box;width:100%;max-width:900px;margin:0 auto;padding:24px;font:14px system-ui,sans-serif;color:#192327;background:#f1f5f3;"
    };
    let mut root = element(ui::ElementType::Div, None).prop("style", root_style);
    root = root.child(element(ui::ElementType::Div, Some("Band TOTP")).prop(
        "style",
        "font-size:26px;font-weight:750;color:#153f3c;line-height:1.1;",
    ));
    root = root.child(
        element(
            ui::ElementType::P,
            Some(&format!("{} / 32 个本地密钥", entries.len())),
        )
        .prop("style", "margin:8px 0 16px;color:#53635f;"),
    );
    root = root.child(
        element(ui::ElementType::Div, Some("密钥以明文保存在 AstroBox 插件目录；没有加密或口令保护。导入、导出和同步均在本机执行。"))
            .prop("style", "padding:10px 12px;border-left:3px solid #b46b24;background:#fff4e5;color:#68420f;line-height:1.45;"),
    );
    if !message.is_empty() {
        root = root.child(
            element(ui::ElementType::P, Some(&message))
                .prop("style", "margin:12px 0;color:#23625d;"),
        );
    }

    let mut list = element(ui::ElementType::Div, None)
        .prop("style", "display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,360px),1fr));gap:10px;margin:18px 0;");
    if entries.is_empty() {
        list = list.child(
            element(
                ui::ElementType::P,
                Some("密钥库为空。添加密钥或导入备份开始使用。"),
            )
            .prop("style", "color:#61706c;"),
        );
    }
    for (index, entry) in entries.iter().enumerate() {
        let code = entry
            .code(unix_time_ms().unwrap_or(0) / 1_000)
            .unwrap_or_default();
        let account = if entry.account.is_empty() {
            ""
        } else {
            entry.account.as_str()
        };
        let mut item = element(ui::ElementType::Div, None).prop(
            "style",
            "min-width:0;box-sizing:border-box;padding:14px;background:#fff;border:1px solid #d6dfdb;border-radius:6px;",
        );
        item = item.child(
            element(ui::ElementType::Div, Some(entry.issuer.as_str())).prop(
                "style",
                "font-weight:700;color:#193e39;overflow-wrap:anywhere;",
            ),
        );
        item = item.child(element(ui::ElementType::Div, Some(account)).prop(
            "style",
            "margin-top:2px;color:#66736f;overflow-wrap:anywhere;",
        ));
        item = item.child(element(ui::ElementType::Div, Some(code.as_str())).prop(
            "style",
            "margin:10px 0;font:700 28px ui-monospace,monospace;color:#183c39;",
        ));
        let mut actions = element(ui::ElementType::Div, None)
            .prop("style", "display:flex;gap:8px;flex-wrap:wrap;");
        actions = actions.child(button("复制验证码", &format!("entry-copy-{index}"), false));
        actions = actions.child(button("删除", &format!("entry-delete-{index}"), false));
        item = item.child(actions);
        list = list.child(item);
    }
    root = root.child(list);

    let mut form_panel = element(ui::ElementType::Div, None).prop("style", "display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,210px),1fr));gap:9px;padding:14px 0;border-top:1px solid #d4ded9;");
    form_panel = form_panel.child(input("服务", "input-issuer", &form.issuer, "例如 GitHub"));
    form_panel = form_panel.child(input(
        "账号",
        "input-account",
        &form.account,
        "name@example.com",
    ));
    form_panel = form_panel.child(input(
        "Base32 密钥",
        "input-secret",
        &form.secret,
        "JBSWY3DPEHPK3PXP",
    ));
    form_panel = form_panel.child(input("位数", "input-digits", &form.digits, "6"));
    form_panel = form_panel.child(input("周期（秒）", "input-period", &form.period, "30"));
    let mut algorithm = element(ui::ElementType::Select, None)
        .prop("id", "input-algorithm")
        .prop("style", input_style())
        .on(ui::Event::Change, "input-algorithm");
    for value in ["SHA1", "SHA256", "SHA512"] {
        let label = if value == "SHA1" {
            "SHA-1"
        } else if value == "SHA256" {
            "SHA-256"
        } else {
            "SHA-512"
        };
        algorithm =
            algorithm.child(element(ui::ElementType::Option, Some(label)).prop("value", value));
    }
    form_panel = form_panel.child(algorithm);
    root = root.child(form_panel);
    root = root.child(button("添加密钥", "entry-save", true));

    let mut file_controls = element(ui::ElementType::Div, None).prop("style", "display:flex;align-items:end;gap:9px;flex-wrap:wrap;margin-top:18px;padding-top:14px;border-top:1px solid #d4ded9;");
    file_controls = file_controls.child(format_select(&selected_format));
    file_controls = file_controls.child(button("导入所选格式", "import", false));
    file_controls = file_controls.child(button("导出备份", "export", false));
    root = root.child(file_controls);

    let mut sync_controls = element(ui::ElementType::Div, None).prop("style", "display:flex;align-items:end;gap:9px;flex-wrap:wrap;margin-top:18px;padding-top:14px;border-top:1px solid #d4ded9;");
    let mut device_select = element(ui::ElementType::Select, None)
        .prop("id", "select-device")
        .prop("style", "box-sizing:border-box;width:100%;min-width:min(220px,100%);padding:9px 10px;border:1px solid #bdcbc6;border-radius:4px;background:#fff;color:#192327;flex:1;")
        .on(ui::Event::Change, "select-device");
    device_select = device_select
        .child(element(ui::ElementType::Option, Some("选择已连接设备")).prop("value", ""));
    for item in &devices {
        device_select = device_select
            .child(element(ui::ElementType::Option, Some(&item.name)).prop("value", &item.addr));
    }
    if !selected_device.is_empty() && devices.iter().any(|item| item.addr == selected_device) {
        device_select = device_select.prop("value", &selected_device);
    }
    sync_controls = sync_controls.child(device_select);
    sync_controls = sync_controls.child(
        button(
            if pending {
                "等待设备确认…"
            } else {
                "替换所选设备密钥"
            },
            "sync",
            true,
        )
        .prop("disabled", if pending { "true" } else { "false" }),
    );
    root = root.child(sync_controls);
    ui::render(id, root);
}

fn element(element_type: ui::ElementType, content: Option<&str>) -> ui::Element {
    ui::Element::new(element_type, content)
}

fn button(label: &str, event_id: &str, primary: bool) -> ui::Element {
    element(ui::ElementType::Button, Some(label))
        .prop("style", if primary { "padding:10px 14px;border:0;border-radius:5px;background:#17675e;color:white;font-weight:650;cursor:pointer;" } else { "padding:9px 12px;border:1px solid #bdcbc6;border-radius:5px;background:#fff;color:#23413d;cursor:pointer;" })
        .on(ui::Event::Click, event_id)
}

fn input(label: &str, id: &str, value: &str, placeholder: &str) -> ui::Element {
    let control = element(ui::ElementType::Input, None)
        .prop("id", id)
        .prop("type", "text")
        .prop("value", value)
        .prop("placeholder", placeholder)
        .prop("autocomplete", "off")
        .prop("style", input_style())
        .on(ui::Event::Input, id);
    element(ui::ElementType::Div, None)
        .prop(
            "style",
            "display:flex;flex-direction:column;gap:5px;min-width:0;",
        )
        .child(
            element(ui::ElementType::Span, Some(label))
                .prop("style", "font-size:12px;color:#53635f;"),
        )
        .child(control)
}

fn input_style() -> &'static str {
    "box-sizing:border-box;width:100%;min-width:0;padding:9px 10px;border:1px solid #bdcbc6;border-radius:4px;background:#fff;color:#192327;"
}

fn format_select(selected: &str) -> ui::Element {
    let mut select = element(ui::ElementType::Select, None)
        .prop("id", "select-format")
        .prop("style", "box-sizing:border-box;width:100%;min-width:min(200px,100%);padding:9px 10px;border:1px solid #bdcbc6;border-radius:4px;background:#fff;color:#192327;flex:1;")
        .on(ui::Event::Change, "select-format");
    for (value, label) in [
        ("auto", "自动识别 / otpauth URI 导出"),
        ("otpauth", "otpauth URI"),
        ("migration", "Google Authenticator 迁移"),
        ("aegis", "Aegis JSON（明文）"),
        ("2fas", "2FAS JSON（明文）"),
    ] {
        select = select.child(element(ui::ElementType::Option, Some(label)).prop("value", value));
    }
    if !selected.is_empty() {
        select = select.prop("value", selected);
    }
    select
}

export!(Plugin);
