use crate::astrobox::psys_host_v4::dialog;

pub const APP_NAME: &str = env!("PLUGIN_NAME");
pub const OPEN_EVENT: &str = "about-open";
const BUILD_INFO_BUTTON: &str = "build-info";
const BRAND_CREDIT: &str = "服务图标：Font Awesome Free Brands by Fonticons, Inc.（https://fontawesome.com；CC BY 4.0，图标已重新着色。）";

pub async fn show() {
    let selection = show_alert(about_dialog()).await;
    if selection.clicked_btn_id == BUILD_INFO_BUTTON {
        show_alert(build_dialog()).await;
    }
}

async fn show_alert(info: dialog::DialogInfo) -> dialog::DialogResult {
    dialog::show_dialog(dialog::DialogType::Alert, dialog::DialogStyle::System, info).await
}

fn about_dialog() -> dialog::DialogInfo {
    dialog::DialogInfo {
        title: format!("关于 {APP_NAME}"),
        content: format!(
            "开发者：{}\n特别感谢：安龙\n{BRAND_CREDIT}",
            env!("PLUGIN_AUTHOR")
        ),
        buttons: vec![
            dialog::DialogButton {
                id: BUILD_INFO_BUTTON.to_string(),
                primary: true,
                content: "编译信息".to_string(),
            },
            close_button(false),
        ],
    }
}

fn build_dialog() -> dialog::DialogInfo {
    dialog::DialogInfo {
        title: "编译信息".to_string(),
        content: format!(
            "插件版本：{}\n编译目标：{}\n声明的宿主 WASI：Preview {}\n声明的 AstroBox API Level：{}",
            env!("CARGO_PKG_VERSION"),
            env!("PLUGIN_BUILD_TARGET"),
            env!("PLUGIN_WASI"),
            env!("PLUGIN_API"),
        ),
        buttons: vec![close_button(true)],
    }
}

fn close_button(primary: bool) -> dialog::DialogButton {
    dialog::DialogButton {
        id: "close".to_string(),
        primary,
        content: "关闭".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_dialog_shows_credits_and_links_to_build_info() {
        let page = about_dialog();
        assert_eq!(page.title, "关于 BandAuth 管理器");
        assert!(page.content.starts_with("开发者：其核\n特别感谢：安龙\n"));
        assert!(page.content.contains("CC BY 4.0"));
        assert!(page.buttons.iter().any(|button| {
            button.id == BUILD_INFO_BUTTON && button.content == build_dialog().title
        }));
    }

    #[test]
    fn build_dialog_reports_plugin_metadata() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../manifest.json")).unwrap();
        assert_eq!(
            build_dialog().content,
            format!(
                "插件版本：{}\n编译目标：{}\n声明的宿主 WASI：Preview {}\n声明的 AstroBox API Level：{}",
                manifest["version"].as_str().unwrap(),
                env!("PLUGIN_BUILD_TARGET"),
                manifest["wasi_version"],
                manifest["api_level"],
            )
        );
    }
}
