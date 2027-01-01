//! API Level 5 bridge. Only public list metadata crosses back to the page.
use crate::{
    AppState, MAX_ENTRIES, astrobox::psys_web_v5::host, formats, icons, lock_state, next_tx, timer,
};
use serde_json::{Value, json};

pub const START: &str = "bandauth-start";
pub const EXPIRE: &str = "bandauth-expire";

pub enum Action {
    Read(bool),
    Import(Option<String>),
    Delete(u32),
    Reorder(Vec<u8>),
    About,
}

pub struct Upload {
    token: u32,
    text: String,
    expiry: u64,
}

impl AppState {
    fn view(&self) -> String {
        let choices: Vec<_> = self
            .choices
            .iter()
            .map(|item| json!({"name": item.name, "addr": item.addr}))
            .collect();
        json!({
            "revision": self.revision,
            "device": self.target.as_ref().map(|target| &target.name),
            "choices": choices,
            "selected": self.selected_device,
            "list": self.snapshot.as_ref().map(|list| json!({
                "token": list.token, "labels": list.labels,
            })),
            "capacity": MAX_ENTRIES,
            "message": self.message,
            "error": self.error,
            "busy": self.busy,
            "imported": self.imported,
        })
        .to_string()
    }

    fn labels(&self, payload: &Value) -> Result<&[String], String> {
        self.snapshot
            .as_ref()
            .filter(|list| payload["token"] == list.token)
            .map(|list| list.labels.as_slice())
            .ok_or_else(|| "列表已变化，请重新读取手环。".into())
    }

    fn discard_upload(&mut self) {
        if let Some(upload) = self.upload.take() {
            timer::clear_timer(upload.expiry);
        }
    }
}

pub fn publish() {
    let data = {
        let mut state = lock_state();
        state.revision += 1;
        state.view()
    };
    // The window can close while CanopusConnect is still transferring frames.
    let _ = host::emit("state.changed", &data);
}

pub fn expire(id: u64) {
    let mut state = lock_state();
    if state
        .upload
        .as_ref()
        .is_some_and(|upload| upload.expiry == id)
    {
        state.upload = None;
    }
}

fn indexes(payload: &Value, len: usize) -> Result<Vec<u8>, String> {
    let indexes: Vec<u8> =
        serde_json::from_value(payload["indexes"].clone()).map_err(|_| "无效的条目编号。")?;
    let mut seen = [false; MAX_ENTRIES];
    for &index in &indexes {
        let index = usize::from(index);
        if index >= len || seen[index] {
            return Err("条目编号重复或越界。".into());
        }
        seen[index] = true;
    }
    if indexes.is_empty() {
        return Err("请先选择条目。".into());
    }
    Ok(indexes)
}

pub fn request(method: &str, payload: &str) -> Result<String, String> {
    let payload: Value = serde_json::from_str(payload).map_err(|_| "请求格式无效。")?;
    let mut state = lock_state();
    if method == "state" {
        return Ok(state.view());
    }
    if method == "icons" {
        // A full list of base64 PNGs can exceed the 256 KiB message limit.
        let labels = state.labels(&payload)?;
        let offset = payload["offset"]
            .as_u64()
            .filter(|&n| n < labels.len() as u64)
            .ok_or("图标位置无效。")?;
        let urls: Vec<_> = labels
            .iter()
            .skip(offset as usize)
            .take(12)
            .map(|label| icons::resolve(&state.custom_icons, label.trim()).map(icons::data_url))
            .collect();
        return Ok(json!(urls).to_string());
    }
    if state.busy {
        return Err("正在同步，请稍后再试。".into());
    }
    let action = match method {
        "read" => Action::Read(false),
        "device.read" => {
            let addr = payload.as_str().ok_or("请选择手环。")?;
            if !state.choices.iter().any(|item| item.addr == addr) {
                return Err("请刷新连接后重新选择手环。".into());
            }
            state.selected_device = addr.to_owned();
            Action::Read(true)
        }
        "device.cancel" => {
            state.choices.clear();
            state.selected_device.clear();
            state.set_status("", false);
            drop(state);
            publish();
            return Ok("null".into());
        }
        "import.file" => {
            state.labels(&payload)?;
            Action::Import(None)
        }
        "import.text" => {
            state.labels(&payload)?;
            let chunk = payload["text"].as_str().ok_or("缺少导入文本。")?;
            let last = payload["last"].as_bool().ok_or("缺少分段标记。")?;
            let mut text = if payload["upload"].is_null() {
                state.discard_upload();
                String::new()
            } else {
                let upload = state
                    .upload
                    .as_mut()
                    .filter(|u| payload["upload"] == u.token)
                    .ok_or("导入已过期，请重新提交。")?;
                let text = std::mem::take(&mut upload.text);
                state.discard_upload();
                text
            };
            if text.len() + chunk.len() > formats::MAX_IMPORT_BYTES {
                return Err("粘贴内容超过 512 KiB。".into());
            }
            text.push_str(chunk);
            if !last {
                let token = next_tx();
                state.upload = Some(Upload {
                    token,
                    text,
                    expiry: timer::set_timeout(30_000, EXPIRE),
                });
                return Ok(token.to_string());
            }
            Action::Import(Some(text))
        }
        "delete" => {
            let indexes = indexes(&payload, state.labels(&payload)?.len())?;
            Action::Delete(indexes.into_iter().fold(0, |mask, i| mask | (1 << i)))
        }
        "reorder" => {
            let len = state.labels(&payload)?.len();
            let order = indexes(&payload, len)?;
            if order.len() != len || order.iter().copied().eq(0..len as u8) {
                return Err("请提交完整且有变化的排序。".into());
            }
            Action::Reorder(order)
        }
        "about" => Action::About,
        _ => return Err("未知的 BandAuth 操作。".into()),
    };
    // File pickers, confirmation dialogs and device I/O can outlive a web request.
    state.discard_upload();
    state.busy = true;
    if !matches!(action, Action::About) {
        state.set_status("", false);
    }
    state.queued = Some((timer::set_timeout(1, START), action));
    drop(state);
    publish();
    Ok("null".into())
}
