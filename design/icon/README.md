# Band TOTP · 腕码

打开本目录的 `index.html` 查看设计母版，可切换深浅衬底，并排比较 92、54、24 px。`previous.svg` 是留档的旧绿色标记，不参与导出。

## 图形规格

- **符号：** 一枚斜放的腕带。右边保留穿腕的开口，左边的短屏显示三个点，表示「在腕上读码」，不代表验证码长度或实时状态。轮廓直接用矢量路径描述，无字体依赖。
- **色彩：** 圆底由墨水蓝 `#506BBC` 过渡到 `#29377D`，米白外带与灰蓝内衬分开，屏幕用深靛蓝。圆内图形全部不透明，不用玻璃描边、反光线或投影。
- **缩小：** 在 128 单位的画布中，小标把屏幕点的半径由 2.7 增至 3.2，中心间距由 8 增至 9，优先保留屏幕和带环的区分。圆外透明。

## 导出

在有 Chrome/Chromium、Python 3.9+、Pillow 10+ 的环境运行 `python3 design/icon/export.py`。可用 `CHROME` 指定可执行文件。只在设计阶段需要浏览器，不影响 Cargo 或手环运行。脚本从 HTML 的 `#export` / `#export-small` 两个透明画板超采样，再输出：

| 文件（仓库根目录起） | 用途 |
| --- | --- |
| `companion/icon.png` | 256 × 256，透明 RGBA，供 AstroBox 插件清单使用 |
| `watch/bandtotp/assets/bandtotp-mark-large.bin` | 92 × 92，标准腕带，用于大号关于页 |
| `watch/bandtotp/assets/bandtotp-mark.bin` | 54 × 54，放大码点并拉开点距；插件标题栏也由此生成标图并显示为 24 px |

手环文件沿用项目的 LVGL ARGB8888 格式（12 字节头、像素字节顺序 BGRA、非预乘 alpha）。只导出图标，不把展示页衬底打进手环。
