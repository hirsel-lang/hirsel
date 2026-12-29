pub const CORPUS_MAGIC: u32 = 0x54484d43;
pub const NEGATIVE_MAGIC: u32 = 0x54484d4e;
pub const SEED: u64 = 0x54484d42;

pub const TIER_OPAQUE: u8 = 0;
pub const TIER_ALPHA: u8 = 1;
pub const TIER_LOWRES: u8 = 2;

pub const SHORT_HEADER: u8 = 0;
pub const ZERO_DIMENSION: u8 = 1;
pub const TRUNCATED_AC: u8 = 2;

pub const OPAQUE_COUNT: usize = 1024;
pub const ALPHA_COUNT: usize = 1024;
pub const LOWRES_COUNT: usize = 2048;
pub const TOTAL_IMAGES: usize = OPAQUE_COUNT + ALPHA_COUNT + LOWRES_COUNT;
pub const NEGATIVE_COUNT: usize = 128;

pub struct SynthImage {
    pub width: u32,
    pub height: u32,
    pub tier: u8,
    pub has_alpha: bool,
    pub rgba: Vec<u8>,
}

pub struct NegativeCase {
    pub class_id: u8,
    pub bytes: Vec<u8>,
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn next_u8(&mut self) -> u8 {
        (self.next() >> 56) as u8
    }

    fn next_f64(&mut self) -> f64 {
        ((self.next() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }
}

fn clamp_u8(v: f64) -> u8 {
    if v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        (v + 0.5) as u8
    }
}

fn rand_color(rng: &mut SplitMix64) -> [f64; 3] {
    [
        16.0 + rng.next_f64() * 223.0,
        16.0 + rng.next_f64() * 223.0,
        16.0 + rng.next_f64() * 223.0,
    ]
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn synth_opaque(rng: &mut SplitMix64, idx: usize) -> SynthImage {
    let (w, h) = match idx % 3 {
        0 => (100u32, 75u32),
        1 => (75u32, 100u32),
        _ => (100u32, 100u32),
    };
    let style = (idx / 3) % 4;
    let c0 = rand_color(rng);
    let c1 = rand_color(rng);
    let c2 = rand_color(rng);
    let c3 = rand_color(rng);
    let cx = 0.2 + rng.next_f64() * 0.6;
    let cy = 0.2 + rng.next_f64() * 0.6;
    let freq_x = 1.0 + rng.next_f64() * 3.0;
    let freq_y = 1.0 + rng.next_f64() * 3.0;
    let phase = rng.next_f64() * 6.283185307179586;
    let horizon = 0.3 + rng.next_f64() * 0.4;

    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    let inv_w = 1.0 / (w as f64);
    let inv_h = 1.0 / (h as f64);
    for y in 0..h {
        let fy = (y as f64 + 0.5) * inv_h;
        for x in 0..w {
            let fx = (x as f64 + 0.5) * inv_w;
            let jitter = ((rng.next() & 7) as f64) - 3.5;
            let rgb = match style {
                0 => {
                    let wave = 0.5 + 0.5 * (fx * freq_x + fy * freq_y + phase).sin();
                    [
                        lerp(lerp(c0[0], c1[0], fx), lerp(c2[0], c3[0], fy), wave),
                        lerp(lerp(c0[1], c1[1], fx), lerp(c2[1], c3[1], fy), wave),
                        lerp(lerp(c0[2], c1[2], fx), lerp(c2[2], c3[2], fy), wave),
                    ]
                }
                1 => {
                    let dx = fx - cx;
                    let dy = fy - cy;
                    let glow = (-((dx * dx + dy * dy) * 9.0)).exp();
                    let base = if fy < horizon {
                        let t = fy / horizon;
                        [lerp(c0[0], c1[0], t), lerp(c0[1], c1[1], t), lerp(c0[2], c1[2], t)]
                    } else {
                        let t = (fy - horizon) / (1.0 - horizon);
                        [lerp(c2[0], c3[0], t), lerp(c2[1], c3[1], t), lerp(c2[2], c3[2], t)]
                    };
                    [
                        lerp(base[0], 245.0, glow * 0.65),
                        lerp(base[1], 235.0, glow * 0.65),
                        lerp(base[2], 210.0, glow * 0.65),
                    ]
                }
                2 => {
                    let qx = if fx < cx { 0 } else { 1 };
                    let qy = if fy < cy { 0 } else { 1 };
                    let base = match (qx, qy) {
                        (0, 0) => c0,
                        (1, 0) => c1,
                        (0, 1) => c2,
                        _ => c3,
                    };
                    let shade = 0.8 + 0.25 * fx - 0.15 * fy;
                    [base[0] * shade, base[1] * shade, base[2] * shade]
                }
                _ => {
                    let dx = fx - cx;
                    let dy = fy - cy;
                    let dist = (dx * dx + dy * dy).sqrt().min(1.0);
                    let ring = (0.5 + 0.5 * (dist * freq_x * 6.0 + phase).cos()) * 0.35;
                    [
                        lerp(c0[0], c1[0], dist) + ring * (c2[0] - 128.0),
                        lerp(c0[1], c1[1], dist) + ring * (c2[1] - 128.0),
                        lerp(c0[2], c1[2], dist) + ring * (c2[2] - 128.0),
                    ]
                }
            };
            rgba.push(clamp_u8(rgb[0] + jitter));
            rgba.push(clamp_u8(rgb[1] + jitter));
            rgba.push(clamp_u8(rgb[2] + jitter));
            rgba.push(255);
        }
    }
    SynthImage {
        width: w,
        height: h,
        tier: TIER_OPAQUE,
        has_alpha: false,
        rgba,
    }
}

fn synth_alpha(rng: &mut SplitMix64, idx: usize) -> SynthImage {
    const SIZES: [(u32, u32); 8] = [
        (64, 64),
        (80, 64),
        (64, 80),
        (80, 80),
        (96, 72),
        (72, 96),
        (100, 75),
        (100, 100),
    ];
    let (w, h) = SIZES[idx % SIZES.len()];
    let style = (idx / SIZES.len()) % 4;
    let c0 = rand_color(rng);
    let c1 = rand_color(rng);
    let c2 = rand_color(rng);
    let cx = 0.38 + rng.next_f64() * 0.24;
    let cy = 0.38 + rng.next_f64() * 0.24;
    let rad = 0.24 + rng.next_f64() * 0.18;
    let soft = 0.04 + rng.next_f64() * 0.08;

    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    let inv_w = 1.0 / (w as f64);
    let inv_h = 1.0 / (h as f64);
    for y in 0..h {
        let fy = (y as f64 + 0.5) * inv_h;
        for x in 0..w {
            let fx = (x as f64 + 0.5) * inv_w;
            let jitter = ((rng.next() & 3) as f64) - 1.5;
            let (rgb, alpha) = match style {
                0 => {
                    let dx = fx - cx;
                    let dy = fy - cy;
                    let d = (dx * dx + dy * dy).sqrt();
                    let a = ((rad + soft - d) / soft).clamp(0.0, 1.0);
                    let t = (d / (rad + soft)).clamp(0.0, 1.0);
                    (
                        [lerp(c0[0], c1[0], t), lerp(c0[1], c1[1], t), lerp(c0[2], c1[2], t)],
                        a,
                    )
                }
                1 => {
                    let bx = (fx - cx).abs() - rad;
                    let by = (fy - cy).abs() - rad * 0.85;
                    let d_main = (bx.max(0.0).hypot(by.max(0.0))) + bx.max(by).min(0.0);
                    let a_main = ((0.06 - d_main) / soft).clamp(0.0, 1.0);
                    let sx = (fx - (cx + 0.05)).abs() - rad;
                    let sy = (fy - (cy + 0.06)).abs() - rad * 0.85;
                    let d_sh = (sx.max(0.0).hypot(sy.max(0.0))) + sx.max(sy).min(0.0);
                    let a_sh = (((0.10 - d_sh) / (soft * 2.0)).clamp(0.0, 1.0)) * 0.45;
                    let a = a_main.max(a_sh);
                    let mix = a_main;
                    (
                        [
                            lerp(24.0, lerp(c0[0], c1[0], fx), mix),
                            lerp(28.0, lerp(c0[1], c1[1], fy), mix),
                            lerp(36.0, lerp(c0[2], c1[2], (fx + fy) * 0.5), mix),
                        ],
                        a,
                    )
                }
                2 => {
                    let d0 = ((fx - cx).hypot(fy - cy) / (rad + 0.12)).clamp(0.0, 1.0);
                    let d1 = ((fx - (1.0 - cx)).hypot(fy - (1.0 - cy)) / (rad + 0.12)).clamp(0.0, 1.0);
                    let a0 = (1.0 - d0) * 0.85;
                    let a1 = (1.0 - d1) * 0.75;
                    let a = (a0 + a1 * (1.0 - a0)).clamp(0.0, 0.94);
                    let w0 = if a > 0.001 { a0 / (a0 + a1 + 1e-6) } else { 0.5 };
                    (
                        [
                            lerp(c1[0], c0[0], w0),
                            lerp(c1[1], c0[1], w0),
                            lerp(c1[2], c0[2], w0),
                        ],
                        a,
                    )
                }
                _ => {
                    let dx = fx - cx;
                    let dy = fy - cy;
                    let d = (dx * dx + dy * dy).sqrt();
                    let wave = 0.06 * (fx * 11.0 + fy * 7.0).sin();
                    let a = ((rad + wave + soft - d) / (soft * 1.4)).clamp(0.0, 1.0);
                    let inner = (fx * 0.6 + fy * 0.4).clamp(0.0, 1.0);
                    (
                        [
                            lerp(c0[0], c2[0], inner),
                            lerp(c0[1], c2[1], inner),
                            lerp(c0[2], c2[2], inner),
                        ],
                        a,
                    )
                }
            };
            rgba.push(clamp_u8(rgb[0] + jitter));
            rgba.push(clamp_u8(rgb[1] + jitter));
            rgba.push(clamp_u8(rgb[2] + jitter));
            rgba.push(clamp_u8(alpha * 255.0));
        }
    }
    // Guarantee non-opaque and non-empty alpha even for extreme random parameters
    rgba[3] = 0;
    let mid = ((h / 2) * w + (w / 2)) as usize * 4;
    if rgba[mid + 3] < 64 {
        rgba[mid + 3] = 220;
    }
    SynthImage {
        width: w,
        height: h,
        tier: TIER_ALPHA,
        has_alpha: true,
        rgba,
    }
}

fn synth_lowres(rng: &mut SplitMix64, idx: usize) -> SynthImage {
    const SIZES: [(u32, u32); 8] = [
        (16, 16),
        (20, 16),
        (16, 20),
        (24, 24),
        (32, 24),
        (24, 32),
        (28, 28),
        (32, 32),
    ];
    let (w, h) = SIZES[idx % SIZES.len()];
    let has_alpha = (idx & 1) == 1;
    let bg0 = rand_color(rng);
    let bg1 = rand_color(rng);
    let fg = rand_color(rng);
    let cx = 0.42 + rng.next_f64() * 0.16;
    let cy = 0.36 + rng.next_f64() * 0.18;

    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    let inv_w = 1.0 / (w as f64);
    let inv_h = 1.0 / (h as f64);
    for y in 0..h {
        let fy = (y as f64 + 0.5) * inv_h;
        for x in 0..w {
            let fx = (x as f64 + 0.5) * inv_w;
            let jitter = ((rng.next() & 3) as f64) - 1.5;
            let head_d = (fx - cx).hypot(fy - cy);
            let body_d = ((fx - cx) * 0.8).hypot((fy - (cy + 0.45)) * 1.1);
            let fg_mask = if head_d < 0.22 || body_d < 0.32 { 1.0 } else { 0.0 };
            let r = lerp(lerp(bg0[0], bg1[0], fy), fg[0], fg_mask * 0.85);
            let g = lerp(lerp(bg0[1], bg1[1], fx), fg[1], fg_mask * 0.85);
            let b = lerp(lerp(bg0[2], bg1[2], (fx + fy) * 0.5), fg[2], fg_mask * 0.85);
            let a = if has_alpha {
                let edge_d = (fx - 0.5).hypot(fy - 0.5);
                ((0.49 - edge_d) / 0.08).clamp(0.0, 1.0) * 255.0
            } else {
                255.0
            };
            rgba.push(clamp_u8(r + jitter));
            rgba.push(clamp_u8(g + jitter));
            rgba.push(clamp_u8(b + jitter));
            rgba.push(clamp_u8(a));
        }
    }
    if has_alpha {
        rgba[3] = 0;
        let mid = ((h / 2) * w + (w / 2)) as usize * 4;
        rgba[mid + 3] = 240;
    }
    SynthImage {
        width: w,
        height: h,
        tier: TIER_LOWRES,
        has_alpha,
        rgba,
    }
}

fn thumbhash_f64_tie_free(w: usize, h: usize, rgba: &[u8]) -> bool {
    let f32_hash = super::thumbhash::rgba_to_thumb_hash(w, h, rgba);
    let mut avg_r = 0.0f64;
    let mut avg_g = 0.0f64;
    let mut avg_b = 0.0f64;
    let mut avg_a = 0.0f64;
    let mut has_alpha = false;
    for px in rgba.chunks_exact(4) {
        if px[3] < 255 {
            has_alpha = true;
        }
        let alpha = px[3] as f64 / 255.0;
        avg_r += alpha / 255.0 * px[0] as f64;
        avg_g += alpha / 255.0 * px[1] as f64;
        avg_b += alpha / 255.0 * px[2] as f64;
        avg_a += alpha;
    }
    if avg_a > 0.0 {
        avg_r /= avg_a;
        avg_g /= avg_a;
        avg_b /= avg_a;
    }
    let l_limit = if has_alpha { 5 } else { 7 };
    let dim = w.max(h);
    let lx = ((2 * l_limit * w + dim) / (2 * dim)).max(1);
    let ly = ((2 * l_limit * h + dim) / (2 * dim)).max(1);
    let mut l = Vec::with_capacity(w * h);
    let mut p = Vec::with_capacity(w * h);
    let mut q = Vec::with_capacity(w * h);
    let mut a = Vec::with_capacity(w * h);
    for px in rgba.chunks_exact(4) {
        let alpha = px[3] as f64 / 255.0;
        let r = avg_r * (1.0 - alpha) + alpha / 255.0 * px[0] as f64;
        let g = avg_g * (1.0 - alpha) + alpha / 255.0 * px[1] as f64;
        let b = avg_b * (1.0 - alpha) + alpha / 255.0 * px[2] as f64;
        l.push((r + g + b) / 3.0);
        p.push((r + g) / 2.0 - b);
        q.push(r - g);
        a.push(alpha);
    }
    let encode_band = |ch: &[f64], nx: usize, ny: usize| -> (f64, Vec<f64>, f64) {
        let mut dc = 0.0f64;
        let mut ac = Vec::with_capacity(nx * ny / 2);
        let mut scale = 0.0f64;
        let mut fx = vec![0.0f64; w];
        for cy in 0..ny {
            let mut cx = 0;
            while cx * ny < nx * (ny - cy) {
                let mut f = 0.0f64;
                for x in 0..w {
                    fx[x] = (std::f64::consts::PI / w as f64 * cx as f64 * (x as f64 + 0.5)).cos();
                }
                for y in 0..h {
                    let fy = (std::f64::consts::PI / h as f64 * cy as f64 * (y as f64 + 0.5)).cos();
                    for x in 0..w {
                        f += ch[x + y * w] * fx[x] * fy;
                    }
                }
                f /= (w * h) as f64;
                if cx > 0 || cy > 0 {
                    ac.push(f);
                    scale = f.abs().max(scale);
                } else {
                    dc = f;
                }
                cx += 1;
            }
        }
        if scale > 0.0 {
            for v in &mut ac {
                *v = 0.5 + 0.5 / scale * *v;
            }
        }
        (dc, ac, scale)
    };
    let (l_dc, l_ac, l_scale) = encode_band(&l, lx.max(3), ly.max(3));
    let (p_dc, p_ac, p_scale) = encode_band(&p, 3, 3);
    let (q_dc, q_ac, q_scale) = encode_band(&q, 3, 3);
    let (a_dc, a_ac, a_scale) = if has_alpha {
        encode_band(&a, 5, 5)
    } else {
        (1.0, Vec::new(), 1.0)
    };
    let is_landscape = w > h;
    let header24 = ((63.0 * l_dc + 0.5).floor() as u32)
        | (((31.5 + 31.5 * p_dc + 0.5).floor() as u32) << 6)
        | (((31.5 + 31.5 * q_dc + 0.5).floor() as u32) << 12)
        | (((31.0 * l_scale + 0.5).floor() as u32) << 18)
        | if has_alpha { 1 << 23 } else { 0 };
    let header16 = (if is_landscape { ly } else { lx }) as u16
        | (((63.0 * p_scale + 0.5).floor() as u16) << 3)
        | (((63.0 * q_scale + 0.5).floor() as u16) << 9)
        | if is_landscape { 1 << 15 } else { 0 };
    let mut f64_hash = Vec::with_capacity(25);
    f64_hash.extend_from_slice(&[
        (header24 & 255) as u8,
        ((header24 >> 8) & 255) as u8,
        (header24 >> 16) as u8,
        (header16 & 255) as u8,
        (header16 >> 8) as u8,
    ]);
    let mut is_odd = false;
    if has_alpha {
        f64_hash.push(
            ((15.0 * a_dc + 0.5).floor() as u8) | (((15.0 * a_scale + 0.5).floor() as u8) << 4),
        );
    }
    for ac in [l_ac, p_ac, q_ac, a_ac] {
        for v in ac {
            let u = (15.0 * v + 0.5).floor() as u8;
            if is_odd {
                *f64_hash.last_mut().unwrap() |= u << 4;
            } else {
                f64_hash.push(u);
            }
            is_odd = !is_odd;
        }
    }
    f64_hash == f32_hash
}

pub fn generate_images() -> Vec<SynthImage> {
    let mut rng = SplitMix64::new(SEED);
    let mut out = Vec::with_capacity(TOTAL_IMAGES);
    for i in 0..OPAQUE_COUNT {
        loop {
            let img = synth_opaque(&mut rng, i);
            if thumbhash_f64_tie_free(img.width as usize, img.height as usize, &img.rgba) {
                out.push(img);
                break;
            }
        }
    }
    for i in 0..ALPHA_COUNT {
        loop {
            let img = synth_alpha(&mut rng, i);
            if thumbhash_f64_tie_free(img.width as usize, img.height as usize, &img.rgba) {
                out.push(img);
                break;
            }
        }
    }
    for i in 0..LOWRES_COUNT {
        loop {
            let img = synth_lowres(&mut rng, i);
            if thumbhash_f64_tie_free(img.width as usize, img.height as usize, &img.rgba) {
                out.push(img);
                break;
            }
        }
    }
    out
}

pub fn generate_negatives(valid_hashes: &[Vec<u8>]) -> Vec<NegativeCase> {
    let mut rng = SplitMix64::new(SEED ^ 0x4e45474154495645);
    let mut out = Vec::with_capacity(NEGATIVE_COUNT);

    // 42 SHORT_HEADER: 0..4 byte streams, plus 5-byte streams with alpha flag set
    for i in 0..42usize {
        let mut bytes = Vec::new();
        if i < 30 {
            let len = i % 5; // 0, 1, 2, 3, 4
            for _ in 0..len {
                bytes.push(rng.next_u8());
            }
        } else {
            // 5-byte header with alpha bit set (requires >= 6 bytes)
            let src = &valid_hashes[(OPAQUE_COUNT + i) % valid_hashes.len()];
            bytes.extend_from_slice(&src[..5]);
            bytes[2] |= 0x80;
            // Ensure short dimension is valid (1..=5) so it fails on short alpha header, not zero dim
            bytes[3] = (bytes[3] & !0x07) | ((i as u8 % 5) + 1);
        }
        out.push(NegativeCase {
            class_id: SHORT_HEADER,
            bytes,
        });
    }

    // 42 ZERO_DIMENSION: valid-length opaque & alpha hashes with 3-bit short dimension forced to 0
    for i in 0..42usize {
        let base_idx = if i % 2 == 0 {
            i * 19 % OPAQUE_COUNT
        } else {
            OPAQUE_COUNT + (i * 23 % ALPHA_COUNT)
        };
        let mut bytes = valid_hashes[base_idx].clone();
        bytes[3] &= !0x07;
        out.push(NegativeCase {
            class_id: ZERO_DIMENSION,
            bytes,
        });
    }

    // 44 TRUNCATED_AC: valid header (non-zero short dim, >=6 bytes when alpha) truncated before AC end
    for i in 0..44usize {
        let base_idx = if i % 2 == 0 {
            (i * 17 + 3) % OPAQUE_COUNT
        } else {
            OPAQUE_COUNT + ((i * 29 + 5) % ALPHA_COUNT)
        };
        let src = &valid_hashes[base_idx];
        let min_len = if (src[2] & 0x80) != 0 { 6 } else { 5 };
        let span = src.len() - min_len;
        let cut = min_len + (i % span);
        out.push(NegativeCase {
            class_id: TRUNCATED_AC,
            bytes: src[..cut].to_vec(),
        });
    }

    out
}
