# Band TOTP · 砂时

打开本目录的 `index.html` 查看设计母版，可切换深浅衬底，并排比较 92、54、24 px。`previous.svg` 是留档的旧绿色标记，不参与导出。

## 图形规格

- **符号：** 米白色沙漏向左倾斜 16°，表示验证码的有限使用时间，不表示实时剩余秒数。两处镂空刻出腔体和砂堆，上腔砂面近乎水平。正面保持纯色；以剪影的透明度生成两层朝右下的阴影，紧贴轮廓的窄影表现厚度，柔和的远影落在圆底和镂空内。
- **取色：** 采用 [Dima Braven / itmeo](https://itmeo.com/) 的 WebGradients [021 True Sunset](https://webgradients.com/gradient/021-pink-to-yellow-linear-gradient-css-background-true-sunset) 的两个色标：玫瑰粉 `#FA709A` 与琥珀黄 `#FEE140`。只引用色值；CSS 的径向渐变把黄色集中在右上，左侧以莓红压暗。白色细方格只在圆底左下露出一小片，向四周渐隐。
- **缩小：** 54 和 24 px 使用同一剪影，省去格纹和单颗落砂，保留两腔的空隙。圆外透明，无字体或远程素材依赖。

## 导出

在有 Chrome/Chromium、Python 3.9+、Pillow 10+ 的环境运行 `python3 design/icon/export.py`。可用 `CHROME` 指定可执行文件。只在设计阶段需要浏览器，不影响 Cargo 或手环运行。脚本从 HTML 的 `#export` / `#export-small` 两个透明画板超采样，再输出：

| 文件（仓库根目录起） | 用途 |
| --- | --- |
| `companion/icon.png` | 256 × 256，透明 RGBA，供 AstroBox 插件清单使用 |
| `watch/bandtotp/assets/bandtotp-mark-large.bin` | 92 × 92，标准沙漏，用于大号关于页 |
| `watch/bandtotp/assets/bandtotp-mark.bin` | 54 × 54，简化沙漏；插件标题栏也由此生成标图并显示为 24 px |

手环文件沿用项目的 LVGL ARGB8888 格式（12 字节头、像素字节顺序 BGRA、非预乘 alpha）。只导出图标，不把展示页衬底打进手环。

关于页的独立背景位图 `watch/bandtotp/assets/about-glow.bin` 由 `python3 design/icon/export_about_glow.py` 生成；使用相同的玫瑰粉和琥珀黄，向下渐隐为透明。
