use num_bigint::BigInt;
use num_traits::{Signed, ToPrimitive};
use std::fs::File;
use std::io::{BufWriter, Write};

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let x = self.0;
        let x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }

    fn signed(&mut self, bits: u32) -> i128 {
        let v = (self.next() as u128) << 64 | self.next() as u128;
        let magnitude = ((v & ((1 << bits) - 1)) | (1 << (bits - 1))) as i128;
        if v >> 127 != 0 {
            -magnitude
        } else {
            magnitude
        }
    }
}

fn fixed(n: i128, scale: u32) -> String {
    let sign = if n < 0 { "-" } else { "" };
    let mut digits = format!("{:0width$}", n.unsigned_abs(), width = 1 + scale as usize);
    if scale > 0 {
        digits.insert(digits.len() - scale as usize, '.');
    }
    format!("{sign}{digits}")
}

fn result(n: BigInt, scale: u32) -> String {
    match n.to_i128() {
        Some(i) if scale <= 38 => fixed(i, scale),
        _ => "Overflow".into(),
    }
}

fn ten(scale: u32) -> BigInt {
    BigInt::from(10).pow(scale)
}

fn rounded(n: &BigInt, d: &BigInt, scale: u32, mode: usize) -> String {
    let negative = n.is_negative() != d.is_negative();
    let n = n.abs();
    let d = d.abs();
    let mut q = &n / &d;
    let r = n % &d;
    if r != BigInt::ZERO {
        let twice = r * 2u8;
        let increment = match mode {
            0 => twice > d || (twice == d && q.bit(0)),
            1 => twice >= d,
            2 => twice > d,
            3 => !negative,
            4 => negative,
            5 => true,
            6 => false,
            _ => unreachable!(),
        };
        if increment {
            q += 1;
        }
    }
    result(if negative { -q } else { q }, scale)
}

fn sample(rng: &mut SplitMix64, wide: bool, i: usize) -> (i128, u32, i128, u32, u32) {
    let s = rng.next() as u32;
    let t = rng.next() as u32;
    let r = rng.next() as u32;
    if wide {
        return match i {
            0 => (i128::MIN, 38, i128::MAX, 38, 38),
            1 => (i128::MAX, 0, i128::MIN, 0, 0),
            _ if i % 4 == 0 => (rng.signed(104), s % 28, rng.signed(23), t % 11, r % 39),
            _ if i % 4 == 1 => (rng.signed(125), 38, rng.signed(122), 37, r % 39),
            _ => (rng.signed(127), s % 39, rng.signed(127), t % 39, r % 39),
        };
    }
    match i % 8 {
        0 => (rng.signed(47), s % 13, rng.signed(47), t % 13, r % 10),
        1 => (rng.signed(72), 10 + s % 6, rng.signed(21), t % 10, r % 7),
        2 => (rng.signed(10), 0, rng.signed(85), 8 + t % 16, r % 12),
        3 => (
            rng.signed(96) / 10 * 9,
            1 + s % 27,
            rng.signed(1),
            0,
            r % (2 + s % 27),
        ),
        4 => (rng.signed(44) * 10 + 5, 1, rng.signed(1), 0, 0),
        5 => (rng.signed(48), s % 15, rng.signed(46), t % 15, r % 10),
        6 => (
            rng.signed(90),
            3 + s % 5,
            rng.signed(85),
            2 + s % 5,
            r % (4 + s % 5),
        ),
        _ => (rng.signed(92) / 6 * 6, 28, rng.signed(2), 0, r % 29),
    }
}

fn main() {
    let mut rng = SplitMix64(0x44454331);
    for (name, count) in [("shared", 65536), ("wide", 16384)] {
        let mut input = BufWriter::new(File::create(format!("{name}.tsv")).unwrap());
        let mut output = BufWriter::new(File::create(format!("{name}.expected")).unwrap());
        for i in 0..count {
            let (a, s, b, t, target) = sample(&mut rng, name == "wide", i);
            let x = fixed(a, s);
            let y = fixed(b, t);
            writeln!(input, "{x}\t{y}\t{target}\t{}", i % 7).unwrap();
            let scale = s.max(t);
            let left = ten(scale - s) * a;
            let right = ten(scale - t) * b;
            let sum = result(&left + &right, scale);
            let diff = result(&left - &right, scale);
            let product = result(BigInt::from(a) * b, s + t);
            let cmp = left.cmp(&right) as i8;
            let parts = |v: i128| {
                format!(
                    "{}:{}:{}",
                    v < 0,
                    v.unsigned_abs() >> 64,
                    v.unsigned_abs() as u64
                )
            };
            let ac = parts(a);
            let bc = parts(b);
            write!(
                output,
                "{x}\t{ac}\t{s}\t{y}\t{bc}\t{t}\t{sum}\t{diff}\t{product}\t{cmp}"
            )
            .unwrap();
            let scaled = ten(target) * a;
            let numerator = &scaled * ten(t);
            let denominator = ten(s) * b;
            for mode in 0..7 {
                let div = rounded(&numerator, &denominator, target, mode);
                let rescale = rounded(&scaled, &ten(s), target, mode);
                write!(output, "\t{div}\t{rescale}").unwrap();
            }
            writeln!(output).unwrap();
        }
        input.flush().unwrap();
        output.flush().unwrap();
    }
}
