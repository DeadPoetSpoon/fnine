# FNine / 四九

[English README](../README.md) · [中文 README](../README_zh.md)

FNine comes from four nine (四九), the book attendant in *The Butterfly Lovers* (《梁山伯与祝英台》). Four upright strokes suggest book spines, joined by a continuous base. On the right, an enclosed counter and returning tail form an abstract 9. The number of uprights echoes 四; the loop makes nine recognizable without spelling the Chinese characters. Steady geometric strokes convey a dependable family bookshelf.

FNine 取名自《梁山伯与祝英台》中的书童四九，取其忠厚、憨直之意。四道竖向笔画暗示书脊，由连续底线收为整体；右侧的封闭留白环与回转尾线构成抽象的数字 9。竖线数量呼应“四”，留白环加强“九”的辨识度，不直接书写汉字，以平稳的几何形态表达可靠的家庭书架。

| Token / 色彩 | Value / 色值 | Use / 用途 |
| --- | --- | --- |
| Ink green / 墨绿 | `#244B43` | App tile, theme color / 应用底色、主题色 |
| Warm white / 暖白 | `#F5F0E5` | Lettering, paper background / 字形、纸色背景 |

## Assets / 资源

| File / 文件 | Purpose / 用途 |
| --- | --- |
| [fnine.svg](../static/icons/fnine.svg) | Primary rounded app mark / 圆角主图标 |
| [fnine-monochrome.svg](../static/icons/fnine-monochrome.svg) | Transparent single-color mark / 透明底单色标记 |
| `icon-192.png`, `icon-512.png` | Regular PWA icons / 普通 PWA 图标 |
| `icon-192-maskable.png`, `icon-512-maskable.png` | Full-bleed PWA icons for platform masking / 供平台裁切的满底图标 |

SVG sources use paths and a background rectangle, with no text elements, external fonts, gradients, or raster images. The monochrome source uses `currentColor` (default ink green); inline SVG can inherit a surrounding color. When embedding it as an image, set its root color for an alternate version. Use the warm-white lettering on a dark background and the green lettering on a light background.

SVG 由路径及背景矩形组成，不含文字元素、外部字体、渐变或位图。单色源使用 `currentColor`，默认墨绿；内联时可继承文字颜色，通过图片引用时可修改根色值导出其他版本。深色背景使用暖白字形，浅色背景使用墨绿字形。

The essential mark, including stroke extents, stays inside the central circle with radius 40% of the canvas width. Maskable assets use a solid green background without pre-rounded corners. Keep the mark's proportions, open spaces, and stroke rhythm; do not add textures or shadows.

图形及笔画边缘位于画布中心、半径为宽度 40% 的安全圆内。maskable 图标使用满幅墨绿底，不预先裁圆角。保留原比例、开放留白与笔画节奏，不添加纹理、阴影。

## Generate / 生成

```sh
npm ci
npm run icons
npm run icons:preview
```

`@resvg/resvg-js` is a development dependency only. Rendering is deterministic and requires no system font. Edit the path-based SVG sources, render PNGs, and commit the sources and generated app assets together. The optional preview writes `target/brand-preview.png` for visual inspection of 16/32/192/512 px icons, light/dark backgrounds, monochrome marks, and circular masking; it is not a runtime asset.

`@resvg/resvg-js` 仅为开发依赖，确定性渲染且不依赖系统字体。编辑路径源文件后重新生成 PNG，将源文件和应用资源一同提交。可选预览写入 `target/brand-preview.png`，用于检查 16／32／192／512 像素、深浅背景、单色和圆形裁切，不属于运行时资源。

Use **FNine** for the product name. Keep `fnine`, `FNINE_*`, route names, data keys, and existing identifiers unchanged for compatibility.

产品展示名使用 **FNine**；命令 `fnine`、环境变量 `FNINE_*`、路径、数据键及已有标识保持兼容。
