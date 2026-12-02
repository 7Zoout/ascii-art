# Bloom 🌸

用 Rust + [macroquad](https://github.com/not-fl3/macroquad) 写的 ASCII 字符花朵动画：

一个小光点 → 长成一朵 3D 的粉色花 → 盛开 → 一边旋转一边被风吹散成字符粒子 → 循环。

<p align="center"><img src="bloom.gif" alt="bloom 动画演示" width="600"></p>

## 运行

```bash
cargo run --release
```

| 按键 | 作用 |
|---|---|
| Space | 暂停 / 继续 |
| R | 重新开始（换一朵新花） |
| Esc | 退出 |

截图模式：在指定秒数保存 PNG 后退出

```bash
cargo run --release -- --shots 3,6.5,10
```

## 原理

1. 用参数方程生成多层花瓣 + 花蕊组成的 3D 花。
2. 每帧旋转、透视投影到字符网格（带深度缓冲）。
3. half-Lambert 光照算亮度，亮度映射到字符 `.,:-=+*oxaO#%&@`，颜色用真彩色。
4. 消散时每个点按固定顺序脱落，带着旋转速度变成粒子，被风和湍流吹走。
