//! Bloom —— 用 ASCII 字符画一朵会开放、又会被风吹散的花。
//!
//! 整体思路：
//! 1. 用参数方程生成一朵 3D 的花（多层花瓣 + 花蕊）。
//! 2. 每一帧把花旋转、投影到屏幕上，落进一张"字符网格"里（带深度缓冲）。
//! 3. 根据光照算出每个格子的亮度，亮度 → 字符（越亮越密），颜色 → 真彩色。
//! 4. 盛开之后，把网格里每个字符变成粒子，被风一点点吹走。

use macroquad::prelude::*;
use macroquad::rand::{gen_range, srand};
use std::f32::consts::TAU;

/// 亮度从暗到亮对应的字符
const RAMP: &[u8] = b".,:-=+*oxaO#%&@";
const FONT_SIZE: u16 = 14;

// ---------- 时间线（秒） ----------
const T_SEED: f32 = 1.2; // 种子：中心一个小光点
const T_BLOOM: f32 = 4.2; // 生长、开放
const T_HOLD: f32 = 2.6; // 盛开停留
const T_SCATTER: f32 = 5.0; // 边旋转边被风吹散
const T_DISSOLVE: f32 = 3.0; // 其中花朵本体完全溶解所需时间（之后只剩飘着的粒子）
const T_REST: f32 = 0.8; // 空白，然后重来
const CYCLE: f32 = T_SEED + T_BLOOM + T_HOLD + T_SCATTER + T_REST;
const SCATTER_AT: f32 = T_SEED + T_BLOOM + T_HOLD;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

// ======================================================================
// 花的结构
// ======================================================================

/// 一层花瓣的参数
struct Layer {
    count: usize, // 这一层有几片
    len: f32,     // 花瓣长度
    width: f32,   // 花瓣半宽（相对长度）
    open: f32,    // 完全开放时与花轴的夹角（弧度）
    closed: f32,  // 花苞时的夹角
    cup: f32,     // 横向内卷（像勺子）
    curl: f32,    // 纵向弯曲：正 = 向内抱，负 = 向外翻
    delay: f32,   // 开放延迟，外层先开
}

/// 单片花瓣（带一点随机，让每朵花都不一样）
struct Petal {
    layer: usize,
    phi: f32, // 绕花轴的方位角
    len_mul: f32,
    tilt_jit: f32,
    seed: f32,
}

struct Stamen {
    dir: Vec3,
    len: f32,
}

struct Flower {
    layers: Vec<Layer>,
    petals: Vec<Petal>,
    stamens: Vec<Stamen>,
}

impl Flower {
    fn new() -> Self {
        let layers = vec![
            // 外层大而外翻，越往里越小、越竖、越向内抱 —— 像山茶 / 牡丹一样饱满
            Layer { count: 5, len: 1.00, width: 0.80, open: 1.28, closed: 0.22, cup: 0.50, curl: -0.35, delay: 0.00 },
            Layer { count: 6, len: 0.92, width: 0.72, open: 1.10, closed: 0.20, cup: 0.55, curl: -0.25, delay: 0.06 },
            Layer { count: 7, len: 0.84, width: 0.66, open: 0.93, closed: 0.18, cup: 0.60, curl: -0.15, delay: 0.12 },
            Layer { count: 7, len: 0.75, width: 0.62, open: 0.77, closed: 0.15, cup: 0.65, curl: -0.05, delay: 0.18 },
            Layer { count: 8, len: 0.66, width: 0.58, open: 0.61, closed: 0.12, cup: 0.70, curl: 0.05, delay: 0.24 },
            Layer { count: 8, len: 0.56, width: 0.55, open: 0.46, closed: 0.10, cup: 0.75, curl: 0.12, delay: 0.30 },
            Layer { count: 7, len: 0.46, width: 0.55, open: 0.32, closed: 0.08, cup: 0.80, curl: 0.20, delay: 0.36 },
            Layer { count: 6, len: 0.36, width: 0.55, open: 0.20, closed: 0.06, cup: 0.80, curl: 0.30, delay: 0.42 },
        ];

        let mut petals = Vec::new();
        for (li, l) in layers.iter().enumerate() {
            // 每层错开一个"黄金角"，花瓣就不会叠在一条线上
            let offset = li as f32 * 2.39996 + gen_range(0.0, TAU);
            for k in 0..l.count {
                petals.push(Petal {
                    layer: li,
                    phi: offset + k as f32 * TAU / l.count as f32 + gen_range(-0.10, 0.10),
                    len_mul: gen_range(0.92, 1.06),
                    tilt_jit: gen_range(-0.07, 0.07),
                    seed: gen_range(0.0, 100.0),
                });
            }
        }

        let stamens = (0..48)
            .map(|_| {
                let th = gen_range(0.05f32, 0.6);
                let ph = gen_range(0.0f32, TAU);
                Stamen {
                    dir: vec3(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin()),
                    len: gen_range(0.16, 0.30),
                }
            })
            .collect();

        Self { layers, petals, stamens }
    }
}

/// 花瓣曲面：u ∈ [0,1] 从花心到花瓣尖，v ∈ [-1,1] 从左边缘到右边缘。
/// 花轴是 +Y。`bl` 是这一层的开放程度 (0..1)。
fn petal_local(l: &Layer, p: &Petal, bl: f32, u: f32, v: f32) -> Vec3 {
    let theta = lerp(l.closed, l.open, bl) + p.tilt_jit;
    let len = l.len * p.len_mul;
    let (sp, cp) = p.phi.sin_cos();
    let (st, ct) = theta.sin_cos();

    let d = vec3(st * cp, ct, st * sp); // 沿花瓣长度方向
    let s = vec3(-sp, 0.0, cp); // 沿花瓣宽度方向
    let n_in = s.cross(d); // 花瓣内侧（朝向花心）的法线

    // 宽度轮廓：两头圆、中间宽，像椭圆
    let w = (1.0 - (2.0 * u.powf(0.7) - 1.0).powi(2)).max(0.0).sqrt();
    let half_w = l.width * len * w;

    let curl = lerp(0.25, l.curl, bl); // 花苞时向内抱，开了以后按层设定
    let cup = l.cup * lerp(1.3, 1.0, bl);
    let ruffle = 0.025 * len * (v * 7.0 + p.seed).sin() * u * u; // 边缘的小波浪

    let lift = cup * v * v * half_w + curl * u * u * len + ruffle;
    d * (u * len) + s * (v * half_w) + n_in * lift
}

// ======================================================================
// 字符网格（带深度缓冲）
// ======================================================================

#[derive(Clone, Copy, Default)]
struct Cell {
    lit: bool,
    depth: f32,
    bright: f32,
    col: Vec3,
    core: bool, // 是否属于花蕊（飘散时最后离开）
    id: u16,    // 属于哪一片花瓣（用来画花瓣之间的分界线）
    spawn: bool, // 这一帧刚刚"脱落"，要变成粒子飞走
    vel: Vec2,   // 脱落时随旋转带出的速度（像素/秒）
}

/// 每个采样点一个固定的伪随机数（0..1），保证每帧同一个点的值不变
fn hash3(a: f32, b: f32, c: f32) -> f32 {
    ((a * 12.9898 + b * 78.233 + c * 37.719).sin() * 43758.547).fract().abs()
}

/// 溶解参数：`cut.0` 之前已经脱落的点不再画；落在 `[cut.0, cut.1)` 的点这一帧脱落变成粒子
#[derive(Clone, Copy)]
struct Dissolve {
    cut: (f32, f32),
    spin_rate: f32,
}

struct Grid {
    cols: usize,
    rows: usize,
    cw: f32,
    ch: f32,
    cells: Vec<Cell>,
}

impl Grid {
    fn new(w: f32, h: f32, cw: f32, ch: f32) -> Self {
        let cols = (w / cw) as usize + 1;
        let rows = (h / ch) as usize + 1;
        Self { cols, rows, cw, ch, cells: vec![Cell::default(); cols * rows] }
    }

    fn clear(&mut self) {
        for c in self.cells.iter_mut() {
            c.lit = false;
        }
    }

    /// 把一个点画进网格：同一格里只保留离观察者最近的点
    #[allow(clippy::too_many_arguments)]
    fn plot(&mut self, x: f32, y: f32, depth: f32, bright: f32, col: Vec3, core: bool, id: u16, spawn: bool, vel: Vec2) {
        if x < 0.0 || y < 0.0 {
            return;
        }
        let (cx, cy) = ((x / self.cw) as usize, (y / self.ch) as usize);
        if cx >= self.cols || cy >= self.rows {
            return;
        }
        let c = &mut self.cells[cy * self.cols + cx];
        if !c.lit || depth > c.depth {
            *c = Cell { lit: true, depth, bright, col, core, id, spawn, vel };
        }
    }
}

// ======================================================================
// 视角：旋转 + 透视投影
// ======================================================================

#[derive(Clone, Copy)]
struct View {
    spin: f32,  // 绕花轴自转
    tilt: f32,  // 花朝观察者倾斜
    scale: f32, // 像素缩放
    cx: f32,
    cy: f32,
}

impl View {
    fn apply(&self, p: Vec3) -> Vec3 {
        let (s, c) = self.spin.sin_cos();
        let (x1, z1) = (p.x * c + p.z * s, -p.x * s + p.z * c);
        let (st, ct) = self.tilt.sin_cos();
        vec3(x1, p.y * ct - z1 * st, p.y * st + z1 * ct)
    }

    fn project(&self, q: Vec3) -> Vec2 {
        let persp = 3.5 / (3.5 - q.z);
        vec2(self.cx + q.x * self.scale * persp, self.cy - q.y * self.scale * persp)
    }
}

// ======================================================================
// 渲染花朵
// ======================================================================

/// `bloom`: 开放进度；`whiten`: 往白色偏多少（种子阶段是白色光点）；`floor`: 最低亮度；
/// `dis`: 溶解状态（None = 还没开始消散）
fn render_flower(f: &Flower, g: &mut Grid, v: &View, bloom: f32, whiten: f32, floor: f32, dis: Option<Dissolve>) {
    // 稍微多转一点的视角，用来算出每个点随旋转的屏幕速度
    let v2 = View { spin: v.spin + 0.01, ..*v };
    let nl = f.layers.len() as f32 - 1.0;

    // 判断一个点（局部坐标 local，屏幕位置 s，溶解序 rel）的状态：
    // None = 已经脱落不再画；Some((这一帧是否脱落, 甩出速度))
    let state = |local: Vec3, s: Vec2, rel: f32| -> Option<(bool, Vec2)> {
        match dis {
            None => Some((false, Vec2::ZERO)),
            Some(d) if rel < d.cut.0 => None,
            Some(d) if rel < d.cut.1 => {
                let vel = (v2.project(v2.apply(local)) - s) * (d.spin_rate / 0.01);
                Some((true, vel))
            }
            Some(_) => Some((false, Vec2::ZERO)),
        }
    };

    let light = vec3(-0.35, 0.30, 0.89).normalize(); // 光从左上前方来（偏正面）
    let half = (light + vec3(0.0, 0.0, 1.0)).normalize();

    let c_base = vec3(0.48, 0.03, 0.22); // 花心深洋红
    let c_mid = vec3(0.96, 0.26, 0.56); // 玫瑰粉
    let c_tip = vec3(1.0, 0.64, 0.82); // 花瓣尖淡粉
    let c_white = vec3(1.0, 0.93, 0.96);
    let e = 0.012;

    for (pid, p) in f.petals.iter().enumerate() {
        let l = &f.layers[p.layer];
        let bl = smoothstep(l.delay, l.delay + 0.55, bloom);

        // 采样密度随屏幕尺寸变化，保证网格里没有空洞
        let len_px = l.len * p.len_mul * v.scale;
        let nu = (len_px / g.cw * 1.8).clamp(3.0, 150.0) as usize;
        let nv = (len_px * l.width * 2.0 / g.cw * 1.8).clamp(3.0, 150.0) as usize;

        for iu in 0..=nu {
            let u = 0.005 + 0.99 * iu as f32 / nu as f32;
            for iv in 0..=nv {
                let vv = (iv as f32 / nv as f32 * 2.0 - 1.0) * 0.98;

                // 溶解顺序：外层先、花瓣尖先，再加一点随机，让边缘参差不齐
                let rel = 0.45 * (1.0 - p.layer as f32 / nl) + 0.3 * (1.0 - u) + 0.25 * hash3(pid as f32, u, vv);
                let local = petal_local(l, p, bl, u, vv);
                let s = v.project(v.apply(local));
                let Some((spawn, vel)) = state(local, s, rel) else { continue };

                // 用相邻两点差分求法线
                let p0 = v.apply(local);
                let pu = v.apply(petal_local(l, p, bl, u + e, vv));
                let pv = v.apply(petal_local(l, p, bl, u, vv + e));
                let n_out = (pu - p0).cross(pv - p0).normalize_or_zero();
                let back = n_out.z > 0.0; // 看到的是花瓣背面
                let n = if back { n_out } else { -n_out };

                // 光照：漫反射 + 高光 + 越靠花心越暗（模拟遮挡）
                // half-Lambert：暗部不会死黑，过渡更柔和
                let diff = 0.2 + 0.8 * (n.dot(light) * 0.5 + 0.5).powi(2);
                let spec = n.dot(half).max(0.0).powf(28.0);
                let ao = lerp(0.55, 1.0, smoothstep(0.0, 0.6, u)) * (1.0 - 0.03 * p.layer as f32);
                let mut b = diff * ao + 0.35 * spec * u;
                if back {
                    b *= 0.85;
                }
                let b = b.max(floor);

                // 基础色：花心深 → 花瓣尖浅
                let mut hue = c_base.lerp(c_mid, smoothstep(0.0, 0.55, u));
                hue = hue.lerp(c_tip, smoothstep(0.55, 1.0, u) * 0.6 + vv.abs().powi(4) * 0.25);
                // 明暗也改变颜色：暗部偏紫红，亮部偏粉白，比单纯变暗更有体积感
                let shadow = hue * vec3(0.30, 0.18, 0.42);
                let highlight = hue.lerp(vec3(1.0, 0.9, 0.95), 0.2);
                let mut col = shadow.lerp(highlight, b.clamp(0.0, 1.0).powf(0.8));
                col = col.lerp(c_white, whiten) + Vec3::splat(spec * 0.35);

                g.plot(s.x, s.y, p0.z, b, col, false, pid as u16, spawn, vel);
            }
        }
    }

    // ---------- 花蕊 ----------
    let sg = smoothstep(0.35, 0.9, bloom);
    if sg <= 0.0 {
        return;
    }
    let c_fil = vec3(1.0, 0.9, 0.55) * 0.8;
    let c_anther = vec3(1.0, 0.78, 0.18);
    let c_core = vec3(0.85, 0.62, 0.12);

    // 中心的小圆顶（斐波那契球面采样，均匀且每帧稳定）
    let nc = 140;
    for i in 0..nc {
        let y = 1.0 - (i as f32 + 0.5) / nc as f32;
        let r = (1.0 - y * y).sqrt();
        let a = i as f32 * 2.39996;
        let n_local = vec3(r * a.cos(), y, r * a.sin());
        let local = n_local * 0.07 * sg;
        let q = v.apply(local);
        let s = v.project(q);
        // 花蕊最后脱落
        let Some((spawn, vel)) = state(local, s, 0.9 + 0.1 * hash3(i as f32, 1.0, 2.0)) else { continue };
        let b = (0.35 + 0.65 * v.apply(n_local).dot(light).max(0.0)).max(floor);
        g.plot(s.x, s.y, q.z, b, c_core * (0.4 + 0.8 * b), true, u16::MAX, spawn, vel);
    }

    // 花丝 + 顶端的花药
    let steps = 16;
    for (k, st) in f.stamens.iter().enumerate() {
        for j in 1..=steps {
            let t = j as f32 / steps as f32;
            let local = st.dir * st.len * sg * t;
            let q = v.apply(local);
            let s = v.project(q);
            let rel = 0.82 + 0.1 * (1.0 - t) + 0.08 * hash3(k as f32, t, 3.0);
            let Some((spawn, vel)) = state(local, s, rel) else { continue };
            if j == steps {
                g.plot(s.x, s.y, q.z + 0.01, 1.0, c_anther, true, u16::MAX, spawn, vel);
            } else {
                g.plot(s.x, s.y, q.z, 0.5, c_fil, true, u16::MAX, spawn, vel);
            }
        }
    }
}

/// 描边：如果某格的邻居属于另一片花瓣、而且在它前面，说明它在那片花瓣的边缘后面，
/// 把它压暗。这样一片片花瓣就能分开，像墨线一样。
fn outline(g: &mut Grid) {
    let (cols, rows) = (g.cols as i32, g.rows as i32);
    let mut dark = vec![false; g.cells.len()];
    for y in 0..rows {
        for x in 0..cols {
            let i = (y * cols + x) as usize;
            let c = g.cells[i];
            if !c.lit || c.core {
                continue;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= cols || ny >= rows {
                    continue;
                }
                let n = g.cells[(ny * cols + nx) as usize];
                if n.lit && n.id != c.id && n.depth - c.depth > 0.09 {
                    dark[i] = true;
                    break;
                }
            }
        }
    }
    for (c, d) in g.cells.iter_mut().zip(dark) {
        if d {
            c.bright *= 0.4;
            c.col *= 0.6;
        }
    }
}

fn draw_glyph(strs: &[String], x: f32, y: f32, ch: f32, bright: f32, col: Vec3, alpha: f32) {
    let idx = (bright.clamp(0.0, 1.0).powf(0.8) * (strs.len() - 1) as f32).round() as usize;
    draw_text_ex(
        &strs[idx],
        x,
        y + ch * 0.85,
        TextParams {
            font_size: FONT_SIZE,
            color: Color::new(col.x.min(1.0), col.y.min(1.0), col.z.min(1.0), alpha),
            ..Default::default()
        },
    );
}

fn draw_grid(g: &Grid, strs: &[String]) {
    for (i, c) in g.cells.iter().enumerate() {
        if c.lit && !c.spawn {
            let x = (i % g.cols) as f32 * g.cw;
            let y = (i / g.cols) as f32 * g.ch;
            draw_glyph(strs, x, y, g.ch, c.bright, c.col, 1.0);
        }
    }
}

// ======================================================================
// 粒子：风把字符吹走
// ======================================================================

struct Particle {
    pos: Vec2,
    vel: Vec2,
    bright: f32,
    col: Vec3,
    age: f32,
    life: f32,
    seed: f32,
}

/// 把这一帧刚脱落的格子变成粒子：它们带着旋转的速度被甩出去
fn spawn_particles(g: &Grid, out: &mut Vec<Particle>) {
    for (i, c) in g.cells.iter().enumerate() {
        if c.lit && c.spawn {
            out.push(Particle {
                pos: vec2((i % g.cols) as f32 * g.cw, (i / g.cols) as f32 * g.ch),
                vel: c.vel * 0.8 + vec2(gen_range(10.0, 60.0), gen_range(-30.0, 15.0)),
                bright: c.bright,
                col: c.col,
                age: 0.0,
                life: if c.core { gen_range(1.4, 2.0) } else { gen_range(1.1, 1.9) },
                seed: gen_range(0.0, 1.0),
            });
        }
    }
}

/// 更新并绘制粒子；`ts` 只用来让湍流随时间变化
fn update_draw_particles(ps: &mut Vec<Particle>, ts: f32, dt: f32, ch: f32, strs: &[String]) {
    ps.retain_mut(|p| {
        p.age += dt;
        let k = p.age / p.life;
        if k >= 1.0 {
            return false;
        }
        // 风：主要向右，加一点向上，再叠加正弦"湍流"让轨迹打卷
        let ax = 380.0 * (0.6 + 0.4 * (p.seed * 7.3).sin().abs())
            + 80.0 * (p.pos.y * 0.018 + ts * 2.1 + p.seed * 6.0).sin();
        let ay = -70.0 + 70.0 * (p.pos.x * 0.014 + ts * 1.7 + p.seed * 4.0).cos();
        p.vel += vec2(ax, ay) * dt;
        p.vel *= 1.0 - 0.5 * dt;
        p.pos += p.vel * dt;

        // 越飘越淡，字符也越来越稀
        let alpha = (1.0 - k).powf(1.3);
        draw_glyph(strs, p.pos.x, p.pos.y, ch, p.bright * (1.0 - 0.75 * k), p.col, alpha);
        true
    });
}

// ======================================================================
// 主循环
// ======================================================================

fn window_conf() -> Conf {
    Conf {
        window_title: "Bloom".to_owned(),
        window_width: 1000,
        window_height: 760,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    srand(macroquad::miniquad::date::now() as u64);

    let strs: Vec<String> = RAMP.iter().map(|&c| (c as char).to_string()).collect();
    let cw = measure_text("@", None, FONT_SIZE, 1.0).width.ceil().max(5.0);
    let ch = (FONT_SIZE as f32 * 0.86).ceil();

    // 截图模式：cargo run --release -- --shots 2,5,9  会在这些时刻保存 PNG 后退出
    let args: Vec<String> = std::env::args().collect();
    let mut shots: Vec<f32> = args
        .iter()
        .position(|a| a == "--shots")
        .and_then(|i| args.get(i + 1))
        .map(|s| s.split(',').filter_map(|x| x.trim().parse().ok()).collect())
        .unwrap_or_default();
    shots.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let shot_mode = !shots.is_empty();

    let mut flower = Flower::new();
    let mut grid = Grid::new(screen_width(), screen_height(), cw, ch);
    let mut particles: Vec<Particle> = Vec::new();
    let mut t = 0.0f32; // 本轮循环内的时间
    let mut clock = 0.0f32; // 总时间
    let mut paused = false;

    loop {
        if is_key_pressed(KeyCode::Escape) {
            break;
        }
        if is_key_pressed(KeyCode::Space) {
            paused = !paused;
        }
        if is_key_pressed(KeyCode::R) {
            t = 0.0;
            particles.clear();
            flower = Flower::new();
        }

        let dt = if shot_mode {
            1.0 / 60.0
        } else if paused {
            0.0
        } else {
            get_frame_time().min(1.0 / 30.0)
        };
        let prev_clock = clock;
        clock += dt;
        t += dt;
        if t >= CYCLE {
            // 新的一轮：换一朵新的花
            t -= CYCLE;
            particles.clear();
            flower = Flower::new();
        }

        let (sw, sh) = (screen_width(), screen_height());
        if grid.cols != (sw / cw) as usize + 1 || grid.rows != (sh / ch) as usize + 1 {
            grid = Grid::new(sw, sh, cw, ch);
        }

        clear_background(BLACK);

        let ts = t - SCATTER_AT; // 消散开始后的时间（负数 = 还没开始）
        if ts < T_DISSOLVE {
            let raw = ((t - T_SEED) / T_BLOOM).clamp(0.0, 1.0);
            let bloom = smoothstep(0.0, 1.0, raw);
            let size = lerp(0.035, 1.0, 1.0 - (1.0 - raw).powi(3));
            let whiten = 1.0 - smoothstep(0.0, 0.35, raw);
            let pulse = if t < T_SEED { 0.75 + 0.25 * (t * 6.0).sin() } else { 0.0 };

            // 消散时越转越快：额外角度 0.18·ts²，对应角速度 0.22 + 0.36·ts
            let extra = if ts > 0.0 { 0.18 * ts * ts } else { 0.0 };
            let spin_rate = 0.22 + if ts > 0.0 { 0.36 * ts } else { 0.0 };
            let dis = (ts >= 0.0).then(|| Dissolve {
                cut: (((ts - dt) / T_DISSOLVE).max(0.0), ts / T_DISSOLVE),
                spin_rate,
            });

            let view = View {
                spin: clock * 0.22 + extra,
                tilt: 0.82 + 0.04 * (clock * 0.6).sin(),
                scale: sw.min(sh) * 0.36 * size,
                cx: sw * 0.5,
                cy: sh * 0.54,
            };
            grid.clear();
            render_flower(&flower, &mut grid, &view, bloom, whiten * 0.85, pulse.max(whiten * 0.6), dis);
            outline(&mut grid);
            draw_grid(&grid, &strs);
            if dis.is_some() {
                spawn_particles(&grid, &mut particles);
            }
        }
        update_draw_particles(&mut particles, ts.max(0.0), dt, ch, &strs);

        if shot_mode {
            while let Some(&s) = shots.first() {
                if prev_clock < s && clock >= s {
                    // 读回的帧缓冲是上下颠倒的，翻转后再保存
                    let mut img = get_screen_data();
                    let row = img.width as usize * 4;
                    let flipped: Vec<u8> = img.bytes.chunks(row).rev().flatten().copied().collect();
                    img.bytes = flipped;
                    img.export_png(&format!("shot_{:05.2}.png", s));
                    shots.remove(0);
                } else {
                    break;
                }
            }
            if shots.is_empty() {
                break;
            }
        } else {
            draw_text("SPACE pause   R restart   ESC quit", 12.0, sh - 12.0, 16.0, Color::new(1.0, 1.0, 1.0, 0.18));
        }

        next_frame().await;
    }
}
