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

fn fingerprint<T: Copy + Into<u64>>(xs: &[T]) -> u64 {
    xs.iter()
        .fold(xs.len() as u64, |h, &x| h.rotate_left(9) ^ x.into())
}

fn text_hash(s: &str) -> u64 {
    fingerprint(s.as_bytes())
}

fn strings_hash(xs: &[String]) -> u64 {
    xs.iter()
        .fold(xs.len() as u64, |h, x| h.rotate_left(9) ^ text_hash(x))
}

fn sample_text(width: usize, n: usize) -> String {
    words(n)
        .into_iter()
        .map(|x| {
            let v = (x & 15) as u32;
            let code = match width {
                1 => 65 + v,
                2 => 1040 + v,
                3 => 12354 + v,
                4 => 128512 + v,
                _ if x & 7 == 0 => 32,
                _ if x & 15 == 3 => 1040 + v,
                _ => 65 + v,
            };
            char::from_u32(code).unwrap()
        })
        .collect()
}

fn parts_hash(parts: &[&str]) -> u64 {
    parts
        .iter()
        .fold(parts.len() as u64, |h, x| h.rotate_left(9) ^ text_hash(x))
}

struct Pcg(u128);
impl Pcg {
    fn draw(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(0x2360ed051fc65da44385df649fccf645)
            .wrapping_add(0x5851f42d4c957f2d14057b7ef767814f);
        let hi = (self.0 >> 64) as u64;
        let mix = (hi ^ (hi >> 32)).wrapping_mul(0xda942042e4dd58b5);
        (mix ^ (mix >> 48)).wrapping_mul((self.0 as u64) | 1)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n.is_power_of_two() {
            return self.draw() & (n - 1);
        }
        let limit = n.wrapping_neg() % n;
        loop {
            let wide = self.draw() as u128 * n as u128;
            if wide as u64 >= limit {
                return (wide >> 64) as u64;
            }
        }
    }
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
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| real(x) * 32.0 - 12.0)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).abs().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn abs_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (real(x) * 32.0 - 12.0) as f32)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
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
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| real(x) * 32.0 - 12.0)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).ceil().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ceil_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (real(x) * 32.0 - 12.0) as f32)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).ceil().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn copysign_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| real(x) * 32.0 - 12.0)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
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
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| real(x) * 32.0 - 12.0)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).mul_add(1.5, 0.25).to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn mul_add_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (real(x) * 32.0 - 12.0) as f32)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).mul_add(1.5, 0.25).to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn floor_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| real(x) * 32.0 - 12.0)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).floor().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn floor_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (real(x) * 32.0 - 12.0) as f32)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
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
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| real(x) * 32.0 - 12.0)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).max(0.4).to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn min_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| real(x) * 32.0 - 12.0)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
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
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| real(x) * 32.0 - 12.0)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).round().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn round_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (real(x) * 32.0 - 12.0) as f32)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).round().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn round_even_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| real(x) * 32.0 - 12.0)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).round_ties_even().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn round_even_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (real(x) * 32.0 - 12.0) as f32)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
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
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| real(x) * 32.0 - 12.0)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).trunc().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn trunc_f32(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (real(x) * 32.0 - 12.0) as f32)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add((x).trunc().to_bits() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn is_sign_negative_f64(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| real(x) * 32.0 - 12.0)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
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

fn reverse_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|seed| seed as u8).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.reverse();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_random_u8(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u8> = words(4096)
        .into_iter()
        .map(|seed| (seed & 127) as u8)
        .collect();
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_none_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = (0..4096).map(|i| (i & 1) as u8).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_all_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = (0..4096).map(|_| (7193u64) as u8).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_whole_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = (0..4096).map(|_| (82u64) as u8).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x == 82);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_whole_u8_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = (0..32).map(|_| (82u64) as u8).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x == 82);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn retain_even_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = (0..4096).map(|i| i as u8).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x & 1 == 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_even_u8_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = (0..32).map(|i| i as u8).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x & 1 == 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn reverse_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = words(4096).into_iter().map(|seed| seed as u16).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.reverse();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_random_u16(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u16> = words(4096)
        .into_iter()
        .map(|seed| (seed & 127) as u16)
        .collect();
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_none_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = (0..4096).map(|i| (i & 1) as u16).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_all_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = (0..4096).map(|_| (7193u64) as u16).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_whole_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = (0..4096).map(|_| (82u64) as u16).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x == 82);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_whole_u16_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = (0..32).map(|_| (82u64) as u16).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x == 82);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn retain_even_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = (0..4096).map(|i| i as u16).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x & 1 == 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_even_u16_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = (0..32).map(|i| i as u16).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x & 1 == 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn reverse_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(4096).into_iter().map(|seed| seed as u32).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.reverse();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_random_u32(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u32> = words(4096)
        .into_iter()
        .map(|seed| (seed & 127) as u32)
        .collect();
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_none_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = (0..4096).map(|i| (i & 1) as u32).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_all_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = (0..4096).map(|_| (7193u64) as u32).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_whole_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = (0..4096).map(|_| (82u64) as u32).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x == 82);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_whole_u32_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = (0..32).map(|_| (82u64) as u32).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x == 82);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn retain_even_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = (0..4096).map(|i| i as u32).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x & 1 == 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_even_u32_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = (0..32).map(|i| i as u32).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x & 1 == 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn retain_none_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = (0..4096).map(|_| (82u64) as u32).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x != 82);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_quarter_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = (0..4096).map(|i| i as u32).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x >= 1024);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn reverse_u64(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096).into_iter().map(|seed| seed as u64).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.reverse();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_random_u64(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(4096)
        .into_iter()
        .map(|seed| (seed & 127) as u64)
        .collect();
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_none_u64(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..4096).map(|i| (i & 1) as u64).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_all_u64(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..4096).map(|_| (7193u64) as u64).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_whole_u64(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..4096).map(|_| (82u64) as u64).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x == 82);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_whole_u64_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..32).map(|_| (82u64) as u64).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x == 82);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn retain_even_u64(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..4096).map(|i| i as u64).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x & 1 == 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn retain_even_u64_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..32).map(|i| i as u64).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.retain(|&x| x & 1 == 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn dedup_random_str_short(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<String> = words(1024)
        .into_iter()
        .map(|seed| format!("{:010x}", seed & 31))
        .collect();
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn dedup_none_str_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = (0..1024).map(|i| format!("{:010x}", i & 1)).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn dedup_all_str_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = (0..1024).map(|_| format!("{:010x}", 7193u64)).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn dedup_random_str_medium(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<String> = words(1024)
        .into_iter()
        .map(|seed| format!("{:064x}", seed & 31))
        .collect();
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn dedup_none_str_medium(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = (0..1024).map(|i| format!("{:064x}", i & 1)).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn dedup_all_str_medium(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = (0..1024).map(|_| format!("{:064x}", 7193u64)).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn dedup_random_str_long(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<String> = words(256)
        .into_iter()
        .map(|seed| format!("{:01024x}", seed & 31))
        .collect();
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 256, digest)
}

fn dedup_none_str_long(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = (0..256).map(|i| format!("{:01024x}", i & 1)).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 256, digest)
}

fn dedup_all_str_long(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = (0..256).map(|_| format!("{:01024x}", 7193u64)).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 256, digest)
}

fn stable_sort_ascending(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(4096);
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn stable_sort_ascending_short(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(24);
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 24, digest)
}

fn stable_sort_descending(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(4096);
    src.sort_unstable();
    src.reverse();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn stable_sort_descending_short(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(24);
    src.sort_unstable();
    src.reverse();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 24, digest)
}

fn stable_sort_mostly_ascending(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(4096);
    src.sort_unstable();
    for j in 0..32 {
        src.swap(j * 97, 4095 - j * 31);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn stable_sort_mostly_descending(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(4096);
    src.sort_unstable();
    src.reverse();
    for j in 0..32 {
        src.swap(j * 97, 4095 - j * 31);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn stable_sort_random(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn stable_sort_random_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(24);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 24, digest)
}

fn stable_sort_strings(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(4096)
        .into_iter()
        .map(|seed| format!("{seed:016x}"))
        .collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn sort_ascending(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(4096);
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn sort_ascending_short(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(24);
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 24, digest)
}

fn sort_descending(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(4096);
    src.sort_unstable();
    src.reverse();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn sort_descending_short(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(24);
    src.sort_unstable();
    src.reverse();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 24, digest)
}

fn sort_mostly_ascending(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(4096);
    src.sort_unstable();
    for j in 0..32 {
        src.swap(j * 97, 4095 - j * 31);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn sort_mostly_descending(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u64> = words(4096);
    src.sort_unstable();
    src.reverse();
    for j in 0..32 {
        src.swap(j * 97, 4095 - j * 31);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn sort_random(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn sort_random_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(24);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 24, digest)
}

fn sort_strings(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(4096)
        .into_iter()
        .map(|seed| format!("{seed:016x}"))
        .collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn sort_mod8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096).into_iter().map(|seed| seed & 7).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn sort_strings_ordered(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<String> = words(4096)
        .into_iter()
        .map(|seed| format!("{seed:016x}"))
        .collect();
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(strings_hash(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn copy_words(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let xs = black_box(&src).clone();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn fill_words(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let xs = vec![black_box(src[0]); 4096];
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn append_words(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut xs = src.clone();
        xs.extend_from_slice(black_box(&src));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn range_words(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let at = black_box(src[0] & 15);
        let xs: Vec<_> = (at..at + 4096).collect();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn copy_into_words(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 4096];
        let start = Instant::now();
        xs.copy_from_slice(black_box(&src));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn fill_bytes(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024).into_iter().map(|seed| seed as u8).collect();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.fill(0);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn sorted_words(reps: usize) -> (u128, usize, u64) {
    let mut src = words(4096);
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let yes = black_box(&src).is_sorted();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(yes)));
    }
    (elapsed, reps * 4096, digest)
}

fn contains_tail(reps: usize) -> (u128, usize, u64) {
    let mut src = words(4096);
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let yes = black_box(&src).contains(&src[4095]);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(yes)));
    }
    (elapsed, reps * 4096, digest)
}

fn starts_words(reps: usize) -> (u128, usize, u64) {
    let mut src = words(4096);
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let pat = src.clone();
        let start = Instant::now();
        let yes = black_box(&src).starts_with(&pat);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(yes)));
    }
    (elapsed, reps * 4096, digest)
}

fn ends_words(reps: usize) -> (u128, usize, u64) {
    let mut src = words(4096);
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let pat = src.clone();
        let start = Instant::now();
        let yes = black_box(&src).ends_with(&pat);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(yes)));
    }
    (elapsed, reps * 4096, digest)
}

fn binary_search_random(reps: usize) -> (u128, usize, u64) {
    let mut xs = words(8192);
    xs.sort_unstable();
    let queries = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&queries[at..at + 4096]) {
            sum = sum.wrapping_add(match xs.binary_search(&x) {
                Ok(_) => 1,
                Err(i) => i as u64 + 2,
            });
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn binary_search_dups(reps: usize) -> (u128, usize, u64) {
    let mut xs = words(8192);
    for v in &mut xs {
        *v &= 1023;
    }
    xs.sort_unstable();
    let mut queries = words(4128);
    for v in &mut queries {
        *v = xs[*v as usize & 8191];
    }
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&queries[at..at + 4096]) {
            sum = sum.wrapping_add(match xs.binary_search(&x) {
                Ok(_) => 1,
                Err(i) => i as u64 + 2,
            });
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn binary_search_worst(reps: usize) -> (u128, usize, u64) {
    let mut xs = words(8192);
    xs.sort_unstable();
    let mut queries = words(4128);
    for v in &mut queries {
        *v = xs[8191];
    }
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&queries[at..at + 4096]) {
            sum = sum.wrapping_add(match xs.binary_search(&x) {
                Ok(_) => 1,
                Err(i) => i as u64 + 2,
            });
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn count_ascii_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 16);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).chars().count();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 16, digest)
}

fn validate_ascii_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 16);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = std::str::from_utf8(black_box(src.as_bytes())).is_ok();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 16, digest)
}

fn count_ascii(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).chars().count();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 4096, digest)
}

fn validate_ascii(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = std::str::from_utf8(black_box(src.as_bytes())).is_ok();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 4096, digest)
}

fn count_cyrillic_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(2, 16);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).chars().count();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 16, digest)
}

fn count_cyrillic(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(2, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).chars().count();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 4096, digest)
}

fn count_kana_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(3, 16);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).chars().count();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 16, digest)
}

fn validate_kana_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(3, 16);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = std::str::from_utf8(black_box(src.as_bytes())).is_ok();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 16, digest)
}

fn count_kana(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(3, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).chars().count();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 4096, digest)
}

fn validate_kana(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(3, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = std::str::from_utf8(black_box(src.as_bytes())).is_ok();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 4096, digest)
}

fn count_emoji_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(4, 16);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).chars().count();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 16, digest)
}

fn count_emoji(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(4, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).chars().count();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 4096, digest)
}

fn validate_emoji(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(4, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = std::str::from_utf8(black_box(src.as_bytes())).is_ok();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 4096, digest)
}

fn count_mixed_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 16);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).chars().count();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 16, digest)
}

fn count_mixed(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).chars().count();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 4096, digest)
}

fn validate_mixed(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = std::str::from_utf8(black_box(src.as_bytes())).is_ok();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 4096, digest)
}

fn ascii_upper(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096).to_ascii_lowercase();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = src.clone();
        let start = Instant::now();
        out.make_ascii_uppercase();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn unicode_upper(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(2, 4096).to_lowercase();

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).to_uppercase();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn char_ascii_upper(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (x as u8 & 127) as char)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.to_ascii_uppercase() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ascii_lower(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = src.clone();
        let start = Instant::now();
        out.make_ascii_lowercase();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn unicode_lower(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).to_lowercase();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn char_ascii_lower(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (x as u8 & 127) as char)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.to_ascii_lowercase() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn digit_2(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (48 + (x as u8 & 63)) as char)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.to_digit(2).unwrap_or(99) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn digit_10(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (48 + (x as u8 & 63)) as char)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.to_digit(10).unwrap_or(99) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn digit_16(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (48 + (x as u8 & 63)) as char)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.to_digit(16).unwrap_or(99) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn digit_36(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (48 + (x as u8 & 63)) as char)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.to_digit(36).unwrap_or(99) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn digit_variable(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| (48 + (x as u8 & 63)) as char)
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(x.to_digit(2 + (r % 35) as u32).unwrap_or(99) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn is_ascii_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 32);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src.as_bytes()[0..]).is_ascii();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 32, digest)
}

fn starts_with_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 32);
    let pat = &src[..src.floor_char_boundary(3)];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).starts_with(pat);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 1, digest)
}

fn ends_with_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 32);
    let pat = &src[..src.floor_char_boundary(3)];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).ends_with(pat);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 1, digest)
}

fn split_space_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 32);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out: Vec<_> = black_box(&src).split(" ").collect();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(parts_hash(black_box(&out)));
    }
    (elapsed, reps * 32, digest)
}

fn split_pair_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 32);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out: Vec<_> = black_box(&src).split("AB").collect();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(parts_hash(black_box(&out)));
    }
    (elapsed, reps * 32, digest)
}

fn fields_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 32);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out: Vec<_> = black_box(&src).split_whitespace().collect();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(parts_hash(black_box(&out)));
    }
    (elapsed, reps * 32, digest)
}

fn eq_ascii_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 32);
    let other = src.to_ascii_lowercase();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).eq_ignore_ascii_case(&other);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 32, digest)
}

fn lower_text_short(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 32);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).to_lowercase();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 32, digest)
}

fn is_ascii(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src.as_bytes()[0..]).is_ascii();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 4096, digest)
}

fn is_ascii_offset(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src.as_bytes()[1..]).is_ascii();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 4096, digest)
}

fn starts_with(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);
    let pat = &src[..src.floor_char_boundary(3)];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).starts_with(pat);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 1, digest)
}

fn ends_with(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);
    let pat = &src[..src.floor_char_boundary(3)];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).ends_with(pat);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 1, digest)
}

fn split_space(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out: Vec<_> = black_box(&src).split(" ").collect();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(parts_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn split_pair(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out: Vec<_> = black_box(&src).split("AB").collect();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(parts_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn fields(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out: Vec<_> = black_box(&src).split_whitespace().collect();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(parts_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn eq_ascii(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);
    let other = src.to_ascii_lowercase();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).eq_ignore_ascii_case(&other);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 4096, digest)
}

fn trim_space(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);
    let s = format!("    {src}    ");
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&s).trim();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1, digest)
}

fn repeat_text(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 32);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).repeat(128);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn replace_text(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).replace("A", "xyz");
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn clone_text(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&src).clone();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn join_text(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 32);
    let parts = vec![src; 128];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&parts).join(",");
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn repair_invalid(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);
    let mut raw = src.into_bytes();
    for i in 0..128 {
        raw[i * 31] = 255;
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = String::from_utf8_lossy(black_box(&raw)).into_owned();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn repair_ascii(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);
    let raw = src.as_bytes();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = String::from_utf8_lossy(black_box(&raw)).into_owned();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn repair_mixed(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(3, 4096);
    let raw = src.as_bytes();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = String::from_utf8_lossy(black_box(&raw)).into_owned();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn append_ascii(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);
    let chars: Vec<_> = src.chars().collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for &c in black_box(&chars) {
            out.push(c);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn decode_ascii(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out: u64 = black_box(&src).chars().map(u64::from).sum();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 4096, digest)
}

fn append_latin(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(2, 4096);
    let chars: Vec<_> = src.chars().collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for &c in black_box(&chars) {
            out.push(c);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn append_kana(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(3, 4096);
    let chars: Vec<_> = src.chars().collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for &c in black_box(&chars) {
            out.push(c);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn decode_kana(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(3, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out: u64 = black_box(&src).chars().map(u64::from).sum();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 4096, digest)
}

fn append_max(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(4, 4096);
    let chars: Vec<_> = src.chars().collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for &c in black_box(&chars) {
            out.push(c);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn count_byte(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(0, 4096);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(src.as_bytes())
            .iter()
            .filter(|&&b| b == b'A')
            .count();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(out) as u64);
    }
    (elapsed, reps * 4096, digest)
}

fn compare_offset(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);
    let a = &src.as_bytes()[1..];
    let b = a.to_vec();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(a).cmp(&b).is_eq();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 4096, digest)
}

fn equal_offset(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);
    let a = &src.as_bytes()[1..];
    let b = a.to_vec();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(a) == b;
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 4096, digest)
}

fn compare_bytes(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);
    let a = &src.as_bytes()[0..];
    let b = a.to_vec();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(a).cmp(&b).is_eq();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 4096, digest)
}

fn equal_bytes(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);
    let a = &src.as_bytes()[0..];
    let b = a.to_vec();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(a) == b;
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(out)));
    }
    (elapsed, reps * 4096, digest)
}

fn append_u16_be(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = Vec::with_capacity(8192);
        let start = Instant::now();
        for &x in black_box(&src) {
            out.extend_from_slice(&(x as u16).to_be_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn put_u16_be(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = vec![0u8; 8192];
        let start = Instant::now();
        for (dst, &x) in out.chunks_exact_mut(2).zip(black_box(&src)) {
            dst.copy_from_slice(&(x as u16).to_be_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn append_u16_le(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = Vec::with_capacity(8192);
        let start = Instant::now();
        for &x in black_box(&src) {
            out.extend_from_slice(&(x as u16).to_le_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn put_u16_le(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = vec![0u8; 8192];
        let start = Instant::now();
        for (dst, &x) in out.chunks_exact_mut(2).zip(black_box(&src)) {
            dst.copy_from_slice(&(x as u16).to_le_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn append_u32_be(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = Vec::with_capacity(16384);
        let start = Instant::now();
        for &x in black_box(&src) {
            out.extend_from_slice(&(x as u32).to_be_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn put_u32_be(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = vec![0u8; 16384];
        let start = Instant::now();
        for (dst, &x) in out.chunks_exact_mut(4).zip(black_box(&src)) {
            dst.copy_from_slice(&(x as u32).to_be_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn append_u32_le(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = Vec::with_capacity(16384);
        let start = Instant::now();
        for &x in black_box(&src) {
            out.extend_from_slice(&(x as u32).to_le_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn put_u32_le(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = vec![0u8; 16384];
        let start = Instant::now();
        for (dst, &x) in out.chunks_exact_mut(4).zip(black_box(&src)) {
            dst.copy_from_slice(&(x as u32).to_le_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn append_u64_be(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = Vec::with_capacity(32768);
        let start = Instant::now();
        for &x in black_box(&src) {
            out.extend_from_slice(&(x as u64).to_be_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn put_u64_be(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = vec![0u8; 32768];
        let start = Instant::now();
        for (dst, &x) in out.chunks_exact_mut(8).zip(black_box(&src)) {
            dst.copy_from_slice(&(x as u64).to_be_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn append_u64_le(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = Vec::with_capacity(32768);
        let start = Instant::now();
        for &x in black_box(&src) {
            out.extend_from_slice(&(x as u64).to_le_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn put_u64_le(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = vec![0u8; 32768];
        let start = Instant::now();
        for (dst, &x) in out.chunks_exact_mut(8).zip(black_box(&src)) {
            dst.copy_from_slice(&(x as u64).to_le_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn read_float32s(reps: usize) -> (u128, usize, u64) {
    let data = sample_text(1, 16384);
    let src = data.as_bytes();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let sum: u64 = black_box(src)
            .chunks_exact(4)
            .map(|p| {
                let v = u32::from_be_bytes(p.try_into().unwrap());
                u64::from(f32::from_bits(v).to_bits())
            })
            .sum();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(sum));
    }
    (elapsed, reps * 4096, digest)
}

fn read_int32s(reps: usize) -> (u128, usize, u64) {
    let data = sample_text(1, 16384);
    let src = data.as_bytes();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let sum: u64 = black_box(src)
            .chunks_exact(4)
            .map(|p| {
                let v = u32::from_be_bytes(p.try_into().unwrap());
                u64::from(v)
            })
            .sum();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(sum));
    }
    (elapsed, reps * 4096, digest)
}

fn copy_bytes(reps: usize) -> (u128, usize, u64) {
    let data = sample_text(1, 16384);
    let src = data.as_bytes();
    let mut out = vec![0u8; 16384];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        out.copy_from_slice(black_box(src));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&out)));
    }
    (elapsed, reps * 16384, digest)
}

fn format_i8_bin(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:b}", x as i8).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_i8_oct(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:o}", x as i8).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_i8_hex(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:x}", x as i8).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_i16_bin(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:b}", x as i16).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_i16_oct(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:o}", x as i16).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_i16_hex(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:x}", x as i16).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_i32_bin(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:b}", x as i32).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_i32_oct(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:o}", x as i32).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_i32_hex(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:x}", x as i32).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_i64_bin(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:b}", x as i64).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_i64_oct(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:o}", x as i64).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_i64_hex(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = String::with_capacity(65536);
        let start = Instant::now();
        for &x in black_box(&xs) {
            write!(out, "{:x}", x as i64).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn push_text(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 7);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for _ in 0..1024 {
            out.push_str(black_box(&src));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_text(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let src = sample_text(1, 7);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for _ in 0..1024 {
            write!(out, "{}", black_box(&src)).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_pair(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let src = sample_text(1, 7);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for _ in 0..1024 {
            write!(out, "{}{}", black_box(&src), black_box(&src)).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_integer_pair(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for &x in black_box(&xs) {
            write!(out, "{x} {x}").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_integer_padding(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for &x in black_box(&xs) {
            write!(out, "{x:020}").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_integer_prefix(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for &x in black_box(&xs) {
            write!(out, "0x{x:x}").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn format_integer_boolean(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let xs = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for &x in black_box(&xs) {
            write!(out, "{}", x & 1 == 0).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn truncate_text(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 32);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out: String = black_box(&src).chars().take(14).collect();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 32, digest)
}

fn pcg_word(reps: usize) -> (u128, usize, u64) {
    let mut rng = Pcg((7193 << 64) | 4281);
    let mut sum = 0u64;
    let start = Instant::now();
    for _ in 0..reps * 4096 {
        sum = sum.wrapping_add(rng.draw());
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn pcg_real(reps: usize) -> (u128, usize, u64) {
    let mut rng = Pcg((7193 << 64) | 4281);
    let mut sum = 0u64;
    let start = Instant::now();
    for _ in 0..reps * 4096 {
        sum = sum
            .wrapping_add((((rng.draw() & ((1 << 53) - 1)) as f64) / 9007199254740992.0).to_bits());
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn pcg_below(reps: usize) -> (u128, usize, u64) {
    let mut rng = Pcg((7193 << 64) | 4281);
    let mut sum = 0u64;
    let start = Instant::now();
    for _ in 0..reps * 4096 {
        sum = sum.wrapping_add(rng.below(1000));
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn pcg_large(reps: usize) -> (u128, usize, u64) {
    let mut rng = Pcg((7193 << 64) | 4281);
    let mut sum = 0u64;
    let start = Instant::now();
    for _ in 0..reps * 4096 {
        sum = sum.wrapping_add(rng.below(4000000000000000000));
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn shuffle(reps: usize) -> (u128, usize, u64) {
    let mut rng = Pcg((7193 << 64) | 4281);
    let mut xs = words(30);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        for i in (1..xs.len()).rev() {
            xs.swap(i, rng.below(i as u64 + 1) as usize);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 30, digest)
}

fn path_join(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 16);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = std::path::Path::new("base").join(black_box(&src));
        let out = out.to_str().unwrap();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1, digest)
}

fn file_name(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 16);
    let s = format!("base/{src}");
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = std::path::Path::new(black_box(&s))
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1, digest)
}

fn ip_v4(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(u32::from(std::net::Ipv4Addr::from(x as u32)) as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ip_v6(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            let ip = std::net::Ipv6Addr::from(((x as u128) << 64) | x.rotate_left(7) as u128);
            let v = u128::from(ip);
            sum = sum.wrapping_add((v >> 64) as u64 ^ v as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn ip_equal(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(u64::from(
                std::net::Ipv4Addr::from(x as u32) == std::net::Ipv4Addr::from(x as u32 | 1),
            ));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn contains_v4(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(u64::from(x as u32 & (1u32 << 31) == 0));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn contains_v6(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(u64::from(x & (1u64 << 63) == 0));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_socket_v4(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| format!("127.0.0.1:{}", x & 65535))
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            let addr = x.parse::<std::net::SocketAddrV4>().unwrap();
            sum = sum.wrapping_add(u32::from(*addr.ip()) as u64 ^ addr.port() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn parse_socket_v6(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128)
        .into_iter()
        .map(|x| format!("[2001:db8::1]:{}", x & 65535))
        .collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for x in black_box(&xs[at..at + 4096]) {
            let addr = x.parse::<std::net::SocketAddrV6>().unwrap();
            let ip = u128::from(*addr.ip());
            sum = sum.wrapping_add((ip >> 64) as u64 ^ ip as u64 ^ addr.port() as u64);
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn format_socket(reps: usize) -> (u128, usize, u64) {
    let xs = words(1024);
    use std::fmt::Write;
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for &x in black_box(&xs) {
            write!(
                out,
                "{}",
                std::net::SocketAddrV4::new(std::net::Ipv4Addr::from(x as u32), (x >> 32) as u16)
            )
            .unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(text_hash(black_box(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn filter_count(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(u64::from(x % 3 == 0));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn filter_sum(reps: usize) -> (u128, usize, u64) {
    let xs = words(4128);
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(if x % 3 == 0 { x } else { 0 });
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn enumerate_sum(reps: usize) -> (u128, usize, u64) {
    let xs = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let xs = black_box(&xs);
        let sum = (0..4096)
            .step_by(1)
            .fold(0u64, |acc, i| acc.wrapping_add(xs[i] ^ i as u64));
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(sum));
    }
    (elapsed, reps * 4096, digest)
}

fn skip_sum(reps: usize) -> (u128, usize, u64) {
    let xs = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let xs = black_box(&xs);
        let sum = (256..4096)
            .step_by(1)
            .fold(0u64, |acc, i| acc.wrapping_add(xs[i]));
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(sum));
    }
    (elapsed, reps * 3840, digest)
}

fn stride_sum(reps: usize) -> (u128, usize, u64) {
    let xs = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let xs = black_box(&xs);
        let sum = (0..4096)
            .step_by(3)
            .fold(0u64, |acc, i| acc.wrapping_add(xs[i]));
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(sum));
    }
    (elapsed, reps * 1366, digest)
}

fn zip_sum(reps: usize) -> (u128, usize, u64) {
    let xs = words(4096);
    let ys = words(4128);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let xs = black_box(&xs);
        let sum = (256..4096)
            .step_by(1)
            .fold(0u64, |acc, i| acc.wrapping_add(xs[i].wrapping_add(ys[i])));
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(sum));
    }
    (elapsed, reps * 3840, digest)
}

fn sum_list(reps: usize) -> (u128, usize, u64) {
    let xs = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let xs = black_box(&xs);
        let sum = (0..4096)
            .step_by(1)
            .fold(0u64, |acc, i| acc.wrapping_add(xs[i]));
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(sum));
    }
    (elapsed, reps * 4096, digest)
}

fn max_value(reps: usize) -> (u128, usize, u64) {
    let xs = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut best = 0u64;
        for &x in black_box(&xs) {
            best = best.max(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(best));
    }
    (elapsed, reps * 4096, digest)
}

fn max_key(reps: usize) -> (u128, usize, u64) {
    let xs = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut best = 0u64;
        for &x in black_box(&xs) {
            if x.rotate_left(13) > best.rotate_left(13) {
                best = x;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(best));
    }
    (elapsed, reps * 4096, digest)
}

fn compare_lists(reps: usize) -> (u128, usize, u64) {
    let xs = words(4096);
    let mut ys = xs.clone();
    ys[4095] ^= 1;
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let value = black_box(&xs) < black_box(&ys);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(value)));
    }
    (elapsed, reps * 4096, digest)
}

fn zip_add(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4096).into_iter().map(real).collect();
    let mut ys = xs.clone();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        for (y, x) in ys.iter_mut().zip(&xs) {
            *y += x;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(
            black_box(&ys)
                .iter()
                .fold(0u64, |h, v| h.rotate_left(9) ^ v.to_bits()),
        );
    }
    (elapsed, reps * 4096, digest)
}

fn all_alpha(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4096)
        .into_iter()
        .map(|x| (65 + x % 26) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let yes = black_box(&xs).iter().all(u8::is_ascii_alphabetic);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(yes)));
    }
    (elapsed, reps * 4096, digest)
}

fn all_alnum(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4096)
        .into_iter()
        .map(|x| (65 + x % 26) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let yes = black_box(&xs).iter().all(u8::is_ascii_alphanumeric);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(yes)));
    }
    (elapsed, reps * 4096, digest)
}

fn all_digit(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4096)
        .into_iter()
        .map(|x| (48 + x % 10) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let yes = black_box(&xs).iter().all(u8::is_ascii_digit);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(yes)));
    }
    (elapsed, reps * 4096, digest)
}

fn all_hex(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4096)
        .into_iter()
        .map(|x| (65 + x % 6) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let yes = black_box(&xs).iter().all(u8::is_ascii_hexdigit);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(yes)));
    }
    (elapsed, reps * 4096, digest)
}

fn all_whitespace(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4096).into_iter().map(|x| (9 + x % 2) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let yes = black_box(&xs).iter().all(u8::is_ascii_whitespace);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(u64::from(black_box(yes)));
    }
    (elapsed, reps * 4096, digest)
}

fn random_insert(reps: usize) -> (u128, usize, u64) {
    let keys = words(100);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = words(130);
        let start = Instant::now();
        for &x in &keys {
            xs.insert(x as usize % (xs.len() + 1), x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 100, digest)
}

fn random_remove(reps: usize) -> (u128, usize, u64) {
    let keys = words(100);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = words(130);
        let start = Instant::now();
        for &x in &keys {
            xs.remove(x as usize % xs.len());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 100, digest)
}

fn deque_push(reps: usize) -> (u128, usize, u64) {
    use std::collections::VecDeque;
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = VecDeque::new();
        let start = Instant::now();
        for &x in &src {
            q.push_front(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(
            black_box(&q)
                .iter()
                .fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        );
    }
    (elapsed, reps * 1024, digest)
}

fn deque_fold(reps: usize) -> (u128, usize, u64) {
    use std::collections::VecDeque;
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = VecDeque::new();
        q.extend(src.iter().copied());
        let start = Instant::now();
        let v = q.iter().fold(0u64, |acc, &x| acc.wrapping_add(x));
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn deque_mutate(reps: usize) -> (u128, usize, u64) {
    use std::collections::VecDeque;
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = VecDeque::new();
        q.extend(src.iter().copied());
        let start = Instant::now();
        for x in &mut q {
            *x ^= 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(
            black_box(&q)
                .iter()
                .fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        );
    }
    (elapsed, reps * 1024, digest)
}

fn deque_pop(reps: usize) -> (u128, usize, u64) {
    use std::collections::VecDeque;
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = VecDeque::new();
        q.extend(src.iter().copied());
        let start = Instant::now();
        let mut v = 0u64;
        while let Some(x) = q.pop_front() {
            v = v.wrapping_add(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn heapify(reps: usize) -> (u128, usize, u64) {
    use std::{cmp::Reverse, collections::BinaryHeap};
    let xs: Vec<_> = words(4096).into_iter().map(Reverse).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let src = black_box(xs.clone());
        let start = Instant::now();
        let mut q = BinaryHeap::from(src);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add({
            let mut h = 0u64;
            while let Some(Reverse(x)) = q.pop() {
                h = h.rotate_left(9) ^ x;
            }
            h
        });
    }
    (elapsed, reps * 4096, digest)
}

fn map_clone(reps: usize) -> (u128, usize, u64) {
    use std::collections::HashMap;
    let keys = words(2048);
    let src: HashMap<_, _> = keys.iter().map(|&x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let dest = black_box(&src).clone();
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(
            black_box(&dest)
                .iter()
                .fold(0u64, |h, (&k, &v)| h.wrapping_add(k.rotate_left(9) ^ v)),
        );
    }
    (elapsed, reps * 2048, digest)
}

fn map_copy(reps: usize) -> (u128, usize, u64) {
    use std::collections::HashMap;
    let keys = words(2048);
    let src: HashMap<_, _> = keys.iter().map(|&x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut dest = HashMap::new();
        for (&k, &v) in black_box(&src) {
            dest.insert(k, v);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(
            black_box(&dest)
                .iter()
                .fold(0u64, |h, (&k, &v)| h.wrapping_add(k.rotate_left(9) ^ v)),
        );
    }
    (elapsed, reps * 2048, digest)
}

fn map_miss(reps: usize) -> (u128, usize, u64) {
    use std::collections::HashMap;
    let keys = words(2048);
    let src: HashMap<_, _> = keys.iter().map(|&x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let sum = black_box(&keys)
            .iter()
            .filter(|&&x| !src.contains_key(&(x ^ 1)))
            .count() as u64;
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(sum));
    }
    (elapsed, reps * 2048, digest)
}

fn set_union(reps: usize) -> (u128, usize, u64) {
    use std::collections::HashSet;
    let xs = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut a: HashSet<_> = xs.iter().copied().collect();
        let b: HashSet<_> = xs.iter().map(|&x| x | 1).collect();
        let start = Instant::now();
        a.extend(b);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(&a).iter().copied().fold(0u64, u64::wrapping_add));
    }
    (elapsed, reps * 2048, digest)
}

fn set_difference(reps: usize) -> (u128, usize, u64) {
    use std::collections::HashSet;
    let xs = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut a: HashSet<_> = xs.iter().copied().collect();
        let b: HashSet<_> = xs.iter().map(|&x| x | 1).collect();
        let start = Instant::now();
        for x in b {
            a.remove(&x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(&a).iter().copied().fold(0u64, u64::wrapping_add));
    }
    (elapsed, reps * 2048, digest)
}

fn tree_endpoints(reps: usize) -> (u128, usize, u64) {
    use std::collections::BTreeMap;
    let m: BTreeMap<_, _> = words(1024).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let (&a, &b) = black_box(&m).first_key_value().unwrap();
        let (&c, &d) = black_box(&m).last_key_value().unwrap();
        let value = a ^ b ^ c ^ d;
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(value));
    }
    (elapsed, reps * 1, digest)
}

fn tree_reverse(reps: usize) -> (u128, usize, u64) {
    use std::collections::BTreeMap;
    let m: BTreeMap<_, _> = words(1024).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let value = black_box(&m)
            .iter()
            .rev()
            .fold(0u64, |h, (&a, &b)| h.rotate_left(9) ^ a ^ b);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(value));
    }
    (elapsed, reps * 1024, digest)
}

fn prefix_mask(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| x as u32).collect();
    let mut sum = 17u64;
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(u64::from(x & 0xffffe000));
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn binary_floats(reps: usize) -> (u128, usize, u64) {
    let xs: Vec<_> = words(4128).into_iter().map(|x| real(x)).collect();
    let mut sum = 17u64;
    let sorted: Vec<_> = (0..4096).map(|i| i as f64 / 4096.0).collect();
    let start = Instant::now();
    for r in 0..reps {
        let at = r & 31;
        for &x in black_box(&xs[at..at + 4096]) {
            sum = sum.wrapping_add(match sorted.binary_search_by(|y| y.total_cmp(&x)) {
                Ok(i) => i as u64,
                Err(i) => i as u64 + 4096,
            });
        }
    }
    (start.elapsed().as_nanos(), reps * 4096, sum)
}

fn buffer_feed(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);
    let raw = src.as_bytes();
    use std::collections::VecDeque;
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut buf = VecDeque::<u8>::new();
        let start = Instant::now();
        for chunk in raw.chunks(64) {
            buf.extend(chunk);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(buf.make_contiguous())));
    }
    (elapsed, reps * 4096, digest)
}

fn buffer_read(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);
    let raw = src.as_bytes();
    use std::collections::VecDeque;
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut buf = VecDeque::<u8>::new();
        buf.extend(raw);
        let start = Instant::now();
        let mut sum = 0u64;
        for _ in 0..256 {
            sum += buf.drain(..16).map(u64::from).sum::<u64>();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(sum ^ fingerprint(black_box(buf.make_contiguous())));
    }
    (elapsed, reps * 4096, digest)
}

fn buffer_interleave(reps: usize) -> (u128, usize, u64) {
    let src = sample_text(1, 4096);
    let raw = src.as_bytes();
    use std::collections::VecDeque;
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut buf = VecDeque::<u8>::new();
        let start = Instant::now();
        let mut sum = 0u64;
        for j in 0..256 {
            buf.extend(&raw[j * 16..j * 16 + 16]);
            sum += buf.drain(..12).map(u64::from).sum::<u64>();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(sum ^ fingerprint(black_box(buf.make_contiguous())));
    }
    (elapsed, reps * 4096, digest)
}

fn stable_sort_costly(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(1024);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_by(|a, b| real(*a).cos().total_cmp(&real(*b).cos()));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn stable_sort_decimal(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(1024);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_by(|a, b| a.to_string().cmp(&b.to_string()));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn stable_sort_wide(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(1024).into_iter().map(|x| [x; 16]).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(xs.as_flattened())));
    }
    (elapsed, reps * 1024, digest)
}

fn sort_costly(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(1024);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable_by(|a, b| real(*a).cos().total_cmp(&real(*b).cos()));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn sort_decimal(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(1024);

    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable_by(|a, b| a.to_string().cmp(&b.to_string()));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn sort_wide(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(1024).into_iter().map(|x| [x; 16]).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(xs.as_flattened())));
    }
    (elapsed, reps * 1024, digest)
}

fn dedup_wide_all(reps: usize) -> (u128, usize, u64) {
    let src = vec![[words(1)[0]; 4]; 4096];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(xs.as_flattened())));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_wide_none(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = (0u64..4096).map(|i| [i & 1; 4]).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(xs.as_flattened())));
    }
    (elapsed, reps * 4096, digest)
}

fn dedup_wide_random(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<_> = words(4096).into_iter().map(|x| [x & 127; 4]).collect();
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.dedup();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(xs.as_flattened())));
    }
    (elapsed, reps * 4096, digest)
}

fn reverse_rgb(reps: usize) -> (u128, usize, u64) {
    let mut xs: Vec<_> = words(4096)
        .into_iter()
        .map(|x| [x as u8, (x >> 8) as u8, (x >> 16) as u8])
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        xs.reverse();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(fingerprint(black_box(xs.as_flattened())));
    }
    (elapsed, reps * 4096, digest)
}

fn tuple_order(reps: usize) -> (u128, usize, u64) {
    let pairs: Vec<_> = words(128)
        .into_iter()
        .map(|x| (format!("{:020x}", x & 15), x))
        .collect();
    let keys = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let sum = black_box(&keys)
            .iter()
            .filter(|&&x| pairs[(x & 127) as usize] < pairs[((x >> 7) & 127) as usize])
            .count() as u64;
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(sum));
    }
    (elapsed, reps * 4096, digest)
}

fn unstable_even_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = (0..4096).map(|i| i as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] & 1 == 0 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn unstable_none_u32(reps: usize) -> (u128, usize, u64) {
    let src = vec![82u32; 4096];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] != 82 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn unstable_quarter_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = (0..4096).map(|i| i as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] >= 1024 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn unstable_even_u16_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = (0..32).map(|i| i as u16).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] & 1 == 0 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn unstable_even_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = (0..4096).map(|i| i as u16).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] & 1 == 0 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn unstable_even_u32_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = (0..32).map(|i| i as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] & 1 == 0 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn unstable_even_u64_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..32).map(|i| i as u64).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] & 1 == 0 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn unstable_even_u64(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..4096).map(|i| i as u64).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] & 1 == 0 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn unstable_even_u8_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = (0..32).map(|i| i as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] & 1 == 0 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn unstable_even_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = (0..4096).map(|i| i as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] & 1 == 0 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn unstable_whole_u32(reps: usize) -> (u128, usize, u64) {
    let src = vec![82u32; 4096];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] == 82 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn unstable_whole_u16_short(reps: usize) -> (u128, usize, u64) {
    let src = vec![82u16; 32];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] == 82 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn unstable_whole_u16(reps: usize) -> (u128, usize, u64) {
    let src = vec![82u16; 4096];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] == 82 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn unstable_whole_u32_short(reps: usize) -> (u128, usize, u64) {
    let src = vec![82u32; 32];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] == 82 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn unstable_whole_u64_short(reps: usize) -> (u128, usize, u64) {
    let src = vec![82u64; 32];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] == 82 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn unstable_whole_u64(reps: usize) -> (u128, usize, u64) {
    let src = vec![82u64; 4096];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] == 82 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn unstable_whole_u8_short(reps: usize) -> (u128, usize, u64) {
    let src = vec![82u8; 32];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] == 82 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn unstable_whole_u8(reps: usize) -> (u128, usize, u64) {
    let src = vec![82u8; 4096];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut i = 0;
        let mut end = xs.len();
        while i < end {
            if xs[i] == 82 {
                i += 1;
            } else {
                end -= 1;
                xs.swap(i, end);
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn ring_half_linear_short(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(32);
        for i in 0..32 {
            q.push_back(u64::from(i < 16));
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 32, digest)
}

fn ring_half_linear(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(4096);
        for i in 0..4096 {
            q.push_back(u64::from(i < 2048));
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 4096, digest)
}

fn ring_half_wrapped_short(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(32);
        for i in 0..32 {
            q.push_back(u64::from(i < 16));
        }
        for _ in 0..16 {
            let x = q.pop_front().unwrap();
            q.push_back(x);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 32, digest)
}

fn ring_half_wrapped(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(4096);
        for i in 0..4096 {
            q.push_back(u64::from(i < 2048));
        }
        for _ in 0..2048 {
            let x = q.pop_front().unwrap();
            q.push_back(x);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 4096, digest)
}

fn ring_odd_linear_short(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(32);
        for i in 0..32 {
            q.push_back((i & 1) as u64);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 32, digest)
}

fn ring_odd_linear(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(4096);
        for i in 0..4096 {
            q.push_back((i & 1) as u64);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 4096, digest)
}

fn ring_odd_wrapped_short(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(32);
        for i in 0..32 {
            q.push_back((i & 1) as u64);
        }
        for _ in 0..16 {
            let x = q.pop_front().unwrap();
            q.push_back(x);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 32, digest)
}

fn ring_odd_wrapped(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(4096);
        for i in 0..4096 {
            q.push_back((i & 1) as u64);
        }
        for _ in 0..2048 {
            let x = q.pop_front().unwrap();
            q.push_back(x);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 4096, digest)
}

fn ring_rand50_linear_short(reps: usize) -> (u128, usize, u64) {
    let src = words(32);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(32);
        for i in 0..32 {
            q.push_back(src[i] & 1);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 32, digest)
}

fn ring_rand50_linear(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(4096);
        for i in 0..4096 {
            q.push_back(src[i] & 1);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 4096, digest)
}

fn ring_rand50_wrapped_short(reps: usize) -> (u128, usize, u64) {
    let src = words(32);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(32);
        for i in 0..32 {
            q.push_back(src[i] & 1);
        }
        for _ in 0..16 {
            let x = q.pop_front().unwrap();
            q.push_back(x);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 32, digest)
}

fn ring_rand50_wrapped(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(4096);
        for i in 0..4096 {
            q.push_back(src[i] & 1);
        }
        for _ in 0..2048 {
            let x = q.pop_front().unwrap();
            q.push_back(x);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 4096, digest)
}

fn ring_whole_linear_short(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(32);
        for _ in 0..32 {
            q.push_back(0);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 32, digest)
}

fn ring_whole_linear(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(4096);
        for _ in 0..4096 {
            q.push_back(0);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 4096, digest)
}

fn ring_whole_wrapped_short(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(32);
        for _ in 0..32 {
            q.push_back(0);
        }
        for _ in 0..16 {
            let x = q.pop_front().unwrap();
            q.push_back(x);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 32, digest)
}

fn ring_whole_wrapped(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::<u64>::with_capacity(4096);
        for _ in 0..4096 {
            q.push_back(0);
        }
        for _ in 0..2048 {
            let x = q.pop_front().unwrap();
            q.push_back(x);
        }
        let mut q = black_box(q);
        let start = Instant::now();
        let mut count = 0;
        for i in 0..q.len() {
            let v = q[i];
            if v == 0 {
                if i != count {
                    q[count] = v;
                }
                count += 1;
            }
        }
        while q.len() > count {
            q.pop_back();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 4096, digest)
}

fn collect_even_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(4096).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = Vec::with_capacity(4096);
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            if x & 1 == 0 {
                xs.push(x);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn collect_even_u32_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(32).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = Vec::with_capacity(32);
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            if x & 1 == 0 {
                xs.push(x);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn ring_extend(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::new();
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            q.push_back(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 1024, digest)
}

fn ring_append(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut q = std::collections::VecDeque::from(src.clone());
        let mut other = black_box(q.clone());
        let start = Instant::now();
        while let Some(x) = other.pop_front() {
            q.push_back(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            (q.len() as u64).rotate_left(17) ^ q.iter().fold(0u64, |h, &v| h.rotate_left(9) ^ v),
        ));
    }
    (elapsed, reps * 1024, digest)
}

fn flip_span<T>(xs: &mut [T], start: usize, end: usize) {
    for i in 0..(end - start) / 2 {
        xs.swap(start + i, end - 1 - i);
    }
}

fn rotate_u64_one(reps: usize) -> (u128, usize, u64) {
    let src = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        flip_span(&mut xs, 0, 1);
        flip_span(&mut xs, 1, 2048);
        flip_span(&mut xs, 0, 2048);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 2048, digest)
}

fn digest_big_items(xs: &[(u64, u64, u64, u64, u64, u64, u64, u64)]) -> u64 {
    xs.iter().fold(xs.len() as u64, |v, x| {
        v.rotate_left(7)
            ^ (x.0 as u64).rotate_left(0)
            ^ (x.1 as u64).rotate_left(5)
            ^ (x.2 as u64).rotate_left(10)
            ^ (x.3 as u64).rotate_left(15)
            ^ (x.4 as u64).rotate_left(20)
            ^ (x.5 as u64).rotate_left(25)
            ^ (x.6 as u64).rotate_left(30)
            ^ (x.7 as u64).rotate_left(35)
    })
}

fn rotate_big_odd(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(2048)
        .into_iter()
        .map(|x| {
            (
                (x >> 0) as u64,
                (x >> 8) as u64,
                (x >> 16) as u64,
                (x >> 24) as u64,
                (x >> 32) as u64,
                (x >> 40) as u64,
                (x >> 48) as u64,
                (x >> 56) as u64,
            )
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        flip_span(&mut xs, 0, 1025);
        flip_span(&mut xs, 1025, 2048);
        flip_span(&mut xs, 0, 2048);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(digest_big_items(&xs)));
    }
    (elapsed, reps * 2048, digest)
}

fn rotate_u8_odd(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(2048).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        flip_span(&mut xs, 0, 1025);
        flip_span(&mut xs, 1025, 2048);
        flip_span(&mut xs, 0, 2048);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 2048, digest)
}

fn rotate_strings_odd(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(2048)
        .into_iter()
        .map(|x| format!("{x:016x}"))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        flip_span(&mut xs, 0, 1025);
        flip_span(&mut xs, 1025, 2048);
        flip_span(&mut xs, 0, 2048);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(strings_hash(&xs)));
    }
    (elapsed, reps * 2048, digest)
}

fn rotate_u64_odd(reps: usize) -> (u128, usize, u64) {
    let src = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        flip_span(&mut xs, 0, 1025);
        flip_span(&mut xs, 1025, 2048);
        flip_span(&mut xs, 0, 2048);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 2048, digest)
}

fn rotate_u64_half(reps: usize) -> (u128, usize, u64) {
    let src = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        flip_span(&mut xs, 0, 1024);
        flip_span(&mut xs, 1024, 2048);
        flip_span(&mut xs, 0, 2048);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 2048, digest)
}

fn rotate_u64_one_short(reps: usize) -> (u128, usize, u64) {
    let src = words(32);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        flip_span(&mut xs, 0, 1);
        flip_span(&mut xs, 1, 32);
        flip_span(&mut xs, 0, 32);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn rotate_u64_half_short(reps: usize) -> (u128, usize, u64) {
    let src = words(32);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        flip_span(&mut xs, 0, 16);
        flip_span(&mut xs, 16, 32);
        flip_span(&mut xs, 0, 32);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn rotate_u64_odd_short(reps: usize) -> (u128, usize, u64) {
    let src = words(32);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        flip_span(&mut xs, 0, 17);
        flip_span(&mut xs, 17, 32);
        flip_span(&mut xs, 0, 32);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn digest_rgb_items(xs: &[(u8, u8, u8)]) -> u64 {
    xs.iter().fold(xs.len() as u64, |v, x| {
        v.rotate_left(7)
            ^ (x.0 as u64).rotate_left(0)
            ^ (x.1 as u64).rotate_left(5)
            ^ (x.2 as u64).rotate_left(10)
    })
}

fn rotate_rgb_odd(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(2048)
        .into_iter()
        .map(|x| ((x >> 0) as u8, (x >> 8) as u8, (x >> 16) as u8))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        flip_span(&mut xs, 0, 1025);
        flip_span(&mut xs, 1025, 2048);
        flip_span(&mut xs, 0, 2048);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(digest_rgb_items(&xs)));
    }
    (elapsed, reps * 2048, digest)
}

fn digest_4x_items(xs: &[(u64, u64, u64, u64)]) -> u64 {
    xs.iter().fold(xs.len() as u64, |v, x| {
        v.rotate_left(7)
            ^ (x.0 as u64).rotate_left(0)
            ^ (x.1 as u64).rotate_left(5)
            ^ (x.2 as u64).rotate_left(10)
            ^ (x.3 as u64).rotate_left(15)
    })
}

fn swap_blocks_4x_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(60)
        .into_iter()
        .map(|x| {
            (
                (x >> 0) as u64,
                (x >> 8) as u64,
                (x >> 16) as u64,
                (x >> 24) as u64,
            )
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for i in 0..30 {
            xs.swap(i, i + 30);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(digest_4x_items(&xs)));
    }
    (elapsed, reps * 30, digest)
}

fn swap_blocks_4x(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(6000)
        .into_iter()
        .map(|x| {
            (
                (x >> 0) as u64,
                (x >> 8) as u64,
                (x >> 16) as u64,
                (x >> 24) as u64,
            )
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for i in 0..3000 {
            xs.swap(i, i + 3000);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(digest_4x_items(&xs)));
    }
    (elapsed, reps * 3000, digest)
}

fn digest_5x_items(xs: &[(u64, u64, u64, u64, u64)]) -> u64 {
    xs.iter().fold(xs.len() as u64, |v, x| {
        v.rotate_left(7)
            ^ (x.0 as u64).rotate_left(0)
            ^ (x.1 as u64).rotate_left(5)
            ^ (x.2 as u64).rotate_left(10)
            ^ (x.3 as u64).rotate_left(15)
            ^ (x.4 as u64).rotate_left(20)
    })
}

fn swap_blocks_5x_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(60)
        .into_iter()
        .map(|x| {
            (
                (x >> 0) as u64,
                (x >> 8) as u64,
                (x >> 16) as u64,
                (x >> 24) as u64,
                (x >> 32) as u64,
            )
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for i in 0..30 {
            xs.swap(i, i + 30);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(digest_5x_items(&xs)));
    }
    (elapsed, reps * 30, digest)
}

fn swap_blocks_5x(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(6000)
        .into_iter()
        .map(|x| {
            (
                (x >> 0) as u64,
                (x >> 8) as u64,
                (x >> 16) as u64,
                (x >> 24) as u64,
                (x >> 32) as u64,
            )
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for i in 0..3000 {
            xs.swap(i, i + 3000);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(digest_5x_items(&xs)));
    }
    (elapsed, reps * 3000, digest)
}

fn swap_blocks_rgb_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(60)
        .into_iter()
        .map(|x| ((x >> 0) as u8, (x >> 8) as u8, (x >> 16) as u8))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for i in 0..30 {
            xs.swap(i, i + 30);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(digest_rgb_items(&xs)));
    }
    (elapsed, reps * 30, digest)
}

fn swap_blocks_rgb(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(6000)
        .into_iter()
        .map(|x| ((x >> 0) as u8, (x >> 8) as u8, (x >> 16) as u8))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for i in 0..3000 {
            xs.swap(i, i + 3000);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(digest_rgb_items(&xs)));
    }
    (elapsed, reps * 3000, digest)
}

fn swap_blocks_u8_short(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(60).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for i in 0..30 {
            xs.swap(i, i + 30);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 30, digest)
}

fn swap_blocks_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(6000).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for i in 0..3000 {
            xs.swap(i, i + 3000);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 3000, digest)
}

fn swap_blocks_u64_short(reps: usize) -> (u128, usize, u64) {
    let src = words(60);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for i in 0..30 {
            xs.swap(i, i + 30);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 30, digest)
}

fn swap_blocks_u64(reps: usize) -> (u128, usize, u64) {
    let src = words(6000);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for i in 0..3000 {
            xs.swap(i, i + 3000);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 3000, digest)
}

fn write_indices(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 256];
        let start = Instant::now();
        for (i, x) in xs.iter_mut().enumerate() {
            *x = i as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 256, digest)
}

fn count_filter_4byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(4, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v += u64::from(x & 192 != 128);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_iter_4byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(4, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in black_box(&s).chars() {
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_manual_4byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(4, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut i = 0;
        while i < xs.len() {
            let x = xs[i];
            i += if x < 128 {
                1
            } else if x < 224 {
                2
            } else if x < 240 {
                3
            } else {
                4
            };
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_filter_4byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(4, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v += u64::from(x & 192 != 128);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn count_iter_4byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(4, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in black_box(&s).chars() {
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn count_manual_4byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(4, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut i = 0;
        while i < xs.len() {
            let x = xs[i];
            i += if x < 128 {
                1
            } else if x < 224 {
                2
            } else if x < 240 {
                3
            } else {
                4
            };
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn count_filter_1byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v += u64::from(x & 192 != 128);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_iter_1byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in black_box(&s).chars() {
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_manual_1byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut i = 0;
        while i < xs.len() {
            let x = xs[i];
            i += if x < 128 {
                1
            } else if x < 224 {
                2
            } else if x < 240 {
                3
            } else {
                4
            };
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_filter_1byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v += u64::from(x & 192 != 128);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn count_iter_1byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in black_box(&s).chars() {
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn count_manual_1byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut i = 0;
        while i < xs.len() {
            let x = xs[i];
            i += if x < 128 {
                1
            } else if x < 224 {
                2
            } else if x < 240 {
                3
            } else {
                4
            };
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn count_filter_2byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(2, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v += u64::from(x & 192 != 128);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_iter_2byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(2, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in black_box(&s).chars() {
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_manual_2byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(2, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut i = 0;
        while i < xs.len() {
            let x = xs[i];
            i += if x < 128 {
                1
            } else if x < 224 {
                2
            } else if x < 240 {
                3
            } else {
                4
            };
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_filter_2byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(2, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v += u64::from(x & 192 != 128);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn count_iter_2byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(2, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in black_box(&s).chars() {
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn count_manual_2byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(2, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut i = 0;
        while i < xs.len() {
            let x = xs[i];
            i += if x < 128 {
                1
            } else if x < 224 {
                2
            } else if x < 240 {
                3
            } else {
                4
            };
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn count_filter_3byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(3, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v += u64::from(x & 192 != 128);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_iter_3byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(3, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in black_box(&s).chars() {
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_manual_3byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(3, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut i = 0;
        while i < xs.len() {
            let x = xs[i];
            i += if x < 128 {
                1
            } else if x < 224 {
                2
            } else if x < 240 {
                3
            } else {
                4
            };
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn count_filter_3byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(3, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v += u64::from(x & 192 != 128);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn count_iter_3byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(3, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in black_box(&s).chars() {
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn count_manual_3byte_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(3, 16);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut i = 0;
        while i < xs.len() {
            let x = xs[i];
            i += if x < 128 {
                1
            } else if x < 224 {
                2
            } else if x < 240 {
                3
            } else {
                4
            };
            v += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn decode_mixed(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for c in black_box(&s).chars() {
            v += c as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn check_control(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| ((x & 7) + 1) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 1u64;
        for &x in xs {
            if !(x < 32 || x == 127) {
                v = 0;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn check_graphic(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| ((x & 7) + 33) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 1u64;
        for &x in xs {
            if !(x >= 33 && x <= 126) {
                v = 0;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn check_lowercase(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| ((x & 7) + 97) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 1u64;
        for &x in xs {
            if !(x >= 97 && x <= 122) {
                v = 0;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn check_uppercase(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| ((x & 7) + 65) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 1u64;
        for &x in xs {
            if !(x >= 65 && x <= 90) {
                v = 0;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn check_punctuation(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| ((x & 7) + 33) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 1u64;
        for &x in xs {
            if !((x >= 33 && x <= 47)
                || (x >= 58 && x <= 64)
                || (x >= 91 && x <= 96)
                || (x >= 123 && x <= 126))
            {
                v = 0;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn ascii_words(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 4097);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 1u64;
        for j in 0..512 {
            let i = j * 8 + 0;
            let group = u64::from_le_bytes(xs[i + 0..i + 8].try_into().unwrap());
            if group & 0x8080808080808080 != 0 {
                v = 0;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn ascii_unrolled(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 4097);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 1u64;
        for j in 0..128 {
            let i = j * 32 + 0;
            let group = u64::from_le_bytes(xs[i + 0..i + 8].try_into().unwrap())
                | u64::from_le_bytes(xs[i + 8..i + 16].try_into().unwrap())
                | u64::from_le_bytes(xs[i + 16..i + 24].try_into().unwrap())
                | u64::from_le_bytes(xs[i + 24..i + 32].try_into().unwrap());
            if group & 0x8080808080808080 != 0 {
                v = 0;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn ascii_words_offset(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 4097);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 1u64;
        for j in 0..512 {
            let i = j * 8 + 1;
            let group = u64::from_le_bytes(xs[i + 0..i + 8].try_into().unwrap());
            if group & 0x8080808080808080 != 0 {
                v = 0;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn ascii_unrolled_offset(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 4097);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 1u64;
        for j in 0..128 {
            let i = j * 32 + 1;
            let group = u64::from_le_bytes(xs[i + 0..i + 8].try_into().unwrap())
                | u64::from_le_bytes(xs[i + 8..i + 16].try_into().unwrap())
                | u64::from_le_bytes(xs[i + 16..i + 24].try_into().unwrap())
                | u64::from_le_bytes(xs[i + 24..i + 32].try_into().unwrap());
            if group & 0x8080808080808080 != 0 {
                v = 0;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn upper_table(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let lut: Vec<_> = (0..256)
        .map(|i| (if i >= 97 && i <= 122 { i - 32 } else { i }) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for byte in &mut xs {
            let x = *byte;
            *byte = lut[x as usize];
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn upper_subtract(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for byte in &mut xs {
            let x = *byte;
            *byte = if x >= 97 && x <= 122 { x - 32 } else { x };
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn upper_and(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for byte in &mut xs {
            let x = *byte;
            *byte = if x >= 97 && x <= 122 { x & 223 } else { x };
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn upper_mask(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for byte in &mut xs {
            let x = *byte;
            *byte = x ^ (u8::from(x >= 97 && x <= 122) << 5);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn upper_lookup_mask(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let lut: Vec<_> = (0..256)
        .map(|i| (if i >= 97 && i <= 122 { 32 } else { 0 }) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for byte in &mut xs {
            let x = *byte;
            *byte = x ^ lut[x as usize];
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn upper_packed32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for block in xs.chunks_exact_mut(4) {
            let x = u32::from_le_bytes(block[..].try_into().unwrap());
            let low = x & 0x7f7f7f7f;
            let hi = ((low + 0x1f1f1f1f) ^ (low + 0x05050505)) & 0x80808080 & (!x);
            block.copy_from_slice(&(x ^ (hi >> 2)).to_le_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn upper_packed64(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for block in xs.chunks_exact_mut(8) {
            let x = u64::from_le_bytes(block[..].try_into().unwrap());
            let low = x & 0x7f7f7f7f7f7f7f7f;
            let hi = ((low + 0x1f1f1f1f1f1f1f1f) ^ (low + 0x0505050505050505))
                & 0x8080808080808080
                & (!x);
            block.copy_from_slice(&(x ^ (hi >> 2)).to_le_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn constant_div_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(4096).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v += (x / 1247) as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn constant_mod_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(4096).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v += (x % 1247) as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn transpose_plain(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(4096).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for a in 0..1 {
            for b in a..1 {
                for i in a * 64..(a + 1) * 64 {
                    for j in b * 64..(b + 1) * 64 {
                        if i < j {
                            xs.swap(i * 64 + j, j * 64 + i);
                        }
                    }
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn transpose_blocked(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(4096).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for a in 0..8 {
            for b in a..8 {
                for i in a * 8..(a + 1) * 8 {
                    for j in b * 8..(b + 1) * 8 {
                        if i < j {
                            xs.swap(i * 64 + j, j * 64 + i);
                        }
                    }
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn dot_f32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<f32> = words(8192).into_iter().map(|x| real(x) as f32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut dot = 0f32;
        for i in 0..4096 {
            dot += xs[i] * xs[i + 4096];
        }
        let v = dot.to_bits() as u64;
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn ordered_digest(m: &std::collections::BTreeMap<u64, u64>) -> u64 {
    m.iter()
        .fold(m.len() as u64, |h, (&x, &y)| h.rotate_left(11) ^ x ^ y)
}

fn ordered_clear(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut m = black_box(&src).clone();
        let v = ordered_digest(&m);
        m.clear();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_drain_all(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut m = black_box(&src).clone();
        let mut v = 0u64;
        for (&x, &y) in src.iter() {
            v = v.rotate_left(7) ^ x ^ y;
            m.remove(&x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_drain_half(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut m = black_box(&src).clone();
        let mut v = 0u64;
        for (&x, &y) in src.iter() {
            if x & 1 == 0 {
                continue;
            }
            v = v.rotate_left(7) ^ x ^ y;
            m.remove(&x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_into_iter(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let m = black_box(&src).clone();
        let mut v = 0u64;
        for (&x, &y) in src.iter() {
            v = v.rotate_left(7) ^ x ^ y;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_pop_all(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut m = black_box(&src).clone();
        let mut v = 0u64;
        while let Some((&x, &y)) = m.first_key_value() {
            v = v.rotate_left(7) ^ x ^ y;
            m.remove(&x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_update(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut m = black_box(&src).clone();
        let mut v = 0u64;
        for (&x, &y) in src.iter() {
            v = v.rotate_left(7) ^ x ^ y;
            m.insert(x, y ^ 1);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_update_backwards(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut m = black_box(&src).clone();
        let mut v = 0u64;
        for (&x, &y) in src.iter().rev() {
            v = v.rotate_left(7) ^ x ^ y;
            m.insert(x, y ^ 1);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_update_bounded(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut m = black_box(&src).clone();
        let mut v = 0u64;
        for (&x, &y) in src.range(0x4000000000000000..0xc000000000000000) {
            v = v.rotate_left(7) ^ x ^ y;
            m.insert(x, y ^ 1);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_update_backwards_bounded(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut m = black_box(&src).clone();
        let mut v = 0u64;
        for (&x, &y) in src.range(0x4000000000000000..0xc000000000000000).rev() {
            v = v.rotate_left(7) ^ x ^ y;
            m.insert(x, y ^ 1);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_copy(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let m = black_box(&src).clone();
        let v = 0u64;
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_remove_all(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut m = black_box(&src).clone();
        let mut v = 0u64;
        for (&x, &y) in src.iter() {
            v = v.rotate_left(7) ^ x ^ y;
            m.remove(&x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_remove_half(reps: usize) -> (u128, usize, u64) {
    let src: std::collections::BTreeMap<u64, u64> =
        words(512).into_iter().map(|x| (x, x >> 7)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut m = black_box(&src).clone();
        let mut v = 0u64;
        for (&x, &y) in src.iter() {
            if x & 1 == 0 {
                continue;
            }
            v = v.rotate_left(7) ^ x ^ y;
            m.remove(&x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(v ^ ordered_digest(&m)));
    }
    (elapsed, reps * 512, digest)
}

fn ordered_difference_random(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut a = std::collections::BTreeSet::<u64>::new();
    let mut b = std::collections::BTreeSet::<u64>::new();
    for i in 0..1024 {
        a.insert(src[i]);
        b.insert(src[i] | 1);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for &x in black_box(&a) {
            let found = b.contains(&x);
            if !found {
                v = v.wrapping_add(x);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn ordered_difference_staggered(reps: usize) -> (u128, usize, u64) {
    let mut a = std::collections::BTreeSet::<u64>::new();
    let mut b = std::collections::BTreeSet::<u64>::new();
    for i in 0..1024 {
        a.insert(i * 2);
        b.insert(i * 3);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for &x in black_box(&a) {
            let found = b.contains(&x);
            if !found {
                v = v.wrapping_add(x);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn ordered_intersection_disjoint(reps: usize) -> (u128, usize, u64) {
    let mut a = std::collections::BTreeSet::<u64>::new();
    let mut b = std::collections::BTreeSet::<u64>::new();
    for i in 0..1024 {
        a.insert(i);
        b.insert(i + 1024);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for &x in black_box(&a) {
            let found = b.contains(&x);
            if found {
                v = v.wrapping_add(x);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn ordered_intersection_random(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut a = std::collections::BTreeSet::<u64>::new();
    let mut b = std::collections::BTreeSet::<u64>::new();
    for i in 0..1024 {
        a.insert(src[i]);
        b.insert(src[i] | 1);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for &x in black_box(&a) {
            let found = b.contains(&x);
            if found {
                v = v.wrapping_add(x);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn ordered_intersection_staggered(reps: usize) -> (u128, usize, u64) {
    let mut a = std::collections::BTreeSet::<u64>::new();
    let mut b = std::collections::BTreeSet::<u64>::new();
    for i in 0..1024 {
        a.insert(i * 2);
        b.insert(i * 3);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for &x in black_box(&a) {
            let found = b.contains(&x);
            if found {
                v = v.wrapping_add(x);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn ordered_subset_contained(reps: usize) -> (u128, usize, u64) {
    let mut a = std::collections::BTreeSet::<u64>::new();
    let mut b = std::collections::BTreeSet::<u64>::new();
    for i in 0..1024 {
        a.insert(i);
        b.insert(i);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for &x in black_box(&a) {
            let found = b.contains(&x);
            if !found {
                v = 1;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn hashed_intersection(reps: usize) -> (u128, usize, u64) {
    let mut a = std::collections::HashSet::new();
    let mut b = std::collections::HashSet::new();
    for x in words(1024) {
        a.insert(x);
        b.insert(x | 1);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for k in black_box(&a) {
            if b.contains(k) {
                v = v.wrapping_add(*k);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn hashed_is_subset(reps: usize) -> (u128, usize, u64) {
    let mut a = std::collections::HashSet::new();
    let mut b = std::collections::HashSet::new();
    for x in words(1024) {
        a.insert(x);
        b.insert(x | 1);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for k in black_box(&a) {
            if !b.contains(k) {
                v = 1;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn hashed_symmetric_difference(reps: usize) -> (u128, usize, u64) {
    let mut a = std::collections::HashSet::new();
    let mut b = std::collections::HashSet::new();
    for x in words(1024) {
        a.insert(x);
        b.insert(x | 1);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for k in black_box(&a) {
            if !b.contains(k) {
                v = v.wrapping_add(*k);
            }
        }
        for k in black_box(&b) {
            if !a.contains(k) {
                v = v.wrapping_add(*k);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn fnv32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 2166136261u32;
        for &x in xs {
            let byte = x as u32;
            v = v.wrapping_mul(16777619) ^ byte;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v as u64));
    }
    (elapsed, reps * 4096, digest)
}

fn fnv32a(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 2166136261u32;
        for &x in xs {
            let byte = x as u32;
            v = (v ^ byte).wrapping_mul(16777619);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v as u64));
    }
    (elapsed, reps * 4096, digest)
}

fn fnv64(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 14695981039346656037u64;
        for &x in xs {
            let byte = x as u64;
            v = v.wrapping_mul(1099511628211) ^ byte;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v as u64));
    }
    (elapsed, reps * 4096, digest)
}

fn fnv64a(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 14695981039346656037u64;
        for &x in xs {
            let byte = x as u64;
            v = (v ^ byte).wrapping_mul(1099511628211);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v as u64));
    }
    (elapsed, reps * 4096, digest)
}

fn fnv128(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut hi = 0x6c62272e07bb0142u64;
        let mut lo = 0x62b821756295c58du64;
        for &x in xs {
            let byte = x as u64;
            let a = lo;
            let p = a as u128 * 315;
            hi = hi
                .wrapping_mul(315)
                .wrapping_add((p >> 64) as u64)
                .wrapping_add(a << 24);
            lo = p as u64 ^ byte;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(hi ^ lo));
    }
    (elapsed, reps * 4096, digest)
}

fn fnv128a(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut hi = 0x6c62272e07bb0142u64;
        let mut lo = 0x62b821756295c58du64;
        for &x in xs {
            let byte = x as u64;
            let a = lo ^ byte;
            let p = a as u128 * 315;
            hi = hi
                .wrapping_mul(315)
                .wrapping_add((p >> 64) as u64)
                .wrapping_add(a << 24);
            lo = p as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(hi ^ lo));
    }
    (elapsed, reps * 4096, digest)
}

fn adler32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut a = 1u64;
        let mut b = 0u64;
        for &x in xs {
            a += x as u64;
            b += a;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(((b % 65521) << 16) | (a % 65521)));
    }
    (elapsed, reps * 4096, digest)
}

fn checksum_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let lut: Vec<u32> = (0..256)
        .map(|i| {
            let mut x = i as u32;
            for _ in 0..8 {
                x = (x >> 1) ^ if x & 1 == 0 { 0 } else { 0xedb88320 };
            }
            x
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut crc = 0xffffffffu32;
        for &x in xs {
            crc = (crc >> 8) ^ lut[((crc ^ x as u32) & 255) as usize];
        }
        let v = (!crc) as u64;
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn checksum_u64(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let lut: Vec<u64> = (0..256)
        .map(|i| {
            let mut x = i as u64;
            for _ in 0..8 {
                x = (x >> 1) ^ if x & 1 == 0 { 0 } else { 0xc96c5795d7870f42 };
            }
            x
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut crc = 0xffffffffffffffffu64;
        for &x in xs {
            crc = (crc >> 8) ^ lut[((crc ^ x as u64) & 255) as usize];
        }
        let v = (!crc) as u64;
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn sip_round([a, b, c, d]: [u64; 4]) -> [u64; 4] {
    let ab = a.wrapping_add(b);
    let cd = c.wrapping_add(d);
    let left = b.rotate_left(13) ^ ab;
    let right = d.rotate_left(16) ^ cd;
    let u = ab.rotate_left(32).wrapping_add(right);
    let w = cd.wrapping_add(left);
    [
        u,
        left.rotate_left(17) ^ w,
        w.rotate_left(32),
        right.rotate_left(21) ^ u,
    ]
}
fn sip_compress(mut s: [u64; 4], word: u64) -> [u64; 4] {
    s[3] ^= word;
    s = sip_round(sip_round(s));
    s[0] ^= word;
    s
}
fn sip_digest(xs: &[u8], k: u64, l: u64) -> u64 {
    let mut s = [
        k ^ 0x736f6d6570736575,
        l ^ 0x646f72616e646f6d,
        k ^ 0x6c7967656e657261,
        l ^ 0x7465646279746573,
    ];
    let mut blocks = xs.chunks_exact(8);
    for block in &mut blocks {
        s = sip_compress(s, u64::from_le_bytes(block.try_into().unwrap()));
    }
    let mut tail = (xs.len() as u64) << 56;
    for (i, &x) in blocks.remainder().iter().enumerate() {
        tail |= (x as u64) << (8 * i);
    }
    s = sip_compress(s, tail);
    s[2] ^= 255;
    for _ in 0..4 {
        s = sip_round(s);
    }
    s[0] ^ s[1] ^ s[2] ^ s[3]
}

fn sip24_4(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sip_digest(xs, 0, 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4, digest)
}

fn sip24_7(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(7).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sip_digest(xs, 0, 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 7, digest)
}

fn sip24_8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(8).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sip_digest(xs, 0, 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 8, digest)
}

fn sip24_16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(16).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sip_digest(xs, 0, 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 16, digest)
}

fn sip24_32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(32).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sip_digest(xs, 0, 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 32, digest)
}

fn sip24_128(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(128).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sip_digest(xs, 0, 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 128, digest)
}

fn sip24_9(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(9).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sip_digest(xs, 0, 0);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 9, digest)
}

fn sip24_4_keyed(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sip_digest(xs, 7193, 4281);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4, digest)
}

fn md5_blocks(xs: &[u8]) -> [u32; 4] {
    const SHIFTS: [u32; 16] = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
    const CONSTANTS: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x2441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x4881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];
    let mut h = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    for block in xs.chunks_exact(64) {
        let [mut a, mut b, mut c, mut d] = h;
        for i in 0..64 {
            let (f, j) = match i {
                0..=15 => (d ^ (b & (c ^ d)), i),
                16..=31 => (c ^ (d & (b ^ c)), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let w = u32::from_le_bytes(block[j * 4..j * 4 + 4].try_into().unwrap());
            let s = a.wrapping_add(f).wrapping_add(w).wrapping_add(CONSTANTS[i]);
            (a, b, c, d) = (
                d,
                b.wrapping_add(s.rotate_left(SHIFTS[i / 16 * 4 + i % 4])),
                b,
                c,
            );
        }
        for (x, v) in h.iter_mut().zip([a, b, c, d]) {
            *x = x.wrapping_add(v);
        }
    }
    h
}

fn md5_4096(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    src.push(128);
    while (src.len() - 0) % 64 != 56 {
        src.push(0);
    }
    src.extend_from_slice(&32768u64.to_le_bytes());
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let [a, b, c, d] = md5_blocks(black_box(&src[0..]));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box((a ^ c) as u64 | (((b ^ d) as u64) << 32)));
    }
    (elapsed, reps * 4096, digest)
}

fn md5_4096_offset(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u8> = words(4097).into_iter().map(|x| (x) as u8).collect();
    src.push(128);
    while (src.len() - 1) % 64 != 56 {
        src.push(0);
    }
    src.extend_from_slice(&32768u64.to_le_bytes());
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let [a, b, c, d] = md5_blocks(black_box(&src[1..]));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box((a ^ c) as u64 | (((b ^ d) as u64) << 32)));
    }
    (elapsed, reps * 4096, digest)
}

fn md5_8(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u8> = words(8).into_iter().map(|x| (x) as u8).collect();
    src.push(128);
    while (src.len() - 0) % 64 != 56 {
        src.push(0);
    }
    src.extend_from_slice(&64u64.to_le_bytes());
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let [a, b, c, d] = md5_blocks(black_box(&src[0..]));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box((a ^ c) as u64 | (((b ^ d) as u64) << 32)));
    }
    (elapsed, reps * 8, digest)
}

fn md5_8_offset(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<u8> = words(9).into_iter().map(|x| (x) as u8).collect();
    src.push(128);
    while (src.len() - 1) % 64 != 56 {
        src.push(0);
    }
    src.extend_from_slice(&64u64.to_le_bytes());
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let [a, b, c, d] = md5_blocks(black_box(&src[1..]));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box((a ^ c) as u64 | (((b ^ d) as u64) << 32)));
    }
    (elapsed, reps * 8, digest)
}

fn cursor_fold(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v = v.wrapping_add(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn chain_fold(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v = v.wrapping_add(x);
        }
        for &x in xs {
            v = v.wrapping_add(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 8192, digest)
}

fn nested_ranges(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(64).into_iter().map(|x| (x & 1023) as u64).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            for j in x..x + 64 {
                v += j;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn double_each(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096).into_iter().map(|x| (x & 1023) as u64).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v += x;
            v += x;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn first_suffix(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096).into_iter().map(|x| (x & 1023) as u64).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut i = 0;
        while i < xs.len() && xs[i] < 1020 {
            i += 1;
        }
        let mut v = 0u64;
        for &x in &xs[i..] {
            v += x;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn take_prefix(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096).into_iter().map(|x| (x & 1023) as u64).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            if x >= 1023 {
                break;
            }
            v += x;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn reverse_position(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4096).into_iter().map(|x| (x & 1023) as u64).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = xs.len();
        while v > 0 {
            v -= 1;
            if xs[v] < 2 {
                break;
            }
        }
        let v = v as u64;
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn cycle_take(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(512).into_iter().map(|x| (x & 1023) as u64).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        let mut i = 100;
        for _ in 0..4096 {
            v += xs[i];
            i = (i + 1) % 509;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn cycle_zip(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(512).into_iter().map(|x| (x & 1023) as u64).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        let mut i = 100;
        let mut j = 10;
        for _ in 0..4096 {
            v += xs[i] + xs[j];
            j = (j + 1) % 512;
            i = (i + 1) % 509;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn chunk_copied(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..1024).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = Vec::with_capacity(32);
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            if true {
                xs.push(x);
                if xs.len() == 32 {
                    break;
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn chunk_even(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..1024).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = Vec::with_capacity(32);
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            if x & 1 == 0 {
                xs.push(x);
                if xs.len() == 32 {
                    break;
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn chunk_mostly_false(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..1024).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = Vec::with_capacity(32);
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            if x % 31 == 0 {
                xs.push(x);
                if xs.len() == 32 {
                    break;
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn chunk_predictably_true(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = (0..1024).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = Vec::with_capacity(32);
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            if x < 100 {
                xs.push(x);
                if xs.len() == 32 {
                    break;
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 32, digest)
}

fn list_chunk_sum(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(2048).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut sums = vec![0u64; 8];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..256 {
            for j in 0..8 {
                sums[j] += src[i * 8 + j] as u64;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&sums)));
    }
    (elapsed, reps * 2048, digest)
}

fn ring_chunk_sum(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(2048).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut sums = vec![0u64; 8];
        let src = black_box(&src);
        let mut q = std::collections::VecDeque::from(src.clone());
        let start = Instant::now();
        for _ in 0..256 {
            for j in 0..8 {
                sums[j] += q.pop_front().unwrap() as u64;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&sums)));
    }
    (elapsed, reps * 2048, digest)
}

fn indexed_xor_u128(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(1024).into_iter().map(|x| (x, x >> 5)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for (i, x) in xs.iter_mut().enumerate() {
            x.0 ^= i as u64;
        }
        let v = xs.iter().fold(0u64, |h, &(a, b)| h.rotate_left(9) ^ a ^ b);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn indexed_xor_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(1024).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for (i, x) in xs.iter_mut().enumerate() {
            *x ^= i as u32;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn indexed_xor_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for (i, x) in xs.iter_mut().enumerate() {
            *x ^= i as u8;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn indexed_add(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        for (i, x) in xs.iter_mut().enumerate() {
            *x = x.wrapping_add(i as u64);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn indexed_zip(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u8; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for (i, x) in xs.iter_mut().enumerate() {
            *x = x.wrapping_add(i as u8) ^ src[i];
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extend_copy(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        out.extend_from_slice(xs);
        let xs = out;
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn flatten_channels(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(1024).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            out.extend_from_slice(&x.rotate_left(8).to_be_bytes());
        }
        let xs = out;
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn dedup_partition(reps: usize) -> (u128, usize, u64) {
    let mut src: Vec<_> = words(2048).into_iter().map(|x| (x & 1023) as u32).collect();
    src.sort_unstable();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut end = 1;
        for i in 1..xs.len() {
            if xs[i] != xs[end - 1] {
                xs.swap(end, i);
                end += 1;
            }
        }
        xs.truncate(end);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 2048, digest)
}

fn rows_concat(reps: usize) -> (u128, usize, u64) {
    let rows: Vec<_> = (0..64).map(words).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut xs = Vec::new();
        for (i, row) in black_box(&rows).iter().enumerate() {
            let _ = i;
            xs.extend_from_slice(row);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 2016, digest)
}

fn rows_join(reps: usize) -> (u128, usize, u64) {
    let rows: Vec<_> = (0..64).map(words).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut xs = Vec::new();
        for (i, row) in black_box(&rows).iter().enumerate() {
            if i != 0 {
                xs.push(0);
            }
            xs.extend_from_slice(row);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 2016, digest)
}

fn get_pixel_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = words(4096).into_iter().map(|x| (x) as u16).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for y in 0..64 {
            for x in 0..64 {
                v = v.wrapping_add(xs[y * 64 + x] as u64);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn get_pixel_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for y in 0..64 {
            for x in 0..64 {
                v = v.wrapping_add(xs[y * 64 + x] as u64);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn put_pixel_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u8; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for y in 0..64 {
            for x in 0..64 {
                xs[y * 64 + x] = src[y * 64 + x];
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn put_pixel_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = words(4096).into_iter().map(|x| (x) as u16).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u16; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for y in 0..64 {
            for x in 0..64 {
                xs[y * 64 + x] = src[y * 64 + x];
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn get_pixel_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(4096).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for y in 0..64 {
            for x in 0..64 {
                v = v.wrapping_add(xs[y * 64 + x] as u64);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn get_pixel_u64(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for y in 0..64 {
            for x in 0..64 {
                v = v.wrapping_add(xs[y * 64 + x] as u64);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn put_pixel_u64(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for y in 0..64 {
            for x in 0..64 {
                xs[y * 64 + x] = src[y * 64 + x];
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn put_pixel_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(4096).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u32; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for y in 0..64 {
            for x in 0..64 {
                xs[y * 64 + x] = src[y * 64 + x];
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn shade(pixel: u64, alpha: u64) -> u64 {
    let r = ((pixel >> 16) & 255) * alpha / 255;
    let g = ((pixel >> 8) & 255) * alpha / 255;
    let b = (pixel & 255) * alpha / 255;
    (r << 16) | (g << 8) | b
}
fn blend_pixel(src: u64, dst: u64, mask: u64) -> u64 {
    let alpha = (src >> 24) * mask / 255;
    let rest = 255 - alpha;
    let out = alpha + (dst >> 24) * rest / 255;
    (out << 24) | (shade(src, alpha) + shade(dst, rest))
}

fn draw_over(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(8192)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0xff402010u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            xs[i] = blend_pixel(src[i], xs[i], 255);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn draw_copy(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(8192)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0xff402010u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            xs[i] = src[i];
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn draw_fill_over(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(8192)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0xff402010u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            xs[i] = blend_pixel(src[0], xs[i], 255);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn draw_fill(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(8192)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0xff402010u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            xs[i] = src[0];
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn draw_mask(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(8192)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0xff402010u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            xs[i] = blend_pixel(src[i], xs[i], src[i + 4096] & 255);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn draw_mask_copy(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(8192)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0xff402010u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            xs[i] = shade(src[i], src[i + 4096] & 255)
                | ((((src[i] >> 24) * (src[i + 4096] & 255)) / 255) << 24);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn convert_gray(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4352)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            let x = src[i];
            xs[i] = ((x & 255) * 29 + ((x >> 8) & 255) * 150 + ((x >> 16) & 255) * 77) >> 8;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn convert_cmyk(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4352)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            let x = src[i];
            xs[i] = shade(x ^ 0xffffff, 255 - (x >> 24));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn convert_indexed(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4352)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            let x = src[i];
            xs[i] = src[4096 + (x & 255) as usize];
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn convert_index_fill(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4352)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            xs[i] = src[4096] & 255;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn convert_rgb_ycc(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4352)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            let x = src[i];
            let a = (x >> 16) & 255;
            let b = (x >> 8) & 255;
            let c = x & 255;
            xs[i] = ((77 * a + 150 * b + 29 * c) >> 8)
                | (((32896 + 128 * c - 43 * a - 85 * b) >> 8) << 8)
                | (((32896 + 128 * a - 107 * b - 21 * c) >> 8) << 16);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn clip_byte(p: u64, q: u64) -> u64 {
    if p < q {
        0
    } else if p - q > 65280 {
        255
    } else {
        (p - q) >> 8
    }
}

fn convert_ycc_rgb(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u64> = words(4352)
        .into_iter()
        .map(|x| (x & 0xffffffff) as u64)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 4096];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..4096 {
            let x = src[i];
            let a = (x >> 16) & 255;
            let b = (x >> 8) & 255;
            let c = x & 255;
            xs[i] = (clip_byte(256 * a + 359 * c, 45952) << 16)
                | (clip_byte(256 * a + 34688, 88 * b + 183 * c) << 8)
                | clip_byte(256 * a + 454 * b, 58112);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 4096, digest)
}

fn shift_magnitude(a: &mut [u64]) {
    let mut high = 0;
    for x in a.iter_mut().rev() {
        let next = *x << 63;
        *x = (*x >> 1) | high;
        high = next;
    }
}
fn subtract_magnitude(a: &mut [u64], b: &[u64]) {
    let mut borrow = false;
    for (x, &y) in a.iter_mut().zip(b) {
        let (v, b1) = x.overflowing_sub(y);
        let (w, b2) = v.overflowing_sub(u64::from(borrow));
        *x = w;
        borrow = b1 || b2;
    }
}

fn gcd_limbs(reps: usize) -> (u128, usize, u64) {
    let mut left = words(8);
    left[0] |= 1;
    let mut right = words(16)[8..].to_vec();
    right[0] |= 1;
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut a = black_box(left.clone());
        let mut b = black_box(right.clone());
        let start = Instant::now();
        loop {
            match a.iter().rev().cmp(b.iter().rev()) {
                std::cmp::Ordering::Equal => break,
                std::cmp::Ordering::Greater => {
                    subtract_magnitude(&mut a, &b);
                    while a[0] & 1 == 0 {
                        shift_magnitude(&mut a);
                    }
                }
                std::cmp::Ordering::Less => {
                    subtract_magnitude(&mut b, &a);
                    while b[0] & 1 == 0 {
                        shift_magnitude(&mut b);
                    }
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&a)));
    }
    (elapsed, reps * 1, digest)
}

fn gcd_limbs_unequal(reps: usize) -> (u128, usize, u64) {
    let mut left = words(8);
    left[0] |= 1;
    let mut right = words(16)[8..].to_vec();
    right[0] |= 1;
    right[2..].fill(0);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut a = black_box(left.clone());
        let mut b = black_box(right.clone());
        let start = Instant::now();
        loop {
            match a.iter().rev().cmp(b.iter().rev()) {
                std::cmp::Ordering::Equal => break,
                std::cmp::Ordering::Greater => {
                    subtract_magnitude(&mut a, &b);
                    while a[0] & 1 == 0 {
                        shift_magnitude(&mut a);
                    }
                }
                std::cmp::Ordering::Less => {
                    subtract_magnitude(&mut b, &a);
                    while b[0] & 1 == 0 {
                        shift_magnitude(&mut b);
                    }
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&a)));
    }
    (elapsed, reps * 1, digest)
}

fn deposit_variable_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(2048).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u8; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[i + 1024];
            let mut place = 1u8;
            let mut dst = 0u8;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_constant_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(2048).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u8; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = 0x55u8;
            let mut place = 1u8;
            let mut dst = 0u8;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_invariant_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(2048).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u8; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[1024];
            let mut place = 1u8;
            let mut dst = 0u8;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_variable_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(2048).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u8; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[i + 1024];
            let mut place = 1u8;
            let mut dst = 0u8;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_constant_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(2048).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u8; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = 0x55u8;
            let mut place = 1u8;
            let mut dst = 0u8;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_invariant_u8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(2048).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u8; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[1024];
            let mut place = 1u8;
            let mut dst = 0u8;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_variable_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = words(2048).into_iter().map(|x| (x) as u16).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u16; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[i + 1024];
            let mut place = 1u16;
            let mut dst = 0u16;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_constant_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = words(2048).into_iter().map(|x| (x) as u16).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u16; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = 0x5555u16;
            let mut place = 1u16;
            let mut dst = 0u16;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_invariant_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = words(2048).into_iter().map(|x| (x) as u16).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u16; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[1024];
            let mut place = 1u16;
            let mut dst = 0u16;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_variable_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = words(2048).into_iter().map(|x| (x) as u16).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u16; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[i + 1024];
            let mut place = 1u16;
            let mut dst = 0u16;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_constant_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = words(2048).into_iter().map(|x| (x) as u16).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u16; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = 0x5555u16;
            let mut place = 1u16;
            let mut dst = 0u16;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_invariant_u16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = words(2048).into_iter().map(|x| (x) as u16).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u16; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[1024];
            let mut place = 1u16;
            let mut dst = 0u16;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_variable_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(2048).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u32; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[i + 1024];
            let mut place = 1u32;
            let mut dst = 0u32;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_constant_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(2048).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u32; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = 0x55555555u32;
            let mut place = 1u32;
            let mut dst = 0u32;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_invariant_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(2048).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u32; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[1024];
            let mut place = 1u32;
            let mut dst = 0u32;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_variable_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(2048).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u32; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[i + 1024];
            let mut place = 1u32;
            let mut dst = 0u32;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_constant_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(2048).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u32; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = 0x55555555u32;
            let mut place = 1u32;
            let mut dst = 0u32;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_invariant_u32(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(2048).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u32; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[1024];
            let mut place = 1u32;
            let mut dst = 0u32;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_variable_u64(reps: usize) -> (u128, usize, u64) {
    let src = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[i + 1024];
            let mut place = 1u64;
            let mut dst = 0u64;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_constant_u64(reps: usize) -> (u128, usize, u64) {
    let src = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = 0x5555555555555555u64;
            let mut place = 1u64;
            let mut dst = 0u64;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_invariant_u64(reps: usize) -> (u128, usize, u64) {
    let src = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[1024];
            let mut place = 1u64;
            let mut dst = 0u64;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & place != 0 {
                    dst |= bit;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_variable_u64(reps: usize) -> (u128, usize, u64) {
    let src = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[i + 1024];
            let mut place = 1u64;
            let mut dst = 0u64;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_constant_u64(reps: usize) -> (u128, usize, u64) {
    let src = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = 0x5555555555555555u64;
            let mut place = 1u64;
            let mut dst = 0u64;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_invariant_u64(reps: usize) -> (u128, usize, u64) {
    let src = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 1024];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            let mut mask = src[1024];
            let mut place = 1u64;
            let mut dst = 0u64;
            while mask != 0 {
                let bit = mask & mask.wrapping_neg();
                if src[i] & bit != 0 {
                    dst |= place;
                }
                place <<= 1;
                mask &= mask - 1;
            }
            xs[i] = dst;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_variable_u128(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 2048];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0usize..1024 {
            let mut at = 0usize;
            for lane in 0usize..2 {
                let mut mask = src[i * 2 + lane + 2048];
                while mask != 0 {
                    let bit = mask & mask.wrapping_neg();
                    let place = 1u64 << (at % 64);
                    let src_at = i * 2 + lane;
                    let dst_at = i * 2 + at / 64;
                    if src[src_at] & bit != 0 {
                        xs[dst_at] = xs[dst_at] | place;
                    }
                    at += 1;
                    mask = mask & (mask - 1);
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_invariant_u128(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 2048];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0usize..1024 {
            let mut at = 0usize;
            for lane in 0usize..2 {
                let mut mask = src[2048 + lane];
                while mask != 0 {
                    let bit = mask & mask.wrapping_neg();
                    let place = 1u64 << (at % 64);
                    let src_at = i * 2 + lane;
                    let dst_at = i * 2 + at / 64;
                    if src[src_at] & bit != 0 {
                        xs[dst_at] = xs[dst_at] | place;
                    }
                    at += 1;
                    mask = mask & (mask - 1);
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn extract_constant_u128(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 2048];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0usize..1024 {
            let mut at = 0usize;
            for lane in 0usize..2 {
                let mut mask = 0x5555555555555555u64;
                while mask != 0 {
                    let bit = mask & mask.wrapping_neg();
                    let place = 1u64 << (at % 64);
                    let src_at = i * 2 + lane;
                    let dst_at = i * 2 + at / 64;
                    if src[src_at] & bit != 0 {
                        xs[dst_at] = xs[dst_at] | place;
                    }
                    at += 1;
                    mask = mask & (mask - 1);
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_variable_u128(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 2048];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0usize..1024 {
            let mut at = 0usize;
            for lane in 0usize..2 {
                let mut mask = src[i * 2 + lane + 2048];
                while mask != 0 {
                    let bit = mask & mask.wrapping_neg();
                    let place = 1u64 << (at % 64);
                    let src_at = i * 2 + at / 64;
                    let dst_at = i * 2 + lane;
                    if src[src_at] & place != 0 {
                        xs[dst_at] = xs[dst_at] | bit;
                    }
                    at += 1;
                    mask = mask & (mask - 1);
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_invariant_u128(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 2048];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0usize..1024 {
            let mut at = 0usize;
            for lane in 0usize..2 {
                let mut mask = src[2048 + lane];
                while mask != 0 {
                    let bit = mask & mask.wrapping_neg();
                    let place = 1u64 << (at % 64);
                    let src_at = i * 2 + at / 64;
                    let dst_at = i * 2 + lane;
                    if src[src_at] & place != 0 {
                        xs[dst_at] = xs[dst_at] | bit;
                    }
                    at += 1;
                    mask = mask & (mask - 1);
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn deposit_constant_u128(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 2048];
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0usize..1024 {
            let mut at = 0usize;
            for lane in 0usize..2 {
                let mut mask = 0x5555555555555555u64;
                while mask != 0 {
                    let bit = mask & mask.wrapping_neg();
                    let place = 1u64 << (at % 64);
                    let src_at = i * 2 + at / 64;
                    let dst_at = i * 2 + lane;
                    if src[src_at] & place != 0 {
                        xs[dst_at] = xs[dst_at] | bit;
                    }
                    at += 1;
                    mask = mask & (mask - 1);
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_i8_radix2(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 255;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 2) as u32, 2).unwrap());
                x /= 2;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (127u64 - d) / 2 {
                    number = 0;
                    break;
                }
                number = number * 2 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_i8_radix16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 255;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 16) as u32, 16).unwrap());
                x /= 16;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (127u64 - d) / 16 {
                    number = 0;
                    break;
                }
                number = number * 16 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_i8_radix36(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 255;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 36) as u32, 36).unwrap());
                x /= 36;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (127u64 - d) / 36 {
                    number = 0;
                    break;
                }
                number = number * 36 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_u8_radix2(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 511;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 2) as u32, 2).unwrap());
                x /= 2;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (255u64 - d) / 2 {
                    number = 0;
                    break;
                }
                number = number * 2 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_u8_radix16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 511;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 16) as u32, 16).unwrap());
                x /= 16;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (255u64 - d) / 16 {
                    number = 0;
                    break;
                }
                number = number * 16 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_u8_radix36(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 511;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 36) as u32, 36).unwrap());
                x /= 36;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (255u64 - d) / 36 {
                    number = 0;
                    break;
                }
                number = number * 36 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_i16_radix2(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 65535;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 2) as u32, 2).unwrap());
                x /= 2;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (32767u64 - d) / 2 {
                    number = 0;
                    break;
                }
                number = number * 2 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_i16_radix16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 65535;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 16) as u32, 16).unwrap());
                x /= 16;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (32767u64 - d) / 16 {
                    number = 0;
                    break;
                }
                number = number * 16 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_i16_radix36(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 65535;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 36) as u32, 36).unwrap());
                x /= 36;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (32767u64 - d) / 36 {
                    number = 0;
                    break;
                }
                number = number * 36 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_u16_radix2(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 131071;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 2) as u32, 2).unwrap());
                x /= 2;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (65535u64 - d) / 2 {
                    number = 0;
                    break;
                }
                number = number * 2 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_u16_radix16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 131071;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 16) as u32, 16).unwrap());
                x /= 16;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (65535u64 - d) / 16 {
                    number = 0;
                    break;
                }
                number = number * 16 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_u16_radix36(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 131071;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 36) as u32, 36).unwrap());
                x /= 36;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (65535u64 - d) / 36 {
                    number = 0;
                    break;
                }
                number = number * 36 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_i32_radix2(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 4294967295;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 2) as u32, 2).unwrap());
                x /= 2;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (2147483647u64 - d) / 2 {
                    number = 0;
                    break;
                }
                number = number * 2 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_i32_radix16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 4294967295;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 16) as u32, 16).unwrap());
                x /= 16;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (2147483647u64 - d) / 16 {
                    number = 0;
                    break;
                }
                number = number * 16 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_i32_radix36(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 4294967295;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 36) as u32, 36).unwrap());
                x /= 36;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (2147483647u64 - d) / 36 {
                    number = 0;
                    break;
                }
                number = number * 36 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_u32_radix2(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 8589934591;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 2) as u32, 2).unwrap());
                x /= 2;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (4294967295u64 - d) / 2 {
                    number = 0;
                    break;
                }
                number = number * 2 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_u32_radix16(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 8589934591;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 16) as u32, 16).unwrap());
                x /= 16;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (4294967295u64 - d) / 16 {
                    number = 0;
                    break;
                }
                number = number * 16 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn narrow_u32_radix36(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .into_iter()
        .map(|x| {
            let mut x = x & 8589934591;
            let mut s = String::new();
            loop {
                s.insert(0, char::from_digit((x % 36) as u32, 36).unwrap());
                x /= 36;
                if x == 0 {
                    break;
                }
            }
            s
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut number = 0u64;
            for byte in s.bytes() {
                let d = if byte <= 57 { byte - 48 } else { byte - 87 } as u64;
                if number > (4294967295u64 - d) / 36 {
                    number = 0;
                    break;
                }
                number = number * 36 + d;
            }
            v += number;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn search_any(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = xs.len() as u64;
        for j in 0..xs.len() {
            let i = j;
            let x = xs[i];
            if x == 44 || x == 46 || x == 59 {
                v = i as u64;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn search_last_any(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = xs.len() as u64;
        for j in 0..xs.len() {
            let i = xs.len() - 1 - j;
            let x = xs[i];
            if x == 44 || x == 46 || x == 59 {
                v = i as u64;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn search_unicode(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = xs.len() as u64;
        for j in 0..xs.len() {
            let i = j;
            let x = xs[i];
            if x == 208 && (xs[i + 1] == 150 || xs[i + 1] == 153) {
                v = i as u64;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn search_last_unicode(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = xs.len() as u64;
        for j in 0..xs.len() {
            let i = xs.len() - 1 - j;
            let x = xs[i];
            if x == 208 && (xs[i + 1] == 150 || xs[i + 1] == 153) {
                v = i as u64;
                break;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn trim_left(reps: usize) -> (u128, usize, u64) {
    let s = format!(
        "{}{}{}",
        " ".repeat(1024),
        sample_text(1, 2048),
        " ".repeat(1024)
    );
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut left = 0;
        let right = xs.len();
        while left < right && xs[left] == 32 {
            left += 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(left as u64 ^ ((right as u64) << 32)));
    }
    (elapsed, reps * 2048, digest)
}

fn trim_right(reps: usize) -> (u128, usize, u64) {
    let s = format!(
        "{}{}{}",
        " ".repeat(1024),
        sample_text(1, 2048),
        " ".repeat(1024)
    );
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let left = 0;
        let mut right = xs.len();
        while right > left && xs[right - 1] == 32 {
            right -= 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(left as u64 ^ ((right as u64) << 32)));
    }
    (elapsed, reps * 2048, digest)
}

fn trim_edges(reps: usize) -> (u128, usize, u64) {
    let s = format!(
        "{}{}{}",
        " ".repeat(1024),
        sample_text(1, 2048),
        " ".repeat(1024)
    );
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut left = 0;
        let mut right = xs.len();
        while left < right && xs[left] == 32 {
            left += 1;
        }
        while right > left && xs[right - 1] == 32 {
            right -= 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(left as u64 ^ ((right as u64) << 32)));
    }
    (elapsed, reps * 2048, digest)
}

fn split_scalars(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for c in black_box(&s).chars() {
            v = v.rotate_left(7) ^ c.len_utf8() as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn split_inclusive(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut prev = 0;
        for j in 0..xs.len() {
            let i = j;
            if xs[i] == 32 {
                v = v.rotate_left(7) ^ (j - prev + 1) as u64;
                prev = j + 1;
            }
        }
        if prev < xs.len() {
            v = v.rotate_left(7) ^ (xs.len() - prev) as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn split_limit(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut prev = 0;
        let mut parts = 0;
        for j in 0..xs.len() {
            let i = j;
            if xs[i] == 32 {
                v = v.rotate_left(7) ^ (j - prev) as u64;
                prev = j + 1;
                parts += 1;
                if parts == 31 {
                    break;
                }
            }
        }
        if prev < xs.len() {
            v = v.rotate_left(7) ^ (xs.len() - prev) as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn split_back_limit(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut prev = 0;
        let mut parts = 0;
        for j in 0..xs.len() {
            let i = xs.len() - 1 - j;
            if xs[i] == 32 {
                v = v.rotate_left(7) ^ (j - prev) as u64;
                prev = j + 1;
                parts += 1;
                if parts == 31 {
                    break;
                }
            }
        }
        if prev < xs.len() {
            v = v.rotate_left(7) ^ (xs.len() - prev) as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn split_if(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut prev = 0;
        for j in 0..xs.len() {
            let i = j;
            if xs[i] == 32 || xs[i] == 66 {
                v = v.rotate_left(7) ^ (j - prev) as u64;
                prev = j + 1;
            }
        }
        if prev < xs.len() {
            v = v.rotate_left(7) ^ (xs.len() - prev) as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn split_term(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut prev = 0;
        for j in 0..xs.len() {
            let i = j;
            if xs[i] == 32 {
                v = v.rotate_left(7) ^ (j - prev) as u64;
                prev = j + 1;
            }
        }
        if prev < xs.len() {
            v = v.rotate_left(7) ^ (xs.len() - prev) as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn reverse_scalars(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for (_, c) in black_box(&s).char_indices().rev() {
            v = v.rotate_left(7) ^ c as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn reverse_indices(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for (i, c) in black_box(&s).char_indices().rev() {
            v = v.rotate_left(7) ^ c as u64 ^ i as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn advance_scalars(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 1000);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for c in black_box(&s).chars().take(1000) {
            v += c.len_utf8() as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1000, digest)
}

fn translate_bytes(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut out = Vec::<u8>::with_capacity(4096);
        for &x in xs {
            out.push(match x {
                65 => 97,
                66 => 98,
                _ => x,
            });
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn translate_text(reps: usize) -> (u128, usize, u64) {
    let alphabet = [
        65, 66, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85,
        86, 87, 88, 89, 90,
    ];
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| alphabet[x as usize % alphabet.len()])
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::<u8>::new();
        for &x in xs {
            match x {
                65 => out.extend_from_slice(&[97, 97]),
                66 => out.extend_from_slice(&[98, 98]),
                _ => out.push(x),
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn map_scalars(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        for c in black_box(&s).chars() {
            out.push(if c == 'A' { 'a' } else { c });
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn escape_html(reps: usize) -> (u128, usize, u64) {
    let alphabet = [
        60, 62, 38, 34, 39, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82,
        83, 84, 85, 86, 87, 88, 89, 90,
    ];
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| alphabet[x as usize % alphabet.len()])
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::<u8>::new();
        for &x in xs {
            match x {
                60 => out.extend_from_slice(&[38, 108, 116, 59]),
                62 => out.extend_from_slice(&[38, 103, 116, 59]),
                38 => out.extend_from_slice(&[38, 97, 109, 112, 59]),
                34 => out.extend_from_slice(&[38, 35, 51, 52, 59]),
                39 => out.extend_from_slice(&[38, 35, 51, 57, 59]),
                _ => out.push(x),
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn escape_quotes(reps: usize) -> (u128, usize, u64) {
    let alphabet = [
        34, 92, 10, 9, 13, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82,
        83, 84, 85, 86, 87, 88, 89, 90,
    ];
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| alphabet[x as usize % alphabet.len()])
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::<u8>::new();
        for &x in xs {
            match x {
                34 => out.extend_from_slice(&[92, 34]),
                92 => out.extend_from_slice(&[92, 92]),
                10 => out.extend_from_slice(&[92, 110]),
                9 => out.extend_from_slice(&[92, 116]),
                13 => out.extend_from_slice(&[92, 114]),
                _ => out.push(x),
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn escape_regex(reps: usize) -> (u128, usize, u64) {
    let alphabet = [
        46, 42, 43, 63, 40, 41, 91, 93, 123, 125, 124, 94, 36, 92, 65, 66, 67, 68, 69, 70, 71, 72,
        73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90,
    ];
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| alphabet[x as usize % alphabet.len()])
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::<u8>::new();
        for &x in xs {
            match x {
                46 => out.extend_from_slice(&[92, 46]),
                42 => out.extend_from_slice(&[92, 42]),
                43 => out.extend_from_slice(&[92, 43]),
                63 => out.extend_from_slice(&[92, 63]),
                40 => out.extend_from_slice(&[92, 40]),
                41 => out.extend_from_slice(&[92, 41]),
                91 => out.extend_from_slice(&[92, 91]),
                93 => out.extend_from_slice(&[92, 93]),
                123 => out.extend_from_slice(&[92, 123]),
                125 => out.extend_from_slice(&[92, 125]),
                124 => out.extend_from_slice(&[92, 124]),
                94 => out.extend_from_slice(&[92, 94]),
                36 => out.extend_from_slice(&[92, 36]),
                92 => out.extend_from_slice(&[92, 92]),
                _ => out.push(x),
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn escape_css(reps: usize) -> (u128, usize, u64) {
    let alphabet = [
        60, 62, 34, 39, 38, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82,
        83, 84, 85, 86, 87, 88, 89, 90,
    ];
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| alphabet[x as usize % alphabet.len()])
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::<u8>::new();
        for &x in xs {
            match x {
                60 => out.extend_from_slice(&[92, 51, 99, 32]),
                62 => out.extend_from_slice(&[92, 51, 101, 32]),
                34 => out.extend_from_slice(&[92, 50, 50, 32]),
                39 => out.extend_from_slice(&[92, 50, 55, 32]),
                38 => out.extend_from_slice(&[92, 50, 54, 32]),
                _ => out.push(x),
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn escape_js(reps: usize) -> (u128, usize, u64) {
    let alphabet = [
        60, 62, 34, 92, 38, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82,
        83, 84, 85, 86, 87, 88, 89, 90,
    ];
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| alphabet[x as usize % alphabet.len()])
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::<u8>::new();
        for &x in xs {
            match x {
                60 => out.extend_from_slice(&[92, 117, 48, 48, 51, 99]),
                62 => out.extend_from_slice(&[92, 117, 48, 48, 51, 101]),
                34 => out.extend_from_slice(&[92, 34]),
                92 => out.extend_from_slice(&[92, 92]),
                38 => out.extend_from_slice(&[92, 117, 48, 48, 50, 54]),
                _ => out.push(x),
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn escape_url(reps: usize) -> (u128, usize, u64) {
    let alphabet = [
        32, 35, 37, 38, 60, 62, 34, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80,
        81, 82, 83, 84, 85, 86, 87, 88, 89, 90,
    ];
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| alphabet[x as usize % alphabet.len()])
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::<u8>::new();
        for &x in xs {
            match x {
                32 => out.extend_from_slice(&[37, 50, 48]),
                35 => out.extend_from_slice(&[37, 50, 51]),
                37 => out.extend_from_slice(&[37, 50, 53]),
                38 => out.extend_from_slice(&[37, 50, 54]),
                60 => out.extend_from_slice(&[37, 51, 67]),
                62 => out.extend_from_slice(&[37, 51, 69]),
                34 => out.extend_from_slice(&[37, 50, 50]),
                _ => out.push(x),
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn escape_space(reps: usize) -> (u128, usize, u64) {
    let alphabet = [
        32, 34, 39, 60, 62, 38, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81,
        82, 83, 84, 85, 86, 87, 88, 89, 90,
    ];
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| alphabet[x as usize % alphabet.len()])
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::<u8>::new();
        for &x in xs {
            match x {
                32 => out.extend_from_slice(&[38, 35, 51, 50, 59]),
                34 => out.extend_from_slice(&[38, 35, 51, 52, 59]),
                39 => out.extend_from_slice(&[38, 35, 51, 57, 59]),
                60 => out.extend_from_slice(&[38, 108, 116, 59]),
                62 => out.extend_from_slice(&[38, 103, 116, 59]),
                38 => out.extend_from_slice(&[38, 97, 109, 112, 59]),
                _ => out.push(x),
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn replace_sequence(reps: usize) -> (u128, usize, u64) {
    let mut s = String::new();
    for x in words(512) {
        s.push_str(if x & 1 == 0 { "abcdefg" } else { "ABabcdef" });
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&s).replace("AB", "xyz");
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn unescape_html(reps: usize) -> (u128, usize, u64) {
    let mut s = String::new();
    for x in words(512) {
        s.push_str(if x & 1 == 0 { "abcdefg" } else { "&amp;abcdef" });
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&s).replace("&amp;", "&");
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn unquote_text(reps: usize) -> (u128, usize, u64) {
    let mut s = String::new();
    for x in words(512) {
        s.push_str(if x & 1 == 0 { "abcdefg" } else { "\\nabcdef" });
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&s).replace("\\n", "\n");
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn decode_css(reps: usize) -> (u128, usize, u64) {
    let mut s = String::new();
    for x in words(512) {
        s.push_str(if x & 1 == 0 { "abcdefg" } else { "\\20 abcdef" });
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let out = black_box(&s).replace("\\20 ", " ");
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn insert_middle(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        let s = black_box(&s);
        out.push_str(&s[..2048]);
        out.push_str("X");
        out.push_str(&s[2048..]);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn insert_middle_short(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 32);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = String::new();
        let s = black_box(&s);
        out.push_str(&s[..16]);
        out.push_str("X");
        out.push_str(&s[16..]);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 32, digest)
}

fn permutation_build(reps: usize) -> (u128, usize, u64) {
    let mut rng = Pcg((7193 << 64) | 4281);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut xs = vec![0u64; 30];
        for i in 0..30 {
            let j = rng.below(i + 1) as usize;
            xs[i as usize] = xs[j];
            xs[j] = i;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 30, digest)
}

fn draw_bounded_31(reps: usize) -> (u128, usize, u64) {
    let mut rng = Pcg((7193 << 64) | 4281);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in 0..4096 {
            let mut x = rng.draw() >> 33;
            while x >= 2147483000 {
                x = rng.draw() >> 33;
            }
            v += x % 1000;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn draw_bounded_63(reps: usize) -> (u128, usize, u64) {
    let mut rng = Pcg((7193 << 64) | 4281);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in 0..4096 {
            let mut x = rng.draw() >> 1;
            while x >= 9223372036854775000 {
                x = rng.draw() >> 1;
            }
            v += x % 1000;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn draw_bounded_32(reps: usize) -> (u128, usize, u64) {
    let mut rng = Pcg((7193 << 64) | 4281);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in 0..4096 {
            let mut p = (rng.draw() >> 32) * 1000000000;
            while p & 0xffffffff < 294967296 {
                p = (rng.draw() >> 32) * 1000000000;
            }
            v += p >> 32;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn draw_bounded_64(reps: usize) -> (u128, usize, u64) {
    let mut rng = Pcg((7193 << 64) | 4281);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut v = 0u64;
        for _ in 0..4096 {
            v += rng.below(2000000000);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn clock_hour(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &seed in xs {
            let x = 1609459200 + seed % 315360000;
            v += (x / 3600) % 24;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn clock_second(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &seed in xs {
            let x = 1609459200 + seed % 315360000;
            v += x % 60;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn calendar_fields(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &seed in xs {
            let x = 1609459200 + seed % 315360000;
            let days = x / 86400 + 719468;
            let era = days / 146097;
            let d = days % 146097;
            let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
            let march_day = d - (365 * y + y / 4 - y / 100);
            let m = (5 * march_day + 2) / 153;
            let year = era * 400 + y + u64::from(m >= 10);
            let month = if m < 10 { m + 3 } else { m - 9 };
            let day = march_day + 1 - (153 * m + 2) / 5;
            v += year * 10000 + month * 100 + day;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn calendar_make(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &seed in xs {
            let x = 1609459200 + seed % 315360000;
            let days = x / 86400 + 719468;
            let era = days / 146097;
            let d = days % 146097;
            let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
            let march_day = d - (365 * y + y / 4 - y / 100);
            let m = (5 * march_day + 2) / 153;
            let year = era * 400 + y + u64::from(m >= 10);
            let jan_days = if year % 4 == 0 { 60u64 } else { 59u64 };
            let ordinal = if m >= 10 {
                march_day - 305
            } else {
                march_day + jan_days + 1
            };
            let prior = year - 1;
            v += (prior * 365 + prior / 4 - prior / 100 + prior / 400 + ordinal - 1) * 86400;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn ordinal_day(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &seed in xs {
            let x = 1609459200 + seed % 315360000;
            let days = x / 86400 + 719468;
            let era = days / 146097;
            let d = days % 146097;
            let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
            let march_day = d - (365 * y + y / 4 - y / 100);
            let m = (5 * march_day + 2) / 153;
            let year = era * 400 + y + u64::from(m >= 10);
            let jan_days = if year % 4 == 0 { 60u64 } else { 59u64 };
            let ordinal = if m >= 10 {
                march_day - 305
            } else {
                march_day + jan_days + 1
            };
            v += ordinal;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn week_number(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &seed in xs {
            let x = 1609459200 + seed % 315360000;
            let days = x / 86400 + 719471 - (x / 86400 + 3) % 7;
            let era = days / 146097;
            let d = days % 146097;
            let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
            let march_day = d - (365 * y + y / 4 - y / 100);
            let m = (5 * march_day + 2) / 153;
            let year = era * 400 + y + u64::from(m >= 10);
            let jan_days = if year % 4 == 0 { 60u64 } else { 59u64 };
            let ordinal = if m >= 10 {
                march_day - 305
            } else {
                march_day + jan_days + 1
            };
            v += (ordinal - 1) / 7 + 1;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn duration_millis(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| format!("{}ms", x % 1000000))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let bytes = s.as_bytes();
            let mut i = 0;
            let mut a = 0u64;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                a = a * 10 + (bytes[i] - 48) as u64;
                i += 1;
            }
            if &bytes[i..] == b"ms" {
                v += a * 1000000;
            } else {
                v += a + 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn duration_invalid(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| format!("{}ms!", x % 1000000))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let bytes = s.as_bytes();
            let mut i = 0;
            let mut a = 0u64;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                a = a * 10 + (bytes[i] - 48) as u64;
                i += 1;
            }
            if &bytes[i..] == b"ms" {
                v += a * 1000000;
            } else {
                v += a + 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn stamp_format(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            write!(
                out,
                "2024-06-{:02}T{:02}:{:02}:{:02}Z",
                1 + x % 28,
                (x / 3600) % 24,
                (x / 60) % 60,
                x % 60
            )
            .unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn stamp_parse(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| format!("2024-06-{}T13:42:25Z", 10 + x % 19))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let day = s[8..10].parse::<u64>().unwrap();
            let hour = s[11..13].parse::<u64>().unwrap();
            let minute = s[14..16].parse::<u64>().unwrap();
            let sec = s[17..19].parse::<u64>().unwrap();
            v += 1717200000 + (day - 1) * 86400 + hour * 3600 + minute * 60 + sec;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn stamp_binary(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            out.extend_from_slice(&x.to_be_bytes());
            out.extend_from_slice(&((x % 1000000000) as u32).to_be_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn pair_add_u32(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = x & 0xffffffff;
            let b = x >> 32;
            let word = a + b + 1;
            v = v.wrapping_add((word & 0xffffffff) ^ (word >> 32));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn pair_sub_u32(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = x & 0xffffffff;
            let b = x >> 32;
            let word = a + 4294967296 - b - 1;
            v = v.wrapping_add((word & 0xffffffff) ^ (word >> 32));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn pair_mul_u32(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = x & 0xffffffff;
            let b = x >> 32;
            let word = a * b;
            v = v.wrapping_add((word & 0xffffffff) ^ (word >> 32));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn pair_div_u32(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let word = ((x >> 1) / 3000000001) ^ ((x >> 1) % 3000000001);
            v = v.wrapping_add((word & 0xffffffff) ^ (word >> 32));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn limbs_add(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut carry = 7193u64;
        for i in 0..1024 {
            let (word, bit) = src[i].overflowing_add(carry);
            xs[i] = word;
            carry = u64::from(bit);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs) ^ carry));
    }
    (elapsed, reps * 1024, digest)
}

fn limbs_sub(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut carry = 7193u64;
        for i in 0..1024 {
            let (word, bit) = src[i].overflowing_sub(carry);
            xs[i] = word;
            carry = u64::from(bit);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs) ^ carry));
    }
    (elapsed, reps * 1024, digest)
}

fn limbs_mul(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut carry = 0u64;
        for i in 0..1024 {
            let wide = src[i] as u128 * 7193 + carry as u128;
            xs[i] = wide as u64;
            carry = (wide >> 64) as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs) ^ carry));
    }
    (elapsed, reps * 1024, digest)
}

fn limbs_accumulate(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut carry = 0u64;
        for i in 0..1024 {
            let wide = src[i] as u128 * 7193 + carry as u128 + xs[i] as u128;
            xs[i] = wide as u64;
            carry = (wide >> 64) as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs) ^ carry));
    }
    (elapsed, reps * 1024, digest)
}

fn limbs_divide(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut carry = 0u64;
        for i in (0..1024).rev() {
            let a = ((carry as u128) << 64) | src[i] as u128;
            xs[i] = (a / 1000000007) as u64;
            carry = (a % 1000000007) as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs) ^ carry));
    }
    (elapsed, reps * 1024, digest)
}

fn limbs_left(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut carry = 0u64;
        for i in 0..1024 {
            let x = src[i];
            xs[i] = (x << 9) | carry;
            carry = x >> 55;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs) ^ carry));
    }
    (elapsed, reps * 1024, digest)
}

fn limbs_right(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        let mut carry = 0u64;
        for i in (0..1024).rev() {
            let x = src[i];
            xs[i] = (x >> 9) | carry;
            carry = (x & 511) << 55;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs) ^ carry));
    }
    (elapsed, reps * 1024, digest)
}

fn bits_set(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![0u64; 256];
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            let i = (x & 255) as usize;
            let mask = 1u64 << ((x >> 8) & 63);
            xs[i] |= mask;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn bits_clear(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = vec![u64::MAX; 256];
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            let i = (x & 255) as usize;
            let mask = 1u64 << ((x >> 8) & 63);
            xs[i] &= !mask;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn product128((a1, a0): (u64, u64), (b1, b0): (u64, u64)) -> (u64, u64) {
    let wide = a0 as u128 * b0 as u128;
    (
        (a1.wrapping_mul(b0))
            .wrapping_add(a0.wrapping_mul(b1))
            .wrapping_add((wide >> 64) as u64),
        wide as u64,
    )
}
fn quotient128(hi: u64, lo: u64, radix: u64) -> (u64, u64, u64) {
    let a = hi / radix;
    let low = (((hi % radix) as u128) << 64) | lo as u128;
    (
        a,
        (low / radix as u128) as u64,
        (low % radix as u128) as u64,
    )
}

fn power128_variable(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let b = x % 35;
            let mut base = if b <= 17 {
                (0u64, b)
            } else {
                (u64::MAX, (b - 17).wrapping_neg())
            };
            let mut power = (x >> 6) & 31;
            let mut acc = (0, 1);
            while power != 0 {
                if power & 1 == 1 {
                    acc = product128(acc, base);
                }
                power >>= 1;
                base = product128(base, base);
            }
            v = v.wrapping_add(acc.0 ^ acc.1);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn power128_seven(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let b = 24u64;
            let mut base = if b <= 17 {
                (0u64, b)
            } else {
                (u64::MAX, (b - 17).wrapping_neg())
            };
            let mut power = (x >> 6) & 31;
            let mut acc = (0, 1);
            while power != 0 {
                if power & 1 == 1 {
                    acc = product128(acc, base);
                }
                power >>= 1;
                base = product128(base, base);
            }
            v = v.wrapping_add(acc.0 ^ acc.1);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn power128_eight(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let b = 25u64;
            let mut base = if b <= 17 {
                (0u64, b)
            } else {
                (u64::MAX, (b - 17).wrapping_neg())
            };
            let mut power = (x >> 6) & 31;
            let mut acc = (0, 1);
            while power != 0 {
                if power & 1 == 1 {
                    acc = product128(acc, base);
                }
                power >>= 1;
                base = product128(base, base);
            }
            v = v.wrapping_add(acc.0 ^ acc.1);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn log128_decimal(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let mut hi = x;
            let mut lo = x.rotate_left(27);
            let radix = 10u64;
            while hi != 0 || lo >= radix {
                (hi, lo, _) = quotient128(hi, lo, radix);
                v += 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn log128_variable(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let mut hi = x;
            let mut lo = x.rotate_left(27);
            let radix = 2 + (x & 15);
            while hi != 0 || lo >= radix {
                (hi, lo, _) = quotient128(hi, lo, radix);
                v += 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn sqrt128(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let mut root = 0u64;
            let lo = x.rotate_left(31);
            for i in 0..64 {
                let t = root | (1u64 << (63 - i));
                let p = t as u128 * t as u128;
                if p <= ((x as u128) << 64) | lo as u128 {
                    root = t;
                }
            }
            v = v.wrapping_add(root);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn digits128_2(reps: usize) -> (u128, usize, u64) {
    let src = words(128);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            let mut hi = x;
            let mut lo = x.rotate_left(31);
            let start = out.len();
            loop {
                let (a, b, d) = quotient128(hi, lo, 2);
                out.push(if d < 10 { 48 + d as u8 } else { 87 + d as u8 });
                hi = a;
                lo = b;
                if hi == 0 && lo == 0 {
                    break;
                }
            }
            out[start..].reverse();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 128, digest)
}

fn digits128_8(reps: usize) -> (u128, usize, u64) {
    let src = words(128);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            let mut hi = x;
            let mut lo = x.rotate_left(31);
            let start = out.len();
            loop {
                let (a, b, d) = quotient128(hi, lo, 8);
                out.push(if d < 10 { 48 + d as u8 } else { 87 + d as u8 });
                hi = a;
                lo = b;
                if hi == 0 && lo == 0 {
                    break;
                }
            }
            out[start..].reverse();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 128, digest)
}

fn digits128_16(reps: usize) -> (u128, usize, u64) {
    let src = words(128);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            let mut hi = x;
            let mut lo = x.rotate_left(31);
            let start = out.len();
            loop {
                let (a, b, d) = quotient128(hi, lo, 16);
                out.push(if d < 10 { 48 + d as u8 } else { 87 + d as u8 });
                hi = a;
                lo = b;
                if hi == 0 && lo == 0 {
                    break;
                }
            }
            out[start..].reverse();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 128, digest)
}

fn digits128_10(reps: usize) -> (u128, usize, u64) {
    let src = words(128);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            let mut hi = x;
            let mut lo = x.rotate_left(31);
            let start = out.len();
            loop {
                let (a, b, d) = quotient128(hi, lo, 10);
                out.push(if d < 10 { 48 + d as u8 } else { 87 + d as u8 });
                hi = a;
                lo = b;
                if hi == 0 && lo == 0 {
                    break;
                }
            }
            out[start..].reverse();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 128, digest)
}

fn reverse_pair(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(1024).into_iter().map(|x| (x, x >> 5)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        flip_span(&mut xs, 0, 1024);
        let v = xs.iter().fold(0u64, |h, &(a, b)| h.rotate_left(7) ^ a ^ b);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn utf16_1byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(1, 1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = Vec::new();
        for c in black_box(&s).chars() {
            let x = c as u32;
            if x < 65536 {
                out.push(x as u16);
            } else {
                out.push((0xd800 + ((x - 65536) >> 10)) as u16);
                out.push((0xdc00 + (x & 1023)) as u16);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn utf16_3byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(3, 1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = Vec::new();
        for c in black_box(&s).chars() {
            let x = c as u32;
            if x < 65536 {
                out.push(x as u16);
            } else {
                out.push((0xd800 + ((x - 65536) >> 10)) as u16);
                out.push((0xdc00 + (x & 1023)) as u16);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn utf16_4byte(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(4, 1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = Vec::new();
        for c in black_box(&s).chars() {
            let x = c as u32;
            if x < 65536 {
                out.push(x as u16);
            } else {
                out.push((0xd800 + ((x - 65536) >> 10)) as u16);
                out.push((0xdc00 + (x & 1023)) as u16);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn decode_surrogate(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u16> = words(2048).into_iter().map(|x| (x) as u16).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for x in xs.chunks_exact(2) {
            v += 65536 + (((x[0] & 1023) as u64) << 10) + (x[1] & 1023) as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn repair_scalar(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = String::new();
        for &x in xs {
            let code = if x & 1 == 0 {
                0xd800
            } else if x & 2 == 0 {
                0x110000
            } else {
                0xffffffff
            };
            out.push(char::from_u32(code).unwrap_or('�'));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn first_utf8_complete(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(4, 1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let w = if x < 128 {
                1
            } else if x < 224 {
                2
            } else if x < 240 {
                3
            } else {
                4
            };
            v += u64::from(w <= 3);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn filter_tags(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024)
        .into_iter()
        .map(|x| (32 + x % 96) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out: Vec<u8> = Vec::new();
        let mut inside = false;
        for &x in xs {
            if x == 60 {
                inside = true;
            }
            if !inside {
                out.push(x);
            }
            if x == 62 {
                inside = false;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn filter_css(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024)
        .into_iter()
        .map(|x| (32 + x % 96) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out: Vec<u8> = Vec::new();
        for &x in xs {
            out.push(if x == 59 || x == 123 || x == 125 {
                32
            } else {
                x
            });
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn filter_srcset(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024)
        .into_iter()
        .map(|x| (32 + x % 96) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out: Vec<u8> = Vec::new();
        for &x in xs {
            out.push(if x == 44 || x == 32 { 32 } else { x });
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn pack_records(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            out.extend_from_slice(&(x as u16).to_be_bytes());
            out.extend_from_slice(&((x >> 13) as u32).to_be_bytes());
            out.extend_from_slice(&x.to_be_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn unpack_records(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(14336).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for row in xs.chunks_exact(14) {
            let a = u16::from_be_bytes(row[0..2].try_into().unwrap());
            let b = u32::from_be_bytes(row[2..6].try_into().unwrap());
            let c = u64::from_be_bytes(row[6..14].try_into().unwrap());
            v = v.wrapping_add(a as u64 ^ b as u64 ^ c);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn base32_encode(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(2560).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out: Vec<u8> = Vec::new();
        let mut bits = 0;
        let mut acc = 0u64;
        for &x in xs {
            acc = ((acc & 31) << 8) | x as u64;
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                let group = ((acc >> bits) & 31) as u8;
                out.push(if group < 26 { 65 + group } else { 24 + group });
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 2560, digest)
}

fn base32_decode(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| {
            (if x % 32 < 26 {
                65 + x % 32
            } else {
                24 + x % 32
            }) as u8
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out: Vec<u8> = Vec::new();
        let mut bits = 0;
        let mut acc = 0u64;
        for &x in xs {
            let group = if x >= 65 { x - 65 } else { x - 24 };
            acc = ((acc & 255) << 5) | group as u64;
            bits += 5;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn buffered_read(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(8192).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out: Vec<u8> = Vec::new();
        for block in xs.chunks_exact(128) {
            out.extend_from_slice(block);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 8192, digest)
}

fn buffered_write(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(8192).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out: Vec<u8> = Vec::new();
        for block in xs.chunks_exact(64) {
            out.extend_from_slice(block);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 8192, digest)
}

fn buffered_line(reps: usize) -> (u128, usize, u64) {
    let s = sample_text(0, 4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(s.as_bytes());
        let start = Instant::now();
        let mut v = 0u64;
        let mut pos = 0;
        for (i, &x) in xs.iter().enumerate() {
            if x == 32 {
                let piece = s[pos..=i].to_owned();
                v = v.wrapping_add(text_hash(&piece));
                pos = i + 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn format_spaced_hex(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(512).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            write!(out, " 0x{x:02x}").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn format_dump_hex(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(512).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            write!(out, " {x:02x}").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn format_ip_hex(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(512).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            write!(out, "{x:02x}").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn media_type(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| {
            if x & 1 == 0 {
                "text/plain;charset=utf-8"
            } else {
                "text/html;charset=utf-8"
            }
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &s in xs {
            let (mut slash, mut param, mut equal) = (false, false, false);
            for x in s.bytes() {
                if x == 47 {
                    slash = true;
                }
                if x == 59 {
                    param = true;
                }
                if x == 61 && param {
                    equal = true;
                }
            }
            v += s.len() as u64 + u64::from(slash && (!param || equal));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn media_invalid(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| {
            if x & 1 == 0 {
                "text/plain;charset;"
            } else {
                "text/html;charset;"
            }
        })
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &s in xs {
            let (mut slash, mut param, mut equal) = (false, false, false);
            for x in s.bytes() {
                if x == 47 {
                    slash = true;
                }
                if x == 59 {
                    param = true;
                }
                if x == 61 && param {
                    equal = true;
                }
            }
            v += s.len() as u64 + u64::from(slash && (!param || equal));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn complex_abs(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = f64::hypot(a, b);
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_phase(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = f64::atan2(b, a);
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_polar(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = f64::hypot(a, b);
            let imag_part = f64::atan2(b, a);
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_conj(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = a;
            let imag_part = -b;
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_rect(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = a * f64::cos(b);
            let imag_part = a * f64::sin(b);
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_cos(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = f64::cos(a) * f64::cosh(b);
            let imag_part = -f64::sin(a) * f64::sinh(b);
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_sin(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = f64::sin(a) * f64::cosh(b);
            let imag_part = f64::cos(a) * f64::sinh(b);
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_cosh(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = f64::cosh(a) * f64::cos(b);
            let imag_part = f64::sinh(a) * f64::sin(b);
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_sinh(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = f64::sinh(a) * f64::cos(b);
            let imag_part = f64::cosh(a) * f64::sin(b);
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_tan(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let den = f64::cos(2.0 * a) + f64::cosh(2.0 * b);
            let real_part = f64::sin(2.0 * a) / den;
            let imag_part = f64::sinh(2.0 * b) / den;
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_tanh(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let den = f64::cosh(2.0 * a) + f64::cos(2.0 * b);
            let real_part = f64::sinh(2.0 * a) / den;
            let imag_part = f64::sin(2.0 * b) / den;
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_log(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = f64::ln(f64::hypot(a, b));
            let imag_part = f64::atan2(b, a);
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_log10(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = f64::ln(f64::hypot(a, b)) / 2.302585092994046;
            let imag_part = f64::atan2(b, a) / 2.302585092994046;
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_exp(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let scale = f64::exp(a);
            let real_part = scale * f64::cos(b);
            let imag_part = scale * f64::sin(b);
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_pow(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let l = f64::ln(f64::hypot(a, b));
            let t = f64::atan2(b, a);
            let scale = f64::exp(b * l - a * t);
            let arg = b * t + a * l;
            let real_part = scale * f64::cos(arg);
            let imag_part = scale * f64::sin(arg);
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn complex_sqrt(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let u = f64::sqrt((f64::hypot(a, b) + a) * 0.5);
            let real_part = u;
            let imag_part = b / (2.0 * u);
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}
fn complex_asin(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let p = f64::hypot(a + 1.0, b);
            let q = f64::hypot(a - 1.0, b);
            let u = 0.5 * (p + q);
            let z = 0.5 * (p - q);
            let real_part = f64::atan2(z, f64::sqrt(1.0 - z * z));
            let imag_part = f64::ln(u + f64::sqrt(u * u - 1.0));
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}
fn complex_acos(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let p = f64::hypot(a + 1.0, b);
            let q = f64::hypot(a - 1.0, b);
            let u = 0.5 * (p + q);
            let z = 0.5 * (p - q);
            let real_part = 1.5707963267948966 - f64::atan2(z, f64::sqrt(1.0 - z * z));
            let imag_part = -f64::ln(u + f64::sqrt(u * u - 1.0));
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}
fn complex_atan(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = 0.5 * f64::atan2(2.0 * a, 1.0 - a * a - b * b);
            let imag_part = 0.5 * f64::ln(f64::hypot(a, b + 1.0) / f64::hypot(a, b - 1.0));
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}
fn complex_asinh(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let p = f64::hypot(b + 1.0, a);
            let q = f64::hypot(b - 1.0, a);
            let u = 0.5 * (p + q);
            let z = 0.5 * (p - q);
            let real_part = f64::ln(u + f64::sqrt(u * u - 1.0));
            let imag_part = f64::atan2(z, f64::sqrt(1.0 - z * z));
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}
fn complex_acosh(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let p = f64::hypot(a + 1.0, b);
            let q = f64::hypot(a - 1.0, b);
            let u = 0.5 * (p + q);
            let z = 0.5 * (p - q);
            let real_part = f64::ln(u + f64::sqrt(u * u - 1.0));
            let imag_part = 1.5707963267948966 - f64::atan2(z, f64::sqrt(1.0 - z * z));
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}
fn complex_atanh(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = 0.5 * f64::ln(f64::hypot(a + 1.0, b) / f64::hypot(a - 1.0, b));
            let imag_part = 0.5 * f64::atan2(2.0 * b, 1.0 - a * a - b * b);
            v = v.wrapping_add(rounded(real_part) ^ rounded(imag_part).rotate_left(17));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn positive_difference(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = if a > b { a - b } else { 0.0 };
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn nearest_remainder(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let b = real(x.rotate_left(23));
            let real_part = a - b * f64::round_ties_even(a / b);
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn decimal_power_neg(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let n = f64::floor(a * 6.0);
            let real_part = f64::exp(-n * 2.302585092994046);
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn decimal_power_pos(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let n = f64::floor(a * 6.0);
            let real_part = f64::exp(n * 2.302585092994046);
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn priority_append(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        use std::{cmp::Reverse, collections::BinaryHeap};
        let mut q = BinaryHeap::<Reverse<u64>>::new();
        let src = black_box(&src);
        for &x in src {
            q.push(Reverse(x));
        }
        let mut other = BinaryHeap::new();
        for &x in src {
            other.push(Reverse(x ^ 1));
        }
        let start = Instant::now();
        while let Some(x) = other.pop() {
            q.push(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box({
            let mut h = 0u64;
            while let Some(Reverse(x)) = q.pop() {
                h = h.rotate_left(9) ^ x;
            }
            h
        }));
    }
    (elapsed, reps * 1024, digest)
}

fn priority_select(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        use std::{cmp::Reverse, collections::BinaryHeap};
        let mut q = BinaryHeap::<Reverse<u64>>::new();
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            let v = !x;
            if q.len() < 64 {
                q.push(Reverse(v));
            } else if v > q.peek().unwrap().0 {
                q.pop();
                q.push(Reverse(v));
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box({
            let mut h = 0u64;
            while let Some(Reverse(x)) = q.pop() {
                h = h.rotate_left(9) ^ x;
            }
            h
        }));
    }
    (elapsed, reps * 1024, digest)
}

fn priority_pop(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        use std::{cmp::Reverse, collections::BinaryHeap};
        let mut q = BinaryHeap::<Reverse<u64>>::new();
        let src = black_box(&src);
        for &x in src {
            q.push(Reverse(x));
        }
        let start = Instant::now();
        let mut xs = Vec::new();
        while let Some(Reverse(x)) = q.pop() {
            xs.push(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn priority_replace(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        use std::{cmp::Reverse, collections::BinaryHeap};
        let mut q = BinaryHeap::<Reverse<u64>>::new();
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            q.pop();
            q.push(Reverse(x));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box({
            let mut h = 0u64;
            while let Some(Reverse(x)) = q.pop() {
                h = h.rotate_left(9) ^ x;
            }
            h
        }));
    }
    (elapsed, reps * 1024, digest)
}

fn priority_clear(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        use std::{cmp::Reverse, collections::BinaryHeap};
        let mut q = BinaryHeap::<Reverse<u64>>::new();
        let src = black_box(&src);
        for &x in src {
            q.push(Reverse(x));
        }
        let start = Instant::now();
        let mut v = 0u64;
        while let Some(Reverse(x)) = q.pop() {
            v = v.wrapping_add(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn priority_clone(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        use std::{cmp::Reverse, collections::BinaryHeap};
        let mut q = BinaryHeap::<Reverse<u64>>::new();
        let src = black_box(&src);
        for &x in src {
            q.push(Reverse(x));
        }
        let start = Instant::now();
        let mut replica = BinaryHeap::new();
        while let Some(x) = q.pop() {
            replica.push(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box({
            let mut h = 0u64;
            while let Some(Reverse(x)) = replica.pop() {
                h = h.rotate_left(9) ^ x;
            }
            h
        }));
    }
    (elapsed, reps * 1024, digest)
}

fn linked_front(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut nodes = Vec::<(u64, u64)>::new();
        let mut at = 0usize;
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            nodes.push((x, at as u64));
            at = nodes.len();
        }
        let mut v = 0u64;
        while at != 0 {
            let (x, next) = nodes[at - 1];
            v = v.rotate_left(7) ^ x;
            at = next as usize;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn linked_cycle(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut nodes = Vec::<(u64, u64)>::new();
        let mut at = 0usize;
        let src = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in src {
            nodes.push((x, at as u64));
            let (y, next) = nodes.pop().unwrap();
            at = next as usize;
            v = v.wrapping_add(y);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn linked_collect(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut nodes = Vec::<(u64, u64)>::new();
        let mut at = 0usize;
        let src = black_box(&src);
        let start = Instant::now();
        for &x in src {
            nodes.push((x, at as u64));
            at = nodes.len();
        }
        let mut v = 0u64;
        while at != 0 {
            let (x, next) = nodes[at - 1];
            v = v.rotate_left(7) ^ x;
            at = next as usize;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn linked_mutate(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut nodes = Vec::<(u64, u64)>::new();
        let mut at = 0usize;
        let src = black_box(&src);
        for &x in src {
            nodes.push((x, at as u64));
            at = nodes.len();
        }
        at = 1;
        let start = Instant::now();
        let mut v = 0u64;
        while at != 0 {
            let (x, _) = nodes[at - 1];
            nodes[at - 1].0 ^= 1;
            v = v.rotate_left(7) ^ (x ^ 1);
            at = if at == nodes.len() { 0 } else { at + 1 };
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn linked_reverse(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut nodes = Vec::<(u64, u64)>::new();
        let mut at = 0usize;
        let src = black_box(&src);
        for &x in src {
            nodes.push((x, at as u64));
            at = nodes.len();
        }
        let start = Instant::now();
        let mut v = 0u64;
        while at != 0 {
            let (x, next) = nodes[at - 1];
            v = v.rotate_left(7) ^ x;
            at = next as usize;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn linked_mutate_rev(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut nodes = Vec::<(u64, u64)>::new();
        let mut at = 0usize;
        let src = black_box(&src);
        for &x in src {
            nodes.push((x, at as u64));
            at = nodes.len();
        }
        let start = Instant::now();
        let mut v = 0u64;
        while at != 0 {
            let (x, next) = nodes[at - 1];
            nodes[at - 1].0 ^= 1;
            v = v.rotate_left(7) ^ (x ^ 1);
            at = next as usize;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn array_map_narrow(reps: usize) -> (u128, usize, u64) {
    let src = words(4096);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs_in = black_box(&src);
        let start = Instant::now();
        let mut xs = Vec::new();
        for i in 0..1024 {
            xs.push(xs_in[i * 4]);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn array_map_wide(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs_in = black_box(&src);
        let start = Instant::now();
        let mut xs = Vec::new();
        for &x in xs_in {
            for _ in 0..4 {
                xs.push(x);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn array_map_same(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs_in = black_box(&src);
        let start = Instant::now();
        let mut xs = Vec::new();
        for &x in xs_in {
            xs.push(x);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 1024, digest)
}

fn sort_cached_decimal(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut pairs: Vec<_> = xs.iter().map(|&x| (x.to_string(), x)).collect();
        pairs.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let xs: Vec<_> = pairs.into_iter().map(|x| x.1).collect();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&xs)));
    }
    (elapsed, reps * 512, digest)
}

fn paths_walk(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| format!("usr/lib/{x}/index"))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let pieces: Vec<_> = s.split('/').collect();
            v = v.wrapping_add(parts_hash(&pieces));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn paths_order(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| format!("usr/lib/{x}/index"))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for pair in xs.windows(2) {
            v += u64::from(pair[0] < pair[1]);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn paths_sort(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| format!("usr/lib/{x}/index"))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut xs = black_box(src.clone());
        let start = Instant::now();
        xs.sort_unstable();
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(strings_hash(&xs)));
    }
    (elapsed, reps * 512, digest)
}

fn paths_hash(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| format!("usr/lib/{x}/index"))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            v = v.wrapping_add(sip_digest(s.as_bytes(), 0, 0));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn paths_lookup(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| format!("usr/lib/{x}/index"))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let table: std::collections::HashSet<_> = src.iter().cloned().collect();
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            v += u64::from(table.contains(s));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn print_decimal_list(reps: usize) -> (u128, usize, u64) {
    let src = words(256);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            write!(out, "{x}, ").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 256, digest)
}

fn print_exponential(reps: usize) -> (u128, usize, u64) {
    let src = words(256);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            let s = x.to_string();
            write!(out, "{}.{}e{}", &s[..1], &s[1..], s.len() - 1).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 256, digest)
}

fn print_complex(reps: usize) -> (u128, usize, u64) {
    let src = words(256);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            write!(out, "({x}+{}i)", x >> 17).unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 256, digest)
}

fn scope_address(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(256)
        .into_iter()
        .map(|x| format!("[fe80::1%{}]:80", 1 + x % 1024))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let scope = s[9..s.len() - 4].parse::<u64>().unwrap();
            let addr = black_box("[fe80::1]:80")
                .parse::<std::net::SocketAddr>()
                .unwrap();
            v += scope + addr.port() as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 256, digest)
}

fn sha1_digest(xs: &[u8]) -> [u8; 20] {
    let mut msg = xs.to_vec();
    msg.push(128);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&(xs.len() as u64 * 8).to_be_bytes());
    let mut h = [
        0x67452301u32,
        0xefcdab89,
        0x98badcfe,
        0x10325476,
        0xc3d2e1f0,
    ];
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (word, part) in w.iter_mut().zip(chunk.chunks_exact(4)) {
            *word = u32::from_be_bytes(part.try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, word) in w.into_iter().enumerate() {
            let (f, k) = match i {
                0..=19 => (d ^ (b & (c ^ d)), 0x5a827999),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (d & (b | c)), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let v = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(k)
                .wrapping_add(e)
                .wrapping_add(word);
            (a, b, c, d, e) = (v, a, b.rotate_left(30), c, d);
        }
        for (x, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(v);
        }
    }
    let mut out = [0u8; 20];
    for (block, word) in out.chunks_exact_mut(4).zip(h) {
        block.copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn sha1_4096(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sha1_digest(xs)
            .iter()
            .fold(0u64, |h, &x| h.rotate_left(7) ^ x as u64);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn sha1_8(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(8).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sha1_digest(xs)
            .iter()
            .fold(0u64, |h, &x| h.rotate_left(7) ^ x as u64);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 8, digest)
}

fn sponge_step(lanes: &mut [u64; 25]) {
    let shifts = [
        0, 1, 62, 28, 27, 36, 44, 6, 55, 20, 3, 10, 43, 25, 39, 41, 45, 15, 21, 8, 18, 2, 61, 56,
        14,
    ];
    let constants = [
        0x1,
        0x8082,
        0x800000000000808a,
        0x8000000080008000,
        0x808b,
        0x80000001,
        0x8000000080008081,
        0x8000000000008009,
        0x8a,
        0x88,
        0x80008009,
        0x8000000a,
        0x8000808b,
        0x800000000000008b,
        0x8000000000008089,
        0x8000000000008003,
        0x8000000000008002,
        0x8000000000000080,
        0x800a,
        0x800000008000000a,
        0x8000000080008081,
        0x8000000000008080,
        0x80000001,
        0x8000000080008008,
    ];
    for round in constants {
        let mut cols = [0u64; 5];
        for x in 0..5 {
            cols[x] = lanes[x] ^ lanes[x + 5] ^ lanes[x + 10] ^ lanes[x + 15] ^ lanes[x + 20];
        }
        let mut tmp = [0u64; 25];
        for x in 0..5 {
            let d = cols[(x + 4) % 5] ^ cols[(x + 1) % 5].rotate_left(1);
            for y in 0..5 {
                let i = x + 5 * y;
                tmp[y + 5 * ((2 * x + 3 * y) % 5)] = (lanes[i] ^ d).rotate_left(shifts[i]);
            }
        }
        for y in 0..5 {
            for x in 0..5 {
                let i = 5 * y;
                lanes[i + x] = tmp[i + x] ^ (!tmp[i + (x + 1) % 5] & tmp[i + (x + 2) % 5]);
            }
        }
        lanes[0] ^= round;
    }
}
fn sponge_digest(src: &[u8], rate: usize, domain: u8, size: usize) -> u64 {
    let mut padded = src.to_vec();
    padded.push(domain);
    while padded.len() % rate != 0 {
        padded.push(0);
    }
    *padded.last_mut().unwrap() |= 128;
    let mut lanes = [0u64; 25];
    for chunk in padded.chunks_exact(rate) {
        for (x, b) in lanes.iter_mut().zip(chunk.chunks_exact(8)) {
            *x ^= u64::from_le_bytes(b.try_into().unwrap());
        }
        sponge_step(&mut lanes);
    }
    let mut v = 0u64;
    for j in 0..size {
        if j != 0 && j % rate == 0 {
            sponge_step(&mut lanes);
        }
        v = v.rotate_left(7) ^ ((lanes[j % rate / 8] >> (8 * (j % 8))) & 255);
    }
    v
}

fn sha3_224(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sponge_digest(xs, 144, 6, 28);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn sha3_384(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sponge_digest(xs, 104, 6, 48);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn shake128(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sponge_digest(xs, 168, 31, 256);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn shake256(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sponge_digest(xs, 136, 31, 256);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn mask_byte_eq(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = x & 0xffffffff;
            let b = x >> 32;
            v += ((a ^ b) & 255).wrapping_sub(1) >> 63;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn mask_word_eq(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = x & 0xffffffff;
            let b = x >> 32;
            v += (a ^ b).wrapping_sub(1) >> 63;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn mask_le(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = x & 0xffffffff;
            let b = x >> 32;
            v += a.wrapping_sub(b + 1) >> 63;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn mask_choose(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = x & 0xffffffff;
            let b = x >> 32;
            let mask = (a & 1).wrapping_neg();
            v += (a & mask) | (b & !mask);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn xor_spans(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(8192).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out: Vec<u8> = Vec::new();
        for i in 0..4096 {
            out.push(xs[i] ^ xs[i + 4096]);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn stream_permutation(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4112).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut table: Vec<u8> = (0..=255).collect();
        let mut j = 0;
        for i in 0..256 {
            j = (j + table[i] as usize + xs[i % 16] as usize) & 255;
            table.swap(i, j);
        }
        j = 0;
        let mut out = Vec::new();
        for k in 0..4096 {
            let i = (k + 1) & 255;
            j = (j + table[i] as usize) & 255;
            table.swap(i, j);
            let idx = table[i].wrapping_add(table[j]) as usize;
            out.push(xs[k + 16] ^ table[idx]);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn put_count(dst: &mut Vec<u8>, value: u64) {
    if value < 128 {
        dst.push(value as u8);
        return;
    }
    let width = 8 - value.leading_zeros() / 8;
    dst.push((256 - width) as u8);
    for i in 0..width {
        dst.push((value >> (8 * (width - i - 1))) as u8);
    }
}
fn read_count(src: &[u8], pos: &mut usize) -> u64 {
    let a = src[*pos] as u64;
    *pos += 1;
    if a < 128 {
        return a;
    }
    let mut n = 0;
    for _ in 0..256 - a {
        n = n << 8 | src[*pos] as u64;
        *pos += 1;
    }
    n
}

fn wire_encode_integer(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            put_count(&mut out, (x & 0x7fffffff) << 1);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn wire_decode_integer(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let xs = &src;
    let mut out = Vec::new();
    for &x in xs {
        put_count(&mut out, (x & 0x7fffffff) << 1);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let out = black_box(&out);
        let start = Instant::now();
        let mut pos = 0;
        let mut v = 0u64;
        while pos < out.len() {
            let x = read_count(out, &mut pos);
            v = v.wrapping_add(x >> 1);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn wire_encode_float(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            put_count(&mut out, real(x).to_bits().swap_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn wire_decode_float(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let xs = &src;
    let mut out = Vec::new();
    for &x in xs {
        put_count(&mut out, real(x).to_bits().swap_bytes());
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let out = black_box(&out);
        let start = Instant::now();
        let mut pos = 0;
        let mut v = 0u64;
        while pos < out.len() {
            let x = read_count(out, &mut pos);
            v = v.wrapping_add(x.swap_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn wire_encode_complex(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            put_count(&mut out, real(x).to_bits().swap_bytes());
            put_count(&mut out, real(x >> 2).to_bits().swap_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn wire_decode_complex(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let xs = &src;
    let mut out = Vec::new();
    for &x in xs {
        put_count(&mut out, real(x).to_bits().swap_bytes());
        put_count(&mut out, real(x >> 2).to_bits().swap_bytes());
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let out = black_box(&out);
        let start = Instant::now();
        let mut pos = 0;
        let mut v = 0u64;
        while pos < out.len() {
            let x = read_count(out, &mut pos);
            v = v.wrapping_add(x.swap_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn wire_encode_string(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            put_count(&mut out, 8);
            out.extend_from_slice(&x.to_le_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn wire_decode_string(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let xs = &src;
    let mut out = Vec::new();
    for &x in xs {
        put_count(&mut out, 8);
        out.extend_from_slice(&x.to_le_bytes());
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let out = black_box(&out);
        let start = Instant::now();
        let mut pos = 0;
        let mut v = 0u64;
        while pos < out.len() {
            let x = read_count(out, &mut pos);
            v = v.wrapping_add(u64::from_le_bytes(out[pos..pos + 8].try_into().unwrap()));
            pos += x as usize;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn wire_bytes(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(xs);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn wire_map(reps: usize) -> (u128, usize, u64) {
    let mut src = Vec::new();
    for x in words(512) {
        put_count(&mut src, x);
        put_count(&mut src, x >> 7);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut table = std::collections::HashMap::new();
        let mut pos = 0;
        while pos < xs.len() {
            let k = read_count(xs, &mut pos);
            let w = read_count(xs, &mut pos);
            table.insert(k, w);
        }
        let v = table.iter().fold(0u64, |v, (&k, &w)| v.wrapping_add(k ^ w));
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn wire_roundtrip(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            put_count(&mut out, x);
        }
        let mut pos = 0;
        let mut v = 0u64;
        while pos < out.len() {
            v = v.wrapping_add(read_count(&out, &mut pos));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn json_record(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            let key = x % 1000000;
            write!(out, "{{\"level\":\"info\",\"id\":{key}}}").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn log_fields(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            let key = x % 1000000;
            write!(out, "level=info id={key}").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn template_text(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            let key = x % 1000000;
            write!(out, "record {key} of 1024").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn template_markup(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            let key = x % 1000000;
            write!(out, "<span data-key=\"{key}\">&amp;</span>").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn header(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            let key = x % 1000000;
            write!(out, "Content-Length: {key}\r\n").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn table_text(reps: usize) -> (u128, usize, u64) {
    let src = words(512);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            let key = x % 1000000;
            write!(out, "field        {key}\n").unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(text_hash(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn mail_comment(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| (if x & 7 == 0 { 41 } else { 65 + x % 26 }) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        let mut from = 0;
        for (i, &x) in xs.iter().enumerate() {
            if x == 41 {
                v = v.rotate_left(7) ^ (i - from) as u64;
                from = i + 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn mail_phrase(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| (if x & 7 == 0 { 44 } else { 65 + x % 26 }) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        let mut from = 0;
        for (i, &x) in xs.iter().enumerate() {
            if x == 44 {
                v = v.rotate_left(7) ^ (i - from) as u64;
                from = i + 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn mime_header(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| (if x & 7 == 0 { 58 } else { 65 + x % 26 }) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        let mut from = 0;
        for (i, &x) in xs.iter().enumerate() {
            if x == 58 {
                v = v.rotate_left(7) ^ (i - from) as u64;
                from = i + 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn template_tokens(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| (if x & 7 == 0 { 123 } else { 65 + x % 26 }) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        let mut from = 0;
        for (i, &x) in xs.iter().enumerate() {
            if x == 123 {
                v = v.rotate_left(7) ^ (i - from) as u64;
                from = i + 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn word_boundary(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| (if x & 7 == 0 { 95 } else { 65 + x % 26 }) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        let mut from = 0;
        for (i, &x) in xs.iter().enumerate() {
            if x == 95 {
                v = v.rotate_left(7) ^ (i - from) as u64;
                from = i + 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn tab_segments(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| (if x & 7 == 0 { 9 } else { 65 + x % 26 }) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        let mut from = 0;
        for (i, &x) in xs.iter().enumerate() {
            if x == 9 {
                v = v.rotate_left(7) ^ (i - from) as u64;
                from = i + 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn scan_numbers(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| format!("{}", x % 10000))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            v += s.parse::<u64>().unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn json_numeric(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| format!("{}", x % 10000))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            if s.bytes().all(|x| x.is_ascii_digit()) {
                v += 1;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn decimal_text(reps: usize) -> (u128, usize, u64) {
    let src: Vec<_> = words(512)
        .into_iter()
        .map(|x| format!("{}_0", x % 10000))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let field = s.replace("_", "");
            v += rounded(field.parse::<f64>().unwrap());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 512, digest)
}

fn bounded_stream(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let mut src = String::new();
    for x in words(1024) {
        writeln!(src, "[{}]", 100 + x % 900).unwrap();
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = Vec::with_capacity(1024);
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            out.push(src[i * 6 + 1..i * 6 + 4].parse::<u64>().unwrap());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn reuse_fields(reps: usize) -> (u128, usize, u64) {
    use std::fmt::Write;
    let mut src = String::new();
    for x in words(1024) {
        writeln!(src, "[{}]", 100 + x % 900).unwrap();
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut out = Vec::with_capacity(1024);
        let src = black_box(&src);
        let start = Instant::now();
        for i in 0..1024 {
            out.push(src[i * 6 + 1..i * 6 + 4].parse::<u64>().unwrap());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn error_series(x: f64) -> f64 {
    let mut term = x;
    let mut sum = x;
    for i in 1..16 {
        let n = i as f64;
        term = term * (-x * x) / n;
        sum += term / (2.0 * n + 1.0);
    }
    1.1283791670955126 * sum
}

fn inverse_error(x: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, 1.25);
    for _ in 0..42 {
        let mid = 0.5 * (lo + hi);
        if error_series(mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

fn log_gamma_positive(x: f64) -> f64 {
    let mut product = 1.0f64;
    for j in 0..16 {
        product *= x + j as f64;
    }
    let z = x + 16.0;
    let t = 1.0 / (z * z);
    let correction = (1.0 / 12.0 - t * (1.0 / 360.0 - t * (1.0 / 1260.0 - t / 1680.0))) / z;
    (z - 0.5) * z.ln() - z + 0.9189385332046727 + correction - product.ln()
}

fn bessel_j(x: f64) -> (f64, f64) {
    let mut a = 1.0f64;
    let mut b = 0.5 * x;
    let mut j0 = a;
    let mut j1 = b;
    for i in 1..14 {
        let n = i as f64;
        a = a * (-0.25 * x * x) / (n * n);
        b = b * (-0.25 * x * x) / (n * (n + 1.0));
        j0 += a;
        j1 += b;
    }
    (j0, j1)
}

fn bessel_j0(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let s = real(x);
            let (y, _) = bessel_j(s);
            v = v.wrapping_add(rounded(y));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn bessel_j1(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let s = real(x);
            let (_, y) = bessel_j(s);
            v = v.wrapping_add(rounded(y));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn bessel_jn(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let s = real(x);
            let (a, b) = bessel_j(s);
            let y = 2.0 * b / s - a;
            v = v.wrapping_add(rounded(y));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn bessel_y(x: f64) -> (f64, f64) {
    let mut a = 1.0f64;
    let mut b = 0.5 * x;
    let mut j0 = a;
    let mut j1 = b;
    let (mut harmonic, mut extra, mut slope) = (0.0, 0.0, 0.0);
    for i in 1..14 {
        let n = i as f64;
        a = a * (-0.25 * x * x) / (n * n);
        b = b * (-0.25 * x * x) / (n * (n + 1.0));
        j0 += a;
        j1 += b;
        harmonic += 1.0 / n;
        extra -= harmonic * a;
        slope -= harmonic * a * 2.0 * n / x;
    }
    let factor = 0.6366197723675814;
    let l = (x * 0.5).ln() + 0.5772156649015329;
    (
        factor * (l * j0 + extra),
        factor * (l * j1 - j0 / x - slope),
    )
}

fn bessel_y0(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let s = real(x);
            let (y, _) = bessel_y(s);
            v = v.wrapping_add(rounded(y));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn bessel_y1(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let s = real(x);
            let (_, y) = bessel_y(s);
            v = v.wrapping_add(rounded(y));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn bessel_yn(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let s = real(x);
            let (a, b) = bessel_y(s);
            let y = 2.0 * b / s - a;
            v = v.wrapping_add(rounded(y));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn special_erf(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let real_part = error_series(a);
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn special_erfc(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let real_part = 1.0 - error_series(a);
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn special_erfinv(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let real_part = inverse_error(a);
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn special_erfcinv(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let real_part = inverse_error(1.0 - a);
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn special_gamma(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let real_part = f64::exp(log_gamma_positive(a));
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}
fn special_lgamma(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = real(x);
            let real_part = log_gamma_positive(a);
            v = v.wrapping_add(rounded(real_part));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn sample_float32(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v = v.wrapping_add((real(x) as f32).to_bits() as u64);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn sample_normfloat64(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v = v.wrapping_add(rounded(
                (-2.0 * real(x).ln()).sqrt() * (6.283185307179586 * real(x.rotate_left(23))).cos(),
            ));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn sample_expfloat64(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            v = v.wrapping_add(rounded(-real(x).ln()));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn sample_bytes(reps: usize) -> (u128, usize, u64) {
    let mut rng = Pcg((7193 << 64) | 4281);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let start = Instant::now();
        let mut out = Vec::new();
        for _ in 0..128 {
            out.extend_from_slice(&rng.draw().to_le_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn compare_rationals(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = x & 65535;
            let b = 1 + ((x >> 16) & 65535);
            let c = (x >> 32) & 65535;
            let d = 1 + (x >> 48);
            v += u64::from(a * d < b * c);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn decimal_precision(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let mut a = 1 + x % 1000000000;
            let (mut twos, mut fives) = (0u64, 0u64);
            while a % 2 == 0 {
                twos += 1;
                a /= 2;
            }
            while a % 5 == 0 {
                fives += 1;
                a /= 5;
            }
            v += twos.max(fives) + u64::from(a == 1);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn fibonacci_limbs(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut a = vec![0u64; 12];
        let mut b = vec![0u64; 12];
        b[0] = 1;
        let start = Instant::now();
        for _ in 0..1024 {
            let mut carry = false;
            for i in 0..12 {
                let (w, c) = a[i].overflowing_add(b[i]);
                let (z, d) = w.overflowing_add(carry as u64);
                a[i] = b[i];
                b[i] = z;
                carry = c || d;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&a)));
    }
    (elapsed, reps * 1024, digest)
}

fn binomial_limbs(reps: usize) -> (u128, usize, u64) {
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut row = vec![0u64; 129];
        row[0] = 1;
        let start = Instant::now();
        for i in 1..129 {
            for j in (1..=i).rev() {
                row[j] = row[j].wrapping_add(row[j - 1]);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&row)));
    }
    (elapsed, reps * 128, digest)
}

fn replace_range(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(src.clone());
        let start = Instant::now();
        let mut out = Vec::with_capacity(1100);
        out.extend_from_slice(&xs[..100]);
        out.extend_from_slice(&src[10..110]);
        out.extend_from_slice(&xs[150..]);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn remove_class(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096)
        .into_iter()
        .map(|x| (97 + x % 26) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for &x in xs {
            if !matches!(x, 99 | 106 | 114 | 119) {
                out.push(x);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn alphabet_inverse(reps: usize) -> (u128, usize, u64) {
    let src = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = vec![255u8; 256];
        for (i, &x) in xs.iter().enumerate() {
            if out[x as usize] != 255 || matches!(x, 10 | 13) {
                break;
            }
            out[x as usize] = i as u8;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 64, digest)
}

fn seeded_bytes(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(4096).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let v = sip_digest(xs, 28991, 51137);
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 4096, digest)
}

fn seeded_comparable(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for x in xs {
            let mut field = Vec::new();
            field.extend_from_slice(&x.to_le_bytes());
            v = v.wrapping_add(sip_digest(&field, 28991, 51137));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn address_adjacent(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let (lo, c) = x.overflowing_add(1);
            let hi = (x >> 8).wrapping_add(c as u64);
            let (back, b) = x.overflowing_sub(1);
            let high = (x >> 8).wrapping_sub(b as u64);
            v = v.wrapping_add(lo ^ hi ^ back ^ high);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn address_binary(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for x in xs {
            out.extend_from_slice(&x.to_be_bytes());
        }
        let mut restored = Vec::new();
        for field in out.chunks_exact(8) {
            restored.push(u64::from_be_bytes(field.try_into().unwrap()));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&restored)));
    }
    (elapsed, reps * 1024, digest)
}

fn suffix_archive(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for x in xs {
            out.extend_from_slice(&x.to_le_bytes());
        }
        let mut restored = Vec::new();
        for field in out.chunks_exact(8) {
            restored.push(u64::from_le_bytes(field.try_into().unwrap()));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&restored)));
    }
    (elapsed, reps * 1024, digest)
}

fn address_expanded(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            for i in 0..8 {
                if i != 0 {
                    out.push(':');
                }
                let y = if i < 4 { x } else { x.rotate_left(23) };
                write!(out, "{:04x}", (y >> (48 - i % 4 * 16)) & 65535).unwrap();
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(out.as_bytes())));
    }
    (elapsed, reps * 1024, digest)
}

fn oid_decimal(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            out.push_str("1.2");
            for i in 0..4 {
                write!(out, ".{}", (x >> (i * 16)) & 65535).unwrap();
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(out.as_bytes())));
    }
    (elapsed, reps * 1024, digest)
}

fn class_render(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut out = String::new();
        for &x in xs {
            write!(
                out,
                "[^\\x{{{:x}}}-\\x{{{:x}}}]",
                4096 + x % 256,
                8192 + x % 256
            )
            .unwrap();
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(out.as_bytes())));
    }
    (elapsed, reps * 1024, digest)
}

fn oid_roundtrip(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        use std::fmt::Write;
        let mut v = 0u64;
        for x in xs {
            let mut out = String::new();
            write!(out, "1.2.{}", x % 10000000).unwrap();
            let mut field = 0u64;
            for b in out.bytes() {
                if b == 46 {
                    v += field;
                    field = 0;
                } else {
                    field = field * 10 + (b - 48) as u64;
                }
            }
            v += field;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn der_integer_write(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024).into_iter().map(|x| (x % 128) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut wire = Vec::new();
        for &x in xs {
            wire.extend_from_slice(&[2u8, 1, x]);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&wire)));
    }
    (elapsed, reps * 1024, digest)
}

fn der_integer_read(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024).into_iter().map(|x| (x % 128) as u8).collect();
    let xs = &src;
    let mut wire = Vec::new();
    for &x in xs {
        wire.extend_from_slice(&[2u8, 1, x]);
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let wire = black_box(&wire);
        let start = Instant::now();
        let mut pos = 0;
        let mut out = Vec::new();
        while pos < wire.len() {
            if wire[pos] != 2 || wire[pos + 1] != 1 {
                break;
            }
            out.push(wire[pos + 2]);
            pos += 3;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn write_queue(reps: usize) -> (u128, usize, u64) {
    let src = words(25);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut q = std::collections::VecDeque::with_capacity(25);
        for &x in xs {
            q.push_back(x);
        }
        let mut v = 0u64;
        while let Some(x) = q.pop_front() {
            v = v.rotate_left(7) ^ x;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 25, digest)
}

fn open_streams(reps: usize) -> (u128, usize, u64) {
    let src = words(128);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut ready = std::collections::VecDeque::with_capacity(128);
        let mut counts = vec![0u64; 32];
        for &x in xs {
            let stream = (x & 31) as usize;
            if counts[stream] == 0 {
                ready.push_back(stream | ((0) as usize * 32));
            }
            counts[stream] += 1;
        }
        let mut v = 0u64;
        while let Some(item) = ready.pop_front() {
            let stream = item & 31;
            let batch = counts[stream].min(1);
            counts[stream] -= batch;
            v = v.rotate_left(9) ^ ((item as u64) * 16 + batch);
            if counts[stream] != 0 {
                ready.push_back(item);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 128, digest)
}

fn drain_streams(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let mut ready = std::collections::VecDeque::with_capacity(128);
        let mut counts = vec![0u64; 32];
        let start = Instant::now();
        for &x in xs {
            let stream = (x & 31) as usize;
            if counts[stream] == 0 {
                ready.push_back(stream | ((0) as usize * 32));
            }
            counts[stream] += 1;
        }
        let mut v = 0u64;
        while let Some(item) = ready.pop_front() {
            let stream = item & 31;
            let batch = counts[stream].min(1);
            counts[stream] -= batch;
            v = v.rotate_left(9) ^ ((item as u64) * 16 + batch);
            if counts[stream] != 0 {
                ready.push_back(item);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn open_priority_1(reps: usize) -> (u128, usize, u64) {
    let src = words(128);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut ready = std::collections::VecDeque::with_capacity(128);
        let mut counts = vec![0u64; 32];
        for &x in xs {
            let stream = (x & 31) as usize;
            if counts[stream] == 0 {
                ready.push_back(stream | (((x >> 5) & 7) as usize * 32));
            }
            counts[stream] += 1;
        }
        let mut v = 0u64;
        for rank in 0..8 {
            while !ready.is_empty() {
                let mut found = false;
                for _ in 0..ready.len() {
                    let item = ready.pop_front().unwrap();
                    if item >> 5 == rank {
                        ready.push_front(item);
                        found = true;
                        break;
                    }
                    ready.push_back(item);
                }
                if !found {
                    break;
                }
                let item = ready.pop_front().unwrap();
                let stream = item & 31;
                let batch = counts[stream].min(1);
                counts[stream] -= batch;
                v = v.rotate_left(9) ^ ((item as u64) * 16 + batch);
                if counts[stream] != 0 {
                    ready.push_back(item);
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 128, digest)
}

fn drain_priority_1(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let mut ready = std::collections::VecDeque::with_capacity(128);
        let mut counts = vec![0u64; 32];
        let start = Instant::now();
        for &x in xs {
            let stream = (x & 31) as usize;
            if counts[stream] == 0 {
                ready.push_back(stream | (((x >> 5) & 7) as usize * 32));
            }
            counts[stream] += 1;
        }
        let mut v = 0u64;
        for rank in 0..8 {
            while !ready.is_empty() {
                let mut found = false;
                for _ in 0..ready.len() {
                    let item = ready.pop_front().unwrap();
                    if item >> 5 == rank {
                        ready.push_front(item);
                        found = true;
                        break;
                    }
                    ready.push_back(item);
                }
                if !found {
                    break;
                }
                let item = ready.pop_front().unwrap();
                let stream = item & 31;
                let batch = counts[stream].min(1);
                counts[stream] -= batch;
                v = v.rotate_left(9) ^ ((item as u64) * 16 + batch);
                if counts[stream] != 0 {
                    ready.push_back(item);
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn open_priority_8(reps: usize) -> (u128, usize, u64) {
    let src = words(128);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut ready = std::collections::VecDeque::with_capacity(128);
        let mut counts = vec![0u64; 32];
        for &x in xs {
            let stream = (x & 31) as usize;
            if counts[stream] == 0 {
                ready.push_back(stream | (((x >> 5) & 7) as usize * 32));
            }
            counts[stream] += 1;
        }
        let mut v = 0u64;
        for rank in 0..8 {
            while !ready.is_empty() {
                let mut found = false;
                for _ in 0..ready.len() {
                    let item = ready.pop_front().unwrap();
                    if item >> 5 == rank {
                        ready.push_front(item);
                        found = true;
                        break;
                    }
                    ready.push_back(item);
                }
                if !found {
                    break;
                }
                let item = ready.pop_front().unwrap();
                let stream = item & 31;
                let batch = counts[stream].min(8);
                counts[stream] -= batch;
                v = v.rotate_left(9) ^ ((item as u64) * 16 + batch);
                if counts[stream] != 0 {
                    ready.push_back(item);
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 128, digest)
}

fn drain_priority_8(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let mut ready = std::collections::VecDeque::with_capacity(128);
        let mut counts = vec![0u64; 32];
        let start = Instant::now();
        for &x in xs {
            let stream = (x & 31) as usize;
            if counts[stream] == 0 {
                ready.push_back(stream | (((x >> 5) & 7) as usize * 32));
            }
            counts[stream] += 1;
        }
        let mut v = 0u64;
        for rank in 0..8 {
            while !ready.is_empty() {
                let mut found = false;
                for _ in 0..ready.len() {
                    let item = ready.pop_front().unwrap();
                    if item >> 5 == rank {
                        ready.push_front(item);
                        found = true;
                        break;
                    }
                    ready.push_back(item);
                }
                if !found {
                    break;
                }
                let item = ready.pop_front().unwrap();
                let stream = item & 31;
                let batch = counts[stream].min(8);
                counts[stream] -= batch;
                v = v.rotate_left(9) ^ ((item as u64) * 16 + batch);
                if counts[stream] != 0 {
                    ready.push_back(item);
                }
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn index_lzw(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(2048).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let pixels = xs;
        let mut codes = std::collections::HashMap::new();
        let mut next = 258u64;
        let mut width = 9;
        let mut bits = 9;
        let mut pending = 256u64;
        let mut out = Vec::new();
        let mut prefix = pixels[0] as u64;
        for &x in &pixels[1..] {
            let byte = x as u64;
            let key = prefix << 8 | byte;
            if let Some(&code) = codes.get(&key) {
                prefix = code;
            } else {
                pending |= prefix << bits;
                bits += width;
                while bits >= 8 {
                    out.push(pending as u8);
                    pending >>= 8;
                    bits -= 8;
                }
                if next == 1 << width {
                    width += 1;
                }
                codes.insert(key, next);
                next += 1;
                prefix = byte;
            }
        }
        pending |= prefix << bits | 257u64 << (bits + width);
        bits += width * 2;
        for _ in 0..(bits + 7) / 8 {
            out.push(pending as u8);
            pending >>= 8;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 2048, digest)
}

fn palette_lzw(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(2048).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let pixels: Vec<u8> = xs
            .iter()
            .map(|&x| (((x >> 16) & 224) | ((x >> 11) & 28) | ((x >> 6) & 3)) as u8)
            .collect();
        let mut codes = std::collections::HashMap::new();
        let mut next = 258u64;
        let mut width = 9;
        let mut bits = 9;
        let mut pending = 256u64;
        let mut out = Vec::new();
        let mut prefix = pixels[0] as u64;
        for &x in &pixels[1..] {
            let byte = x as u64;
            let key = prefix << 8 | byte;
            if let Some(&code) = codes.get(&key) {
                prefix = code;
            } else {
                pending |= prefix << bits;
                bits += width;
                while bits >= 8 {
                    out.push(pending as u8);
                    pending >>= 8;
                    bits -= 8;
                }
                if next == 1 << width {
                    width += 1;
                }
                codes.insert(key, next);
                next += 1;
                prefix = byte;
            }
        }
        pending |= prefix << bits | 257u64 << (bits + width);
        bits += width * 2;
        for _ in 0..(bits + 7) / 8 {
            out.push(pending as u8);
            pending >>= 8;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 2048, digest)
}

fn cosine_forward(reps: usize) -> (u128, usize, u64) {
    let src: Vec<f64> = words(64).iter().map(|x| (x & 255) as f64 - 128.0).collect();
    let basis = [
        0.3535533905932738,
        0.4903926402016152,
        0.46193976625564337,
        0.4157348061512726,
        0.3535533905932738,
        0.27778511650980114,
        0.19134171618254492,
        0.09754516100806417,
        0.3535533905932738,
        0.4157348061512726,
        0.19134171618254492,
        -0.0975451610080641,
        -0.35355339059327373,
        -0.4903926402016152,
        -0.4619397662556434,
        -0.2777851165098011,
        0.3535533905932738,
        0.27778511650980114,
        -0.19134171618254486,
        -0.4903926402016152,
        -0.35355339059327384,
        0.09754516100806415,
        0.46193976625564326,
        0.41573480615127273,
        0.3535533905932738,
        0.09754516100806417,
        -0.46193976625564337,
        -0.2777851165098011,
        0.3535533905932737,
        0.41573480615127273,
        -0.19134171618254495,
        -0.4903926402016153,
        0.3535533905932738,
        -0.0975451610080641,
        -0.4619397662556434,
        0.2777851165098009,
        0.35355339059327384,
        -0.41573480615127256,
        -0.19134171618254528,
        0.4903926402016152,
        0.3535533905932738,
        -0.277785116509801,
        -0.19134171618254517,
        0.4903926402016153,
        -0.35355339059327334,
        -0.09754516100806489,
        0.4619397662556437,
        -0.415734806151272,
        0.3535533905932738,
        -0.4157348061512727,
        0.191341716182545,
        0.09754516100806396,
        -0.35355339059327356,
        0.49039264020161516,
        -0.46193976625564354,
        0.2777851165098022,
        0.3535533905932738,
        -0.4903926402016152,
        0.46193976625564326,
        -0.4157348061512721,
        0.3535533905932733,
        -0.27778511650980076,
        0.19134171618254314,
        -0.09754516100806254,
    ];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let mut tmp = vec![0.0; 64];
        let mut out = vec![0.0; 64];
        let start = Instant::now();
        for i in 0..8 {
            for j in 0..8 {
                let mut sum = 0.0;
                for k in 0..8 {
                    sum += xs[i * 8 + k] * basis[k * 8 + j];
                }
                tmp[j * 8 + i] = sum;
            }
        }
        for i in 0..8 {
            for j in 0..8 {
                let mut sum = 0.0;
                for k in 0..8 {
                    sum += tmp[i * 8 + k] * basis[k * 8 + j];
                }
                out[j * 8 + i] = sum;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            out.iter()
                .fold(0u64, |acc, &x| acc.rotate_left(7) ^ rounded(x)),
        ));
    }
    (elapsed, reps * 64, digest)
}

fn cosine_inverse(reps: usize) -> (u128, usize, u64) {
    let src: Vec<f64> = words(64).iter().map(|x| (x & 255) as f64 - 128.0).collect();
    let basis = [
        0.3535533905932738,
        0.3535533905932738,
        0.3535533905932738,
        0.3535533905932738,
        0.3535533905932738,
        0.3535533905932738,
        0.3535533905932738,
        0.3535533905932738,
        0.4903926402016152,
        0.4157348061512726,
        0.27778511650980114,
        0.09754516100806417,
        -0.0975451610080641,
        -0.277785116509801,
        -0.4157348061512727,
        -0.4903926402016152,
        0.46193976625564337,
        0.19134171618254492,
        -0.19134171618254486,
        -0.46193976625564337,
        -0.4619397662556434,
        -0.19134171618254517,
        0.191341716182545,
        0.46193976625564326,
        0.4157348061512726,
        -0.0975451610080641,
        -0.4903926402016152,
        -0.2777851165098011,
        0.2777851165098009,
        0.4903926402016153,
        0.09754516100806396,
        -0.4157348061512721,
        0.3535533905932738,
        -0.35355339059327373,
        -0.35355339059327384,
        0.3535533905932737,
        0.35355339059327384,
        -0.35355339059327334,
        -0.35355339059327356,
        0.3535533905932733,
        0.27778511650980114,
        -0.4903926402016152,
        0.09754516100806415,
        0.41573480615127273,
        -0.41573480615127256,
        -0.09754516100806489,
        0.49039264020161516,
        -0.27778511650980076,
        0.19134171618254492,
        -0.4619397662556434,
        0.46193976625564326,
        -0.19134171618254495,
        -0.19134171618254528,
        0.4619397662556437,
        -0.46193976625564354,
        0.19134171618254314,
        0.09754516100806417,
        -0.2777851165098011,
        0.41573480615127273,
        -0.4903926402016153,
        0.4903926402016152,
        -0.415734806151272,
        0.2777851165098022,
        -0.09754516100806254,
    ];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let mut tmp = vec![0.0; 64];
        let mut out = vec![0.0; 64];
        let start = Instant::now();
        for i in 0..8 {
            for j in 0..8 {
                let mut sum = 0.0;
                for k in 0..8 {
                    sum += xs[i * 8 + k] * basis[k * 8 + j];
                }
                tmp[j * 8 + i] = sum;
            }
        }
        for i in 0..8 {
            for j in 0..8 {
                let mut sum = 0.0;
                for k in 0..8 {
                    sum += tmp[i * 8 + k] * basis[k * 8 + j];
                }
                out[j * 8 + i] = sum;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(
            out.iter()
                .fold(0u64, |acc, &x| acc.rotate_left(7) ^ rounded(x)),
        ));
    }
    (elapsed, reps * 64, digest)
}

fn suffix_order(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1024).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let mut order: Vec<u64> = (0..1024).collect();
        let xs = black_box(&src);
        let start = Instant::now();
        order.sort_unstable_by(|&i, &j| xs[i as usize..].cmp(&xs[j as usize..]));
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&order)));
    }
    (elapsed, reps * 1024, digest)
}

fn mime_lookup(reps: usize) -> (u128, usize, u64) {
    let keys = [
        ".pdf", ".txt", ".html", ".jpeg", ".png", ".gif", ".wav", ".css",
    ];
    let values = [
        "application/pdf",
        "text/plain",
        "text/html",
        "image/jpeg",
        "image/png",
        "image/gif",
        "audio/wav",
        "text/css",
    ];
    let mut table = std::collections::HashMap::new();
    for i in 0..8 {
        table.insert(keys[i], values[i]);
    }
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for x in xs {
            if let Some(s) = table.get(keys[(x % 8) as usize]) {
                v += s.len() as u64;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn extension_lookup(reps: usize) -> (u128, usize, u64) {
    let keys = [
        "application/pdf",
        "text/plain",
        "text/html",
        "image/jpeg",
        "image/png",
        "image/gif",
        "audio/wav",
        "text/css",
    ];
    let values = [
        ".pdf", ".txt", ".html", ".jpeg", ".png", ".gif", ".wav", ".css",
    ];
    let mut table = std::collections::HashMap::new();
    for i in 0..8 {
        table.insert(keys[i], values[i]);
    }
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for x in xs {
            if let Some(s) = table.get(keys[(x % 8) as usize]) {
                v += s.len() as u64;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn simple_fold_ascii(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let a = x & 127;
            let y = if (65..=90).contains(&a) || (97..=122).contains(&a) {
                a ^ 32
            } else {
                a
            };
            v += match a {
                107 => 8490,
                115 => 383,
                _ => y,
            };
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn mantissa_add(reps: usize) -> (u128, usize, u64) {
    let src = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut carry = false;
        let mut out = Vec::new();
        for i in 0..1024 {
            let aligned = xs[i + 1024] >> 1 | if i < 1023 { xs[i + 1025] << 63 } else { 0 };
            let (a, c) = xs[i].overflowing_add(aligned);
            let (b, d) = a.overflowing_add(carry as u64);
            out.push(b);
            carry = c || d;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out) ^ carry as u64));
    }
    (elapsed, reps * 1024, digest)
}

fn mantissa_sub(reps: usize) -> (u128, usize, u64) {
    let src = words(2048);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut carry = false;
        let mut out = Vec::new();
        for i in 0..1024 {
            let aligned = xs[i + 1024] >> 1 | if i < 1023 { xs[i + 1025] << 63 } else { 0 };
            let (a, c) = xs[i].overflowing_sub(aligned);
            let (b, d) = a.overflowing_sub(carry as u64);
            out.push(b);
            carry = c || d;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out) ^ carry as u64));
    }
    (elapsed, reps * 1024, digest)
}

fn decimal_limbs(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(288)
        .into_iter()
        .map(|x| (48 + x % 10) as u8)
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut digits = vec![0u64; 32];
        for &b in xs {
            let mut carry = (b - 48) as u64;
            for d in &mut digits {
                let w = *d * 10 + carry;
                *d = w & 4294967295;
                carry = w >> 32;
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&digits)));
    }
    (elapsed, reps * 288, digest)
}

fn fraction_digits(reps: usize) -> (u128, usize, u64) {
    let src = words(4);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut digits: Vec<u64> = xs.iter().map(|x| x & 4294967295).collect();
        let mut out = Vec::new();
        for _ in 0..72 {
            let mut carry = 0u64;
            for d in &mut digits {
                let w = *d * 10 + carry;
                *d = w & 4294967295;
                carry = w >> 32;
            }
            out.push((48 + carry) as u8);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 288, digest)
}

fn parse_hex_float(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(1024)
        .iter()
        .map(|x| format!("0x1.{:04x}p-2", x & 65535))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let bytes = s.as_bytes();
            let mut number = 1u64;
            let mut scale = 1.0;
            let mut i = 4;
            while bytes[i] != 112 {
                let b = bytes[i];
                number = number * 16 + (if b <= 57 { b - 48 } else { b - 87 }) as u64;
                scale *= 0.0625;
                i += 1;
            }
            for _ in 0..bytes[i + 2] - 48 {
                scale *= 0.5;
            }
            v += rounded(number as f64 * scale);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn decimal_exponent_10(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(128)
        .iter()
        .map(|x| format!("1e-{}", x % 10))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut exp = 0;
            for &b in &s.as_bytes()[3..] {
                exp = exp * 10 + (b - 48) as usize;
            }
            let mut digits = vec![0u64; 12];
            digits[11] = 2147483648;
            for _ in 0..exp {
                let mut carry = 0;
                for d in digits.iter_mut().rev() {
                    let w = *d + (carry << 32);
                    *d = w / 10;
                    carry = w % 10;
                }
            }
            v = v.rotate_left(7) ^ fingerprint(&digits);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 128, digest)
}

fn decimal_exponent_100(reps: usize) -> (u128, usize, u64) {
    let src: Vec<String> = words(128)
        .iter()
        .map(|x| format!("1e-{}", x % 100))
        .collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for s in xs {
            let mut exp = 0;
            for &b in &s.as_bytes()[3..] {
                exp = exp * 10 + (b - 48) as usize;
            }
            let mut digits = vec![0u64; 12];
            digits[11] = 2147483648;
            for _ in 0..exp {
                let mut carry = 0;
                for d in digits.iter_mut().rev() {
                    let w = *d + (carry << 32);
                    *d = w / 10;
                    carry = w % 10;
                }
            }
            v = v.rotate_left(7) ^ fingerprint(&digits);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 128, digest)
}

fn local_paths(reps: usize) -> (u128, usize, u64) {
    let names = [
        "a/b",
        "one/../two",
        "/root",
        "",
        "../up",
        "./f",
        "a/b/../../x",
        "a/../..",
    ];
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for x in xs {
            let b = names[(x % 8) as usize].as_bytes();
            let n = b.len();
            if n == 0 || b[0] == 47 {
                continue;
            }
            let mut depth = 0;
            let mut at = 0;
            let mut valid = true;
            for i in 0..=n {
                if i < n && b[i] != 47 {
                    continue;
                }
                if i == at + 2 && b[at] == 46 && b[at + 1] == 46 {
                    if depth == 0 {
                        valid = false;
                        break;
                    }
                    depth -= 1;
                } else if i > at && (i != at + 1 || b[at] != 46) {
                    depth += 1;
                }
                at = i + 1;
            }
            v += valid as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn mapped_octets(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let mut out = Vec::new();
            out.extend_from_slice(&0u64.to_be_bytes());
            out.extend_from_slice(&(0xffff00000000 | (x & 4294967295)).to_be_bytes());
            v = v.wrapping_add(fingerprint(&out));
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn quarter_round(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    state[a] = state[a].wrapping_add(state[b]);
    state[d] = (state[d] ^ state[a]).rotate_left(16);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_left(12);
    state[a] = state[a].wrapping_add(state[b]);
    state[d] = (state[d] ^ state[a]).rotate_left(8);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_left(7);
}

fn draw_block(key: &[u32], count: u32) -> [u32; 16] {
    let initial = [
        0x61707865, 0x3320646e, 0x79622d32, 0x6b206574, key[0], key[1], key[2], key[3], key[4],
        key[5], key[6], key[7], count, 0, 0, 0,
    ];
    let mut state = initial;
    for _ in 0..4 {
        quarter_round(&mut state, 0, 4, 8, 12);
        quarter_round(&mut state, 1, 5, 9, 13);
        quarter_round(&mut state, 2, 6, 10, 14);
        quarter_round(&mut state, 3, 7, 11, 15);
        quarter_round(&mut state, 0, 5, 10, 15);
        quarter_round(&mut state, 1, 6, 11, 12);
        quarter_round(&mut state, 2, 7, 8, 13);
        quarter_round(&mut state, 3, 4, 9, 14);
    }
    for i in 0..16 {
        state[i] = state[i].wrapping_add(initial[i]);
    }
    state
}

fn draw_blocks(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(8).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for i in 0..4 {
            for x in draw_block(xs, i) {
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 256, digest)
}

fn draw_stream(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(8).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for i in 0..32 {
            let state = draw_block(xs, i);
            for j in 0..8 {
                v = v.wrapping_add((state[2 * j + 1] as u64) << 32 | state[2 * j] as u64);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 2048, digest)
}

fn draw_octets(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(8).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for i in 0..32 {
            for x in draw_block(xs, i) {
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 2048, digest)
}

fn draw_state(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(8).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        for i in 0u64..1 {
            for word in xs {
                out.extend_from_slice(&word.to_le_bytes());
            }
            out.extend_from_slice(&i.to_le_bytes());
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 40, digest)
}

fn draw_state_consume(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u32> = words(8).into_iter().map(|x| (x) as u32).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        let state = draw_block(xs, 0);
        for i in 0u64..64 {
            for word in xs {
                out.extend_from_slice(&word.to_le_bytes());
            }
            out.extend_from_slice(&i.to_le_bytes());
            out.push((state[i as usize / 4] >> (i % 4 * 8)) as u8);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 2560, digest)
}

fn power_mod_small(x: u64, e: u64, m: u64) -> u64 {
    let mut power = e;
    let mut base = x % m;
    let mut acc = 1;
    while power != 0 {
        if power & 1 == 1 {
            acc = acc * base % m;
        }
        base = base * base % m;
        power >>= 1;
    }
    acc
}

fn mod_inverse(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let mut a = 1000000007u64;
            let mut b = 1 + x % (a - 1);
            let (mut y, mut z) = (0u64, 1u64);
            while b != 0 {
                let q = a / b;
                let r = a % b;
                let t = (y + 1000000007 - q * z % 1000000007) % 1000000007;
                a = b;
                b = r;
                y = z;
                z = t;
            }
            v += y;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn residue_3mod4(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let p = 1000000007u64;
            let a = 1 + x % (p - 1);
            let square = a * a % p;
            let root = power_mod_small(square, (p + 1) / 4, p);
            v += root;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn residue_tonelli(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let p = 1000000009u64;
            let a = 1 + x % (p - 1);
            let square = a * a % p;
            let odd = (p - 1) / 8;
            let mut m = 3;
            let mut c = power_mod_small(11, odd, p);
            let mut t = power_mod_small(square, odd, p);
            let mut root = power_mod_small(square, (odd + 1) / 2, p);
            while t != 1 {
                let mut i = 0;
                let mut tt = t;
                while tt != 1 {
                    tt = tt * tt % p;
                    i += 1;
                }
                let b = power_mod_small(c, 1u64 << (m - i - 1), p);
                root = root * b % p;
                c = b * b % p;
                t = t * c % p;
                m = i;
            }
            v += root;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn residue_5mod8(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let p = 1000000021u64;
            let a = 1 + x % (p - 1);
            let square = a * a % p;
            let mut root = power_mod_small(square, (p + 3) / 8, p);
            if root * root % p != square {
                root = root * power_mod_small(2, (p - 1) / 4, p) % p;
            }
            v += root;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn probable_prime(reps: usize) -> (u128, usize, u64) {
    let src = words(1024);
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut v = 0u64;
        for &x in xs {
            let p = 3 + 2 * (x % 1000000000);
            let mut d = p - 1;
            let mut s = 0;
            while d & 1 == 0 {
                d >>= 1;
                s += 1;
            }
            let mut t = power_mod_small(2, d, p);
            let mut passed = t == 1 || t == p - 1;
            for _ in 1..s {
                t = t * t % p;
                if t == p - 1 {
                    passed = true;
                }
            }
            v += passed as u64;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn hilbert_product(reps: usize) -> (u128, usize, u64) {
    let inverse: Vec<i64> = vec![
        64,
        -2016,
        20160,
        -92400,
        221760,
        -288288,
        192192,
        -51480,
        -2016,
        84672,
        -952560,
        4656960,
        -11642400,
        15567552,
        -10594584,
        2882880,
        20160,
        -952560,
        11430720,
        -58212000,
        149688000,
        -204324120,
        141261120,
        -38918880,
        -92400,
        4656960,
        -58212000,
        304920000,
        -800415000,
        1109908800,
        -776936160,
        216216000,
        221760,
        -11642400,
        149688000,
        -800415000,
        2134440000,
        -2996753760,
        2118916800,
        -594594000,
        -288288,
        15567552,
        -204324120,
        1109908800,
        -2996753760,
        4249941696,
        -3030051024,
        856215360,
        192192,
        -10594584,
        141261120,
        -776936160,
        2118916800,
        -3030051024,
        2175421248,
        -618377760,
        -51480,
        2882880,
        -38918880,
        216216000,
        -594594000,
        856215360,
        -618377760,
        176679360,
    ];
    let matrix: Vec<i64> = (0..64).map(|k| 360360 / (1 + k / 8 + k % 8)).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let matrix = black_box(&matrix);
        let inverse = black_box(&inverse);
        let start = Instant::now();
        let mut out = Vec::new();
        for i in 0..8 {
            for j in 0..8 {
                let mut sum = 0i64;
                for k in 0..8 {
                    sum += matrix[i * 8 + k] * inverse[k * 8 + j];
                }
                out.push(sum as u64);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 512, digest)
}

fn sha256_digest(input: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let constants: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0xfc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x6ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut data = input.to_vec();
    data.push(128);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&((input.len() as u64) * 8).to_be_bytes());
    for block in data.chunks_exact(64) {
        let mut words = [0u32; 64];
        for (i, p) in block.chunks_exact(4).enumerate() {
            words[i] = u32::from_be_bytes(p.try_into().unwrap());
        }
        for i in 16..64 {
            let x = words[i - 15];
            let y = words[i - 2];
            let u = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
            let v = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
            words[i] = words[i - 16]
                .wrapping_add(u)
                .wrapping_add(words[i - 7])
                .wrapping_add(v);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let t = h
                .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
                .wrapping_add((e & f) ^ (!e & g))
                .wrapping_add(constants[i])
                .wrapping_add(words[i]);
            let u = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22))
                .wrapping_add((a & b) ^ (b & c) ^ (c & a));
            [a, b, c, d, e, f, g, h] = [t.wrapping_add(u), a, b, c, d.wrapping_add(t), e, f, g];
        }
        for (s, x) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(x);
        }
    }
    let mut out = [0u8; 32];
    for (p, s) in out.chunks_exact_mut(4).zip(state) {
        p.copy_from_slice(&s.to_be_bytes());
    }
    out
}

fn sha512_digest(input: &[u8]) -> [u8; 64] {
    let mut state: [u64; 8] = [
        0x6a09e667f3bcc908,
        0xbb67ae8584caa73b,
        0x3c6ef372fe94f82b,
        0xa54ff53a5f1d36f1,
        0x510e527fade682d1,
        0x9b05688c2b3e6c1f,
        0x1f83d9abfb41bd6b,
        0x5be0cd19137e2179,
    ];
    let constants: [u64; 80] = [
        0x428a2f98d728ae22,
        0x7137449123ef65cd,
        0xb5c0fbcfec4d3b2f,
        0xe9b5dba58189dbbc,
        0x3956c25bf348b538,
        0x59f111f1b605d019,
        0x923f82a4af194f9b,
        0xab1c5ed5da6d8118,
        0xd807aa98a3030242,
        0x12835b0145706fbe,
        0x243185be4ee4b28c,
        0x550c7dc3d5ffb4e2,
        0x72be5d74f27b896f,
        0x80deb1fe3b1696b1,
        0x9bdc06a725c71235,
        0xc19bf174cf692694,
        0xe49b69c19ef14ad2,
        0xefbe4786384f25e3,
        0xfc19dc68b8cd5b5,
        0x240ca1cc77ac9c65,
        0x2de92c6f592b0275,
        0x4a7484aa6ea6e483,
        0x5cb0a9dcbd41fbd4,
        0x76f988da831153b5,
        0x983e5152ee66dfab,
        0xa831c66d2db43210,
        0xb00327c898fb213f,
        0xbf597fc7beef0ee4,
        0xc6e00bf33da88fc2,
        0xd5a79147930aa725,
        0x6ca6351e003826f,
        0x142929670a0e6e70,
        0x27b70a8546d22ffc,
        0x2e1b21385c26c926,
        0x4d2c6dfc5ac42aed,
        0x53380d139d95b3df,
        0x650a73548baf63de,
        0x766a0abb3c77b2a8,
        0x81c2c92e47edaee6,
        0x92722c851482353b,
        0xa2bfe8a14cf10364,
        0xa81a664bbc423001,
        0xc24b8b70d0f89791,
        0xc76c51a30654be30,
        0xd192e819d6ef5218,
        0xd69906245565a910,
        0xf40e35855771202a,
        0x106aa07032bbd1b8,
        0x19a4c116b8d2d0c8,
        0x1e376c085141ab53,
        0x2748774cdf8eeb99,
        0x34b0bcb5e19b48a8,
        0x391c0cb3c5c95a63,
        0x4ed8aa4ae3418acb,
        0x5b9cca4f7763e373,
        0x682e6ff3d6b2b8a3,
        0x748f82ee5defb2fc,
        0x78a5636f43172f60,
        0x84c87814a1f0ab72,
        0x8cc702081a6439ec,
        0x90befffa23631e28,
        0xa4506cebde82bde9,
        0xbef9a3f7b2c67915,
        0xc67178f2e372532b,
        0xca273eceea26619c,
        0xd186b8c721c0c207,
        0xeada7dd6cde0eb1e,
        0xf57d4f7fee6ed178,
        0x6f067aa72176fba,
        0xa637dc5a2c898a6,
        0x113f9804bef90dae,
        0x1b710b35131c471b,
        0x28db77f523047d84,
        0x32caab7b40c72493,
        0x3c9ebe0a15c9bebc,
        0x431d67c49c100d4c,
        0x4cc5d4becb3e42b6,
        0x597f299cfc657e2a,
        0x5fcb6fab3ad6faec,
        0x6c44198c4a475817,
    ];
    let mut data = input.to_vec();
    data.push(128);
    while data.len() % 128 != 112 {
        data.push(0);
    }
    data.extend_from_slice(&((input.len() as u128) * 8).to_be_bytes());
    for block in data.chunks_exact(128) {
        let mut words = [0u64; 80];
        for (i, p) in block.chunks_exact(8).enumerate() {
            words[i] = u64::from_be_bytes(p.try_into().unwrap());
        }
        for i in 16..80 {
            let x = words[i - 15];
            let y = words[i - 2];
            let u = x.rotate_right(1) ^ x.rotate_right(8) ^ (x >> 7);
            let v = y.rotate_right(19) ^ y.rotate_right(61) ^ (y >> 6);
            words[i] = words[i - 16]
                .wrapping_add(u)
                .wrapping_add(words[i - 7])
                .wrapping_add(v);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..80 {
            let t = h
                .wrapping_add(e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41))
                .wrapping_add((e & f) ^ (!e & g))
                .wrapping_add(constants[i])
                .wrapping_add(words[i]);
            let u = (a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39))
                .wrapping_add((a & b) ^ (b & c) ^ (c & a));
            [a, b, c, d, e, f, g, h] = [t.wrapping_add(u), a, b, c, d.wrapping_add(t), e, f, g];
        }
        for (s, x) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(x);
        }
    }
    let mut out = [0u8; 64];
    for (p, s) in out.chunks_exact_mut(8).zip(state) {
        p.copy_from_slice(&s.to_be_bytes());
    }
    out
}

fn md5_digest(input: &[u8]) -> Vec<u8> {
    let mut data = input.to_vec();
    data.push(128);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&(input.len() as u64 * 8).to_le_bytes());
    md5_blocks(&data)
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect()
}

fn mac_md5(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut inner = Vec::new();
    let mut outer = Vec::new();
    for i in 0..64 {
        let v = key.get(i).copied().unwrap_or(0);
        inner.push(v ^ 54);
        outer.push(v ^ 92);
    }
    inner.extend_from_slice(data);
    outer.extend_from_slice(&md5_digest(&inner));
    md5_digest(&outer).to_vec()
}

fn derive_md5(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(25).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let key = mac_md5(&xs[..8], &xs[8..16]);
        let mut info = xs[16..24].to_vec();
        info.push(1);
        let out = mac_md5(&key, &info);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 16, digest)
}

fn mac_sha1(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut inner = Vec::new();
    let mut outer = Vec::new();
    for i in 0..64 {
        let v = key.get(i).copied().unwrap_or(0);
        inner.push(v ^ 54);
        outer.push(v ^ 92);
    }
    inner.extend_from_slice(data);
    outer.extend_from_slice(&sha1_digest(&inner));
    sha1_digest(&outer).to_vec()
}

fn derive_sha1(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(25).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let key = mac_sha1(&xs[..8], &xs[8..16]);
        let mut info = xs[16..24].to_vec();
        info.push(1);
        let out = mac_sha1(&key, &info);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 20, digest)
}

fn derive_iterated_sha1(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(28).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let key = &xs[..20];
        let mut salt = xs[20..].to_vec();
        salt.extend_from_slice(&1u32.to_be_bytes());
        let mut u = mac_sha1(key, &salt);
        let mut out = u.clone();
        for _ in 1..4096 {
            u = mac_sha1(key, &u);
            for i in 0..20 {
                out[i] ^= u[i];
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn mac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut inner = Vec::new();
    let mut outer = Vec::new();
    for i in 0..64 {
        let v = key.get(i).copied().unwrap_or(0);
        inner.push(v ^ 54);
        outer.push(v ^ 92);
    }
    inner.extend_from_slice(data);
    outer.extend_from_slice(&sha256_digest(&inner));
    sha256_digest(&outer).to_vec()
}

fn derive_sha256(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(25).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let key = mac_sha256(&xs[..8], &xs[8..16]);
        let mut info = xs[16..24].to_vec();
        info.push(1);
        let out = mac_sha256(&key, &info);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 32, digest)
}

fn derive_iterated_sha256(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(40).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let key = &xs[..32];
        let mut salt = xs[32..].to_vec();
        salt.extend_from_slice(&1u32.to_be_bytes());
        let mut u = mac_sha256(key, &salt);
        let mut out = u.clone();
        for _ in 1..4096 {
            u = mac_sha256(key, &u);
            for i in 0..32 {
                out[i] ^= u[i];
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 4096, digest)
}

fn mac_sha512(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut inner = Vec::new();
    let mut outer = Vec::new();
    for i in 0..128 {
        let v = key.get(i).copied().unwrap_or(0);
        inner.push(v ^ 54);
        outer.push(v ^ 92);
    }
    inner.extend_from_slice(data);
    outer.extend_from_slice(&sha512_digest(&inner));
    sha512_digest(&outer).to_vec()
}

fn derive_sha512(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(25).into_iter().map(|x| (x) as u8).collect();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let key = mac_sha512(&xs[..8], &xs[8..16]);
        let mut info = xs[16..24].to_vec();
        info.push(1);
        let out = mac_sha512(&key, &info);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 64, digest)
}

fn xtime(x: u8) -> u8 {
    x << 1 ^ if x >= 128 { 27 } else { 0 }
}
fn expand_key(key: &[u8], table: &[u8]) -> Vec<u8> {
    let mut keys = key.to_vec();
    let mut rc = 1;
    for i in 4..44 {
        let start = 4 * (i - 1);
        for j in 0..4 {
            let mut x = keys[start + j];
            if i % 4 == 0 {
                x = table[keys[start + (j + 1) % 4] as usize];
                if j == 0 {
                    x ^= rc;
                }
            }
            keys.push(x ^ keys[4 * (i - 4) + j]);
        }
        if i % 4 == 0 {
            rc = xtime(rc);
        }
    }
    keys
}

fn forward_rounds(state: &mut [u8; 16], keys: &[u8], table: &[u8]) {
    for i in 0..16 {
        state[i] ^= keys[0 + i];
    }
    for step in 1..11 {
        let round = step;
        let old = *state;
        for i in 0..16 {
            let j = (i + 1 * 4 * (i % 4)) % 16;
            state[i] = table[old[j] as usize];
        }
        if step != 10 {
            for column in 0..4 {
                let at = column * 4;
                let x0 = state[at + 0];
                let x1 = state[at + 1];
                let x2 = state[at + 2];
                let x3 = state[at + 3];
                let y0 = x0;
                let y1 = x1;
                let y2 = x2;
                let y3 = x3;
                state[at + 0] = y1 ^ y2 ^ y3 ^ xtime(y0 ^ y1);
                state[at + 1] = y2 ^ y3 ^ y0 ^ xtime(y1 ^ y2);
                state[at + 2] = y3 ^ y0 ^ y1 ^ xtime(y2 ^ y3);
                state[at + 3] = y0 ^ y1 ^ y2 ^ xtime(y3 ^ y0);
            }
        }
        for i in 0..16 {
            state[i] ^= keys[16 * round + i];
        }
    }
}

fn inverse_rounds(state: &mut [u8; 16], keys: &[u8], table: &[u8]) {
    for i in 0..16 {
        state[i] ^= keys[160 + i];
    }
    for step in 1..11 {
        let round = 10 - step;
        let old = *state;
        for i in 0..16 {
            let j = (i + 3 * 4 * (i % 4)) % 16;
            state[i] = table[old[j] as usize];
        }
        for i in 0..16 {
            state[i] ^= keys[16 * round + i];
        }
        if step != 10 {
            for column in 0..4 {
                let at = column * 4;
                let x0 = state[at + 0];
                let x1 = state[at + 1];
                let x2 = state[at + 2];
                let x3 = state[at + 3];
                let u = xtime(xtime(x0 ^ x2));
                let v = xtime(xtime(x1 ^ x3));
                let y0 = x0 ^ u;
                let y1 = x1 ^ v;
                let y2 = x2 ^ u;
                let y3 = x3 ^ v;
                state[at + 0] = y1 ^ y2 ^ y3 ^ xtime(y0 ^ y1);
                state[at + 1] = y2 ^ y3 ^ y0 ^ xtime(y1 ^ y2);
                state[at + 2] = y3 ^ y0 ^ y1 ^ xtime(y2 ^ y3);
                state[at + 3] = y0 ^ y1 ^ y2 ^ xtime(y3 ^ y0);
            }
        }
    }
}

fn substitution() -> Vec<u8> {
    vec![
        99, 124, 119, 123, 242, 107, 111, 197, 48, 1, 103, 43, 254, 215, 171, 118, 202, 130, 201,
        125, 250, 89, 71, 240, 173, 212, 162, 175, 156, 164, 114, 192, 183, 253, 147, 38, 54, 63,
        247, 204, 52, 165, 229, 241, 113, 216, 49, 21, 4, 199, 35, 195, 24, 150, 5, 154, 7, 18,
        128, 226, 235, 39, 178, 117, 9, 131, 44, 26, 27, 110, 90, 160, 82, 59, 214, 179, 41, 227,
        47, 132, 83, 209, 0, 237, 32, 252, 177, 91, 106, 203, 190, 57, 74, 76, 88, 207, 208, 239,
        170, 251, 67, 77, 51, 133, 69, 249, 2, 127, 80, 60, 159, 168, 81, 163, 64, 143, 146, 157,
        56, 245, 188, 182, 218, 33, 16, 255, 243, 210, 205, 12, 19, 236, 95, 151, 68, 23, 196, 167,
        126, 61, 100, 93, 25, 115, 96, 129, 79, 220, 34, 42, 144, 136, 70, 238, 184, 20, 222, 94,
        11, 219, 224, 50, 58, 10, 73, 6, 36, 92, 194, 211, 172, 98, 145, 149, 228, 121, 231, 200,
        55, 109, 141, 213, 78, 169, 108, 86, 244, 234, 101, 122, 174, 8, 186, 120, 37, 46, 28, 166,
        180, 198, 232, 221, 116, 31, 75, 189, 139, 138, 112, 62, 181, 102, 72, 3, 246, 14, 97, 53,
        87, 185, 134, 193, 29, 158, 225, 248, 152, 17, 105, 217, 142, 148, 155, 30, 135, 233, 206,
        85, 40, 223, 140, 161, 137, 13, 191, 230, 66, 104, 65, 153, 45, 15, 176, 84, 187, 22,
    ]
}

fn inverse_substitution() -> Vec<u8> {
    vec![
        82, 9, 106, 213, 48, 54, 165, 56, 191, 64, 163, 158, 129, 243, 215, 251, 124, 227, 57, 130,
        155, 47, 255, 135, 52, 142, 67, 68, 196, 222, 233, 203, 84, 123, 148, 50, 166, 194, 35, 61,
        238, 76, 149, 11, 66, 250, 195, 78, 8, 46, 161, 102, 40, 217, 36, 178, 118, 91, 162, 73,
        109, 139, 209, 37, 114, 248, 246, 100, 134, 104, 152, 22, 212, 164, 92, 204, 93, 101, 182,
        146, 108, 112, 72, 80, 253, 237, 185, 218, 94, 21, 70, 87, 167, 141, 157, 132, 144, 216,
        171, 0, 140, 188, 211, 10, 247, 228, 88, 5, 184, 179, 69, 6, 208, 44, 30, 143, 202, 63, 15,
        2, 193, 175, 189, 3, 1, 19, 138, 107, 58, 145, 17, 65, 79, 103, 220, 234, 151, 242, 207,
        206, 240, 180, 230, 115, 150, 172, 116, 34, 231, 173, 53, 133, 226, 249, 55, 232, 28, 117,
        223, 110, 71, 241, 26, 113, 29, 41, 197, 137, 111, 183, 98, 14, 170, 24, 190, 27, 252, 86,
        62, 75, 198, 210, 121, 32, 154, 219, 192, 254, 120, 205, 90, 244, 31, 221, 168, 51, 136, 7,
        199, 49, 177, 18, 16, 89, 39, 128, 236, 95, 96, 81, 127, 169, 25, 181, 74, 13, 45, 229,
        122, 159, 147, 201, 156, 239, 160, 224, 59, 77, 174, 42, 245, 176, 200, 235, 187, 60, 131,
        83, 153, 97, 23, 43, 4, 126, 186, 119, 214, 38, 225, 105, 20, 99, 85, 33, 12, 125,
    ]
}

fn expand_block_key(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1040).into_iter().map(|x| (x) as u8).collect();
    let table = substitution();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let keys = expand_key(&xs[..16], &table);
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&keys)));
    }
    (elapsed, reps * 16, digest)
}

fn block_forward(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1040).into_iter().map(|x| (x) as u8).collect();
    let keys = expand_key(&src[..16], &substitution());
    let table = substitution();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::with_capacity(1024);
        for block in 0..64 {
            let mut state = [0u8; 16];
            for i in 0..16 {
                state[i] = xs[16 + block * 16 + i];
            }
            forward_rounds(&mut state, &keys, &table);
            for i in 0..16 {
                out.push(state[i]);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn block_inverse(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1040).into_iter().map(|x| (x) as u8).collect();
    let keys = expand_key(&src[..16], &substitution());
    let table = inverse_substitution();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::with_capacity(1024);
        for block in 0..64 {
            let mut state = [0u8; 16];
            for i in 0..16 {
                state[i] = xs[16 + block * 16 + i];
            }
            inverse_rounds(&mut state, &keys, &table);
            for i in 0..16 {
                out.push(state[i]);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn chain_forward(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1040).into_iter().map(|x| (x) as u8).collect();
    let keys = expand_key(&src[..16], &substitution());
    let table = substitution();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::with_capacity(1024);
        let mut chain = [0u8; 16];
        for block in 0..64 {
            let mut state = [0u8; 16];
            for i in 0..16 {
                state[i] = xs[16 + block * 16 + i] ^ chain[i];
            }
            forward_rounds(&mut state, &keys, &table);
            for i in 0..16 {
                out.push(state[i]);
                chain[i] = state[i];
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn chain_inverse(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1040).into_iter().map(|x| (x) as u8).collect();
    let keys = expand_key(&src[..16], &substitution());
    let table = inverse_substitution();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::with_capacity(1024);
        let mut chain = [0u8; 16];
        for block in 0..64 {
            let mut state = [0u8; 16];
            for i in 0..16 {
                state[i] = xs[16 + block * 16 + i];
            }
            inverse_rounds(&mut state, &keys, &table);
            for i in 0..16 {
                out.push(state[i] ^ chain[i]);
                chain[i] = xs[16 + block * 16 + i];
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn counter_stream(reps: usize) -> (u128, usize, u64) {
    let src: Vec<u8> = words(1040).into_iter().map(|x| (x) as u8).collect();
    let keys = expand_key(&src[..16], &substitution());
    let table = substitution();
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::with_capacity(1024);
        for block in 0..64 {
            let mut state = [0u8; 16];
            state[15] = block as u8;
            forward_rounds(&mut state, &keys, &table);
            for i in 0..16 {
                out.push(state[i] ^ xs[16 + block * 16 + i]);
            }
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 1024, digest)
}

fn auto_close_breaks(reps: usize) -> (u128, usize, u64) {
    let mut src = String::new();
    for x in words(1024) {
        src.push_str(if x & 1 == 0 { "<BR/>" } else { "<br>" });
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let data = xs.as_bytes();
        let mut i = 0;
        let mut v = 0u64;
        let mut pending = false;
        while i + 3 < data.len() {
            if pending {
                v = v.rotate_left(5) ^ 2;
            }
            if data[i] != 60 || data[i + 1] | 32 != 98 || data[i + 2] | 32 != 114 {
                break;
            }
            i += 3;
            v = v.rotate_left(5) ^ 1;
            pending = data[i] != 47;
            if !pending {
                v = v.rotate_left(5) ^ 2;
                i += 1;
            }
            if data[i] != 62 {
                break;
            }
            i += 1;
        }
        if pending {
            v = v.rotate_left(5) ^ 2;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest.rotate_left(11).wrapping_add(black_box(v));
    }
    (elapsed, reps * 1024, digest)
}

fn stored_runs(reps: usize) -> (u128, usize, u64) {
    let mut src = Vec::new();
    for x in words(8) {
        src.extend(std::iter::repeat_n(x as u8, 1024));
    }
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut out = Vec::new();
        let mut pos = 0;
        while pos < xs.len() {
            let b = xs[pos];
            let start_pos = pos;
            while pos < xs.len() && xs[pos] == b {
                pos += 1;
            }
            out.push(b);
            out.extend_from_slice(&((pos - start_pos) as u64).to_le_bytes());
        }
        let mut restored = Vec::with_capacity(8192);
        let mut p = 0;
        while p < out.len() {
            let n = u64::from_le_bytes(out[p + 1..p + 9].try_into().unwrap());
            for _ in 0..n {
                restored.push(out[p]);
            }
            p += 9;
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&restored)));
    }
    (elapsed, reps * 8192, digest)
}

fn decode_sort_block(reps: usize) -> (u128, usize, u64) {
    let src = vec![
        126, 220, 51, 136, 13, 138, 5, 46, 85, 56, 53, 137, 129, 181, 104, 236, 113, 146, 40, 13,
        32, 116, 233, 115, 119, 205, 129, 182, 110, 61, 114, 132, 12, 149, 19, 112, 169, 131, 1,
        110, 220, 131, 48, 48, 99, 39, 239, 83, 185, 10, 45, 209, 194, 165, 210, 174, 82, 108, 123,
        21, 77, 200, 134, 62, 84, 74, 101, 38, 7, 178, 118, 65, 185, 215, 38, 148, 172, 80, 41,
        233, 102, 128, 29, 0, 42, 165, 234, 245, 136, 30, 159, 76, 220, 228, 2, 173, 82, 55, 24,
        20, 203, 183, 40, 95, 28, 88, 65, 152, 83, 5, 213, 152, 116, 189, 201, 164, 44, 146, 143,
        64, 234, 2, 242, 198, 199, 144, 90, 140, 195, 22, 199, 214, 43, 60, 213, 1, 22, 9, 8, 135,
        38, 96, 144, 34, 204, 219, 2, 116, 213, 16, 208, 78, 142, 141, 34, 100, 25, 243, 107, 154,
        36, 98, 201, 67, 163, 43, 201, 176, 94, 100, 147, 162, 8, 140, 131, 100, 85, 192, 113, 226,
        203, 54, 128, 17, 8, 39, 67, 216, 188, 82, 97, 56, 3, 207, 140, 157, 102, 109, 8, 38, 203,
        157, 39, 20, 25, 41, 23, 163, 20, 34, 4, 25, 176, 69, 69, 14, 38, 102, 132, 163, 67, 137,
        148, 145, 48, 164, 192, 212, 1, 219, 61, 32, 73, 50, 4, 42, 216, 185, 86, 9, 112, 52, 41,
        204, 6, 102, 232, 123, 147, 9, 207, 178, 22, 76, 51, 245, 170, 9, 40, 102, 53, 104, 246,
        165, 15, 8, 100, 168, 80, 166, 203, 152, 33, 16, 225, 10, 179, 72, 32, 21, 110, 188, 136,
        54, 34, 218, 153, 88, 153, 153, 211, 44, 132, 192, 118, 17, 1, 132, 235, 28, 154, 114, 189,
        59, 101, 36, 197, 60, 112, 149, 104, 117, 7, 135, 4, 26, 85, 234, 69, 175, 160, 3, 38, 96,
        208, 242, 201, 132, 175, 36, 57, 50, 194, 46, 153, 38, 8, 181, 27, 54, 45, 193, 157, 44,
        104, 73, 102, 195, 14, 171, 80, 41, 211, 183, 236, 22, 46, 104, 216, 242, 247, 47, 207,
        132, 14, 145, 19, 132, 169, 80, 184, 124, 37, 232, 5, 47, 80, 183, 92, 252, 208, 68, 2, 69,
        137, 42, 184, 59, 21, 195, 25, 135, 58, 229, 216, 240, 204, 7, 138, 72, 225, 155, 163, 76,
        74, 33, 58, 44, 171, 86, 200, 85, 52, 108, 224, 128, 55, 196, 23, 22, 78, 228, 250, 16,
        199, 149, 181, 116, 128, 235, 133, 75, 207, 135, 46, 73, 34, 118, 12, 200, 140, 44, 85,
        168, 3, 6, 139, 41, 130,
    ];
    let mut elapsed = 0u128;
    let mut digest = 17u64;
    for _ in 0..reps {
        let xs = black_box(&src);
        let start = Instant::now();
        let mut symbols: Vec<u8> = (32..96).collect();
        let mut last = Vec::new();
        let mut data = 0u64;
        let mut bits = 0;
        let mut step = 1;
        for &byte in xs {
            data = data << 8 | byte as u64;
            bits += 8;
            while bits >= 7 {
                bits -= 7;
                let code = ((data >> bits) & 127) as usize;
                if code == 65 {
                    break;
                }
                if code < 2 {
                    for _ in 0..step * (code + 1) {
                        last.push(symbols[0]);
                    }
                    step *= 2;
                } else {
                    step = 1;
                    let x = symbols[code - 1];
                    let mut j = code - 1;
                    while j > 0 {
                        symbols[j] = symbols[j - 1];
                        j -= 1;
                    }
                    symbols[0] = x;
                    last.push(x);
                }
            }
        }
        let mut starts = vec![0usize; 257];
        for &b in &last {
            starts[b as usize + 1] += 1;
        }
        for i in 1..257 {
            starts[i] += starts[i - 1];
        }
        let mut next = vec![0; last.len()];
        for (i, &b) in last.iter().enumerate() {
            next[starts[b as usize]] = i;
            starts[b as usize] += 1;
        }
        let mut cursor = 419;
        let mut out = Vec::new();
        for _ in 0..last.len() {
            cursor = next[cursor];
            out.push(last[cursor]);
        }
        elapsed += start.elapsed().as_nanos();
        digest = digest
            .rotate_left(11)
            .wrapping_add(black_box(fingerprint(&out)));
    }
    (elapsed, reps * 512, digest)
}

const KERNELS: &[(&str, usize)] = &[
    ("unstable_even_u32", 442),
    ("unstable_none_u32", 501),
    ("unstable_quarter_u32", 671),
    ("unstable_even_u16_short", 44220),
    ("unstable_even_u16", 576),
    ("unstable_even_u32_short", 49454),
    ("unstable_even_u64_short", 44803),
    ("unstable_even_u64", 550),
    ("unstable_even_u8_short", 41331),
    ("unstable_even_u8", 519),
    ("unstable_whole_u32", 687),
    ("unstable_whole_u16_short", 52275),
    ("unstable_whole_u16", 754),
    ("unstable_whole_u32_short", 49769),
    ("unstable_whole_u64_short", 58226),
    ("unstable_whole_u64", 875),
    ("unstable_whole_u8_short", 54825),
    ("unstable_whole_u8", 701),
    ("ring_half_linear_short", 19878),
    ("ring_half_linear", 194),
    ("ring_half_wrapped_short", 21559),
    ("ring_half_wrapped", 220),
    ("ring_odd_linear_short", 19957),
    ("ring_odd_linear", 190),
    ("ring_odd_wrapped_short", 19832),
    ("ring_odd_wrapped", 197),
    ("ring_rand50_linear_short", 19296),
    ("ring_rand50_linear", 152),
    ("ring_rand50_wrapped_short", 19048),
    ("ring_rand50_wrapped", 149),
    ("ring_whole_linear_short", 28903),
    ("ring_whole_linear", 338),
    ("ring_whole_wrapped_short", 29113),
    ("ring_whole_wrapped", 327),
    ("collect_even_u32", 299),
    ("collect_even_u32_short", 45667),
    ("ring_extend", 590),
    ("ring_append", 441),
    ("rotate_u64_one", 1490),
    ("rotate_big_odd", 274),
    ("rotate_u8_odd", 1148),
    ("rotate_strings_odd", 525),
    ("rotate_u64_odd", 1100),
    ("rotate_u64_half", 1389),
    ("rotate_u64_one_short", 46894),
    ("rotate_u64_half_short", 52459),
    ("rotate_u64_odd_short", 55154),
    ("rotate_rgb_odd", 486),
    ("swap_blocks_4x_short", 28347),
    ("swap_blocks_4x", 600),
    ("swap_blocks_5x_short", 27460),
    ("swap_blocks_5x", 338),
    ("swap_blocks_rgb_short", 35412),
    ("swap_blocks_rgb", 455),
    ("swap_blocks_u8_short", 63784),
    ("swap_blocks_u8", 908),
    ("swap_blocks_u64_short", 72041),
    ("swap_blocks_u64", 1160),
    ("write_indices", 33188),
    ("count_filter_4byte", 299),
    ("count_iter_4byte", 408),
    ("count_manual_4byte", 408),
    ("count_filter_4byte_short", 46403),
    ("count_iter_4byte_short", 65873),
    ("count_manual_4byte_short", 62625),
    ("count_filter_1byte", 1184),
    ("count_iter_1byte", 938),
    ("count_manual_1byte", 1297),
    ("count_filter_1byte_short", 98565),
    ("count_iter_1byte_short", 65617),
    ("count_manual_1byte_short", 74859),
    ("count_filter_2byte", 449),
    ("count_iter_2byte", 396),
    ("count_manual_2byte", 935),
    ("count_filter_2byte_short", 73322),
    ("count_iter_2byte_short", 82749),
    ("count_manual_2byte_short", 105503),
    ("count_filter_3byte", 392),
    ("count_iter_3byte", 407),
    ("count_manual_3byte", 409),
    ("count_filter_3byte_short", 56230),
    ("count_iter_3byte_short", 65548),
    ("count_manual_3byte_short", 69107),
    ("decode_mixed", 2440),
    ("check_control", 1071),
    ("check_graphic", 1798),
    ("check_lowercase", 1789),
    ("check_uppercase", 1799),
    ("check_punctuation", 1386),
    ("ascii_words", 13197),
    ("ascii_unrolled", 20345),
    ("ascii_words_offset", 13414),
    ("ascii_unrolled_offset", 13716),
    ("upper_table", 1872),
    ("upper_subtract", 924),
    ("upper_and", 915),
    ("upper_mask", 933),
    ("upper_lookup_mask", 1852),
    ("upper_packed32", 3003),
    ("upper_packed64", 5378),
    ("constant_div_u32", 856),
    ("constant_mod_u32", 937),
    ("transpose_plain", 1002),
    ("transpose_blocked", 1015),
    ("dot_f32", 577),
    ("ordered_clear", 919),
    ("ordered_drain_all", 68),
    ("ordered_drain_half", 121),
    ("ordered_into_iter", 1179),
    ("ordered_pop_all", 66),
    ("ordered_update", 115),
    ("ordered_update_backwards", 113),
    ("ordered_update_bounded", 227),
    ("ordered_update_backwards_bounded", 225),
    ("ordered_copy", 1921),
    ("ordered_remove_all", 68),
    ("ordered_remove_half", 117),
    ("ordered_difference_random", 83),
    ("ordered_difference_staggered", 85),
    ("ordered_intersection_disjoint", 112),
    ("ordered_intersection_random", 83),
    ("ordered_intersection_staggered", 87),
    ("ordered_subset_contained", 107),
    ("hashed_intersection", 280),
    ("hashed_is_subset", 45422),
    ("hashed_symmetric_difference", 125),
    ("fnv32", 714),
    ("fnv32a", 714),
    ("fnv64", 713),
    ("fnv64a", 714),
    ("fnv128", 576),
    ("fnv128a", 572),
    ("adler32", 1414),
    ("checksum_u32", 358),
    ("checksum_u64", 358),
    ("sip24_4", 97886),
    ("sip24_7", 91852),
    ("sip24_8", 95173),
    ("sip24_16", 85441),
    ("sip24_32", 74958),
    ("sip24_128", 40167),
    ("sip24_9", 92902),
    ("sip24_4_keyed", 97836),
    ("md5_4096", 286),
    ("md5_4096_offset", 292),
    ("md5_8", 15230),
    ("md5_8_offset", 15398),
    ("cursor_fold", 10301),
    ("chain_fold", 4713),
    ("nested_ranges", 1410),
    ("double_each", 1387),
    ("first_suffix", 4455),
    ("take_prefix", 8910),
    ("reverse_position", 27743),
    ("cycle_take", 778),
    ("cycle_zip", 646),
    ("chunk_copied", 34481),
    ("chunk_even", 31540),
    ("chunk_mostly_false", 3816),
    ("chunk_predictably_true", 34447),
    ("list_chunk_sum", 2449),
    ("ring_chunk_sum", 480),
    ("indexed_xor_u128", 2570),
    ("indexed_xor_u32", 7714),
    ("indexed_xor_u8", 7326),
    ("indexed_add", 7720),
    ("indexed_zip", 5282),
    ("extend_copy", 16779),
    ("flatten_channels", 2525),
    ("dedup_partition", 1264),
    ("rows_concat", 2468),
    ("rows_join", 1683),
    ("get_pixel_u16", 1473),
    ("get_pixel_u8", 3146),
    ("put_pixel_u8", 4152),
    ("put_pixel_u16", 4352),
    ("get_pixel_u32", 1473),
    ("get_pixel_u64", 3739),
    ("put_pixel_u64", 2305),
    ("put_pixel_u32", 4306),
    ("draw_over", 91),
    ("draw_copy", 3612),
    ("draw_fill_over", 116),
    ("draw_fill", 2188),
    ("draw_mask", 79),
    ("draw_mask_copy", 269),
    ("convert_gray", 541),
    ("convert_cmyk", 199),
    ("convert_indexed", 1653),
    ("convert_index_fill", 2314),
    ("convert_rgb_ycc", 240),
    ("convert_ycc_rgb", 108),
    ("gcd_limbs", 207),
    ("gcd_limbs_unequal", 242),
    ("deposit_variable_u8", 268),
    ("deposit_constant_u8", 708),
    ("deposit_invariant_u8", 481),
    ("extract_variable_u8", 414),
    ("extract_constant_u8", 483),
    ("extract_invariant_u8", 363),
    ("deposit_variable_u16", 174),
    ("deposit_constant_u16", 337),
    ("deposit_invariant_u16", 220),
    ("extract_variable_u16", 130),
    ("extract_constant_u16", 342),
    ("extract_invariant_u16", 340),
    ("deposit_variable_u32", 143),
    ("deposit_constant_u32", 213),
    ("deposit_invariant_u32", 245),
    ("extract_variable_u32", 136),
    ("extract_constant_u32", 210),
    ("extract_invariant_u32", 240),
    ("deposit_variable_u64", 86),
    ("deposit_constant_u64", 108),
    ("deposit_invariant_u64", 90),
    ("extract_variable_u64", 83),
    ("extract_constant_u64", 106),
    ("extract_invariant_u64", 77),
    ("extract_variable_u128", 12),
    ("extract_invariant_u128", 10),
    ("extract_constant_u128", 12),
    ("deposit_variable_u128", 11),
    ("deposit_invariant_u128", 9),
    ("deposit_constant_u128", 11),
    ("narrow_i8_radix2", 288),
    ("narrow_i8_radix16", 656),
    ("narrow_i8_radix36", 634),
    ("narrow_u8_radix2", 231),
    ("narrow_u8_radix16", 471),
    ("narrow_u8_radix36", 565),
    ("narrow_i16_radix2", 168),
    ("narrow_i16_radix16", 291),
    ("narrow_i16_radix36", 303),
    ("narrow_u16_radix2", 155),
    ("narrow_u16_radix16", 252),
    ("narrow_u16_radix36", 280),
    ("narrow_i32_radix2", 62),
    ("narrow_i32_radix16", 111),
    ("narrow_i32_radix36", 142),
    ("narrow_u32_radix2", 86),
    ("narrow_u32_radix16", 119),
    ("narrow_u32_radix36", 144),
    ("search_any", 650),
    ("search_last_any", 533),
    ("search_unicode", 796),
    ("search_last_unicode", 857),
    ("trim_left", 8612),
    ("trim_right", 6946),
    ("trim_edges", 1957),
    ("split_scalars", 567),
    ("split_inclusive", 687),
    ("split_limit", 9213),
    ("split_back_limit", 12520),
    ("split_if", 508),
    ("split_term", 683),
    ("reverse_scalars", 384),
    ("reverse_indices", 383),
    ("advance_scalars", 2082),
    ("translate_bytes", 546),
    ("translate_text", 308),
    ("map_scalars", 225),
    ("escape_html", 247),
    ("escape_quotes", 234),
    ("escape_regex", 108),
    ("escape_css", 230),
    ("escape_js", 141),
    ("escape_url", 212),
    ("escape_space", 198),
    ("replace_sequence", 444),
    ("unescape_html", 402),
    ("unquote_text", 409),
    ("decode_css", 403),
    ("insert_middle", 9805),
    ("insert_middle_short", 25805),
    ("permutation_build", 9448),
    ("draw_bounded_31", 208),
    ("draw_bounded_63", 173),
    ("draw_bounded_32", 181),
    ("draw_bounded_64", 154),
    ("clock_hour", 369),
    ("clock_second", 466),
    ("calendar_fields", 75),
    ("calendar_make", 58),
    ("ordinal_day", 77),
    ("week_number", 61),
    ("duration_millis", 660),
    ("duration_invalid", 716),
    ("stamp_format", 57),
    ("stamp_parse", 226),
    ("stamp_binary", 2146),
    ("pair_add_u32", 1142),
    ("pair_sub_u32", 1109),
    ("pair_mul_u32", 3981),
    ("pair_div_u32", 899),
    ("limbs_add", 3782),
    ("limbs_sub", 4415),
    ("limbs_mul", 1296),
    ("limbs_accumulate", 628),
    ("limbs_divide", 494),
    ("limbs_left", 1066),
    ("limbs_right", 2870),
    ("bits_set", 4844),
    ("bits_clear", 3762),
    ("power128_variable", 128),
    ("power128_seven", 152),
    ("power128_eight", 129),
    ("log128_decimal", 8),
    ("log128_variable", 2),
    ("sqrt128", 6),
    ("digits128_2", 36),
    ("digits128_8", 115),
    ("digits128_16", 85),
    ("digits128_10", 57),
    ("reverse_pair", 975),
    ("utf16_1byte", 1248),
    ("utf16_3byte", 1080),
    ("utf16_4byte", 613),
    ("decode_surrogate", 3415),
    ("repair_scalar", 346),
    ("first_utf8_complete", 1300),
    ("filter_tags", 2175),
    ("filter_css", 2276),
    ("filter_srcset", 2425),
    ("pack_records", 981),
    ("unpack_records", 2625),
    ("base32_encode", 326),
    ("base32_decode", 287),
    ("buffered_read", 3633),
    ("buffered_write", 2603),
    ("buffered_line", 208),
    ("format_spaced_hex", 342),
    ("format_dump_hex", 322),
    ("format_ip_hex", 446),
    ("media_type", 228),
    ("media_invalid", 268),
    ("complex_abs", 41),
    ("complex_phase", 26),
    ("complex_polar", 20),
    ("complex_conj", 159),
    ("complex_rect", 79),
    ("complex_cos", 31),
    ("complex_sin", 20),
    ("complex_cosh", 21),
    ("complex_sinh", 20),
    ("complex_tan", 17),
    ("complex_tanh", 23),
    ("complex_log", 15),
    ("complex_log10", 15),
    ("complex_exp", 56),
    ("complex_pow", 13),
    ("complex_sqrt", 28),
    ("complex_asin", 15),
    ("complex_acos", 15),
    ("complex_atan", 15),
    ("complex_asinh", 15),
    ("complex_acosh", 15),
    ("complex_atanh", 15),
    ("positive_difference", 165),
    ("nearest_remainder", 250),
    ("decimal_power_neg", 100),
    ("decimal_power_pos", 115),
    ("priority_append", 95),
    ("priority_select", 474),
    ("priority_pop", 105),
    ("priority_replace", 675),
    ("priority_clear", 109),
    ("priority_clone", 105),
    ("linked_front", 867),
    ("linked_cycle", 3812),
    ("linked_collect", 848),
    ("linked_mutate", 1703),
    ("linked_reverse", 1539),
    ("linked_mutate_rev", 1395),
    ("array_map_narrow", 2230),
    ("array_map_wide", 311),
    ("array_map_same", 2857),
    ("sort_cached_decimal", 41),
    ("paths_walk", 44),
    ("paths_order", 908),
    ("paths_sort", 31),
    ("paths_hash", 169),
    ("paths_lookup", 157),
    ("print_decimal_list", 286),
    ("print_exponential", 105),
    ("print_complex", 138),
    ("scope_address", 152),
    ("sha1_4096", 141),
    ("sha1_8", 5431),
    ("sha3_224", 172),
    ("sha3_384", 143),
    ("shake128", 455),
    ("shake256", 411),
    ("mask_byte_eq", 2552),
    ("mask_word_eq", 2554),
    ("mask_le", 2894),
    ("mask_choose", 2020),
    ("xor_spans", 348),
    ("stream_permutation", 166),
    ("wire_encode_integer", 421),
    ("wire_decode_integer", 1029),
    ("wire_encode_float", 361),
    ("wire_decode_float", 880),
    ("wire_encode_complex", 185),
    ("wire_decode_complex", 410),
    ("wire_encode_string", 1832),
    ("wire_decode_string", 4067),
    ("wire_bytes", 30613),
    ("wire_map", 72),
    ("wire_roundtrip", 236),
    ("json_record", 165),
    ("log_fields", 191),
    ("template_text", 182),
    ("template_markup", 155),
    ("header", 161),
    ("table_text", 173),
    ("mail_comment", 574),
    ("mail_phrase", 522),
    ("mime_header", 556),
    ("template_tokens", 549),
    ("word_boundary", 552),
    ("tab_segments", 573),
    ("scan_numbers", 493),
    ("json_numeric", 238),
    ("decimal_text", 50),
    ("bounded_stream", 477),
    ("reuse_fields", 477),
    ("bessel_j0", 41),
    ("bessel_j1", 41),
    ("bessel_jn", 39),
    ("bessel_y0", 28),
    ("bessel_y1", 27),
    ("bessel_yn", 24),
    ("special_erf", 53),
    ("special_erfc", 52),
    ("special_erfinv", 1),
    ("special_erfcinv", 1),
    ("special_gamma", 47),
    ("special_lgamma", 47),
    ("sample_float32", 3068),
    ("sample_normfloat64", 91),
    ("sample_expfloat64", 230),
    ("sample_bytes", 5055),
    ("compare_rationals", 2011),
    ("decimal_precision", 519),
    ("fibonacci_limbs", 183),
    ("binomial_limbs", 399),
    ("replace_range", 12253),
    ("remove_class", 340),
    ("alphabet_inverse", 40437),
    ("seeded_bytes", 1865),
    ("seeded_comparable", 123),
    ("address_adjacent", 2742),
    ("address_binary", 1512),
    ("suffix_archive", 1716),
    ("address_expanded", 18),
    ("oid_decimal", 30),
    ("class_render", 68),
    ("oid_roundtrip", 32),
    ("der_integer_write", 1928),
    ("der_integer_read", 1857),
    ("write_queue", 16474),
    ("open_streams", 2928),
    ("drain_streams", 431),
    ("open_priority_1", 698),
    ("drain_priority_1", 101),
    ("open_priority_8", 2135),
    ("drain_priority_8", 491),
    ("index_lzw", 25),
    ("palette_lzw", 25),
    ("cosine_forward", 5623),
    ("cosine_inverse", 6076),
    ("suffix_order", 31),
    ("mime_lookup", 86),
    ("extension_lookup", 72),
    ("simple_fold_ascii", 1093),
    ("mantissa_add", 1330),
    ("mantissa_sub", 1400),
    ("decimal_limbs", 304),
    ("fraction_digits", 6998),
    ("parse_hex_float", 168),
    ("decimal_exponent_10", 180),
    ("decimal_exponent_100", 20),
    ("local_paths", 205),
    ("mapped_octets", 79),
    ("draw_blocks", 5910),
    ("draw_stream", 1257),
    ("draw_octets", 901),
    ("draw_state", 26621),
    ("draw_state_consume", 1770),
    ("mod_inverse", 29),
    ("residue_3mod4", 31),
    ("residue_tonelli", 11),
    ("residue_5mod8", 20),
    ("probable_prime", 11),
    ("hilbert_product", 5155),
    ("derive_md5", 607),
    ("derive_sha1", 623),
    ("derive_iterated_sha1", 1),
    ("derive_sha256", 596),
    ("derive_iterated_sha256", 1),
    ("derive_sha512", 413),
    ("expand_block_key", 4077),
    ("block_forward", 61),
    ("block_inverse", 53),
    ("chain_forward", 67),
    ("chain_inverse", 48),
    ("counter_stream", 68),
    ("auto_close_breaks", 645),
    ("stored_runs", 126),
    ("decode_sort_block", 300),
    ("leading_zeros_u8", 1350),
    ("leading_zeros_u16", 1338),
    ("leading_zeros_u32", 1489),
    ("leading_zeros_u64", 2166),
    ("trailing_zeros_u8", 1324),
    ("trailing_zeros_u16", 1307),
    ("trailing_zeros_u32", 1313),
    ("trailing_zeros_u64", 1443),
    ("count_ones_u8", 1938),
    ("count_ones_u16", 1746),
    ("count_ones_u32", 1955),
    ("count_ones_u64", 2096),
    ("reverse_bits_u8", 487),
    ("reverse_bits_u16", 406),
    ("reverse_bits_u32", 425),
    ("reverse_bits_u64", 429),
    ("swap_bytes_u16", 2180),
    ("swap_bytes_u32", 2184),
    ("swap_bytes_u64", 2176),
    ("rotate_left_u8", 1191),
    ("rotate_left_u16", 1191),
    ("rotate_left_u32", 2170),
    ("rotate_left_u64", 1432),
    ("add_carry_u64", 629),
    ("sub_borrow_u64", 643),
    ("mul_wide", 1068),
    ("div_wide", 4),
    ("abs_f64", 710),
    ("abs_f32", 635),
    ("acos_f64", 43),
    ("acosh_f64", 27),
    ("asin_f64", 69),
    ("asinh_f64", 26),
    ("atan_f64", 46),
    ("atan2_f64", 18),
    ("atanh_f64", 29),
    ("cbrt_f64", 25),
    ("ceil_f64", 1060),
    ("ceil_f32", 792),
    ("copysign_f64", 614),
    ("cos_f64", 59),
    ("cosh_f64", 41),
    ("expm1_f64", 36),
    ("mul_add_f64", 1203),
    ("mul_add_f32", 962),
    ("floor_f64", 1021),
    ("floor_f32", 797),
    ("hypot_f64", 21),
    ("log10_f64", 42),
    ("log1p_f64", 47),
    ("max_f64", 371),
    ("min_f64", 402),
    ("nextafter_f64", 291),
    ("round_f64", 656),
    ("round_f32", 560),
    ("round_even_f64", 1033),
    ("round_even_f32", 789),
    ("sin_f64", 55),
    ("sin_cos_f64", 38),
    ("sinh_f64", 32),
    ("tan_f64", 23),
    ("tanh_f64", 27),
    ("trunc_f64", 1051),
    ("trunc_f32", 784),
    ("is_sign_negative_f64", 1023),
    ("to_bits64", 7582),
    ("to_bits32", 2280),
    ("from_bits64", 1079),
    ("from_bits32", 1019),
    ("sqrt_f64", 359),
    ("isqrt_u8", 155),
    ("ilog10_u8", 615),
    ("ilog_u8", 173),
    ("isqrt_u16", 153),
    ("ilog10_u16", 611),
    ("ilog_u16", 52),
    ("isqrt_u32", 83),
    ("ilog10_u32", 605),
    ("ilog_u32", 13),
    ("isqrt_u64", 42),
    ("ilog10_u64", 286),
    ("ilog_u64", 3),
    ("parse_u64_base2", 10),
    ("parse_u64_base16", 12),
    ("parse_u64_base36", 16),
    ("parse_i64_base2", 7),
    ("parse_i64_base16", 9),
    ("parse_i64_base36", 13),
    ("nextafter_f32", 353),
    ("fmod", 70),
    ("modf", 223),
    ("ilogb", 948),
    ("ldexp", 325),
    ("frexp", 367),
    ("sqrt_chain_f32", 167),
    ("sqrt_chain_f64", 125),
    ("parse_u8", 94),
    ("parse_i8", 64),
    ("parse_u16", 81),
    ("parse_i16", 61),
    ("parse_u32", 98),
    ("parse_i32", 63),
    ("add_carry_chain", 618),
    ("sub_borrow_chain", 607),
    ("reverse_u8", 260),
    ("dedup_random_u8", 528),
    ("dedup_none_u8", 1346),
    ("dedup_all_u8", 723),
    ("retain_whole_u8", 1404),
    ("retain_whole_u8_short", 71104),
    ("retain_even_u8", 841),
    ("retain_even_u8_short", 48166),
    ("reverse_u16", 1148),
    ("dedup_random_u16", 545),
    ("dedup_none_u16", 701),
    ("dedup_all_u16", 703),
    ("retain_whole_u16", 1294),
    ("retain_whole_u16_short", 68068),
    ("retain_even_u16", 844),
    ("retain_even_u16_short", 53870),
    ("reverse_u32", 1397),
    ("dedup_random_u32", 624),
    ("dedup_none_u32", 1274),
    ("dedup_all_u32", 929),
    ("retain_whole_u32", 1353),
    ("retain_whole_u32_short", 69911),
    ("retain_even_u32", 956),
    ("retain_even_u32_short", 57382),
    ("retain_none_u32", 1084),
    ("retain_quarter_u32", 847),
    ("reverse_u64", 1373),
    ("dedup_random_u64", 610),
    ("dedup_none_u64", 710),
    ("dedup_all_u64", 1013),
    ("retain_whole_u64", 1375),
    ("retain_whole_u64_short", 59935),
    ("retain_even_u64", 930),
    ("retain_even_u64_short", 54490),
    ("dedup_random_str_short", 105),
    ("dedup_none_str_short", 454),
    ("dedup_all_str_short", 118),
    ("dedup_random_str_medium", 111),
    ("dedup_none_str_medium", 428),
    ("dedup_all_str_medium", 108),
    ("dedup_random_str_long", 173),
    ("dedup_none_str_long", 331),
    ("dedup_all_str_long", 93),
    ("stable_sort_ascending", 720),
    ("stable_sort_ascending_short", 26316),
    ("stable_sort_descending", 470),
    ("stable_sort_descending_short", 17913),
    ("stable_sort_mostly_ascending", 20),
    ("stable_sort_mostly_descending", 38),
    ("stable_sort_random", 20),
    ("stable_sort_random_short", 6337),
    ("stable_sort_strings", 4),
    ("sort_ascending", 1274),
    ("sort_ascending_short", 56306),
    ("sort_descending", 35),
    ("sort_descending_short", 10338),
    ("sort_mostly_ascending", 42),
    ("sort_mostly_descending", 35),
    ("sort_random", 37),
    ("sort_random_short", 18639),
    ("sort_strings", 5),
    ("sort_mod8", 136),
    ("sort_strings_ordered", 103),
    ("copy_words", 2048),
    ("fill_words", 2819),
    ("append_words", 751),
    ("range_words", 1080),
    ("copy_into_words", 2611),
    ("fill_bytes", 24414),
    ("sorted_words", 1378),
    ("contains_tail", 2029),
    ("starts_words", 2668),
    ("ends_words", 3110),
    ("binary_search_random", 7),
    ("binary_search_dups", 7),
    ("binary_search_worst", 25),
    ("count_ascii_short", 94454),
    ("validate_ascii_short", 98008),
    ("count_ascii", 6726),
    ("validate_ascii", 9766),
    ("count_cyrillic_short", 79750),
    ("count_cyrillic", 5129),
    ("count_kana_short", 79577),
    ("validate_kana_short", 51529),
    ("count_kana", 5401),
    ("validate_kana", 357),
    ("count_emoji_short", 98924),
    ("count_emoji", 3821),
    ("validate_emoji", 479),
    ("count_mixed_short", 113698),
    ("count_mixed", 14707),
    ("validate_mixed", 718),
    ("ascii_upper", 10389),
    ("unicode_upper", 21),
    ("char_ascii_upper", 156),
    ("ascii_lower", 11199),
    ("unicode_lower", 146),
    ("char_ascii_lower", 159),
    ("digit_2", 136),
    ("digit_10", 139),
    ("digit_16", 131),
    ("digit_36", 138),
    ("digit_variable", 105),
    ("is_ascii_short", 66348),
    ("starts_with_short", 97107),
    ("ends_with_short", 98651),
    ("split_space_short", 18782),
    ("split_pair_short", 30737),
    ("fields_short", 20385),
    ("eq_ascii_short", 83200),
    ("lower_text_short", 16466),
    ("is_ascii", 1429),
    ("is_ascii_offset", 1345),
    ("starts_with", 50000),
    ("ends_with", 50000),
    ("split_space", 198),
    ("split_pair", 1026),
    ("fields", 175),
    ("eq_ascii", 4015),
    ("trim_space", 50000),
    ("repeat_text", 6104),
    ("replace_text", 705),
    ("clone_text", 6104),
    ("join_text", 2132),
    ("repair_invalid", 206),
    ("repair_ascii", 673),
    ("repair_mixed", 236),
    ("append_ascii", 259),
    ("decode_ascii", 549),
    ("append_latin", 193),
    ("append_kana", 170),
    ("decode_kana", 240),
    ("append_max", 138),
    ("count_byte", 2094),
    ("compare_offset", 21995),
    ("equal_offset", 21798),
    ("compare_bytes", 24414),
    ("equal_bytes", 6104),
    ("append_u16_be", 255),
    ("put_u16_be", 793),
    ("append_u16_le", 305),
    ("put_u16_le", 915),
    ("append_u32_be", 308),
    ("put_u32_be", 1151),
    ("append_u32_le", 332),
    ("put_u32_le", 1379),
    ("append_u64_be", 313),
    ("put_u64_be", 1212),
    ("append_u64_le", 327),
    ("put_u64_le", 2787),
    ("read_float32s", 686),
    ("read_int32s", 1282),
    ("copy_bytes", 1526),
    ("format_i8_bin", 51),
    ("format_i8_oct", 74),
    ("format_i8_hex", 123),
    ("format_i16_bin", 30),
    ("format_i16_oct", 53),
    ("format_i16_hex", 82),
    ("format_i32_bin", 15),
    ("format_i32_oct", 34),
    ("format_i32_hex", 104),
    ("format_i64_bin", 6),
    ("format_i64_oct", 16),
    ("format_i64_hex", 114),
    ("push_text", 892),
    ("format_text", 438),
    ("format_pair", 162),
    ("format_integer_pair", 62),
    ("format_integer_padding", 102),
    ("format_integer_prefix", 128),
    ("format_integer_boolean", 257),
    ("truncate_text", 33269),
    ("pcg_word", 391),
    ("pcg_real", 311),
    ("pcg_below", 183),
    ("pcg_large", 93),
    ("shuffle", 10358),
    ("path_join", 52548),
    ("file_name", 58762),
    ("ip_v4", 610),
    ("ip_v6", 325),
    ("ip_equal", 302),
    ("contains_v4", 482),
    ("contains_v6", 456),
    ("parse_socket_v4", 20),
    ("parse_socket_v6", 16),
    ("format_socket", 20),
    ("filter_count", 664),
    ("filter_sum", 479),
    ("enumerate_sum", 2143),
    ("skip_sum", 10501),
    ("stride_sum", 5976),
    ("zip_sum", 5086),
    ("sum_list", 10006),
    ("max_value", 1450),
    ("max_key", 693),
    ("compare_lists", 260),
    ("zip_add", 2507),
    ("all_alpha", 1446),
    ("all_alnum", 552),
    ("all_digit", 1442),
    ("all_hex", 601),
    ("all_whitespace", 1651),
    ("random_insert", 885),
    ("random_remove", 1340),
    ("deque_push", 552),
    ("deque_fold", 2984),
    ("deque_mutate", 95),
    ("deque_pop", 1051),
    ("heapify", 174),
    ("map_clone", 71),
    ("map_copy", 19),
    ("map_miss", 55),
    ("set_union", 18),
    ("set_difference", 32),
    ("tree_endpoints", 68759),
    ("tree_reverse", 196),
    ("prefix_mask", 280),
    ("binary_floats", 11),
    ("buffer_feed", 4375),
    ("buffer_read", 801),
    ("buffer_interleave", 726),
    ("stable_sort_costly", 17),
    ("stable_sort_decimal", 4),
    ("stable_sort_wide", 14),
    ("sort_costly", 19),
    ("sort_decimal", 5),
    ("sort_wide", 13),
    ("dedup_wide_all", 375),
    ("dedup_wide_none", 960),
    ("dedup_wide_random", 326),
    ("reverse_rgb", 653),
    ("tuple_order", 101),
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
        "reverse_u8" => reverse_u8(reps),
        "dedup_random_u8" => dedup_random_u8(reps),
        "dedup_none_u8" => dedup_none_u8(reps),
        "dedup_all_u8" => dedup_all_u8(reps),
        "retain_whole_u8" => retain_whole_u8(reps),
        "retain_whole_u8_short" => retain_whole_u8_short(reps),
        "retain_even_u8" => retain_even_u8(reps),
        "retain_even_u8_short" => retain_even_u8_short(reps),
        "reverse_u16" => reverse_u16(reps),
        "dedup_random_u16" => dedup_random_u16(reps),
        "dedup_none_u16" => dedup_none_u16(reps),
        "dedup_all_u16" => dedup_all_u16(reps),
        "retain_whole_u16" => retain_whole_u16(reps),
        "retain_whole_u16_short" => retain_whole_u16_short(reps),
        "retain_even_u16" => retain_even_u16(reps),
        "retain_even_u16_short" => retain_even_u16_short(reps),
        "reverse_u32" => reverse_u32(reps),
        "dedup_random_u32" => dedup_random_u32(reps),
        "dedup_none_u32" => dedup_none_u32(reps),
        "dedup_all_u32" => dedup_all_u32(reps),
        "retain_whole_u32" => retain_whole_u32(reps),
        "retain_whole_u32_short" => retain_whole_u32_short(reps),
        "retain_even_u32" => retain_even_u32(reps),
        "retain_even_u32_short" => retain_even_u32_short(reps),
        "retain_none_u32" => retain_none_u32(reps),
        "retain_quarter_u32" => retain_quarter_u32(reps),
        "reverse_u64" => reverse_u64(reps),
        "dedup_random_u64" => dedup_random_u64(reps),
        "dedup_none_u64" => dedup_none_u64(reps),
        "dedup_all_u64" => dedup_all_u64(reps),
        "retain_whole_u64" => retain_whole_u64(reps),
        "retain_whole_u64_short" => retain_whole_u64_short(reps),
        "retain_even_u64" => retain_even_u64(reps),
        "retain_even_u64_short" => retain_even_u64_short(reps),
        "dedup_random_str_short" => dedup_random_str_short(reps),
        "dedup_none_str_short" => dedup_none_str_short(reps),
        "dedup_all_str_short" => dedup_all_str_short(reps),
        "dedup_random_str_medium" => dedup_random_str_medium(reps),
        "dedup_none_str_medium" => dedup_none_str_medium(reps),
        "dedup_all_str_medium" => dedup_all_str_medium(reps),
        "dedup_random_str_long" => dedup_random_str_long(reps),
        "dedup_none_str_long" => dedup_none_str_long(reps),
        "dedup_all_str_long" => dedup_all_str_long(reps),
        "stable_sort_ascending" => stable_sort_ascending(reps),
        "stable_sort_ascending_short" => stable_sort_ascending_short(reps),
        "stable_sort_descending" => stable_sort_descending(reps),
        "stable_sort_descending_short" => stable_sort_descending_short(reps),
        "stable_sort_mostly_ascending" => stable_sort_mostly_ascending(reps),
        "stable_sort_mostly_descending" => stable_sort_mostly_descending(reps),
        "stable_sort_random" => stable_sort_random(reps),
        "stable_sort_random_short" => stable_sort_random_short(reps),
        "stable_sort_strings" => stable_sort_strings(reps),
        "sort_ascending" => sort_ascending(reps),
        "sort_ascending_short" => sort_ascending_short(reps),
        "sort_descending" => sort_descending(reps),
        "sort_descending_short" => sort_descending_short(reps),
        "sort_mostly_ascending" => sort_mostly_ascending(reps),
        "sort_mostly_descending" => sort_mostly_descending(reps),
        "sort_random" => sort_random(reps),
        "sort_random_short" => sort_random_short(reps),
        "sort_strings" => sort_strings(reps),
        "sort_mod8" => sort_mod8(reps),
        "sort_strings_ordered" => sort_strings_ordered(reps),
        "copy_words" => copy_words(reps),
        "fill_words" => fill_words(reps),
        "append_words" => append_words(reps),
        "range_words" => range_words(reps),
        "copy_into_words" => copy_into_words(reps),
        "fill_bytes" => fill_bytes(reps),
        "sorted_words" => sorted_words(reps),
        "contains_tail" => contains_tail(reps),
        "starts_words" => starts_words(reps),
        "ends_words" => ends_words(reps),
        "binary_search_random" => binary_search_random(reps),
        "binary_search_dups" => binary_search_dups(reps),
        "binary_search_worst" => binary_search_worst(reps),
        "count_ascii_short" => count_ascii_short(reps),
        "validate_ascii_short" => validate_ascii_short(reps),
        "count_ascii" => count_ascii(reps),
        "validate_ascii" => validate_ascii(reps),
        "count_cyrillic_short" => count_cyrillic_short(reps),
        "count_cyrillic" => count_cyrillic(reps),
        "count_kana_short" => count_kana_short(reps),
        "validate_kana_short" => validate_kana_short(reps),
        "count_kana" => count_kana(reps),
        "validate_kana" => validate_kana(reps),
        "count_emoji_short" => count_emoji_short(reps),
        "count_emoji" => count_emoji(reps),
        "validate_emoji" => validate_emoji(reps),
        "count_mixed_short" => count_mixed_short(reps),
        "count_mixed" => count_mixed(reps),
        "validate_mixed" => validate_mixed(reps),
        "ascii_upper" => ascii_upper(reps),
        "unicode_upper" => unicode_upper(reps),
        "char_ascii_upper" => char_ascii_upper(reps),
        "ascii_lower" => ascii_lower(reps),
        "unicode_lower" => unicode_lower(reps),
        "char_ascii_lower" => char_ascii_lower(reps),
        "digit_2" => digit_2(reps),
        "digit_10" => digit_10(reps),
        "digit_16" => digit_16(reps),
        "digit_36" => digit_36(reps),
        "digit_variable" => digit_variable(reps),
        "is_ascii_short" => is_ascii_short(reps),
        "starts_with_short" => starts_with_short(reps),
        "ends_with_short" => ends_with_short(reps),
        "split_space_short" => split_space_short(reps),
        "split_pair_short" => split_pair_short(reps),
        "fields_short" => fields_short(reps),
        "eq_ascii_short" => eq_ascii_short(reps),
        "lower_text_short" => lower_text_short(reps),
        "is_ascii" => is_ascii(reps),
        "is_ascii_offset" => is_ascii_offset(reps),
        "starts_with" => starts_with(reps),
        "ends_with" => ends_with(reps),
        "split_space" => split_space(reps),
        "split_pair" => split_pair(reps),
        "fields" => fields(reps),
        "eq_ascii" => eq_ascii(reps),
        "trim_space" => trim_space(reps),
        "repeat_text" => repeat_text(reps),
        "replace_text" => replace_text(reps),
        "clone_text" => clone_text(reps),
        "join_text" => join_text(reps),
        "repair_invalid" => repair_invalid(reps),
        "repair_ascii" => repair_ascii(reps),
        "repair_mixed" => repair_mixed(reps),
        "append_ascii" => append_ascii(reps),
        "decode_ascii" => decode_ascii(reps),
        "append_latin" => append_latin(reps),
        "append_kana" => append_kana(reps),
        "decode_kana" => decode_kana(reps),
        "append_max" => append_max(reps),
        "count_byte" => count_byte(reps),
        "compare_offset" => compare_offset(reps),
        "equal_offset" => equal_offset(reps),
        "compare_bytes" => compare_bytes(reps),
        "equal_bytes" => equal_bytes(reps),
        "append_u16_be" => append_u16_be(reps),
        "put_u16_be" => put_u16_be(reps),
        "append_u16_le" => append_u16_le(reps),
        "put_u16_le" => put_u16_le(reps),
        "append_u32_be" => append_u32_be(reps),
        "put_u32_be" => put_u32_be(reps),
        "append_u32_le" => append_u32_le(reps),
        "put_u32_le" => put_u32_le(reps),
        "append_u64_be" => append_u64_be(reps),
        "put_u64_be" => put_u64_be(reps),
        "append_u64_le" => append_u64_le(reps),
        "put_u64_le" => put_u64_le(reps),
        "read_float32s" => read_float32s(reps),
        "read_int32s" => read_int32s(reps),
        "copy_bytes" => copy_bytes(reps),
        "format_i8_bin" => format_i8_bin(reps),
        "format_i8_oct" => format_i8_oct(reps),
        "format_i8_hex" => format_i8_hex(reps),
        "format_i16_bin" => format_i16_bin(reps),
        "format_i16_oct" => format_i16_oct(reps),
        "format_i16_hex" => format_i16_hex(reps),
        "format_i32_bin" => format_i32_bin(reps),
        "format_i32_oct" => format_i32_oct(reps),
        "format_i32_hex" => format_i32_hex(reps),
        "format_i64_bin" => format_i64_bin(reps),
        "format_i64_oct" => format_i64_oct(reps),
        "format_i64_hex" => format_i64_hex(reps),
        "push_text" => push_text(reps),
        "format_text" => format_text(reps),
        "format_pair" => format_pair(reps),
        "format_integer_pair" => format_integer_pair(reps),
        "format_integer_padding" => format_integer_padding(reps),
        "format_integer_prefix" => format_integer_prefix(reps),
        "format_integer_boolean" => format_integer_boolean(reps),
        "truncate_text" => truncate_text(reps),
        "pcg_word" => pcg_word(reps),
        "pcg_real" => pcg_real(reps),
        "pcg_below" => pcg_below(reps),
        "pcg_large" => pcg_large(reps),
        "shuffle" => shuffle(reps),
        "path_join" => path_join(reps),
        "file_name" => file_name(reps),
        "ip_v4" => ip_v4(reps),
        "ip_v6" => ip_v6(reps),
        "ip_equal" => ip_equal(reps),
        "contains_v4" => contains_v4(reps),
        "contains_v6" => contains_v6(reps),
        "parse_socket_v4" => parse_socket_v4(reps),
        "parse_socket_v6" => parse_socket_v6(reps),
        "format_socket" => format_socket(reps),
        "filter_count" => filter_count(reps),
        "filter_sum" => filter_sum(reps),
        "enumerate_sum" => enumerate_sum(reps),
        "skip_sum" => skip_sum(reps),
        "stride_sum" => stride_sum(reps),
        "zip_sum" => zip_sum(reps),
        "sum_list" => sum_list(reps),
        "max_value" => max_value(reps),
        "max_key" => max_key(reps),
        "compare_lists" => compare_lists(reps),
        "zip_add" => zip_add(reps),
        "all_alpha" => all_alpha(reps),
        "all_alnum" => all_alnum(reps),
        "all_digit" => all_digit(reps),
        "all_hex" => all_hex(reps),
        "all_whitespace" => all_whitespace(reps),
        "random_insert" => random_insert(reps),
        "random_remove" => random_remove(reps),
        "deque_push" => deque_push(reps),
        "deque_fold" => deque_fold(reps),
        "deque_mutate" => deque_mutate(reps),
        "deque_pop" => deque_pop(reps),
        "heapify" => heapify(reps),
        "map_clone" => map_clone(reps),
        "map_copy" => map_copy(reps),
        "map_miss" => map_miss(reps),
        "set_union" => set_union(reps),
        "set_difference" => set_difference(reps),
        "tree_endpoints" => tree_endpoints(reps),
        "tree_reverse" => tree_reverse(reps),
        "prefix_mask" => prefix_mask(reps),
        "binary_floats" => binary_floats(reps),
        "buffer_feed" => buffer_feed(reps),
        "buffer_read" => buffer_read(reps),
        "buffer_interleave" => buffer_interleave(reps),
        "stable_sort_costly" => stable_sort_costly(reps),
        "stable_sort_decimal" => stable_sort_decimal(reps),
        "stable_sort_wide" => stable_sort_wide(reps),
        "sort_costly" => sort_costly(reps),
        "sort_decimal" => sort_decimal(reps),
        "sort_wide" => sort_wide(reps),
        "dedup_wide_all" => dedup_wide_all(reps),
        "dedup_wide_none" => dedup_wide_none(reps),
        "dedup_wide_random" => dedup_wide_random(reps),
        "reverse_rgb" => reverse_rgb(reps),
        "tuple_order" => tuple_order(reps),
        "unstable_even_u32" => unstable_even_u32(reps),
        "unstable_none_u32" => unstable_none_u32(reps),
        "unstable_quarter_u32" => unstable_quarter_u32(reps),
        "unstable_even_u16_short" => unstable_even_u16_short(reps),
        "unstable_even_u16" => unstable_even_u16(reps),
        "unstable_even_u32_short" => unstable_even_u32_short(reps),
        "unstable_even_u64_short" => unstable_even_u64_short(reps),
        "unstable_even_u64" => unstable_even_u64(reps),
        "unstable_even_u8_short" => unstable_even_u8_short(reps),
        "unstable_even_u8" => unstable_even_u8(reps),
        "unstable_whole_u32" => unstable_whole_u32(reps),
        "unstable_whole_u16_short" => unstable_whole_u16_short(reps),
        "unstable_whole_u16" => unstable_whole_u16(reps),
        "unstable_whole_u32_short" => unstable_whole_u32_short(reps),
        "unstable_whole_u64_short" => unstable_whole_u64_short(reps),
        "unstable_whole_u64" => unstable_whole_u64(reps),
        "unstable_whole_u8_short" => unstable_whole_u8_short(reps),
        "unstable_whole_u8" => unstable_whole_u8(reps),
        "ring_half_linear_short" => ring_half_linear_short(reps),
        "ring_half_linear" => ring_half_linear(reps),
        "ring_half_wrapped_short" => ring_half_wrapped_short(reps),
        "ring_half_wrapped" => ring_half_wrapped(reps),
        "ring_odd_linear_short" => ring_odd_linear_short(reps),
        "ring_odd_linear" => ring_odd_linear(reps),
        "ring_odd_wrapped_short" => ring_odd_wrapped_short(reps),
        "ring_odd_wrapped" => ring_odd_wrapped(reps),
        "ring_rand50_linear_short" => ring_rand50_linear_short(reps),
        "ring_rand50_linear" => ring_rand50_linear(reps),
        "ring_rand50_wrapped_short" => ring_rand50_wrapped_short(reps),
        "ring_rand50_wrapped" => ring_rand50_wrapped(reps),
        "ring_whole_linear_short" => ring_whole_linear_short(reps),
        "ring_whole_linear" => ring_whole_linear(reps),
        "ring_whole_wrapped_short" => ring_whole_wrapped_short(reps),
        "ring_whole_wrapped" => ring_whole_wrapped(reps),
        "collect_even_u32" => collect_even_u32(reps),
        "collect_even_u32_short" => collect_even_u32_short(reps),
        "ring_extend" => ring_extend(reps),
        "ring_append" => ring_append(reps),
        "rotate_u64_one" => rotate_u64_one(reps),
        "rotate_big_odd" => rotate_big_odd(reps),
        "rotate_u8_odd" => rotate_u8_odd(reps),
        "rotate_strings_odd" => rotate_strings_odd(reps),
        "rotate_u64_odd" => rotate_u64_odd(reps),
        "rotate_u64_half" => rotate_u64_half(reps),
        "rotate_u64_one_short" => rotate_u64_one_short(reps),
        "rotate_u64_half_short" => rotate_u64_half_short(reps),
        "rotate_u64_odd_short" => rotate_u64_odd_short(reps),
        "rotate_rgb_odd" => rotate_rgb_odd(reps),
        "swap_blocks_4x_short" => swap_blocks_4x_short(reps),
        "swap_blocks_4x" => swap_blocks_4x(reps),
        "swap_blocks_5x_short" => swap_blocks_5x_short(reps),
        "swap_blocks_5x" => swap_blocks_5x(reps),
        "swap_blocks_rgb_short" => swap_blocks_rgb_short(reps),
        "swap_blocks_rgb" => swap_blocks_rgb(reps),
        "swap_blocks_u8_short" => swap_blocks_u8_short(reps),
        "swap_blocks_u8" => swap_blocks_u8(reps),
        "swap_blocks_u64_short" => swap_blocks_u64_short(reps),
        "swap_blocks_u64" => swap_blocks_u64(reps),
        "write_indices" => write_indices(reps),
        "count_filter_4byte" => count_filter_4byte(reps),
        "count_iter_4byte" => count_iter_4byte(reps),
        "count_manual_4byte" => count_manual_4byte(reps),
        "count_filter_4byte_short" => count_filter_4byte_short(reps),
        "count_iter_4byte_short" => count_iter_4byte_short(reps),
        "count_manual_4byte_short" => count_manual_4byte_short(reps),
        "count_filter_1byte" => count_filter_1byte(reps),
        "count_iter_1byte" => count_iter_1byte(reps),
        "count_manual_1byte" => count_manual_1byte(reps),
        "count_filter_1byte_short" => count_filter_1byte_short(reps),
        "count_iter_1byte_short" => count_iter_1byte_short(reps),
        "count_manual_1byte_short" => count_manual_1byte_short(reps),
        "count_filter_2byte" => count_filter_2byte(reps),
        "count_iter_2byte" => count_iter_2byte(reps),
        "count_manual_2byte" => count_manual_2byte(reps),
        "count_filter_2byte_short" => count_filter_2byte_short(reps),
        "count_iter_2byte_short" => count_iter_2byte_short(reps),
        "count_manual_2byte_short" => count_manual_2byte_short(reps),
        "count_filter_3byte" => count_filter_3byte(reps),
        "count_iter_3byte" => count_iter_3byte(reps),
        "count_manual_3byte" => count_manual_3byte(reps),
        "count_filter_3byte_short" => count_filter_3byte_short(reps),
        "count_iter_3byte_short" => count_iter_3byte_short(reps),
        "count_manual_3byte_short" => count_manual_3byte_short(reps),
        "decode_mixed" => decode_mixed(reps),
        "check_control" => check_control(reps),
        "check_graphic" => check_graphic(reps),
        "check_lowercase" => check_lowercase(reps),
        "check_uppercase" => check_uppercase(reps),
        "check_punctuation" => check_punctuation(reps),
        "ascii_words" => ascii_words(reps),
        "ascii_unrolled" => ascii_unrolled(reps),
        "ascii_words_offset" => ascii_words_offset(reps),
        "ascii_unrolled_offset" => ascii_unrolled_offset(reps),
        "upper_table" => upper_table(reps),
        "upper_subtract" => upper_subtract(reps),
        "upper_and" => upper_and(reps),
        "upper_mask" => upper_mask(reps),
        "upper_lookup_mask" => upper_lookup_mask(reps),
        "upper_packed32" => upper_packed32(reps),
        "upper_packed64" => upper_packed64(reps),
        "constant_div_u32" => constant_div_u32(reps),
        "constant_mod_u32" => constant_mod_u32(reps),
        "transpose_plain" => transpose_plain(reps),
        "transpose_blocked" => transpose_blocked(reps),
        "dot_f32" => dot_f32(reps),
        "ordered_clear" => ordered_clear(reps),
        "ordered_drain_all" => ordered_drain_all(reps),
        "ordered_drain_half" => ordered_drain_half(reps),
        "ordered_into_iter" => ordered_into_iter(reps),
        "ordered_pop_all" => ordered_pop_all(reps),
        "ordered_update" => ordered_update(reps),
        "ordered_update_backwards" => ordered_update_backwards(reps),
        "ordered_update_bounded" => ordered_update_bounded(reps),
        "ordered_update_backwards_bounded" => ordered_update_backwards_bounded(reps),
        "ordered_copy" => ordered_copy(reps),
        "ordered_remove_all" => ordered_remove_all(reps),
        "ordered_remove_half" => ordered_remove_half(reps),
        "ordered_difference_random" => ordered_difference_random(reps),
        "ordered_difference_staggered" => ordered_difference_staggered(reps),
        "ordered_intersection_disjoint" => ordered_intersection_disjoint(reps),
        "ordered_intersection_random" => ordered_intersection_random(reps),
        "ordered_intersection_staggered" => ordered_intersection_staggered(reps),
        "ordered_subset_contained" => ordered_subset_contained(reps),
        "hashed_intersection" => hashed_intersection(reps),
        "hashed_is_subset" => hashed_is_subset(reps),
        "hashed_symmetric_difference" => hashed_symmetric_difference(reps),
        "fnv32" => fnv32(reps),
        "fnv32a" => fnv32a(reps),
        "fnv64" => fnv64(reps),
        "fnv64a" => fnv64a(reps),
        "fnv128" => fnv128(reps),
        "fnv128a" => fnv128a(reps),
        "adler32" => adler32(reps),
        "checksum_u32" => checksum_u32(reps),
        "checksum_u64" => checksum_u64(reps),
        "sip24_4" => sip24_4(reps),
        "sip24_7" => sip24_7(reps),
        "sip24_8" => sip24_8(reps),
        "sip24_16" => sip24_16(reps),
        "sip24_32" => sip24_32(reps),
        "sip24_128" => sip24_128(reps),
        "sip24_9" => sip24_9(reps),
        "sip24_4_keyed" => sip24_4_keyed(reps),
        "md5_4096" => md5_4096(reps),
        "md5_4096_offset" => md5_4096_offset(reps),
        "md5_8" => md5_8(reps),
        "md5_8_offset" => md5_8_offset(reps),
        "cursor_fold" => cursor_fold(reps),
        "chain_fold" => chain_fold(reps),
        "nested_ranges" => nested_ranges(reps),
        "double_each" => double_each(reps),
        "first_suffix" => first_suffix(reps),
        "take_prefix" => take_prefix(reps),
        "reverse_position" => reverse_position(reps),
        "cycle_take" => cycle_take(reps),
        "cycle_zip" => cycle_zip(reps),
        "chunk_copied" => chunk_copied(reps),
        "chunk_even" => chunk_even(reps),
        "chunk_mostly_false" => chunk_mostly_false(reps),
        "chunk_predictably_true" => chunk_predictably_true(reps),
        "list_chunk_sum" => list_chunk_sum(reps),
        "ring_chunk_sum" => ring_chunk_sum(reps),
        "indexed_xor_u128" => indexed_xor_u128(reps),
        "indexed_xor_u32" => indexed_xor_u32(reps),
        "indexed_xor_u8" => indexed_xor_u8(reps),
        "indexed_add" => indexed_add(reps),
        "indexed_zip" => indexed_zip(reps),
        "extend_copy" => extend_copy(reps),
        "flatten_channels" => flatten_channels(reps),
        "dedup_partition" => dedup_partition(reps),
        "rows_concat" => rows_concat(reps),
        "rows_join" => rows_join(reps),
        "get_pixel_u16" => get_pixel_u16(reps),
        "get_pixel_u8" => get_pixel_u8(reps),
        "put_pixel_u8" => put_pixel_u8(reps),
        "put_pixel_u16" => put_pixel_u16(reps),
        "get_pixel_u32" => get_pixel_u32(reps),
        "get_pixel_u64" => get_pixel_u64(reps),
        "put_pixel_u64" => put_pixel_u64(reps),
        "put_pixel_u32" => put_pixel_u32(reps),
        "draw_over" => draw_over(reps),
        "draw_copy" => draw_copy(reps),
        "draw_fill_over" => draw_fill_over(reps),
        "draw_fill" => draw_fill(reps),
        "draw_mask" => draw_mask(reps),
        "draw_mask_copy" => draw_mask_copy(reps),
        "convert_gray" => convert_gray(reps),
        "convert_cmyk" => convert_cmyk(reps),
        "convert_indexed" => convert_indexed(reps),
        "convert_index_fill" => convert_index_fill(reps),
        "convert_rgb_ycc" => convert_rgb_ycc(reps),
        "convert_ycc_rgb" => convert_ycc_rgb(reps),
        "gcd_limbs" => gcd_limbs(reps),
        "gcd_limbs_unequal" => gcd_limbs_unequal(reps),
        "deposit_variable_u8" => deposit_variable_u8(reps),
        "deposit_constant_u8" => deposit_constant_u8(reps),
        "deposit_invariant_u8" => deposit_invariant_u8(reps),
        "extract_variable_u8" => extract_variable_u8(reps),
        "extract_constant_u8" => extract_constant_u8(reps),
        "extract_invariant_u8" => extract_invariant_u8(reps),
        "deposit_variable_u16" => deposit_variable_u16(reps),
        "deposit_constant_u16" => deposit_constant_u16(reps),
        "deposit_invariant_u16" => deposit_invariant_u16(reps),
        "extract_variable_u16" => extract_variable_u16(reps),
        "extract_constant_u16" => extract_constant_u16(reps),
        "extract_invariant_u16" => extract_invariant_u16(reps),
        "deposit_variable_u32" => deposit_variable_u32(reps),
        "deposit_constant_u32" => deposit_constant_u32(reps),
        "deposit_invariant_u32" => deposit_invariant_u32(reps),
        "extract_variable_u32" => extract_variable_u32(reps),
        "extract_constant_u32" => extract_constant_u32(reps),
        "extract_invariant_u32" => extract_invariant_u32(reps),
        "deposit_variable_u64" => deposit_variable_u64(reps),
        "deposit_constant_u64" => deposit_constant_u64(reps),
        "deposit_invariant_u64" => deposit_invariant_u64(reps),
        "extract_variable_u64" => extract_variable_u64(reps),
        "extract_constant_u64" => extract_constant_u64(reps),
        "extract_invariant_u64" => extract_invariant_u64(reps),
        "extract_variable_u128" => extract_variable_u128(reps),
        "extract_invariant_u128" => extract_invariant_u128(reps),
        "extract_constant_u128" => extract_constant_u128(reps),
        "deposit_variable_u128" => deposit_variable_u128(reps),
        "deposit_invariant_u128" => deposit_invariant_u128(reps),
        "deposit_constant_u128" => deposit_constant_u128(reps),
        "narrow_i8_radix2" => narrow_i8_radix2(reps),
        "narrow_i8_radix16" => narrow_i8_radix16(reps),
        "narrow_i8_radix36" => narrow_i8_radix36(reps),
        "narrow_u8_radix2" => narrow_u8_radix2(reps),
        "narrow_u8_radix16" => narrow_u8_radix16(reps),
        "narrow_u8_radix36" => narrow_u8_radix36(reps),
        "narrow_i16_radix2" => narrow_i16_radix2(reps),
        "narrow_i16_radix16" => narrow_i16_radix16(reps),
        "narrow_i16_radix36" => narrow_i16_radix36(reps),
        "narrow_u16_radix2" => narrow_u16_radix2(reps),
        "narrow_u16_radix16" => narrow_u16_radix16(reps),
        "narrow_u16_radix36" => narrow_u16_radix36(reps),
        "narrow_i32_radix2" => narrow_i32_radix2(reps),
        "narrow_i32_radix16" => narrow_i32_radix16(reps),
        "narrow_i32_radix36" => narrow_i32_radix36(reps),
        "narrow_u32_radix2" => narrow_u32_radix2(reps),
        "narrow_u32_radix16" => narrow_u32_radix16(reps),
        "narrow_u32_radix36" => narrow_u32_radix36(reps),
        "search_any" => search_any(reps),
        "search_last_any" => search_last_any(reps),
        "search_unicode" => search_unicode(reps),
        "search_last_unicode" => search_last_unicode(reps),
        "trim_left" => trim_left(reps),
        "trim_right" => trim_right(reps),
        "trim_edges" => trim_edges(reps),
        "split_scalars" => split_scalars(reps),
        "split_inclusive" => split_inclusive(reps),
        "split_limit" => split_limit(reps),
        "split_back_limit" => split_back_limit(reps),
        "split_if" => split_if(reps),
        "split_term" => split_term(reps),
        "reverse_scalars" => reverse_scalars(reps),
        "reverse_indices" => reverse_indices(reps),
        "advance_scalars" => advance_scalars(reps),
        "translate_bytes" => translate_bytes(reps),
        "translate_text" => translate_text(reps),
        "map_scalars" => map_scalars(reps),
        "escape_html" => escape_html(reps),
        "escape_quotes" => escape_quotes(reps),
        "escape_regex" => escape_regex(reps),
        "escape_css" => escape_css(reps),
        "escape_js" => escape_js(reps),
        "escape_url" => escape_url(reps),
        "escape_space" => escape_space(reps),
        "replace_sequence" => replace_sequence(reps),
        "unescape_html" => unescape_html(reps),
        "unquote_text" => unquote_text(reps),
        "decode_css" => decode_css(reps),
        "insert_middle" => insert_middle(reps),
        "insert_middle_short" => insert_middle_short(reps),
        "permutation_build" => permutation_build(reps),
        "draw_bounded_31" => draw_bounded_31(reps),
        "draw_bounded_63" => draw_bounded_63(reps),
        "draw_bounded_32" => draw_bounded_32(reps),
        "draw_bounded_64" => draw_bounded_64(reps),
        "clock_hour" => clock_hour(reps),
        "clock_second" => clock_second(reps),
        "calendar_fields" => calendar_fields(reps),
        "calendar_make" => calendar_make(reps),
        "ordinal_day" => ordinal_day(reps),
        "week_number" => week_number(reps),
        "duration_millis" => duration_millis(reps),
        "duration_invalid" => duration_invalid(reps),
        "stamp_format" => stamp_format(reps),
        "stamp_parse" => stamp_parse(reps),
        "stamp_binary" => stamp_binary(reps),
        "pair_add_u32" => pair_add_u32(reps),
        "pair_sub_u32" => pair_sub_u32(reps),
        "pair_mul_u32" => pair_mul_u32(reps),
        "pair_div_u32" => pair_div_u32(reps),
        "limbs_add" => limbs_add(reps),
        "limbs_sub" => limbs_sub(reps),
        "limbs_mul" => limbs_mul(reps),
        "limbs_accumulate" => limbs_accumulate(reps),
        "limbs_divide" => limbs_divide(reps),
        "limbs_left" => limbs_left(reps),
        "limbs_right" => limbs_right(reps),
        "bits_set" => bits_set(reps),
        "bits_clear" => bits_clear(reps),
        "power128_variable" => power128_variable(reps),
        "power128_seven" => power128_seven(reps),
        "power128_eight" => power128_eight(reps),
        "log128_decimal" => log128_decimal(reps),
        "log128_variable" => log128_variable(reps),
        "sqrt128" => sqrt128(reps),
        "digits128_2" => digits128_2(reps),
        "digits128_8" => digits128_8(reps),
        "digits128_16" => digits128_16(reps),
        "digits128_10" => digits128_10(reps),
        "reverse_pair" => reverse_pair(reps),
        "utf16_1byte" => utf16_1byte(reps),
        "utf16_3byte" => utf16_3byte(reps),
        "utf16_4byte" => utf16_4byte(reps),
        "decode_surrogate" => decode_surrogate(reps),
        "repair_scalar" => repair_scalar(reps),
        "first_utf8_complete" => first_utf8_complete(reps),
        "filter_tags" => filter_tags(reps),
        "filter_css" => filter_css(reps),
        "filter_srcset" => filter_srcset(reps),
        "pack_records" => pack_records(reps),
        "unpack_records" => unpack_records(reps),
        "base32_encode" => base32_encode(reps),
        "base32_decode" => base32_decode(reps),
        "buffered_read" => buffered_read(reps),
        "buffered_write" => buffered_write(reps),
        "buffered_line" => buffered_line(reps),
        "format_spaced_hex" => format_spaced_hex(reps),
        "format_dump_hex" => format_dump_hex(reps),
        "format_ip_hex" => format_ip_hex(reps),
        "media_type" => media_type(reps),
        "media_invalid" => media_invalid(reps),
        "complex_abs" => complex_abs(reps),
        "complex_phase" => complex_phase(reps),
        "complex_polar" => complex_polar(reps),
        "complex_conj" => complex_conj(reps),
        "complex_rect" => complex_rect(reps),
        "complex_cos" => complex_cos(reps),
        "complex_sin" => complex_sin(reps),
        "complex_cosh" => complex_cosh(reps),
        "complex_sinh" => complex_sinh(reps),
        "complex_tan" => complex_tan(reps),
        "complex_tanh" => complex_tanh(reps),
        "complex_log" => complex_log(reps),
        "complex_log10" => complex_log10(reps),
        "complex_exp" => complex_exp(reps),
        "complex_pow" => complex_pow(reps),
        "complex_sqrt" => complex_sqrt(reps),
        "complex_asin" => complex_asin(reps),
        "complex_acos" => complex_acos(reps),
        "complex_atan" => complex_atan(reps),
        "complex_asinh" => complex_asinh(reps),
        "complex_acosh" => complex_acosh(reps),
        "complex_atanh" => complex_atanh(reps),
        "positive_difference" => positive_difference(reps),
        "nearest_remainder" => nearest_remainder(reps),
        "decimal_power_neg" => decimal_power_neg(reps),
        "decimal_power_pos" => decimal_power_pos(reps),
        "priority_append" => priority_append(reps),
        "priority_select" => priority_select(reps),
        "priority_pop" => priority_pop(reps),
        "priority_replace" => priority_replace(reps),
        "priority_clear" => priority_clear(reps),
        "priority_clone" => priority_clone(reps),
        "linked_front" => linked_front(reps),
        "linked_cycle" => linked_cycle(reps),
        "linked_collect" => linked_collect(reps),
        "linked_mutate" => linked_mutate(reps),
        "linked_reverse" => linked_reverse(reps),
        "linked_mutate_rev" => linked_mutate_rev(reps),
        "array_map_narrow" => array_map_narrow(reps),
        "array_map_wide" => array_map_wide(reps),
        "array_map_same" => array_map_same(reps),
        "sort_cached_decimal" => sort_cached_decimal(reps),
        "paths_walk" => paths_walk(reps),
        "paths_order" => paths_order(reps),
        "paths_sort" => paths_sort(reps),
        "paths_hash" => paths_hash(reps),
        "paths_lookup" => paths_lookup(reps),
        "print_decimal_list" => print_decimal_list(reps),
        "print_exponential" => print_exponential(reps),
        "print_complex" => print_complex(reps),
        "scope_address" => scope_address(reps),
        "sha1_4096" => sha1_4096(reps),
        "sha1_8" => sha1_8(reps),
        "sha3_224" => sha3_224(reps),
        "sha3_384" => sha3_384(reps),
        "shake128" => shake128(reps),
        "shake256" => shake256(reps),
        "mask_byte_eq" => mask_byte_eq(reps),
        "mask_word_eq" => mask_word_eq(reps),
        "mask_le" => mask_le(reps),
        "mask_choose" => mask_choose(reps),
        "xor_spans" => xor_spans(reps),
        "stream_permutation" => stream_permutation(reps),
        "wire_encode_integer" => wire_encode_integer(reps),
        "wire_decode_integer" => wire_decode_integer(reps),
        "wire_encode_float" => wire_encode_float(reps),
        "wire_decode_float" => wire_decode_float(reps),
        "wire_encode_complex" => wire_encode_complex(reps),
        "wire_decode_complex" => wire_decode_complex(reps),
        "wire_encode_string" => wire_encode_string(reps),
        "wire_decode_string" => wire_decode_string(reps),
        "wire_bytes" => wire_bytes(reps),
        "wire_map" => wire_map(reps),
        "wire_roundtrip" => wire_roundtrip(reps),
        "json_record" => json_record(reps),
        "log_fields" => log_fields(reps),
        "template_text" => template_text(reps),
        "template_markup" => template_markup(reps),
        "header" => header(reps),
        "table_text" => table_text(reps),
        "mail_comment" => mail_comment(reps),
        "mail_phrase" => mail_phrase(reps),
        "mime_header" => mime_header(reps),
        "template_tokens" => template_tokens(reps),
        "word_boundary" => word_boundary(reps),
        "tab_segments" => tab_segments(reps),
        "scan_numbers" => scan_numbers(reps),
        "json_numeric" => json_numeric(reps),
        "decimal_text" => decimal_text(reps),
        "bounded_stream" => bounded_stream(reps),
        "reuse_fields" => reuse_fields(reps),
        "bessel_j0" => bessel_j0(reps),
        "bessel_j1" => bessel_j1(reps),
        "bessel_jn" => bessel_jn(reps),
        "bessel_y0" => bessel_y0(reps),
        "bessel_y1" => bessel_y1(reps),
        "bessel_yn" => bessel_yn(reps),
        "special_erf" => special_erf(reps),
        "special_erfc" => special_erfc(reps),
        "special_erfinv" => special_erfinv(reps),
        "special_erfcinv" => special_erfcinv(reps),
        "special_gamma" => special_gamma(reps),
        "special_lgamma" => special_lgamma(reps),
        "sample_float32" => sample_float32(reps),
        "sample_normfloat64" => sample_normfloat64(reps),
        "sample_expfloat64" => sample_expfloat64(reps),
        "sample_bytes" => sample_bytes(reps),
        "compare_rationals" => compare_rationals(reps),
        "decimal_precision" => decimal_precision(reps),
        "fibonacci_limbs" => fibonacci_limbs(reps),
        "binomial_limbs" => binomial_limbs(reps),
        "replace_range" => replace_range(reps),
        "remove_class" => remove_class(reps),
        "alphabet_inverse" => alphabet_inverse(reps),
        "seeded_bytes" => seeded_bytes(reps),
        "seeded_comparable" => seeded_comparable(reps),
        "address_adjacent" => address_adjacent(reps),
        "address_binary" => address_binary(reps),
        "suffix_archive" => suffix_archive(reps),
        "address_expanded" => address_expanded(reps),
        "oid_decimal" => oid_decimal(reps),
        "class_render" => class_render(reps),
        "oid_roundtrip" => oid_roundtrip(reps),
        "der_integer_write" => der_integer_write(reps),
        "der_integer_read" => der_integer_read(reps),
        "write_queue" => write_queue(reps),
        "open_streams" => open_streams(reps),
        "drain_streams" => drain_streams(reps),
        "open_priority_1" => open_priority_1(reps),
        "drain_priority_1" => drain_priority_1(reps),
        "open_priority_8" => open_priority_8(reps),
        "drain_priority_8" => drain_priority_8(reps),
        "index_lzw" => index_lzw(reps),
        "palette_lzw" => palette_lzw(reps),
        "cosine_forward" => cosine_forward(reps),
        "cosine_inverse" => cosine_inverse(reps),
        "suffix_order" => suffix_order(reps),
        "mime_lookup" => mime_lookup(reps),
        "extension_lookup" => extension_lookup(reps),
        "simple_fold_ascii" => simple_fold_ascii(reps),
        "mantissa_add" => mantissa_add(reps),
        "mantissa_sub" => mantissa_sub(reps),
        "decimal_limbs" => decimal_limbs(reps),
        "fraction_digits" => fraction_digits(reps),
        "parse_hex_float" => parse_hex_float(reps),
        "decimal_exponent_10" => decimal_exponent_10(reps),
        "decimal_exponent_100" => decimal_exponent_100(reps),
        "local_paths" => local_paths(reps),
        "mapped_octets" => mapped_octets(reps),
        "draw_blocks" => draw_blocks(reps),
        "draw_stream" => draw_stream(reps),
        "draw_octets" => draw_octets(reps),
        "draw_state" => draw_state(reps),
        "draw_state_consume" => draw_state_consume(reps),
        "mod_inverse" => mod_inverse(reps),
        "residue_3mod4" => residue_3mod4(reps),
        "residue_tonelli" => residue_tonelli(reps),
        "residue_5mod8" => residue_5mod8(reps),
        "probable_prime" => probable_prime(reps),
        "hilbert_product" => hilbert_product(reps),
        "derive_md5" => derive_md5(reps),
        "derive_sha1" => derive_sha1(reps),
        "derive_iterated_sha1" => derive_iterated_sha1(reps),
        "derive_sha256" => derive_sha256(reps),
        "derive_iterated_sha256" => derive_iterated_sha256(reps),
        "derive_sha512" => derive_sha512(reps),
        "expand_block_key" => expand_block_key(reps),
        "block_forward" => block_forward(reps),
        "block_inverse" => block_inverse(reps),
        "chain_forward" => chain_forward(reps),
        "chain_inverse" => chain_inverse(reps),
        "counter_stream" => counter_stream(reps),
        "auto_close_breaks" => auto_close_breaks(reps),
        "stored_runs" => stored_runs(reps),
        "decode_sort_block" => decode_sort_block(reps),
        _ => std::process::exit(2),
    };
    println!("{name}\t{}\t{digest:016x}", ns * 1000 / units as u128);
}
