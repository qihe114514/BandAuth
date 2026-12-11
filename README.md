# BandAuth

BandAuth 是面向 Canopus 手环的 TOTP 验证码工具，配套 AstroBox「BandAuth 管理器」插件管理本地密钥。手环使用黑底、玫瑰粉强调色和白色进度条；关于页顶部的粉金渐变延伸至透明标题栏下方。界面根据 Aeris UI 提供的屏幕视口和安全区适配不同设备。

应用图标「砂时」用倾斜的沙漏剪影表示验证码的有效期。查看[图标预览](design/icon/index.html)或[配色来源与导出方法](design/icon/README.md)。

## 功能

- 生成标准 TOTP（SHA-1、SHA-256、SHA-512；6 位或 8 位；自定义周期）和 Steam 验证码。
- 在 AstroBox 点击「读取手环数据」，设备不止一台时选择目标手环。每张卡片只显示服务图标和名称；手环不会把验证码、账号或密钥发回插件。
- 在「添加 TOTP」中直接粘贴一条或多条 otpauth 链接（支持换行或反斜杠分隔），或选择已有备份文件。插件自动识别 otpauth、单批次 Google Authenticator 迁移、Aegis 明文 JSON 和 2FAS 明文 JSON，不需要选择格式。每次只追加完整的一批，保留手环已有条目，最多保存 32 条。
- 点「多选」，选择要移除的卡片后点「批量删除」并确认。手环列表变化后需要重新读取，旧选择不能用于删除新列表中的条目。每步等待回执 5 秒，未确认时只重发当前帧一次。
- 读取、追加和批量删除需要 AstroBox 插件 0.1.3 和手环模块 0.1.8 或更新版本。追加成功时会同步当前 UTC 时间；手环模块仍兼容旧插件的同步协议。新版插件不再管理或导出 AstroBox 本地密钥库，旧文件不会被修改；如有尚未上手环的旧密钥，可用旧插件导出后重新导入。
- 手环密钥文件和导入文件是明文；同步协议本身不提供加密。请妥善保管设备与备份文件。
- 各设备的首页卡片统一为深灰底、灰色服务名和白色大号验证码，两行文字左对齐，品牌 Logo 或简写标识置于左侧。手环 11 的标识置于左上角，文字在下方，给八位码保留完整的一行。有效期进度条以第一张卡片的周期为准，悬浮在列表上，不占用滚动区域。手环 10 Pro 使用底部居中的直条；手环 11 与 REDMI Watch 6 使用沿下缘弯曲的进度条。详情页提供倒计时和手环本地删除操作，不显示进度条。
- 小米手环 11 针对胶囊屏使用 Aeris 弧形时钟和向上滑动删除。「关于」按钮随列表滚动，位于最后一张卡片之后。关于页居中显示图标、名称和版本，下方紧接署名与编译信息入口。
- 首页进度条下叠加浅淡的底部渐变，卡片仍可滚动到屏幕底边。

## 项目结构

- `core/`：`no_std` TOTP、时钟锚点和设备同步协议。
- `companion/`：AstroBox WASI 3 插件、自动识别导入与 CanopusConnect 手环管理。
- `watch/bandtotp/`：BandAuth Canopus 手环模块、Aeris 原生页面与 DevBox 预览入口。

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

手环发布包按设备单独构建，以避免把其他设备的 ELF 带进安装包。Band 11 当前仅支持固件 `4.100.179`；Band 11 `4.100.155` 和 REDMI Watch 6 不包含在发布包中。两个包都沿用 `bandtotp` 模块 ID，按设备和固件选装其中一个。

使用 Canopus CLI `0.2.1`、SDK 修订 `b12b70d35b74f7bfabb447517aa77afbc4dd2746`、Rust 目标 `thumbv8m.main-none-eabi` 和 Node.js 22.18 以上版本。发布时同步更新 `Cargo.toml` 和三份 Canopus 清单的版本号，并递增三份 Canopus 清单的 `version_code`。

```bash
cd watch/bandtotp
./build-release.sh band10pro
./build-release.sh band11
```

发布构建仅打包 `watch/bandtotp/aeris-bitmaps.toml` 中按设备列出的 Aeris 位图，不在 ELF 中嵌入库存素材。列表中不带后缀的条目使用原始像素，带 `:角色` 的条目在构建时着色。修改原生页面所用的组件或按钮样式时，请同步更新列表；DevBox 不受此列表限制。

发布包中的位图按内容去重并无损压缩；首次显示时将其解压到模块数据目录，之后复用。启动器图标随模块内嵌，并在注册前写入此目录。发布脚本仅在包通过 Canopus 校验且不超过 1,000,000 字节时替换最终产物。

主题色和 Band 10 Pro、Band 11、REDMI Watch 6 的预览配置集中在 `watch/bandtotp/aeris.config.toml`。按 [Aeris DevBox 文档](watch/bandtotp/vendor/aeris-ui/devbox/README.md)准备工具链。启动器和项目使用同一 [Aeris UI 修订](watch/bandtotp/vendor/aeris-ui/UPSTREAM.md)，在仓库根目录运行：

```bash
cargo install --locked --force --git https://github.com/ClaralightDesign/Aeris-UI.git --rev 749f67e5ffe85a80fcc1b67872469bfac38acfcd cargo-aeris-devbox
cargo aeris-devbox watch/bandtotp/aeris.config.toml
```

当前 Canopus SDK 的 target-private 原生页面后端尚未包含 REDMI Watch 6，因此 RW6 仅用于 DevBox 预览，不生成原生发布包。

**当前原生设备范围：** Xiaomi Band 10 Pro `3.101.043` 和 Band 11 `4.100.179`。REDMI Watch 6 `3.100.043` 当前仅用于 DevBox UI 预览。原生页面注册和密钥同步需要在 DevBox / Mirage / 真机上进一步验证；源码构建本身不能证明设备固件行为。
