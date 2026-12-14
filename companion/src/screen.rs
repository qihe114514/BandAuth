use crate::{AppState, Snapshot, Target, about, all_entries, icons, order_changed, ui};
use bandtotp_core::MAX_ENTRIES;
use ui::{Element, ElementType as Kind};


include!(concat!(env!("OUT_DIR"), "/brand_icons.rs"));

const LINE: &str = "color-mix(in srgb, currentColor 19%, transparent)";
const SURFACE: &str = "color-mix(in srgb, currentColor 5%, transparent)";
const SELECTED: &str = "color-mix(in srgb, #30936e 20%, transparent)";
const SERVICE_ICON_SIZE: u32 = 32;

pub struct View {
    target: Option<Target>,
    choices: Vec<Target>,
    selected_device: String,
    list: Option<Snapshot>,
    selecting: bool,
    selection: u32,
    order: Option<Vec<u8>>,
    draft: String,
    draft_epoch: u32,
    custom_icons: icons::CustomIcons,
    message: String,
    error: bool,
    busy: bool,
}

impl From<&AppState> for View {
    fn from(state: &AppState) -> Self {
        Self {
            target: state.target.clone(),
            choices: state.choices.clone(),
            selected_device: state.selected_device.clone(),
            list: state.snapshot.clone(),
            selecting: state.selecting,
            selection: state.selection,
            order: state.order.clone(),
            draft: state.draft.clone(),
            draft_epoch: state.draft_epoch,
            custom_icons: state.custom_icons.clone(),
            message: state.message.clone(),
            error: state.error,
            busy: state.busy,
        }
    }
}

pub fn render(view: View) -> Element {
    column("bandauth", 18)
        .width_full()
        .max_width(780)
        .padding_bottom(20)
        .child(header(&view))
        .child(separator("list-rule"))
        .child(service_list(&view))
        .child(separator("import-rule"))
        .child(import_panel(&view))
}

fn header(view: &View) -> Element {
    let (read, device) = match (&view.list, view.choices.is_empty()) {
        (_, false) => ("刷新连接", "选择已连接的手环"),
        (Some(_), _) => ("重新读取", ""),
        (None, _) => ("读取手环数据", "未读取手环"),
    };
    let name = view
        .target
        .as_ref()
        .map_or(device, |item| item.name.as_str());
    let mut header = column("header", 12)
        .child(
            spread()
                .child(
                    row().child(image(APP_MARK, 24)).child(
                        text(about::APP_NAME)
                            .prop("size", "4")
                            .prop("weight", "bold"),
                    ),
                )
                .child(action("关于", about::OPEN_EVENT, "gray", "ghost", false)),
        )
        .child(
            spread()
                .child(text(name).prop("color", "gray"))
                .child(action(
                    read,
                    "read",
                    "green",
                    if view.list.is_some() { "soft" } else { "solid" },
                    view.busy,
                )),
        );
    if !view.choices.is_empty() {
        let mut select = Element::new(Kind::Select, None)
            .prop("key", &format!("devices-{}", view.selected_device))
            .prop("aria-label", "已连接的设备")
            .prop("default-value", &view.selected_device)
            .width_full()
            .on(ui::Event::Change, "select-device");
        for item in &view.choices {
            select = select
                .child(Element::new(Kind::Option, Some(&item.name)).prop("value", &item.addr));
        }
        header = header.child(
            column("choose-device", 8).child(select).child(
                row()
                    .child(action(
                        "读取所选手环",
                        "read-selected",
                        "green",
                        "solid",
                        view.busy,
                    ))
                    .child(action("取消", "cancel-device", "gray", "soft", view.busy)),
            ),
        );
    }
    if !view.message.is_empty() {
        header = header.child(
            Element::new(Kind::Div, Some(&view.message))
                .prop("role", if view.error { "alert" } else { "status" })
                .prop("class", "break-words")
                .padding(10)
                .radius(7)
                .bg(if view.error {
                    "color-mix(in srgb, #c54844 17%, transparent)"
                } else {
                    SURFACE
                }),
        );
    }
    header
}

fn service_list(view: &View) -> Element {
    let count = view.list.as_ref().map(|list| list.labels.len());
    let mut title = row().child(heading("手环上的 TOTP"));
    if let Some(count) = count {
        title = title.child(
            Element::new(Kind::Badge, Some(&format!("{count} / {MAX_ENTRIES}")))
                .prop("color", "gray")
                .prop("variant", "soft"),
        );
    }
    let mut toolbar = spread().child(title);
    if count.is_some_and(|count| count > 0) && view.order.is_none() {
        let mut actions = row();
        if count.is_some_and(|count| count > 1) && !view.selecting {
            actions = actions.child(action("排序", "reorder-start", "gray", "soft", view.busy));
        }
        toolbar = toolbar.child(actions.child(action(
            if view.selecting {
                "取消多选"
            } else {
                "多选"
            },
            "select-mode",
            "gray",
            "soft",
            view.busy,
        )));
    }
    let mut section = column("list", 12).child(toolbar);
    let Some(list) = &view.list else {
        return section.child(empty(if view.busy {
            "正在等待手环列表…"
        } else {
            "尚未读取手环列表"
        }));
    };
    if list.labels.is_empty() {
        return section.child(empty("手环上还没有 TOTP"));
    }
    if let Some(order) = &view.order {
        section = section.child(spread().child(text("用箭头调整顺序")).child(
            row()
                .child(action("取消", "reorder-cancel", "gray", "soft", view.busy))
                .child(action(
                    "保存排序",
                    "reorder-save",
                    "green",
                    "solid",
                    view.busy || !order_changed(order),
                )),
        ));
    }
    if view.selecting {
        let label = if view.selection == all_entries(list.labels.len()) {
            "取消全选"
        } else {
            "全选"
        };
        section = section.child(
            spread()
                .child(text(&format!("已选 {} 项", view.selection.count_ones())))
                .child(
                    row()
                        .child(action(label, "select-all", "gray", "ghost", view.busy))
                        .child(action(
                            "批量删除",
                            "delete-selected",
                            "red",
                            "soft",
                            view.busy || view.selection == 0,
                        )),
                ),
        );
    }
    let mut grid = Element::new(Kind::Grid, None)
        .width_full()
        .grid_template_columns(if view.order.is_some() {
            "minmax(0,1fr)"
        } else {
            "repeat(auto-fit,minmax(min(100%,168px),1fr))"
        })
        .gap(8);
    for position in 0..list.labels.len() {
        let index = view.order.as_ref().map_or(position, |order| usize::from(order[position]));
        let mut card = service_card(view, list.id, index, &list.labels[index]);
        if view.order.is_some() {
            let snapshot = list.id;
            card = card.child(
                row()
                    .child(action(
                        "↑",
                        &format!("reorder-up-{snapshot}-{index}"),
                        "gray",
                        "soft",
                        view.busy || position == 0,
                    ).prop("aria-label", "上移"))
                    .child(action(
                        "↓",
                        &format!("reorder-down-{snapshot}-{index}"),
                        "gray",
                        "soft",
                        view.busy || position + 1 == list.labels.len(),
                    ).prop("aria-label", "下移")),
            );
        }
        grid = grid.child(card);
    }
    section.child(
        Element::new(Kind::ScrollArea, None)
            .prop("type", "auto")
            .prop("scrollbars", "vertical")
            .max_height(308)
            .child(grid),
    )
}

fn service_card(view: &View, snapshot: u64, index: usize, issuer: &str) -> Element {
    let name = if issuer.trim().is_empty() {
        "未命名服务"
    } else {
        issuer.trim()
    };
    let selected = view.selection & (1 << index) != 0;
    let id = format!("entry-{snapshot}-{index}");
    let mut card = if view.selecting {
        inactive(
            Element::new(Kind::Button, None)
                .without_default_styles()
                .prop("class", "cursor-pointer")
                .prop("aria-pressed", if selected { "true" } else { "false" })
                .on(ui::Event::Click, &id),
            view.busy,
        )
    } else {
        Element::new(Kind::Div, None)
    };
    card = card
        .prop("key", &id)
        .flex()
        .align_center()
        .gap(9)
        .min_width(0)
        .min_height(50)
        .padding(10)
        .radius(7)
        .border(1, if selected { "#30936e" } else { LINE })
        .bg(if selected { SELECTED } else { SURFACE })
        .child(brand_icon(&view.custom_icons, issuer))
        .child(
            text(name)
                .prop("weight", "medium")
                .prop("class", "break-all text-left")
                .min_width(0)
                .flex_grow(1.0),
        );
    if view.selecting {
        let mark = Element::new(Kind::Div, None)
            .flex()
            .align_center()
            .justify_center()
            .size(17)
            .flex_shrink(0.0)
            .radius(4)
            .border(1, if selected { "#30936e" } else { LINE });
        card = card.child(if selected {
            mark.bg("#30936e").child(image(CHECK, 13))
        } else {
            mark
        });
    }
    card
}

fn brand_icon(custom: &icons::CustomIcons, issuer: &str) -> Element {
    let service = icons::brand::lookup(issuer);
    let glyph = match icons::resolve(custom, issuer) {
        Some(icon) => image(&icons::data_url(icon), SERVICE_ICON_SIZE),
        None => {
            let issuer = issuer.trim();
            let name = if issuer.is_empty() {
                service.mark
            } else {
                issuer
            };
            let initial = name
                .chars()
                .next()
                .map_or(name, |letter| &name[..letter.len_utf8()]);
            text(initial)
                .prop("size", "4")
                .prop("weight", "bold")
                .text_color("#B8B8B8")
        }
    };
    Element::new(Kind::Div, None)
        .size(SERVICE_ICON_SIZE + 10)
        .flex()
        .align_center()
        .justify_center()
        .flex_shrink(0.0)
        .radius(7)
        .bg("#242424")
        .child(glyph)
}

fn import_panel(view: &View) -> Element {
    let full = view
        .list
        .as_ref()
        .is_some_and(|list| list.labels.len() == MAX_ENTRIES);
    let unavailable = view.busy || view.selecting || view.order.is_some() || view.list.is_none();
    let input = Element::new(Kind::Textarea, None)
        .prop("key", &format!("draft-{}", view.draft_epoch))
        .prop("aria-label", "TOTP 链接或备份文本")
        .prop("placeholder", "粘贴 otpauth:// 链接或备份文本")
        .prop("default-value", &view.draft)
        .prop("auto-complete", "off")
        .width_full()
        .min_height(102)
        .on(ui::Event::Input, "import-text");
    column("import", 9)
        .child(heading("添加 TOTP"))
        .child(inactive(input, view.busy))
        .child(
            spread()
                .child(
                    text(if full {
                        "手环容量已满"
                    } else {
                        "自动识别格式"
                    })
                    .prop("size", "1")
                    .prop("color", "gray"),
                )
                .child(
                    row()
                        .child(action(
                            "选择文件",
                            "import-file",
                            "gray",
                            "soft",
                            unavailable,
                        ))
                        .child(action(
                            "添加到手环",
                            "import-submit",
                            "green",
                            "solid",
                            unavailable,
                        )),
                ),
        )
}

fn row() -> Element {
    Element::new(Kind::Div, None)
        .flex()
        .align_center()
        .gap(8)
        .prop("class", "flex-wrap")
}

fn spread() -> Element {
    row().prop("class", "flex-wrap justify-between")
}

fn column(key: &str, gap: u32) -> Element {
    Element::new(Kind::Div, None)
        .prop("key", key)
        .flex()
        .flex_direction(ui::FlexDirection::Column)
        .gap(gap)
}

fn separator(key: &str) -> Element {
    Element::new(Kind::Separator, None)
        .prop("key", key)
        .width_full()
        .prop("color", "gray")
}

fn text(value: &str) -> Element {
    Element::new(Kind::Span, Some(value))
}

fn heading(value: &str) -> Element {
    text(value)
        .prop("size", "3")
        .prop("weight", "bold")
        .prop("role", "heading")
        .prop("aria-level", "2")
}

fn empty(value: &str) -> Element {
    Element::new(Kind::Div, None)
        .padding(14)
        .radius(7)
        .bg(SURFACE)
        .border(1, LINE)
        .child(text(value).prop("color", "gray"))
}

fn image(src: &str, size: u32) -> Element {
    Element::new(Kind::Image, Some(src))
        .size(size)
        .flex_shrink(0.0)
}

fn action(label: &str, id: &str, color: &str, variant: &str, disabled: bool) -> Element {
    inactive(
        Element::new(Kind::Button, Some(label))
            .prop("key", id)
            .prop("color", color)
            .prop("variant", variant)
            .radius(7)
            .min_height(34)
            .on(ui::Event::Click, id),
        disabled,
    )
}

fn inactive(element: Element, disabled: bool) -> Element {
    if disabled {
        element.disabled()
    } else {
        element
    }
}

const CHECK: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='white' stroke-width='2.5' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m20 6-11 11-5-5'/%3E%3C/svg%3E";
