# ASCII Art

用代码画的 ASCII 字符动画合集，Rust + [macroquad](https://github.com/not-fl3/macroquad)。

<p align="center"><img src="bloom/bloom.gif" alt="bloom 动画演示" width="600"></p>

## 作品

| 名字 | 说明 |
|---|---|
| [bloom](bloom/) 🌸 | 一朵 3D 的粉色花，从一个光点长大、盛开，再一边旋转一边被风吹散成字符 |

## 运行

在仓库根目录：

```bash
cargo run --release -p bloom
```

或者进到某个动画的目录里 `cargo run --release`。

## 新增一个动画

```bash
cargo new <名字>
```

然后：

1. 在根目录 `Cargo.toml` 的 `members` 里加上 `"<名字>"`。
2. 在 `<名字>/Cargo.toml` 的 `[dependencies]` 里写 `macroquad.workspace = true`。
3. 在上面的作品表里加一行。

所有动画共用一个 `target/` 编译目录，依赖只编译一次。
