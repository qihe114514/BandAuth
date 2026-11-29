# BandAuth 真机启动与黑屏问题交接

## 交接目标

请独立排查并修复 BandAuth 在小米手环 11 和小米手环 10 Pro 上的两个不同故障。用户明确说旧版也装不了，本次从当前产物入手，不做旧版回归。静态 ELF/包校验通过不代表真机兼容。

## 真机症状

### Xiaomi Band 11

- 用户在 Canopus 管理器启动/激活 BandAuth 后，模块状态显示“运行失败”，模块错误 `err -1`。
- 最新照片显示版本码 47。仓库当前 Band 11 构建目标为 `xiaomi-band-11-4.100.179`；照片未显示真机固件版本。

### Xiaomi Band 10 Pro

- 用户报告模块能打开，但应用界面全黑；手环本身没有卡死。
- 这不是与 Band 11 `err -1` 等价的现象。更可能处于模块已运行、原生页面打开后的页面创建/绘制/资源加载路径，但目前没有实机调用阶段证据，仍需验证。
- target 为 `xiaomi-band-10-pro-3.101.043`，用户此前确认固件一致，并反馈其他模块可安装。较早的版本 42 和 45 截图分别显示 `err -1` 和 `err -38`；这是历史症状，不是当前黑屏的诊断结果，也不是 Band 11 的错误记录。

## 当前构建配置与产物

- `watch/bandtotp/Canopus.band11.toml` 当前版本为 `1.0.10`、`version_code = 47`，target `xiaomi-band-11-4.100.179`。
- `watch/bandtotp/Canopus.band10pro.toml` 当前版本为 `1.0.10`、`version_code = 47`，target `xiaomi-band-10-pro-3.101.043`。
- 构建脚本：`watch/bandtotp/build-release.sh band11` 或 `watch/bandtotp/build-release.sh band10pro`。
- 第 47 版产物 `watch/bandtotp/dist/BandAuth-11-1.0.10.canopus` 和 `watch/bandtotp/dist/BandAuth-10Pro-1.0.10.canopus` 均通过 `canopus package verify`。本轮也复核了从 Band 11 包抽出的 ELF，在 `.179` target 下静态校验通过：15 个 section、200,980 字节常驻、0 个未定义符号、3,553 个重定位、1 个构造函数和 1 个析构函数。这不能证明目标手环上的 loader 能加载、构造函数成功注册或服务回调成功。
- 用户提供过实机日志归档：`/Users/aemeath/Documents/OPPO 互联/29598_log.tar _7_.gz`。此前检查未找到可区分 Canopus 模块加载阶段与激活回调阶段的诊断记录。不要泛泛要求用户“去找真机日志”；若需要新证据，应先明确指出需要哪一个特定字段/事件，以及如何从管理器/设备导出。

## 相关模块路径

- 共用 descriptor、`prepare`、`activate`、页面 `create` 与 staged publish 回调位于 `watch/bandtotp/src/band.rs`。
- `prepare` 检查 Time 和 FS 服务，并应用主题。
- `activate` 创建 250 ms 定时器；若 Connect 服务存在，再创建同步过期定时器并注册 Connect listener。timer 创建或 listener 注册的负值会原样向 Supervisor 返回。因此 `-1` 有可能来自回调，但当前没有证据证明 Band 11 实际执行到了这条路径。
- `create` 检查上下文、`state.registered` 和 `assets::ensure()`，然后调用 `Screen::mount`。其失败可能返回 `-5`；timer start 失败返回原始值。
- 界面组装入口为 `watch/bandtotp/src/screen.rs` 的 `Screen::mount` / `mount_pages`；Band 11 特有页面实现位于 `watch/bandtotp/src/screen/band11.rs`。
- 资源检查实现位于 `watch/bandtotp/vendor/aeris-ui/crates/aeris-ui/src/device/assets.rs`。release 构建启用资源打包/位图处理环境变量；应重点核对包内资源名、资源路径解析和目标端实际读取行为，不能仅凭 bitmap 压缩是近期改动就断定它是根因。
- Canopus SDK 的 Band 11 `.179` loader profile 在本机 Cargo checkout：`/Users/aemeath/.cargo/git/checkouts/canopus-55096d996991cbad/b12b70d/targets/xiaomi-band-11-4.100.179/`。其 `target.toml` 将 loader 标为 `custom-staged-band11-lua-owned-static-test`，导入为 none，profile 允许的 ARM relocation 有限；loader README 明确物理设备验证仍 pending。继续使用时须将这些标注作为待核对的限制，不要凭名字直接归因。
- SDK 的 `sdk/c/canopus_module_entry.h` 说明 Band 11 自定义 loader 构造函数通过 `ctx->services->module_register` 注册 descriptor；Band 10 Pro stock-modlib 则走 CMR1 文件描述符注册。检查两台设备时要分别遵守不同 loader 路径。
- Supervisor loader 代码位于 Canopus checkout 的 `manager/service/canopus_supervisor_platform.c`，状态/激活错误码处理位于 `manager/service/canopus_supervisor.c`。需确认状态页 `err -1` 对应的是 loader、注册、activate 还是后续发布阶段；不要只根据同一个数值推测。

## 最近改动的范围

- 最近提交 `4e96998b Fix Band 10 Pro module activation` 调整了共享 `band.rs`：Connect 变成可选能力、定时器/监听按能力创建，并更改 staged launcher 注册调用及状态查询。提交标题和主要动机是 Band 10 Pro 激活兼容。
- 因为 `band.rs` 共用，这些源代码改动会进入 Band 11 的构建；但 Band 11 真机版本 47 仍报 `err -1`，所以它们没有解决已观察到的 Band 11 故障。
- 版本 47 的包也包含先前的 bitmap/resource 压缩相关代码。包校验通过不代表真机解码、FS 映射及 LVGL image source 行为正常。
- 当前工作区有用户未提交改动，尤其是 `Canopus*.toml`、`aeris.config.toml`、品牌和界面文件，以及新加的雨云资源。**先检查 `git status` 和 diff；不要覆盖、回滚或顺手清理这些改动。** 本文之外不要改动与修复无关的界面/品牌工作。

## 建议排查顺序

1. 先确定第 47 版 Band 11 `err -1` 来源于哪个阶段：ELF load/relocation、constructor/descriptor register、prepare、activate 或 staged app publish。检查 Supervisor 是否将各阶段结果合并写入同一 `activation_error`；如是，找出可利用的现存结构化事件或测试钩子来切分阶段。
2. 独立审查 Band 11 `.179` ELF 的目标属性、实际 relocation/import 集、构造器、descriptor ABI/大小/flags、`target_id` 与 loader profile。特别核对 verifier 是否有任何规则只是静态候选而非硬件 loader 已验证。
3. 分析 `activate` 里能精确返回 `-1` 的调用，并与 Band 11 时间/Connect 服务表实现对照。不要把 `query()` 自身的错误返回误当成激活错误。
4. 对 Band 10 Pro 黑屏，确认 launcher `create` 是否触发、`Screen::mount` 走到哪一项失败、资源检查/FS 解压/位图注册是否成功、页面对象是否可见且有背景。利用现有 host/emulator 测试和包内容检查缩小范围；若没有目标端证据，明确说清尚缺的阶段字段。
5. 只有找到有证据支持的根因后才改代码。遵守该模块每轮递增 `version_code` 并分别构建 release 包；跑相关测试、target verifier 与包校验。若仍不能定位，不做猜测性兼容改动，交代具体未决点及需要采集的最小诊断证据。

## 当前结论

目前尚未找到能证明两个故障根因的证据，也没有为这两台设备做新的源代码修复。Band 11 的 `err -1` 和 Band 10 Pro 的黑屏应作为两条独立问题线处理。
