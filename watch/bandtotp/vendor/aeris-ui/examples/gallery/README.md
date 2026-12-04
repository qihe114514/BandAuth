# Aeris UI Gallery

Gallery 是组件库内的独立示例应用。小米手环 10 Pro、小米手环 11 和 REDMI Watch 6 共用 `src/gallery.rs`，由 Aeris UI 组件根据设备配置适配字号、标题栏、分页和滚动留白。

在 Aeris UI 根目录运行 `cargo aeris-devbox --demo`，或进入此目录运行 `cargo aeris-devbox`。DevBox 默认并排显示上述三种设备。要调整设备和显示顺序，修改 `aeris.config.toml` 中的 `[devbox].devices`。

首页默认打开卡片展页。纵向滚动时，卡片和分级滑块从屏幕下方以顶部中央为锚点缩放淡入。滚到列表顶部后继续下拉时，靠近屏幕底部的卡片会随位置缩小，松手时随列表回弹恢复。横向可切换到按钮和反馈展页。点击 **Inputs / Input Controls** 可进入滚轮及确认滑块。默认使用自定义双页滑动，支持从正文左缘向右拖动返回。修改 `src/navigation.rs` 的 `INPUTS_MODE` 可以用同一入口体验松手返回或原生系统切换。反馈展页包含对话框和结果浮层示例。交互状态仅用于本地演示。

安装并启用 Gallery 后，可从手环应用列表打开。使用支持直接打开原生应用的 Canopus Supervisor 时，也可在管理器的模块详情中点击 **打开界面** 直达 Gallery 首页。构建使用 Canopus `feat/quickapp-features` 的 `b12b70d3` SDK。

准备好 Canopus CLI、Rust 的 `thumbv8m.main-none-eabi` 目标和 `ld.lld` 后，在组件库根目录运行 `sh examples/gallery/build.sh`，生成并校验小米手环 10 Pro `3.101.043` 的安装包。REDMI Watch 6 `3.100.043` 使用 `sh examples/gallery/build.sh redmi-watch-6-3.100.043`。可用 `CANOPUS_CLI`、`CANOPUS_ROOT`、`LD` 和 `AERIS_PACKAGE_OUTPUT` 指定工具、框架和输出位置。

生成的安装包与构建缓存位于本目录的 `dist/`、`target/`、`build/`，不纳入版本控制。字体许可见 `fonts/OFL.txt`。

## 主题

在应用根目录的 [aeris.config.toml](aeris.config.toml) 的 `[theme]` 中设置 `button_style` 为 `"glass"`（玻璃）或 `"flat"`（扁平）。在 `[theme.colors]` 中，`accent`、`switch`、`success`、`warning`、`error`、`ring` 分别对应主题色、开关色、成功色、警告色、错误色和进度环色，默认值为 `#0091FF`、`#0AB348`、`#32BE61`、`#E2AB21`、`#F55438`、`#FF8400`。可选的 `background`、`primary_text` 和 `secondary_text` 控制页面和边缘遮罩、主文字、次文字。色值使用 `#RRGGBB`。也可在 DevBox 的资源面板编辑并直接应用。

在 `[theme]` 下用 `accent_button_tone` 选择默认配色（`"default"`）、深底浅字（`"dark"`）或浅底深字（`"light"`）。默认配色使用主题种子色做按钮底色，并按组件原有规则选择前景色。深浅两种方案从 Material 3 HCT 色板取色。省略时，内置蓝使用默认配色，自定义主题色使用深底浅字。页面强调文字根据背景单独取色。

`build.sh` 在构建机生成主题色、渐变色阶和已着色的 LVGL `.bin`，把位图作为 Canopus 资源纳入安装包。设备从模块数据目录直接加载这些文件。`[devbox]` 配置预览设备、构建特性、源码入口和监听目录。DevBox 会监听该文件，原生安装包需重新构建。
