use std::{
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use bandtotp_core::{Entry, MAX_ENTRIES, MAX_UNIX_MS, MIN_UNIX_MS, wire};
use base64::Engine;
use serde_json::Value;

mod about;
mod formats;
mod sync;
mod vault;

wit_bindgen::generate!({
    path: "wit",
    world: "psys-world-v4-canopusconnect",
    generate_all,
});

use astrobox::psys_host_v4::{canopusconnect as host_canopusconnect, device, dialog, timer, ui};
use exports::astrobox::psys_plugin_v4::{canopusconnect, event, lifecycle};

const MODULE_NAME: &str = "bandtotp";
const SYNC_TIMEOUT_MS: u64 = 5_000;
const REFRESH_INTERVAL_MS: u64 = 1_000;
const REFRESH_PAYLOAD: &str = "bandtotp-refresh";
const MAX_TEXT_INPUT_BYTES: usize = 256;

static NEXT_TX: LazyLock<AtomicU32> = LazyLock::new(|| {
    use std::hash::{BuildHasher, RandomState};

    AtomicU32::new(RandomState::new().hash_one(MODULE_NAME) as u32)
});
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

#[derive(Clone)]
struct EntryLabel {
    issuer: String,
    account: String,
}

struct AppState {
    form: Form,
    entry_labels: Vec<EntryLabel>,
    editing: bool,
    selected_device: String,
    selected_format: String,
    message: String,
    pending: Option<sync::Pending>,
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
            entry_labels: Vec::new(),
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
        match vault::load() {
            Ok(entries) => update_entry_labels(&entries),
            Err(error) => set_message(format!("本地密钥文件无法读取：{error}")),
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
        if event_id == about::OPEN_EVENT {
            if ui_event == ui::Event::Click {
                about::show().await;
            }
            return String::new();
        }
        let edits_entry = handle_input_event(&event_id, ui_event, &event_payload);
        if edits_entry {
            return String::new();
        }
        let result = match event_id.as_str() {
            "entry-save" => add_entry(),
            "entry-form-cancel" => cancel_entry_form(),
            "import" => import_file().await,
            "export" => export_file().await,
            "sync" => sync_selected_device(false).await,
            "sync-clock" => sync_selected_device(true).await,
            id if id.starts_with("entry-delete-") => delete_entry(id).await,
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
        let Ok(message) = wire::decode(&bytes) else {
            return;
        };
        let action = {
            let mut state = lock_state();
            state.pending.as_mut().and_then(|pending| {
                let tx = pending.tx;
                pending
                    .acknowledge(&device_addr, message)
                    .map(|(timer, next)| (tx, timer, next))
            })
        };
        if let Some((tx, timer_id, next)) = action {
            timer::clear_timer(timer_id);
            drive_sync(tx, next).await;
        }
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

fn update_entry_labels(entries: &[Entry]) {
    lock_state().entry_labels = entries
        .iter()
        .map(|entry| EntryLabel {
            issuer: entry.issuer.as_str().to_owned(),
            account: entry.account.as_str().to_owned(),
        })
        .collect();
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

async fn sync_selected_device(clock_only: bool) -> Result<(), String> {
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
    let tx = NEXT_TX.fetch_add(1, Ordering::Relaxed);
    let pending = if clock_only {
        sync::Pending::clock(device_addr.clone(), tx)
    } else {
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
        sync::Pending::replacement(device_addr.clone(), tx, &entries)
            .map_err(|_| "密钥无法编码为设备消息。".to_string())?
    };
    unix_time_ms()?;
    {
        let mut state = lock_state();
        if state.pending.is_some() {
            return Err("另一台设备的同步刚刚开始，请稍后再试。".to_string());
        }
        state.message = format!("正在连接 {} 的 Band TOTP 模块…", selected.name);
        state.pending = Some(pending);
    }
    if let Err(error) =
        host_canopusconnect::listen(device_addr.clone(), MODULE_NAME.to_string()).await
    {
        let mut state = lock_state();
        state.pending = None;
        state.message = format!("无法监听设备回执：{error}");
        return Ok(());
    }
    drive_sync(tx, sync::Next::Send).await;
    Ok(())
}

async fn drive_sync(tx: u32, mut next: sync::Next) {
    while next == sync::Next::Send {
        let (addr, frame) = {
            let mut state = lock_state();
            let Some(pending) = state.pending.as_mut().filter(|pending| pending.tx == tx) else {
                return;
            };
            let frame = pending.start_send(unix_time_ms);
            let addr = pending.addr.clone();
            state.message = pending.progress();
            (addr, frame)
        };
        let frame = match frame {
            Ok(Some(frame)) => frame,
            Ok(None) => return,
            Err(error) => {
                finish_sync(tx, format!("{error}。本次操作未完成。")).await;
                return;
            }
        };
        let failed = host_canopusconnect::send(
            addr,
            MODULE_NAME.to_string(),
            host_canopusconnect::Payload::Binary(frame.to_vec()),
        )
        .await
        .is_err();
        let mut state = lock_state();
        let Some(pending) = state.pending.as_mut().filter(|pending| pending.tx == tx) else {
            return;
        };
        next = pending.sent(failed, || {
            timer::set_timeout(SYNC_TIMEOUT_MS, sync::TIMEOUT_PAYLOAD)
        });
    }
    if let sync::Next::Finish(result) = next {
        let step = {
            let state = lock_state();
            let Some(pending) = state.pending.as_ref().filter(|pending| pending.tx == tx) else {
                return;
            };
            pending.step()
        };
        finish_sync(tx, sync_message(step, result)).await;
    }
}

async fn finish_sync(tx: u32, message: String) {
    let addr = {
        let mut state = lock_state();
        let Some(pending) = state.pending.as_ref().filter(|pending| pending.tx == tx) else {
            return;
        };
        let addr = pending.addr.clone();
        state.message = message;
        addr
    };
    let _ = host_canopusconnect::unlisten(addr, MODULE_NAME.to_string()).await;
    lock_state().pending = None;
    rerender().await;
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

    if kind != "timeout" || timer_payload != sync::TIMEOUT_PAYLOAD {
        return;
    }
    let action = {
        let mut state = lock_state();
        state
            .pending
            .as_mut()
            .and_then(|pending| pending.timed_out(timer_id).map(|next| (pending.tx, next)))
    };
    if let Some((tx, next)) = action {
        drive_sync(tx, next).await;
    }
}

fn sync_message(step: sync::Step, result: Result<(), sync::Failure>) -> String {
    use bandtotp_core::sync::{ACK_NO_TRANSACTION, ACK_STORAGE_FAILED};
    use sync::{Failure, Step};

    match result {
        Ok(()) if step == Step::Clock => "手环已确认校时，密钥未变更。".to_string(),
        Ok(()) => "同步成功，手环已保存密钥并校时。".to_string(),
        Err(Failure::Device {
            status: ACK_STORAGE_FAILED,
            ..
        }) => "手环无法保存密钥，未替换原有密钥。".to_string(),
        Err(Failure::Device {
            status: ACK_NO_TRANSACTION,
            step: Step::Commit,
        }) => "手环找不到待提交的事务，无法确认密钥是否已保存。请检查后重试。".to_string(),
        Err(Failure::Device {
            step: Step::Clock, ..
        }) => "手环拒绝了校时请求，请检查系统时间。".to_string(),
        Err(Failure::Device { .. }) => "手环拒绝了同步数据，未替换原有密钥。".to_string(),
        Err(Failure::Unconfirmed { step, send_failed }) => {
            let reason = if send_failed {
                "CanopusConnect 发送失败"
            } else {
                "手环未确认"
            };
            let hint = match step {
                Step::Ready => "请检查连接，并将手环模块更新到 0.1.7 或更新版本。未发送密钥。",
                Step::Entry(_) => "未提交密钥，请检查连接后重试。",
                Step::Commit => "无法确认手环是否已保存密钥，请检查手环后重试。",
                Step::Clock => "无法确认手环是否已校时，密钥未变更。",
            };
            format!("{reason}。{hint}")
        }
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
    update_entry_labels(&entries);
    set_message("已从本地密钥库删除该密钥。".to_string());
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
    update_entry_labels(&entries);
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
    let (form, entries, selected_device, selected_format, message, pending) = {
        let state = lock_state();
        (
            state.form.clone(),
            state.entry_labels.clone(),
            state.selected_device.clone(),
            state.selected_format.clone(),
            state.message.clone(),
            state.pending.is_some(),
        )
    };
    let devices = device::get_connected_device_list().await;
    let viewport = ui::get_render_size().await;
    let compact = viewport.width != 0 && viewport.width < 520;
    let root_style = if compact {
        "box-sizing:border-box;width:100%;padding:14px;font:14px system-ui,sans-serif;color:#192327;background:#f1f5f3;"
    } else {
        "box-sizing:border-box;width:100%;max-width:900px;margin:0 auto;padding:24px;font:14px system-ui,sans-serif;color:#192327;background:#f1f5f3;"
    };
    let mut root = element(ui::ElementType::Div, None).prop("style", root_style);
    root = root.child(
        element(ui::ElementType::Div, None)
            .prop(
                "style",
                "display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;",
            )
            .child(element(ui::ElementType::Div, Some(about::APP_NAME)).prop(
                "style",
                "font-size:26px;font-weight:750;color:#153f3c;line-height:1.1;",
            ))
            .child(button("关于", about::OPEN_EVENT, false)),
    );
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
        item = item.child(
            element(ui::ElementType::Div, None)
                .prop("style", "margin-top:10px;")
                .child(button("删除", &format!("entry-delete-{index}"), false)),
        );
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
    let unavailable = pending || !devices.iter().any(|item| item.addr == selected_device);
    let disabled = if unavailable { "true" } else { "false" };
    sync_controls = sync_controls
        .child(button("替换所选设备密钥", "sync", true).prop("disabled", disabled))
        .child(button("仅校时", "sync-clock", false).prop("disabled", disabled));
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
