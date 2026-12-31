# BandAuth 管理器 1.1.0

在支持 API Level 5 和 CanopusConnect 的 AstroBox 中管理手环上的 TOTP 和 Steam Guard。验证码由手环生成，管理器只显示服务名称和图标。

[下载管理器 1.1.0](https://raw.githubusercontent.com/qihe114514/BandAuth/refs/heads/astrobox-release/BandAuth-1.1.0.abp) · [本版源码与构建方法](https://github.com/qihe114514/BandAuth/tree/1a9b8ff14093e2b9b88a6018f3194cf1ca4ebb56)

1. 按下方型号和固件安装 BandAuth 手环模块 1.0.0。已安装的用户可继续使用原模块。REDMI Watch 6 仅支持预览。
2. 在 AstroBox 中安装管理器，连接手环，点「读取手环数据」。同时连接多台设备时，选择目标手环。
3. 在「添加 TOTP」中粘贴 otpauth:// 链接或备份文本，再点「添加到手环」，也可点「选择文件」直接导入。支持 Google Authenticator 单批次迁移、Aegis 和 2FAS 明文备份，最大 512 KiB。导入会跳过重复条目，手环最多保存 32 条。
4. 点「排序」用箭头调整顺序，再点「保存排序」。点「多选」可批量删除，删除前会弹出确认框。读取列表时会补传缺少的服务图标。

**隐私提醒：** 手环密钥文件为明文，手环同步协议本身不提供加密。请妥善保管设备、导入链接和备份文件，不要将真实密钥或验证码截图提交到 GitHub。

## 手环模块下载

- [小米手环 10 Pro · 3.101.043](https://raw.githubusercontent.com/qihe114514/BandAuth/refs/heads/astrobox-release/modules/BandAuth-10Pro-1.0.0.canopus)
- [小米手环 11 · 4.100.179](https://raw.githubusercontent.com/qihe114514/BandAuth/refs/heads/astrobox-release/modules/BandAuth-11-1.0.0.canopus)

插件品牌图标来源及许可见 [署名](dist/ATTRIBUTION.md) 和 [GPL 文本](dist/STRATUM-GPL-3.0.txt)。

网页使用 [AstroBox Plugin SDK v5](https://github.com/AstralSightStudios/AstroBox-NG-Module-PluginSystem/tree/6910c2b12bc384f6603ac4b3f856460ec70859d6/sdk/v5)，参见 [SDK 许可](dist/AstroBox-SDK-LICENSE.txt)。
