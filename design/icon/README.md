# Band TOTP · 刻钥

打开本目录的 `index.html` 查看完整设计稿：可单独看钥匙与底片、切换深浅衬底，并按实际用途比较三个尺寸。`previous.svg` 只作旧版对照，不参与导出。

## 图形规格

- **符号：** 对照了 Lucide 的圆头 `key-round` 与 [Tabler 的方头钥匙](https://github.com/tabler/tabler-icons/blob/main/icons/outline/key.svg)。前者与现有 ISC 素材同系列，圆头能容纳指针，不必再拼接第二个时钟。沿用 Lucide 0.468.0 的外轮廓，其余光学层、内盘和指针重新绘制，无前端运行时依赖。参考图仅作观察，不包含在导出的图标中。
- **网格：** 画布为直径 100 的正圆。符号使用 24 × 24 矢量坐标，外框占画布 72%，水平居中、向上光学校正 1%。表圈中心在 `(15.5, 8.5)`，外半径 6.17，内半径 4.16。内盘留足负空间，不写数字。
- **材质次序：** 墨蓝圆片 → 青蓝边缘光及两道曲面反射 → 宽约半片的方格遮罩 → 钥匙轮廓软影 → 冰白匙身与匙脊 → 略微下沉的圈影及表圈 → 暗镜面、琥珀指针与轴心。方格间距为直径的 8.5%，至 54% 处完全消失。没有动画，也不跟随设备时间。
- **色彩范围：** 品牌图标以墨蓝 `#122D50`、钴蓝 `#335FA1` 替代旧标的 `#00E3A4`；冰白 `#DCF6FF` 和琥珀 `#FFC487` 分属匙身与指针。此轮不改应用内交互状态色或第三方服务标志。

## 导出

在有 Chrome/Chromium、Python 3.9+、Pillow 10+ 的环境运行 `python3 design/icon/export.py`。可用 `CHROME` 指定可执行文件。只在设计阶段需要浏览器，不影响 Cargo 或手环运行。脚本从 HTML 的 `#export` / `#export-small` 两个透明画板超采样，再输出：

| 文件（仓库根目录起） | 用途 |
| --- | --- |
| `companion/icon.png` | 256 × 256，透明 RGBA，供 AstroBox 插件清单使用 |
| `watch/bandtotp/assets/bandtotp-mark-large.bin` | 92 × 92，保留细刻度、半幅网格，用于大号关于页 |
| `watch/bandtotp/assets/bandtotp-mark.bin` | 54 × 54，无网格、无刻度、加粗指针；插件标题栏也由此生成标图并显示为 24 px |

手环文件沿用项目的 LVGL ARGB8888 格式（12 字节头、像素字节顺序 BGRA、非预乘 alpha）。替换这两项即可，不要把网页、阴影滤镜或展示页的衬底打进手环。图形来源及许可见 `watch/bandtotp/assets/Lucide-ISC.md`。
