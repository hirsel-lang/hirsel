use std::{hint::black_box, time::Instant};

fn words(n: usize) -> Vec<u64> {
    let mut x = 7193u64;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        })
        .collect()
}

fn real(x: u64) -> f64 {
    (x >> 44) as f64 * (1.0 / 2097152.0) + 0.125
}

fn rounded(x: f64) -> u64 {
    (x * 1073741824.0).round() as i64 as u64
}

fn leading_zeros_u8(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u8).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.leading_zeros() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn leading_zeros_u16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u16).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.leading_zeros() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn leading_zeros_u32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.leading_zeros() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn leading_zeros_u64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.leading_zeros() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn trailing_zeros_u8(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u8).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.trailing_zeros() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn trailing_zeros_u16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u16).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.trailing_zeros() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn trailing_zeros_u32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.trailing_zeros() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn trailing_zeros_u64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.trailing_zeros() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn count_ones_u8(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u8).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.count_ones() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn count_ones_u16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u16).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.count_ones() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn count_ones_u32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.count_ones() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn count_ones_u64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.count_ones() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn reverse_bits_u8(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u8).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.reverse_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn reverse_bits_u16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u16).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.reverse_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn reverse_bits_u32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.reverse_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn reverse_bits_u64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.reverse_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn swap_bytes_u16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u16).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.swap_bytes() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn swap_bytes_u32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.swap_bytes() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn swap_bytes_u64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.swap_bytes() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn rotate_left_u8(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u8).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.rotate_left(r as u32) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn rotate_left_u16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u16).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.rotate_left(r as u32) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn rotate_left_u32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.rotate_left(r as u32) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn rotate_left_u64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.rotate_left(r as u32) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn add_carry_u64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let mut carry = false;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let (word, next) = x.carrying_add(0x7f7f7f7f7f7f7f7f, carry);
            carry = next;
            sum = sum.wrapping_add(word ^ u64::from(carry));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn sub_borrow_u64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let mut carry = false;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let (word, next) = x.borrowing_sub(0x7f7f7f7f7f7f7f7f, carry);
            carry = next;
            sum = sum.wrapping_add(word ^ u64::from(carry));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn mul_wide(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let v = x as u128 * 1000000007;
            let (upper, lower) = ((v >> 64) as u64, v as u64);
            sum = sum.wrapping_add(upper ^ lower);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn div_wide(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let v = (1u128 << 64) | x as u128;
            let (upper, lower) = ((v / 1000000007) as u64, (v % 1000000007) as u64);
            sum = sum.wrapping_add(upper ^ lower);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn abs_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).abs().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn abs_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x) as f32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).abs().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn acos_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).acos()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn acosh_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x + 1.0).acosh()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn asin_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).asin()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn asinh_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).asinh()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn atan_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).atan()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn atan2_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).atan2(0.7)));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn atanh_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).atanh()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn cbrt_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).cbrt()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ceil_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).ceil().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ceil_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x) as f32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).ceil().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn copysign_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).copysign(-0.5).to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn cos_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).cos()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn cosh_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).cosh()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn expm1_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).exp_m1()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn mul_add_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).mul_add(1.5, 0.25).to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn mul_add_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x) as f32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).mul_add(1.5, 0.25).to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn floor_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).floor().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn floor_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x) as f32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).floor().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn hypot_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).hypot(0.7)));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn log10_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).log10()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn log1p_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).ln_1p()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn max_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).max(0.4).to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn min_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).min(0.4).to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn nextafter_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).next_up().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn round_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).round().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn round_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x) as f32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).round().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn round_even_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).round_ties_even().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn round_even_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x) as f32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).round_ties_even().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn sin_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).sin()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn sin_cos_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let (a, b) = x.sin_cos();
            sum = sum.wrapping_add(rounded(a) ^ rounded(b));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn sinh_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).sinh()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn tan_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).tan()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn tanh_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(rounded((x).tanh()));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn trunc_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).trunc().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn trunc_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x) as f32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).trunc().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn is_sign_negative_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let x = x * 32.0 - 12.0;
            sum = sum.wrapping_add((x).is_sign_negative() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn to_bits64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn to_bits32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x) as f32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn from_bits64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let v = f64::from_bits(x);
            sum = sum.wrapping_add(if v.is_nan() {
                f64::NAN.to_bits() as u64
            } else {
                v.to_bits() as u64
            });
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn from_bits32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let v = f32::from_bits(x);
            sum = sum.wrapping_add(if v.is_nan() {
                f32::NAN.to_bits() as u64
            } else {
                v.to_bits() as u64
            });
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn sqrt_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).sqrt().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn isqrt_u8(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u8).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.isqrt() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ilog10_u8(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u8).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x | 1).ilog10() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ilog_u8(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u8).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x | 1).ilog(((r & 127) + 2) as u8) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn isqrt_u16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u16).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.isqrt() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ilog10_u16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u16).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x | 1).ilog10() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ilog_u16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u16).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x | 1).ilog(((r & 127) + 2) as u16) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn isqrt_u32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.isqrt() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ilog10_u32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x | 1).ilog10() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ilog_u32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x | 1).ilog(((r & 127) + 2) as u32) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn isqrt_u64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.isqrt() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ilog10_u64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x | 1).ilog10() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ilog_u64(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x | 1).ilog(((r & 127) + 2) as u64) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_u64_base2(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let mut v = x >> 3;
            let mut digits = Vec::new();
            loop {
                digits.push(char::from_digit((v % 2) as u32, 2).unwrap());
                v /= 2;
                if v == 0 {
                    break;
                }
            }
            let mut field = String::new();
            if x & 3 == 0 {
                field.push('-');
            }
            field.extend(digits.into_iter().rev());
            if x & 15 == 1 {
                field.push('!');
            }
            field
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(u64::from_str_radix(x, 2).unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_u64_base16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let mut v = x >> 3;
            let mut digits = Vec::new();
            loop {
                digits.push(char::from_digit((v % 16) as u32, 16).unwrap());
                v /= 16;
                if v == 0 {
                    break;
                }
            }
            let mut field = String::new();
            if x & 3 == 0 {
                field.push('-');
            }
            field.extend(digits.into_iter().rev());
            if x & 15 == 1 {
                field.push('!');
            }
            field
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(u64::from_str_radix(x, 16).unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_u64_base36(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let mut v = x >> 3;
            let mut digits = Vec::new();
            loop {
                digits.push(char::from_digit((v % 36) as u32, 36).unwrap());
                v /= 36;
                if v == 0 {
                    break;
                }
            }
            let mut field = String::new();
            if x & 3 == 0 {
                field.push('-');
            }
            field.extend(digits.into_iter().rev());
            if x & 15 == 1 {
                field.push('!');
            }
            field
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(u64::from_str_radix(x, 36).unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_i64_base2(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let mut v = x >> 3;
            let mut digits = Vec::new();
            loop {
                digits.push(char::from_digit((v % 2) as u32, 2).unwrap());
                v /= 2;
                if v == 0 {
                    break;
                }
            }
            let mut field = String::new();
            if x & 3 == 0 {
                field.push('-');
            }
            field.extend(digits.into_iter().rev());
            if x & 15 == 1 {
                field.push('!');
            }
            field
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(i64::from_str_radix(x, 2).unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_i64_base16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let mut v = x >> 3;
            let mut digits = Vec::new();
            loop {
                digits.push(char::from_digit((v % 16) as u32, 16).unwrap());
                v /= 16;
                if v == 0 {
                    break;
                }
            }
            let mut field = String::new();
            if x & 3 == 0 {
                field.push('-');
            }
            field.extend(digits.into_iter().rev());
            if x & 15 == 1 {
                field.push('!');
            }
            field
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(i64::from_str_radix(x, 16).unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_i64_base36(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let mut v = x >> 3;
            let mut digits = Vec::new();
            loop {
                digits.push(char::from_digit((v % 36) as u32, 36).unwrap());
                v /= 36;
                if v == 0 {
                    break;
                }
            }
            let mut field = String::new();
            if x & 3 == 0 {
                field.push('-');
            }
            field.extend(digits.into_iter().rev());
            if x & 15 == 1 {
                field.push('!');
            }
            field
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(i64::from_str_radix(x, 36).unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn nextafter_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x) as f32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.next_up().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn fmod(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x % 0.1875).to_bits());
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn modf(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let y = x * 16.0;
            sum = sum.wrapping_add(y.trunc().to_bits() ^ y.fract().to_bits());
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ilogb(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(((x.to_bits() >> 52) as i32 - 1023) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ldexp(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x * 2.0f64.powi(5)).to_bits());
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn frexp(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let exponent = (x.to_bits() >> 52) as i32 - 1022;
            let m = (x.to_bits() & ((1 << 52) - 1)) | (1022 << 52);
            sum = sum.wrapping_add(m ^ exponent as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn sqrt_chain_f32(reps: usize) -> (u128, usize, u64) {
    let inputs: Vec<_> = words(4096).into_iter().map(|x| real(x) as f32).collect();
    let mut x = 1.0f32;
    let start = Instant::now();
    for _ in 0..reps {
        for y in &inputs {
            x = (x + y).sqrt();
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, x.to_bits() as u64)
}

fn sqrt_chain_f64(reps: usize) -> (u128, usize, u64) {
    let inputs: Vec<_> = words(4096).into_iter().map(|x| real(x) as f64).collect();
    let mut x = 1.0f64;
    let start = Instant::now();
    for _ in 0..reps {
        for y in &inputs {
            x = (x + y).sqrt();
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, x.to_bits() as u64)
}

fn parse_u8(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let v = x % (1u64 << ((x & 31) + 1));
            let sign = if x & 256 == 0 { "-" } else { "" };
            format!("{sign}{v}")
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.parse::<u8>().unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_i8(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let v = x % (1u64 << ((x & 31) + 1));
            let sign = if x & 256 == 0 { "-" } else { "" };
            format!("{sign}{v}")
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.parse::<i8>().unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_u16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let v = x % (1u64 << ((x & 31) + 1));
            let sign = if x & 256 == 0 { "-" } else { "" };
            format!("{sign}{v}")
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.parse::<u16>().unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_i16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let v = x % (1u64 << ((x & 31) + 1));
            let sign = if x & 256 == 0 { "-" } else { "" };
            format!("{sign}{v}")
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.parse::<i16>().unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_u32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let v = x % (1u64 << ((x & 31) + 1));
            let sign = if x & 256 == 0 { "-" } else { "" };
            format!("{sign}{v}")
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.parse::<u32>().unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_i32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| {
            let v = x % (1u64 << ((x & 31) + 1));
            let sign = if x & 256 == 0 { "-" } else { "" };
            format!("{sign}{v}")
        })
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.parse::<i32>().unwrap_or(91) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn add_carry_chain(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let mut s0 = 1u64;
    let mut s1 = 2u64;
    let mut s2 = 3u64;
    let mut s3 = 4u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let (w0, c0) = x.carrying_add(s0, false);
            s0 = w0;
            let (w1, c1) = x.carrying_add(s1, c0);
            s1 = w1;
            let (w2, c2) = x.carrying_add(s2, c1);
            s2 = w2;
            let (w3, c3) = x.carrying_add(s3, c2);
            s3 = w3;
            sum = sum.wrapping_add(w0 ^ w1 ^ w2 ^ w3 ^ u64::from(c3));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn sub_borrow_chain(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let mut s0 = 1u64;
    let mut s1 = 2u64;
    let mut s2 = 3u64;
    let mut s3 = 4u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let (w0, c0) = x.borrowing_sub(s0, false);
            s0 = w0;
            let (w1, c1) = x.borrowing_sub(s1, c0);
            s1 = w1;
            let (w2, c2) = x.borrowing_sub(s2, c1);
            s2 = w2;
            let (w3, c3) = x.borrowing_sub(s3, c2);
            s3 = w3;
            sum = sum.wrapping_add(w0 ^ w1 ^ w2 ^ w3 ^ u64::from(c3));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

const KERNELS: &[(&str, usize)] = &[
    ("leading_zeros_u8", 1341),
    ("leading_zeros_u16", 1356),
    ("leading_zeros_u32", 1589),
    ("leading_zeros_u64", 2114),
    ("trailing_zeros_u8", 1327),
    ("trailing_zeros_u16", 1314),
    ("trailing_zeros_u32", 1313),
    ("trailing_zeros_u64", 1429),
    ("count_ones_u8", 2096),
    ("count_ones_u16", 1865),
    ("count_ones_u32", 2099),
    ("count_ones_u64", 2121),
    ("reverse_bits_u8", 495),
    ("reverse_bits_u16", 406),
    ("reverse_bits_u32", 432),
    ("reverse_bits_u64", 426),
    ("swap_bytes_u16", 2110),
    ("swap_bytes_u32", 2142),
    ("swap_bytes_u64", 2142),
    ("rotate_left_u8", 1177),
    ("rotate_left_u16", 1177),
    ("rotate_left_u32", 2121),
    ("rotate_left_u64", 1440),
    ("add_carry_u64", 646),
    ("sub_borrow_u64", 643),
    ("mul_wide", 1064),
    ("div_wide", 4),
    ("abs_f64", 852),
    ("abs_f32", 760),
    ("acos_f64", 57),
    ("acosh_f64", 32),
    ("asin_f64", 68),
    ("asinh_f64", 32),
    ("atan_f64", 59),
    ("atan2_f64", 22),
    ("atanh_f64", 36),
    ("cbrt_f64", 36),
    ("ceil_f64", 1325),
    ("ceil_f32", 908),
    ("copysign_f64", 723),
    ("cos_f64", 81),
    ("cosh_f64", 52),
    ("expm1_f64", 43),
    ("mul_add_f64", 1465),
    ("mul_add_f32", 1133),
    ("floor_f64", 1295),
    ("floor_f32", 906),
    ("hypot_f64", 29),
    ("log10_f64", 63),
    ("log1p_f64", 59),
    ("max_f64", 374),
    ("min_f64", 192),
    ("nextafter_f64", 347),
    ("round_f64", 946),
    ("round_f32", 732),
    ("round_even_f64", 1305),
    ("round_even_f32", 904),
    ("sin_f64", 75),
    ("sin_cos_f64", 49),
    ("sinh_f64", 42),
    ("tan_f64", 32),
    ("tanh_f64", 32),
    ("trunc_f64", 1299),
    ("trunc_f32", 904),
    ("is_sign_negative_f64", 1268),
    ("to_bits64", 8627),
    ("to_bits32", 2009),
    ("from_bits64", 1077),
    ("from_bits32", 995),
    ("sqrt_f64", 360),
    ("isqrt_u8", 174),
    ("ilog10_u8", 652),
    ("ilog_u8", 171),
    ("isqrt_u16", 154),
    ("ilog10_u16", 642),
    ("ilog_u16", 58),
    ("isqrt_u32", 87),
    ("ilog10_u32", 646),
    ("ilog_u32", 21),
    ("isqrt_u64", 44),
    ("ilog10_u64", 313),
    ("ilog_u64", 7),
    ("parse_u64_base2", 10),
    ("parse_u64_base16", 12),
    ("parse_u64_base36", 15),
    ("parse_i64_base2", 7),
    ("parse_i64_base16", 9),
    ("parse_i64_base36", 13),
    ("nextafter_f32", 800),
    ("fmod", 70),
    ("modf", 70),
    ("ilogb", 70),
    ("ldexp", 70),
    ("frexp", 70),
    ("sqrt_chain_f32", 300),
    ("sqrt_chain_f64", 300),
    ("parse_u8", 20),
    ("parse_i8", 20),
    ("parse_u16", 20),
    ("parse_i16", 20),
    ("parse_u32", 20),
    ("parse_i32", 20),
    ("add_carry_chain", 800),
    ("sub_borrow_chain", 800),
];

fn main() {
    let mut args = std::env::args().skip(1);
    let arg = args.next().unwrap_or_default();
    if arg == "list" {
        for (k, n) in KERNELS {
            println!("{k}\t{n}");
        }
        return;
    }
    let reps = arg
        .parse()
        .ok()
        .filter(|&x| x > 0)
        .unwrap_or_else(|| std::process::exit(2));
    let name = args.next().unwrap_or_default();
    let (ns, units, digest) = match name.as_str() {
        "leading_zeros_u8" => leading_zeros_u8(reps),
        "leading_zeros_u16" => leading_zeros_u16(reps),
        "leading_zeros_u32" => leading_zeros_u32(reps),
        "leading_zeros_u64" => leading_zeros_u64(reps),
        "trailing_zeros_u8" => trailing_zeros_u8(reps),
        "trailing_zeros_u16" => trailing_zeros_u16(reps),
        "trailing_zeros_u32" => trailing_zeros_u32(reps),
        "trailing_zeros_u64" => trailing_zeros_u64(reps),
        "count_ones_u8" => count_ones_u8(reps),
        "count_ones_u16" => count_ones_u16(reps),
        "count_ones_u32" => count_ones_u32(reps),
        "count_ones_u64" => count_ones_u64(reps),
        "reverse_bits_u8" => reverse_bits_u8(reps),
        "reverse_bits_u16" => reverse_bits_u16(reps),
        "reverse_bits_u32" => reverse_bits_u32(reps),
        "reverse_bits_u64" => reverse_bits_u64(reps),
        "swap_bytes_u16" => swap_bytes_u16(reps),
        "swap_bytes_u32" => swap_bytes_u32(reps),
        "swap_bytes_u64" => swap_bytes_u64(reps),
        "rotate_left_u8" => rotate_left_u8(reps),
        "rotate_left_u16" => rotate_left_u16(reps),
        "rotate_left_u32" => rotate_left_u32(reps),
        "rotate_left_u64" => rotate_left_u64(reps),
        "add_carry_u64" => add_carry_u64(reps),
        "sub_borrow_u64" => sub_borrow_u64(reps),
        "mul_wide" => mul_wide(reps),
        "div_wide" => div_wide(reps),
        "abs_f64" => abs_f64(reps),
        "abs_f32" => abs_f32(reps),
        "acos_f64" => acos_f64(reps),
        "acosh_f64" => acosh_f64(reps),
        "asin_f64" => asin_f64(reps),
        "asinh_f64" => asinh_f64(reps),
        "atan_f64" => atan_f64(reps),
        "atan2_f64" => atan2_f64(reps),
        "atanh_f64" => atanh_f64(reps),
        "cbrt_f64" => cbrt_f64(reps),
        "ceil_f64" => ceil_f64(reps),
        "ceil_f32" => ceil_f32(reps),
        "copysign_f64" => copysign_f64(reps),
        "cos_f64" => cos_f64(reps),
        "cosh_f64" => cosh_f64(reps),
        "expm1_f64" => expm1_f64(reps),
        "mul_add_f64" => mul_add_f64(reps),
        "mul_add_f32" => mul_add_f32(reps),
        "floor_f64" => floor_f64(reps),
        "floor_f32" => floor_f32(reps),
        "hypot_f64" => hypot_f64(reps),
        "log10_f64" => log10_f64(reps),
        "log1p_f64" => log1p_f64(reps),
        "max_f64" => max_f64(reps),
        "min_f64" => min_f64(reps),
        "nextafter_f64" => nextafter_f64(reps),
        "round_f64" => round_f64(reps),
        "round_f32" => round_f32(reps),
        "round_even_f64" => round_even_f64(reps),
        "round_even_f32" => round_even_f32(reps),
        "sin_f64" => sin_f64(reps),
        "sin_cos_f64" => sin_cos_f64(reps),
        "sinh_f64" => sinh_f64(reps),
        "tan_f64" => tan_f64(reps),
        "tanh_f64" => tanh_f64(reps),
        "trunc_f64" => trunc_f64(reps),
        "trunc_f32" => trunc_f32(reps),
        "is_sign_negative_f64" => is_sign_negative_f64(reps),
        "to_bits64" => to_bits64(reps),
        "to_bits32" => to_bits32(reps),
        "from_bits64" => from_bits64(reps),
        "from_bits32" => from_bits32(reps),
        "sqrt_f64" => sqrt_f64(reps),
        "isqrt_u8" => isqrt_u8(reps),
        "ilog10_u8" => ilog10_u8(reps),
        "ilog_u8" => ilog_u8(reps),
        "isqrt_u16" => isqrt_u16(reps),
        "ilog10_u16" => ilog10_u16(reps),
        "ilog_u16" => ilog_u16(reps),
        "isqrt_u32" => isqrt_u32(reps),
        "ilog10_u32" => ilog10_u32(reps),
        "ilog_u32" => ilog_u32(reps),
        "isqrt_u64" => isqrt_u64(reps),
        "ilog10_u64" => ilog10_u64(reps),
        "ilog_u64" => ilog_u64(reps),
        "parse_u64_base2" => parse_u64_base2(reps),
        "parse_u64_base16" => parse_u64_base16(reps),
        "parse_u64_base36" => parse_u64_base36(reps),
        "parse_i64_base2" => parse_i64_base2(reps),
        "parse_i64_base16" => parse_i64_base16(reps),
        "parse_i64_base36" => parse_i64_base36(reps),
        "nextafter_f32" => nextafter_f32(reps),
        "fmod" => fmod(reps),
        "modf" => modf(reps),
        "ilogb" => ilogb(reps),
        "ldexp" => ldexp(reps),
        "frexp" => frexp(reps),
        "sqrt_chain_f32" => sqrt_chain_f32(reps),
        "sqrt_chain_f64" => sqrt_chain_f64(reps),
        "parse_u8" => parse_u8(reps),
        "parse_i8" => parse_i8(reps),
        "parse_u16" => parse_u16(reps),
        "parse_i16" => parse_i16(reps),
        "parse_u32" => parse_u32(reps),
        "parse_i32" => parse_i32(reps),
        "add_carry_chain" => add_carry_chain(reps),
        "sub_borrow_chain" => sub_borrow_chain(reps),
        _ => std::process::exit(2),
    };
    println!("{name}\t{}\t{digest:016x}", ns * 1000 / units as u128);
}
