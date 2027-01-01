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

const KERNELS: &[(&str, usize)] = &[
    ("unstable_even_u32", 959),
    ("unstable_none_u32", 889),
    ("unstable_quarter_u32", 1114),
    ("unstable_even_u16_short", 65942),
    ("unstable_even_u16", 467),
    ("unstable_even_u32_short", 43487),
    ("unstable_even_u64_short", 50863),
    ("unstable_even_u64", 635),
    ("unstable_even_u8_short", 60189),
    ("unstable_even_u8", 972),
    ("unstable_whole_u32", 1429),
    ("unstable_whole_u16_short", 76090),
    ("unstable_whole_u16", 1416),
    ("unstable_whole_u32_short", 73825),
    ("unstable_whole_u64_short", 84051),
    ("unstable_whole_u64", 1413),
    ("unstable_whole_u8_short", 79760),
    ("unstable_whole_u8", 1145),
    ("ring_half_linear_short", 27017),
    ("ring_half_linear", 267),
    ("ring_half_wrapped_short", 29601),
    ("ring_half_wrapped", 302),
    ("ring_odd_linear_short", 26269),
    ("ring_odd_linear", 261),
    ("ring_odd_wrapped_short", 28622),
    ("ring_odd_wrapped", 266),
    ("ring_rand50_linear_short", 27195),
    ("ring_rand50_linear", 199),
    ("ring_rand50_wrapped_short", 25339),
    ("ring_rand50_wrapped", 199),
    ("ring_whole_linear_short", 48129),
    ("ring_whole_linear", 527),
    ("ring_whole_wrapped_short", 47841),
    ("ring_whole_wrapped", 556),
    ("collect_even_u32", 373),
    ("collect_even_u32_short", 65064),
    ("ring_extend", 714),
    ("ring_append", 678),
    ("rotate_u64_one", 2632),
    ("rotate_big_odd", 447),
    ("rotate_u8_odd", 1354),
    ("rotate_strings_odd", 777),
    ("rotate_u64_odd", 2588),
    ("rotate_u64_half", 2517),
    ("rotate_u64_one_short", 76800),
    ("rotate_u64_half_short", 80128),
    ("rotate_u64_odd_short", 76220),
    ("rotate_rgb_odd", 763),
    ("swap_blocks_4x_short", 43539),
    ("swap_blocks_4x", 625),
    ("swap_blocks_5x_short", 28311),
    ("swap_blocks_5x", 334),
    ("swap_blocks_rgb_short", 35777),
    ("swap_blocks_rgb", 448),
    ("swap_blocks_u8_short", 65630),
    ("swap_blocks_u8", 915),
    ("swap_blocks_u64_short", 71454),
    ("swap_blocks_u64", 1171),
    ("write_indices", 33908),
    ("count_filter_4byte", 293),
    ("count_iter_4byte", 400),
    ("count_manual_4byte", 400),
    ("count_filter_4byte_short", 47576),
    ("count_iter_4byte_short", 66376),
    ("count_manual_4byte_short", 69068),
    ("count_filter_1byte", 1186),
    ("count_iter_1byte", 936),
    ("count_manual_1byte", 1308),
    ("count_filter_1byte_short", 100048),
    ("count_iter_1byte_short", 96080),
    ("count_manual_1byte_short", 111250),
    ("count_filter_2byte", 569),
    ("count_iter_2byte", 719),
    ("count_manual_2byte", 922),
    ("count_filter_2byte_short", 80293),
    ("count_iter_2byte_short", 90936),
    ("count_manual_2byte_short", 103391),
    ("count_filter_3byte", 399),
    ("count_iter_3byte", 399),
    ("count_manual_3byte", 412),
    ("count_filter_3byte_short", 54070),
    ("count_iter_3byte_short", 65534),
    ("count_manual_3byte_short", 67604),
    ("decode_mixed", 2347),
    ("check_control", 1102),
    ("check_graphic", 1541),
    ("check_lowercase", 1655),
    ("check_uppercase", 1783),
    ("check_punctuation", 1347),
    ("ascii_words", 14112),
    ("ascii_unrolled", 19849),
    ("ascii_words_offset", 13951),
    ("ascii_unrolled_offset", 13951),
    ("upper_table", 1906),
    ("upper_subtract", 930),
    ("upper_and", 930),
    ("upper_mask", 937),
    ("upper_lookup_mask", 1871),
    ("upper_packed32", 2439),
    ("upper_packed64", 5450),
    ("constant_div_u32", 865),
    ("constant_mod_u32", 930),
    ("transpose_plain", 833),
    ("transpose_blocked", 1019),
    ("dot_f32", 578),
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
        _ => std::process::exit(2),
    };
    println!("{name}\t{}\t{digest:016x}", ns * 1000 / units as u128);
}
