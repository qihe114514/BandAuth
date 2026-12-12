# BandAuth 管理器 1.0.0


BandAuth 管理器是手环端 BandAuth 的配套插件。它不单独生成验证码：导入完成后，验证码由手环模块生成和显示。

1. 按型号安装对应的 BandAuth 模块，再在 AstroBox 连接手环并启用插件。手环 10 Pro 和手环 11 的安装包不可互换。本次不提供 REDMI Watch 6 的安装包。
2. 点「添加 TOTP」，粘贴 `otpauth://` 链接或选取备份文件。支持 Google Authenticator 单批次迁移、Aegis 明文 JSON 和 2FAS 明文 JSON。导入会跳过与手环或本批次重复的条目，不会删除原有条目。手环最多保存 32 条。
3. 在「读取手环数据」中管理条目。点「排序」，用上下箭头调整后保存；也可以多选并批量删除。可识别的品牌图标会同步到手环；找不到图标时显示服务名首字。

**隐私提醒：** 手环密钥文件为明文，手环同步协议本身不提供加密。请妥善保管设备、导入链接和备份文件，不要将真实密钥或验证码截图提交到 GitHub。

## 手环模块下载

- [小米手环 10 Pro · 3.101.043](https://raw.githubusercontent.com/qihe114514/BandAuth/refs/heads/astrobox-release/modules/BandAuth-10Pro-1.0.0.canopus)
- [小米手环 11 · 4.100.179](https://raw.githubusercontent.com/qihe114514/BandAuth/refs/heads/astrobox-release/modules/BandAuth-11-1.0.0.canopus)

插件品牌图标来源及许可见 [署名](dist/ATTRIBUTION.md) 和 [GPL 文本](dist/STRATUM-GPL-3.0.txt)。
