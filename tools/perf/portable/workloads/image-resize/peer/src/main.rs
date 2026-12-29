use std::env;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::process;
use std::time::Instant;

use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{
    create_srgb_mapper, CpuExtensions, FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer,
};
use sha2::{Digest, Sha256};

const CORPUS_SEED: u64 = 0x5245_535a;

#[inline(always)]
fn splitmix_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[inline(always)]
fn clamp_u8_i64(v: i64) -> u8 {
    if v <= 0 {
        0
    } else if v >= 255 {
        255
    } else {
        v as u8
    }
}

fn generate_image(width: usize, height: usize, with_alpha: bool) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(width * height * 4);
    let mut state = CORPUS_SEED
        ^ (width as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (height as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9)
        ^ if with_alpha { 0x94d0_49bb_1331_11eb } else { 0 };
    let hx = width / 2;
    let hy = height / 2;
    let hx_div = hx.max(1);
    let hy_div = hy.max(1);
    let bh_div = (height - hy).max(1);
    let w_div = width.max(1);

    for y in 0..height {
        for x in 0..width {
            let rnd = splitmix_next(&mut state);
            let (mut r, mut g, mut b): (u8, u8, u8);
            if y < hy && x < hx {
                let gx = (x * 255 / hx_div) as i64;
                let gy = (y * 255 / hy_div) as i64;
                let dr = (rnd & 7) as i64 - 3;
                let dg = ((rnd >> 8) & 7) as i64 - 3;
                let db = ((rnd >> 16) & 7) as i64 - 3;
                r = clamp_u8_i64(gx + dr);
                g = clamp_u8_i64(gy + dg);
                b = clamp_u8_i64((gx + gy) / 2 + db);
            } else if y < hy {
                let lx = x - hx;
                let ly = y;
                let on = lx % 17 == 0
                    || ly % 13 == 0
                    || ((lx / 5 + ly / 7) % 5 == 0 && (lx % 5 < 2 || ly % 7 < 2));
                if on {
                    if (lx + ly) % 3 == 0 {
                        r = 250;
                        g = 245;
                        b = 255;
                    } else {
                        r = 12;
                        g = 16;
                        b = 24;
                    }
                } else if ((lx / 32) ^ (ly / 32)) & 1 == 0 {
                    r = 240;
                    g = 236;
                    b = 228;
                } else {
                    r = 24;
                    g = 60;
                    b = 140;
                }
            } else if x < hx {
                let ly = y - hy;
                let band = ly * 3 / bh_div;
                let bit = if band == 0 {
                    (x ^ y) & 1
                } else if band == 1 {
                    ((x / 2) ^ (y / 2)) & 1
                } else {
                    ((x / 3) ^ (y / 3)) & 1
                };
                if bit == 0 {
                    r = 255;
                    g = 255;
                    b = 255;
                } else {
                    r = 0;
                    g = 0;
                    b = 0;
                }
            } else {
                let bx = x / 24;
                let by = y / 24;
                if (bx + by) % 4 == 0 {
                    r = ((bx * 53 + by * 19) & 255) as u8;
                    g = ((bx * 29 + by * 97) & 255) as u8;
                    b = ((bx * 113 + by * 41) & 255) as u8;
                } else {
                    r = (rnd & 255) as u8;
                    g = ((rnd >> 8) & 255) as u8;
                    b = ((rnd >> 16) & 255) as u8;
                }
            }
            let a = if !with_alpha {
                255u8
            } else {
                let cell = (x / 32 + y / 32) % 5;
                if cell == 0 {
                    r = 0;
                    g = 255;
                    b = 0;
                    0u8
                } else if cell == 1 {
                    255u8
                } else if (x / 16) % 2 == 0 {
                    (x * 255 / w_div) as u8
                } else {
                    (1 + ((rnd >> 24) % 254)) as u8
                }
            };
            rgba.push(r);
            rgba.push(g);
            rgba.push(b);
            rgba.push(a);
        }
    }
    rgba
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(s, "{:02x}", b);
    }
    s
}

fn parse_filter(name: &str) -> Option<FilterType> {
    match name {
        "lanczos3" => Some(FilterType::Lanczos3),
        "catmullrom" => Some(FilterType::CatmullRom),
        "mitchell" => Some(FilterType::Mitchell),
        "bilinear" => Some(FilterType::Bilinear),
        "box" => Some(FilterType::Box),
        _ => None,
    }
}

fn filter_radius(name: &str) -> f64 {
    match name {
        "box" => 0.5,
        "bilinear" => 1.0,
        "catmullrom" => 2.0,
        "mitchell" => 2.0,
        "lanczos3" => 3.0,
        _ => panic!("unknown filter {name}"),
    }
}

fn eval_filter(name: &str, x: f64) -> f64 {
    let ax = x.abs();
    match name {
        "box" => {
            if x > -0.5 && x <= 0.5 {
                1.0
            } else {
                0.0
            }
        }
        "bilinear" => {
            if ax < 1.0 {
                1.0 - ax
            } else {
                0.0
            }
        }
        "catmullrom" => {
            if ax < 1.0 {
                1.5 * ax * ax * ax - 2.5 * ax * ax + 1.0
            } else if ax < 2.0 {
                -0.5 * ax * ax * ax + 2.5 * ax * ax - 4.0 * ax + 2.0
            } else {
                0.0
            }
        }
        "mitchell" => {
            let b = 1.0 / 3.0;
            let c = 1.0 / 3.0;
            if ax < 1.0 {
                ((12.0 - 9.0 * b - 6.0 * c) * ax * ax * ax
                    + (-18.0 + 12.0 * b + 6.0 * c) * ax * ax
                    + (6.0 - 2.0 * b))
                    / 6.0
            } else if ax < 2.0 {
                ((-b - 6.0 * c) * ax * ax * ax
                    + (6.0 * b + 30.0 * c) * ax * ax
                    + (-12.0 * b - 48.0 * c) * ax
                    + (8.0 * b + 24.0 * c))
                    / 6.0
            } else {
                0.0
            }
        }
        "lanczos3" => {
            if ax == 0.0 {
                1.0
            } else if ax < 3.0 {
                let px = std::f64::consts::PI * ax;
                let px3 = px / 3.0;
                (px.sin() / px) * (px3.sin() / px3)
            } else {
                0.0
            }
        }
        _ => panic!("unknown filter {name}"),
    }
}

fn srgb_to_linear_f64(u: u8) -> f64 {
    let x = (u as f64) / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_u8(v: f64) -> u8 {
    let x = v.clamp(0.0, 1.0);
    let s = if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
}

// Independent double-precision separable convolution oracle.
fn reference_resize(
    src: &[u8],
    sw: usize,
    sh: usize,
    dw: usize,
    dh: usize,
    filter_name: &str,
    linear: bool,
    with_alpha: bool,
    clamp_intermediate: bool,
) -> Vec<u8> {
    let r_base = filter_radius(filter_name);
    let build_weights = |src_len: usize, dst_len: usize| -> Vec<(usize, Vec<f64>)> {
        let scale = (src_len as f64) / (dst_len as f64);
        let filter_scale = scale.max(1.0);
        let support = r_base * filter_scale;
        let inv_scale = 1.0 / filter_scale;
        let mut table = Vec::with_capacity(dst_len);
        for d in 0..dst_len {
            let center = (d as f64 + 0.5) * scale;
            let left = ((center - support).floor() as isize).max(0) as usize;
            let right = ((center + support).ceil() as isize).min(src_len as isize) as usize;
            let mut ws = Vec::with_capacity(right.saturating_sub(left));
            let mut sum = 0.0f64;
            for s in left..right {
                let dist = (s as f64 + 0.5 - center) * inv_scale;
                let w = eval_filter(filter_name, dist);
                ws.push(w);
                sum += w;
            }
            if sum != 0.0 {
                for w in &mut ws {
                    *w /= sum;
                }
            }
            table.push((left, ws));
        }
        table
    };

    let wx = build_weights(sw, dw);
    let wy = build_weights(sh, dh);

    // Convert source to double-precision premultiplied (or opaque) channels in [0, 1].
    let mut src_f = vec![0.0f64; sw * sh * 4];
    for i in 0..(sw * sh) {
        let a = if with_alpha {
            src[i * 4 + 3] as f64 / 255.0
        } else {
            1.0
        };
        for c in 0..3 {
            let v = if linear {
                srgb_to_linear_f64(src[i * 4 + c])
            } else {
                src[i * 4 + c] as f64 / 255.0
            };
            src_f[i * 4 + c] = v * a;
        }
        src_f[i * 4 + 3] = a;
    }

    // Pass order + optional intermediate clamping:
    // - Encoded (U8x4) in both image_core and fast_image_resize runs vertical first into a clamped [0,255] intermediate.
    // - Linear runs horizontal first (image_core uses an unclamped f32 row ring; fast_image_resize uses U16x4 [0,65535]).
    let mut out = vec![0u8; dw * dh * 4];
    let mut final_f = vec![0.0f64; dw * dh * 4];
    if clamp_intermediate && !linear {
        // Vertical pass first: sw x sh -> sw x dh
        let mut tmp = vec![0.0f64; sw * dh * 4];
        for dy in 0..dh {
            let (top, ref ws) = wy[dy];
            for x in 0..sw {
                let mut acc = [0.0f64; 4];
                for (k, &w) in ws.iter().enumerate() {
                    let si = ((top + k) * sw + x) * 4;
                    for c in 0..4 {
                        acc[c] += src_f[si + c] * w;
                    }
                }
                for c in 0..4 {
                    acc[c] = acc[c].clamp(0.0, 1.0);
                }
                let ti = (dy * sw + x) * 4;
                tmp[ti..ti + 4].copy_from_slice(&acc);
            }
        }
        // Horizontal pass second: sw x dh -> dw x dh
        for dy in 0..dh {
            for dx in 0..dw {
                let (left, ref ws) = wx[dx];
                let mut acc = [0.0f64; 4];
                for (k, &w) in ws.iter().enumerate() {
                    let ti = (dy * sw + left + k) * 4;
                    for c in 0..4 {
                        acc[c] += tmp[ti + c] * w;
                    }
                }
                let oi = (dy * dw + dx) * 4;
                final_f[oi..oi + 4].copy_from_slice(&acc);
            }
        }
    } else {
        // Horizontal pass first: sw x sh -> dw x sh
        let mut tmp = vec![0.0f64; dw * sh * 4];
        for y in 0..sh {
            for dx in 0..dw {
                let (left, ref ws) = wx[dx];
                let mut acc = [0.0f64; 4];
                for (k, &w) in ws.iter().enumerate() {
                    let si = (y * sw + left + k) * 4;
                    for c in 0..4 {
                        acc[c] += src_f[si + c] * w;
                    }
                }
                if clamp_intermediate {
                    for c in 0..4 {
                        acc[c] = acc[c].clamp(0.0, 1.0);
                    }
                }
                let di = (y * dw + dx) * 4;
                tmp[di..di + 4].copy_from_slice(&acc);
            }
        }
        // Vertical pass second: dw x sh -> dw x dh
        for dy in 0..dh {
            let (top, ref ws) = wy[dy];
            for dx in 0..dw {
                let mut acc = [0.0f64; 4];
                for (k, &w) in ws.iter().enumerate() {
                    let ti = ((top + k) * dw + dx) * 4;
                    for c in 0..4 {
                        acc[c] += tmp[ti + c] * w;
                    }
                }
                let oi = (dy * dw + dx) * 4;
                final_f[oi..oi + 4].copy_from_slice(&acc);
            }
        }
    }

    for i in 0..(dw * dh) {
        let oi = i * 4;
        let acc = &final_f[oi..oi + 4];
        if !with_alpha {
            for c in 0..3 {
                let v = acc[c].clamp(0.0, 1.0);
                out[oi + c] = if linear {
                    linear_to_srgb_u8(v)
                } else {
                    (v * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
                };
            }
            out[oi + 3] = 255;
        } else {
            let a = acc[3].clamp(0.0, 1.0);
            let a_u8 = (a * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8;
            out[oi + 3] = a_u8;
            if a_u8 == 0 {
                out[oi] = 0;
                out[oi + 1] = 0;
                out[oi + 2] = 0;
            } else {
                for c in 0..3 {
                    let v = (acc[c].clamp(0.0, a) / a).clamp(0.0, 1.0);
                    out[oi + c] = if linear {
                        linear_to_srgb_u8(v)
                    } else {
                        (v * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
                    };
                }
            }
        }
    }
    out
}

fn peer_resize_once(
    src: &[u8],
    sw: usize,
    sh: usize,
    dw: usize,
    dh: usize,
    filter: FilterType,
    linear: bool,
    with_alpha: bool,
) -> Vec<u8> {
    let mut resizer = Resizer::new();
    assert_eq!(
        resizer.cpu_extensions(),
        CpuExtensions::Avx2,
        "expected fast_image_resize CpuExtensions::Avx2, got {:?}",
        resizer.cpu_extensions()
    );
    let src_img = ImageRef::new(sw as u32, sh as u32, src, PixelType::U8x4).unwrap();
    let mut dst_img = Image::new(dw as u32, dh as u32, PixelType::U8x4);
    let opts = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(filter))
        .use_alpha(with_alpha);
    if linear {
        let mapper = create_srgb_mapper();
        let mut lin_src = Image::new(sw as u32, sh as u32, PixelType::U16x4);
        let mut lin_dst = Image::new(dw as u32, dh as u32, PixelType::U16x4);
        mapper.forward_map(&src_img, &mut lin_src).unwrap();
        resizer.resize(&lin_src, &mut lin_dst, &opts).unwrap();
        mapper.backward_map(&lin_dst, &mut dst_img).unwrap();
    } else {
        resizer.resize(&src_img, &mut dst_img, &opts).unwrap();
    }
    dst_img.into_vec()
}

fn compare_buffers(a: &[u8], b: &[u8], with_alpha: bool) -> (u8, usize, usize, u8) {
    assert_eq!(a.len(), b.len());
    let mut max_delta = 0u8;
    let mut off_by_one = 0usize;
    let mut over_one = 0usize;
    let mut max_premul_delta = 0u8;
    for px in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        let (pa, pb) = px;
        for c in 0..4 {
            let d = pa[c].abs_diff(pb[c]);
            if d > max_delta {
                max_delta = d;
            }
            if d == 1 {
                off_by_one += 1;
            } else if d > 1 {
                over_one += 1;
            }
        }
        if with_alpha {
            let aa = pa[3] as i32;
            let ab = pb[3] as i32;
            let da = (aa - ab).unsigned_abs() as u8;
            if da > max_premul_delta {
                max_premul_delta = da;
            }
            for c in 0..3 {
                let pma = (pa[c] as i32 * aa + 127) / 255;
                let pmb = (pb[c] as i32 * ab + 127) / 255;
                let dp = (pma - pmb).unsigned_abs() as u8;
                if dp > max_premul_delta {
                    max_premul_delta = dp;
                }
            }
        }
    }
    (max_delta, off_by_one, over_one, max_premul_delta)
}

fn perf_ctl(ctl_path: Option<&str>, ack_path: Option<&str>, cmd: &str) {
    let (Some(ctl), Some(ack)) = (ctl_path, ack_path) else {
        return;
    };
    let mut f = OpenOptions::new().write(true).open(ctl).expect("open perf.ctl");
    f.write_all(cmd.as_bytes()).expect("write perf.ctl");
    drop(f);
    let mut a = OpenOptions::new().read(true).open(ack).expect("open perf.ack");
    let mut buf = [0u8; 5];
    a.read_exact(&mut buf).expect("read perf.ack");
    assert_eq!(&buf, b"ack\n\0", "unexpected perf.ack reply");
}

fn run_corpus() {
    let specs: [(&str, usize, usize, bool); 8] = [
        ("uhd_opaque", 3840, 2160, false),
        ("hd_opaque", 1920, 1080, false),
        ("xga_opaque", 1024, 768, false),
        ("odd_opaque", 513, 389, false),
        ("uhd_alpha", 3840, 2160, true),
        ("oracle_opaque_64x48", 64, 48, false),
        ("oracle_alpha_65x47", 65, 47, true),
        ("oracle_odd_37x29", 37, 29, false),
    ];
    for (name, w, h, alpha) in specs {
        let img = generate_image(w, h, alpha);
        println!("{}  {}_{}x{}", sha256_hex(&img), name, w, h);
    }
}

fn run_compare(args: &[String]) {
    // compare <sw> <sh> <dw> <dh> <filter> <light> <opaque|alpha> <hirsel_raw_file> <check_ref: 0|1>
    let sw: usize = args[0].parse().unwrap();
    let sh: usize = args[1].parse().unwrap();
    let dw: usize = args[2].parse().unwrap();
    let dh: usize = args[3].parse().unwrap();
    let filter_name = &args[4];
    let light_name = &args[5];
    let with_alpha = args[6] == "alpha";
    let hirsel_path = &args[7];
    let check_ref = args[8] == "1";

    let filter = parse_filter(filter_name).expect("bad filter");
    let linear = match light_name.as_str() {
        "linear" => true,
        "encoded" => false,
        _ => panic!("bad light {light_name}"),
    };
    let src = generate_image(sw, sh, with_alpha);
    let hirsel = fs::read(hirsel_path).expect("read hirsel output");
    assert_eq!(hirsel.len(), dw * dh * 4);
    let peer = peer_resize_once(&src, sw, sh, dw, dh, filter, linear, with_alpha);
    let total_ch = dw * dh * 4;

    let (hp_max, hp_one, hp_over, hp_premul) = compare_buffers(&hirsel, &peer, with_alpha);

    if !with_alpha {
        // Both sides are within +/-1 of the exact staged double-precision reference;
        // by triangle inequality, two independent +/-1 approximations can differ by 2
        // on boundary half-integers (<0.01% of channels). When check_ref=1 we also
        // assert exact <=1 against the double-precision reference for both sides.
        assert!(
            hp_max <= 2 && hp_over * 10000 <= total_ch,
            "FAIL {sw}x{sh}->{dw}x{dh} {filter_name}/{light_name}: hirsel vs peer max_delta={hp_max} over_one={hp_over}/{total_ch}"
        );
        // Also verify opaque stays opaque (alpha == 255 everywhere) on both sides.
        for i in 0..(dw * dh) {
            assert_eq!(hirsel[i * 4 + 3], 255, "hirsel alpha drifted from 255");
            assert_eq!(peer[i * 4 + 3], 255, "peer alpha drifted from 255");
        }
    } else {
        assert!(
            hp_premul <= 2,
            "FAIL {sw}x{sh}->{dw}x{dh} {filter_name}/{light_name}/alpha: hirsel vs peer max_premul_delta={hp_premul} > 2"
        );
        // Zero alpha-bleed check: wherever alpha == 0, RGB must be 0.
        for i in 0..(dw * dh) {
            if hirsel[i * 4 + 3] == 0 {
                assert_eq!(&hirsel[i * 4..i * 4 + 3], &[0, 0, 0], "hirsel alpha bleed");
            }
            if peer[i * 4 + 3] == 0 {
                assert_eq!(&peer[i * 4..i * 4 + 3], &[0, 0, 0], "peer alpha bleed");
            }
        }
    }

    if check_ref {
        let ref_clamped = reference_resize(&src, sw, sh, dw, dh, filter_name, linear, with_alpha, true);
        let (hrc_max, hrc_one, hrc_over, hrc_pm) = compare_buffers(&hirsel, &ref_clamped, with_alpha);
        let (prc_max, prc_one, prc_over, prc_pm) = compare_buffers(&peer, &ref_clamped, with_alpha);
        println!(
            "OK {sw}x{sh}->{dw}x{dh} {filter_name} {light_name} alpha={with_alpha} | vs_peer: max={hp_max} pm={hp_premul} +-1={hp_one}/{total_ch} ({:.2}%) >1={hp_over} | vs_ref: H(max={hrc_max} pm={hrc_pm} +-1={:.2}% >1={hrc_over}) P(max={prc_max} pm={prc_pm} +-1={:.2}% >1={prc_over}) | hirsel_sha={} peer_sha={}",
            100.0 * hp_one as f64 / total_ch as f64,
            100.0 * hrc_one as f64 / total_ch as f64,
            100.0 * prc_one as f64 / total_ch as f64,
            sha256_hex(&hirsel),
            sha256_hex(&peer),
        );
        if !with_alpha {
            assert!(
                hrc_max <= 1,
                "FAIL ref {sw}x{sh}->{dw}x{dh} {filter_name}/{light_name}: hirsel vs ref max={hrc_max} (peer max={prc_max})"
            );
            assert!(
                prc_max <= 1,
                "FAIL ref {sw}x{sh}->{dw}x{dh} {filter_name}/{light_name}: peer vs ref max={prc_max}"
            );
        } else {
            assert!(
                hrc_pm <= 1 && prc_pm <= 1,
                "FAIL ref alpha {sw}x{sh}->{dw}x{dh} {filter_name}/{light_name}: hirsel_pm={hrc_pm}, peer_pm={prc_pm}"
            );
        }
    } else {
        println!(
            "OK {sw}x{sh}->{dw}x{dh} {filter_name} {light_name} alpha={with_alpha} | hirsel_vs_peer: max={hp_max} pm={hp_premul} +-1={hp_one}/{total_ch} ({:.2}%) >1={hp_over} | hirsel_sha={} peer_sha={}",
            100.0 * hp_one as f64 / total_ch as f64,
            sha256_hex(&hirsel),
            sha256_hex(&peer),
        );
    }
}

fn run_time(args: &[String]) {
    // time <sw> <sh> <dw> <dh> <filter> <light> <reused|new> <opaque|alpha> <iters> [perf.ctl perf.ack]
    let sw: usize = args[0].parse().unwrap();
    let sh: usize = args[1].parse().unwrap();
    let dw: usize = args[2].parse().unwrap();
    let dh: usize = args[3].parse().unwrap();
    let filter_name = &args[4];
    let light_name = &args[5];
    let plan_mode = &args[6];
    let with_alpha = args[7] == "alpha";
    let iters: usize = args[8].parse().unwrap();
    let ctl_path = args.get(9).map(|s| s.as_str()).filter(|s| fs::metadata(s).is_ok());
    let ack_path = args.get(10).map(|s| s.as_str()).filter(|s| fs::metadata(s).is_ok());

    let filter = parse_filter(filter_name).expect("bad filter");
    let linear = match light_name.as_str() {
        "linear" => true,
        "encoded" => false,
        _ => panic!("bad light {light_name}"),
    };
    let reuse = match plan_mode.as_str() {
        "reused" => true,
        "new" => false,
        _ => panic!("bad plan mode {plan_mode}"),
    };

    let src = generate_image(sw, sh, with_alpha);
    let in_digest = sha256_hex(&src);
    let src_img = ImageRef::new(sw as u32, sh as u32, &src, PixelType::U8x4).unwrap();
    let opts = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(filter))
        .use_alpha(with_alpha);

    // Preallocate destination (and linear staging images for Linear rows) before timed window.
    let mut dst_img = Image::new(dw as u32, dh as u32, PixelType::U8x4);
    let mapper = if linear { Some(create_srgb_mapper()) } else { None };
    let mut lin_src = if linear {
        Some(Image::new(sw as u32, sh as u32, PixelType::U16x4))
    } else {
        None
    };
    let mut lin_dst = if linear {
        Some(Image::new(dw as u32, dh as u32, PixelType::U16x4))
    } else {
        None
    };

    let mut resizer = Resizer::new();
    let ext = resizer.cpu_extensions();
    if ext != CpuExtensions::Avx2 {
        eprintln!("refused: expected CpuExtensions::Avx2, got {:?}", ext);
        process::exit(9);
    }

    // Warm pass outside timed window.
    if linear {
        let m = mapper.as_ref().unwrap();
        let ls = lin_src.as_mut().unwrap();
        let ld = lin_dst.as_mut().unwrap();
        m.forward_map(&src_img, ls).unwrap();
        resizer.resize(ls, ld, &opts).unwrap();
        m.backward_map(ld, &mut dst_img).unwrap();
    } else {
        resizer.resize(&src_img, &mut dst_img, &opts).unwrap();
    }

    let out_len = dw * dh * 4;
    let mut acc = 0u64;
    perf_ctl(ctl_path, ack_path, "enable\n");
    let start = Instant::now();
    if reuse {
        if linear {
            let m = mapper.as_ref().unwrap();
            let ls = lin_src.as_mut().unwrap();
            let ld = lin_dst.as_mut().unwrap();
            for _ in 0..iters {
                m.forward_map(&src_img, ls).unwrap();
                resizer.resize(ls, ld, &opts).unwrap();
                m.backward_map(ld, &mut dst_img).unwrap();
                let b = dst_img.buffer();
                acc = acc.wrapping_add(b[0] as u64 + b[out_len - 1] as u64);
            }
        } else {
            for _ in 0..iters {
                resizer.resize(&src_img, &mut dst_img, &opts).unwrap();
                let b = dst_img.buffer();
                acc = acc.wrapping_add(b[0] as u64 + b[out_len - 1] as u64);
            }
        }
    } else if linear {
        let m = mapper.as_ref().unwrap();
        let ls = lin_src.as_mut().unwrap();
        let ld = lin_dst.as_mut().unwrap();
        for _ in 0..iters {
            let mut fresh = Resizer::new();
            m.forward_map(&src_img, ls).unwrap();
            fresh.resize(ls, ld, &opts).unwrap();
            m.backward_map(ld, &mut dst_img).unwrap();
            let b = dst_img.buffer();
            acc = acc.wrapping_add(b[0] as u64 + b[out_len - 1] as u64);
        }
    } else {
        for _ in 0..iters {
            let mut fresh = Resizer::new();
            fresh.resize(&src_img, &mut dst_img, &opts).unwrap();
            let b = dst_img.buffer();
            acc = acc.wrapping_add(b[0] as u64 + b[out_len - 1] as u64);
        }
    }
    let kernel_ns = start.elapsed().as_nanos() as u64;
    perf_ctl(ctl_path, ack_path, "disable\n");

    let digest = sha256_hex(dst_img.buffer());
    let total_in_pixels = (sw as u64) * (sh as u64) * (iters as u64);
    let total_out_pixels = (dw as u64) * (dh as u64) * (iters as u64);
    println!(
        "{{\"src_width\":{sw},\"src_height\":{sh},\"dst_width\":{dw},\"dst_height\":{dh},\"filter\":\"{filter_name}\",\"light\":\"{light_name}\",\"plan\":\"{plan_mode}\",\"alpha\":{with_alpha},\"iters\":{iters},\"total_in_pixels\":{total_in_pixels},\"total_out_pixels\":{total_out_pixels},\"in_digest\":\"{in_digest}\",\"digest\":\"{digest}\",\"cpu_extensions\":\"Avx2\",\"checksum\":{acc},\"kernel_ns\":{kernel_ns}}}"
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: peer <corpus|compare|time> ...");
        process::exit(2);
    }
    match args[0].as_str() {
        "corpus" => run_corpus(),
        "compare" => run_compare(&args[1..]),
        "time" => run_time(&args[1..]),
        other => {
            eprintln!("unknown mode: {other}");
            process::exit(2);
        }
    }
}
