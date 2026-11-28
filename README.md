# Band TOTP

面向 Canopus 手环的 TOTP 验证码工具，配套 AstroBox 插件用于本地密钥管理。手环界面遵循参考图的黑底与绿色强调色，并根据 Aeris UI 提供的屏幕视口和安全区适配不同设备。

## 功能

- 生成标准 TOTP（SHA-1、SHA-256、SHA-512；6 位或 8 位；自定义周期）和 Steam 验证码。
- 通过 AstroBox 插件管理最多 32 条密钥，支持常见 otpauth URI、Google Authenticator 迁移数据、Aegis JSON 和 2FAS JSON 格式。
- 在 AstroBox 插件中点击「刷新设备」获取已连接设备，选择手环并确认后，通过 CanopusConnect 替换手环密钥。手环逐条确认收到密钥，保存完成后再确认提交；每步等待回执 5 秒，未确认时只重发当前帧一次。未提交的密钥不会替换设备上的密钥。
- 可单独发送当前 UTC 时间，不修改手环上的密钥。从插件 0.1.1 起，密钥替换需要手环模块 0.1.7 或更新版本；旧插件仍可同步到新模块。新增的回执不提供传输加密。
- 密钥仅本地保存，为明文且无口令或加密保护。导入、导出文件同样是明文；请自行保管设备与备份文件。
- 首页卡片直接显示实时验证码和白色品牌 Logo；没有匹配 Logo 的发行方使用简写标识。详情页提供倒计时和手环本地删除操作。
- 小米手环 11 针对胶囊屏使用 Aeris 弧形时钟、验证码优先的卡片、原生进度条和向上滑动删除。关于页居中显示图标、名称和版本，下方紧接署名与编译信息入口。
- 小米手环 10 Pro 不显示底部渐变；手环 11 和 REDMI Watch 6 的首页保留底部渐变。

## 项目结构

- `core/`：`no_std` TOTP、时钟锚点和设备同步协议。
- `companion/`：AstroBox WASI 3 插件、导入导出、明文密钥库与 CanopusConnect 同步。
- `watch/bandtotp/`：Canopus 手环模块、Aeris 原生页面与 DevBox 预览入口。

## 检查与构建

桌面可运行的内核测试：

```powershell
cargo test --manifest-path core/Cargo.toml
```

AstroBox 插件测试与 WASI 构建：

```powershell
$hostTarget = (rustc -vV | Select-String '^host: ').ToString().Substring(6)
cargo test --manifest-path companion/Cargo.toml --target $hostTarget
cargo build --manifest-path companion/Cargo.toml --target wasm32-wasip2 --release
```

手环需在配置好匹配 Canopus SDK 与目标私有依赖的环境中，通过 `canopus package --build` 构建发布包。Aeris DevBox 使用 `watch/bandtotp/devbox.json` 中的 Band 10 Pro、Band 11 和 REDMI Watch 6 屏幕 profile 共用页面源码；启动器和 Emscripten 工具链需按 [Aeris DevBox 文档](https://abox.run/docs/canopus-dev/devbox)安装。当前 Canopus SDK 的 target-private 原生页面后端尚未包含 REDMI Watch 6，因此 RW6 先支持 DevBox UI 预览，不生成原生发布包。

**当前原生设备范围：** Xiaomi Band 10 Pro `3.101.043`、Band 11 `4.100.155`。REDMI Watch 6 `3.100.043` 当前仅用于 DevBox UI 预览。原生页面注册和密钥同步需要在 DevBox / Mirage / 真机上进一步验证；源码构建本身不能证明设备固件行为。
