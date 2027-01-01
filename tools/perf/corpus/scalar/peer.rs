#![allow(unused_variables)]

use std::time::Instant;

#[inline(never)]
fn signed_divide_unit(x: u32, y: u32) -> u32 {
    let value: u32 = { ((x as i32) / 1) as u32 };
    value ^ y.rotate_left(3)
}

#[inline(never)]
fn signed_divide_constant(x: u32, y: u32) -> u32 {
    ((x as i32) / 37) as u32
}

#[inline(never)]
fn signed_divide_power(x: u32, y: u32) -> u32 {
    ((x as i32) / 32) as u32
}

#[inline(never)]
fn signed_divide_variable(x: u32, y: u32) -> u32 {
    ((x as i32) / (((y >> 1) | 1) as i32)) as u32
}

#[inline(never)]
fn signed_remainder_unit(x: u32, y: u32) -> u32 {
    let value: u32 = { ((x as i32) % 1) as u32 };
    value ^ y.rotate_left(3)
}

#[inline(never)]
fn signed_remainder_constant(x: u32, y: u32) -> u32 {
    ((x as i32) % 37) as u32
}

#[inline(never)]
fn signed_remainder_power(x: u32, y: u32) -> u32 {
    ((x as i32) % 32) as u32
}

#[inline(never)]
fn signed_remainder_variable(x: u32, y: u32) -> u32 {
    ((x as i32) % (((y >> 1) | 1) as i32)) as u32
}

#[inline(never)]
fn unsigned_divide_unit(x: u32, y: u32) -> u32 {
    let value: u32 = { x / 1 };
    value ^ y.rotate_left(3)
}

#[inline(never)]
fn unsigned_divide_constant(x: u32, y: u32) -> u32 {
    x / 37
}

#[inline(never)]
fn unsigned_divide_power(x: u32, y: u32) -> u32 {
    x / 32
}

#[inline(never)]
fn unsigned_divide_variable(x: u32, y: u32) -> u32 {
    x / (y | 1)
}

#[inline(never)]
fn unsigned_remainder_constant(x: u32, y: u32) -> u32 {
    x % 37
}

#[inline(never)]
fn unsigned_remainder_power(x: u32, y: u32) -> u32 {
    x % 32
}

#[inline(never)]
fn unsigned_remainder_variable(x: u32, y: u32) -> u32 {
    x % (y | 1)
}

#[inline(never)]
fn divisible(x: u32, y: u32) -> u32 {
    if x % 37 == 0 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn divisible_signed(x: u32, y: u32) -> u32 {
    if (x as i32) % 37 == 0 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn quotient_remainder(x: u32, y: u32) -> u32 {
    (x / 37) ^ (x % 37)
}

#[inline(never)]
fn flag_choice(x: u32, y: u32) -> u32 {
    if x & 1 == 0 {
        19
    } else {
        53
    }
}

#[inline(never)]
fn compare_choice(x: u32, y: u32) -> u32 {
    if x < y {
        17
    } else {
        41
    }
}

#[inline(never)]
fn choice_chain(x: u32, y: u32) -> u32 {
    if x < y {
        1
    } else if x == y {
        2
    } else {
        3
    }
}

#[inline(never)]
fn both_limits(x: u32, y: u32) -> u32 {
    if x >= 1073741824 && x < 3221225472 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn either_limit(x: u32, y: u32) -> u32 {
    if x < 1073741824 || x >= 3221225472 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn exclusive_limits(x: u32, y: u32) -> u32 {
    if (x < 1073741824) != (x < 3221225472) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn equal_word(x: u32, y: u32) -> u32 {
    if (x & 255) == (y & 255) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn equalities(x: u32, y: u32) -> u32 {
    if (x & 255) == 7 || (x & 255) == 39 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn unsigned_order(x: u32, y: u32) -> u32 {
    if x < y {
        1
    } else {
        0
    }
}

#[inline(never)]
fn boolean_word(x: u32, y: u32) -> u32 {
    if x > 2147483647 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn boolean_mask(x: u32, y: u32) -> u32 {
    if x < y {
        0xffffffff
    } else {
        0
    }
}

#[inline(never)]
fn lower_word(x: u32, y: u32) -> u32 {
    if x < y {
        x
    } else {
        y
    }
}

#[inline(never)]
fn higher_word(x: u32, y: u32) -> u32 {
    if x > y {
        x
    } else {
        y
    }
}

#[inline(never)]
fn guard_return(x: u32, y: u32) -> u32 {
    if x == 0 {
        return y;
    }
    x
}

#[inline(never)]
fn nested_guard(x: u32, y: u32) -> u32 {
    if x < y {
        if x == y {
            return 7;
        }
        return x;
    }
    y
}

#[inline(never)]
fn range_chain(x: u32, y: u32) -> u32 {
    if x < 100 {
        return 0;
    }
    if x < 50 {
        return 1;
    }
    if x < 200 {
        return 2;
    }
    3
}

#[inline(never)]
fn guarded_choice(x: u32, y: u32) -> u32 {
    if x < y {
        return x;
    }
    if x >= y {
        y
    } else {
        0
    }
}

#[inline(never)]
fn implied_limit(x: u32, y: u32) -> u32 {
    if x >= y {
        return 0;
    }
    if x <= y {
        x
    } else {
        y
    }
}

#[inline(never)]
fn offset_limit(x: u32, y: u32) -> u32 {
    if x >= 65536 {
        return 0;
    }
    if x + 17 <= 65552 {
        x + 17
    } else {
        y
    }
}

#[inline(never)]
fn thread_guard(x: u32, y: u32) -> u32 {
    if x & 1 == 0 {
        if x & 1 != 0 {
            return 0;
        }
        return y;
    }
    x
}

#[inline(never)]
fn thread_phi(x: u32, y: u32) -> u32 {
    let v = if x < y { 0u32 } else { x };
    if v == 0 {
        y
    } else {
        x
    }
}

#[inline(never)]
fn index_order(x: u32, y: u32) -> u32 {
    if (x & 1023) + 1 <= (y & 1023) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn choose_masked(x: u32, y: u32) -> u32 {
    if x < y {
        x & 255
    } else {
        y
    }
}

#[inline(never)]
fn switch_pair(x: u32, y: u32) -> u32 {
    match x & 3 {
        0 => y,
        1 => 9,
        _ => 17,
    }
}

#[inline(never)]
fn switch_lookup(x: u32, y: u32) -> u32 {
    match x & 7 {
        0 => 57,
        1 => 34,
        2 => 6,
        3 => 81,
        4 => 23,
        5 => 44,
        _ => y,
    }
}

#[inline(never)]
fn choose_sum(x: u32, y: u32) -> u32 {
    if x < y {
        x.wrapping_add(y)
    } else {
        y
    }
}

#[inline(never)]
fn choose_difference(x: u32, y: u32) -> u32 {
    if x < y {
        x.wrapping_sub(y)
    } else {
        y
    }
}

#[inline(never)]
fn choose_product(x: u32, y: u32) -> u32 {
    if x < y {
        x.wrapping_mul(y)
    } else {
        y
    }
}

#[inline(never)]
fn signed_order(x: u32, y: u32) -> u32 {
    if (x as i32) < (y as i32) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn signed_min(x: u32, y: u32) -> u32 {
    if (x as i32) < (y as i32) {
        x
    } else {
        y
    }
}

#[inline(never)]
fn signed_max(x: u32, y: u32) -> u32 {
    if (x as i32) < (y as i32) {
        y
    } else {
        x
    }
}

#[inline(never)]
fn high_zeroes(x: u32, y: u32) -> u32 {
    x.leading_zeros()
}

#[inline(never)]
fn high_zeroes_test(x: u32, y: u32) -> u32 {
    if x.leading_zeros() == 1 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn high_zeroes_pair(x: u32, y: u32) -> u32 {
    x.leading_zeros() ^ y.leading_zeros()
}

#[inline(never)]
fn low_zeroes(x: u32, y: u32) -> u32 {
    x.trailing_zeros()
}

#[inline(never)]
fn low_zeroes_test(x: u32, y: u32) -> u32 {
    if x.trailing_zeros() == 1 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn low_zeroes_pair(x: u32, y: u32) -> u32 {
    x.trailing_zeros() ^ y.trailing_zeros()
}

#[inline(never)]
fn bit_count(x: u32, y: u32) -> u32 {
    x.count_ones()
}

#[inline(never)]
fn bit_count_test(x: u32, y: u32) -> u32 {
    if x.count_ones() == 16 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn bit_count_pair(x: u32, y: u32) -> u32 {
    x.count_ones() ^ y.count_ones()
}

#[inline(never)]
fn reverse_bits(x: u32, y: u32) -> u32 {
    x.reverse_bits()
}

#[inline(never)]
fn reverse_bits_test(x: u32, y: u32) -> u32 {
    if x.reverse_bits() < 2147483648 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn reverse_bits_pair(x: u32, y: u32) -> u32 {
    x.reverse_bits() ^ y.reverse_bits()
}

#[inline(never)]
fn reverse_bytes(x: u32, y: u32) -> u32 {
    x.swap_bytes()
}

#[inline(never)]
fn reverse_bytes_test(x: u32, y: u32) -> u32 {
    if x.swap_bytes() < 2147483648 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn reverse_bytes_pair(x: u32, y: u32) -> u32 {
    x.swap_bytes() ^ y.swap_bytes()
}

#[inline(never)]
fn rotate_parts(x: u32, y: u32) -> u32 {
    (x << 13) | (x >> 19)
}

#[inline(never)]
fn funnel_left(x: u32, y: u32) -> u32 {
    (x << 7) | (y >> 25)
}

#[inline(never)]
fn funnel_right(x: u32, y: u32) -> u32 {
    (x >> 7) | (y << 25)
}

#[inline(never)]
fn clear_low_bit(x: u32, y: u32) -> u32 {
    x & x.wrapping_sub(1)
}

#[inline(never)]
fn and_not(x: u32, y: u32) -> u32 {
    x & !y
}

#[inline(never)]
fn or_not(x: u32, y: u32) -> u32 {
    x | !y
}

#[inline(never)]
fn magnitude(x: u32, y: u32) -> u32 {
    (x as i32).wrapping_abs() as u32
}

#[inline(never)]
fn saturate_add(x: u32, y: u32) -> u32 {
    x.saturating_add(y)
}

#[inline(never)]
fn saturate_signed_add(x: u32, y: u32) -> u32 {
    (x as i32).saturating_add(y as i32) as u32
}

#[inline(never)]
fn saturate_sub(x: u32, y: u32) -> u32 {
    x.saturating_sub(y)
}

#[inline(never)]
fn saturate_signed_sub(x: u32, y: u32) -> u32 {
    (x as i32).saturating_sub(y as i32) as u32
}

#[inline(never)]
fn add_carry(x: u32, y: u32) -> u32 {
    x.checked_add(y).is_none() as u32
}

#[inline(never)]
fn subtract_borrow(x: u32, y: u32) -> u32 {
    x.checked_sub(y).is_none() as u32
}

#[inline(never)]
fn multiply_overflow(x: u32, y: u32) -> u32 {
    x.checked_mul(y).is_none() as u32
}

#[inline(never)]
fn signed_add_check(x: u32, y: u32) -> u32 {
    (x as i32).checked_add(y as i32).is_none() as u32
}

#[inline(never)]
fn float_equal(x: u32, y: u32) -> u32 {
    let a = f32::from_bits((x & 0x800000ff) | 0x3f800000);
    let b = f32::from_bits((y & 0x800000ff) | 0x3f800000);
    if a == b {
        1
    } else {
        0
    }
}

#[inline(never)]
fn ordered_choice(x: u32, y: u32) -> u32 {
    let a = f32::from_bits((x & 0x807fffff) | 0x3f800000);
    let b = f32::from_bits((y & 0x807fffff) | 0x3f800000);
    (if a < b { a } else { b }).to_bits()
}

#[inline(never)]
fn double_negation(x: u32, y: u32) -> u32 {
    let a = f32::from_bits((x & 0x807fffff) | 0x3f800000);
    (-(-a)).to_bits()
}

#[inline(never)]
fn abs_negated(x: u32, y: u32) -> u32 {
    let a = f32::from_bits((x & 0x807fffff) | 0x3f800000);
    (-a).abs().to_bits()
}

#[inline(never)]
fn multiply_add(x: u32, y: u32) -> u32 {
    let a = f32::from_bits((x & 0x807fffff) | 0x3f800000);
    let b = f32::from_bits((y & 0x807fffff) | 0x3f800000);
    (a * b + a).to_bits()
}

#[inline(never)]
fn float_roundtrip(x: u32, y: u32) -> u32 {
    let a = f32::from_bits((x & 0x807fffff) | 0x3f800000);
    (a as f64 as f32).to_bits()
}

fn accumulate(n: u32, total: u32) -> u32 {
    if n == 0 {
        return total;
    }
    accumulate(n - 1, total.wrapping_add(n))
}

#[inline(never)]
fn tail_sum(x: u32, y: u32) -> u32 {
    accumulate(x & 31, y)
}

#[inline(never)]
fn tail_forward(x: u32, y: u32) -> u32 {
    accumulate(x & 7, y)
}

#[inline(never)]
fn count_to_limit(x: u32, y: u32) -> u32 {
    let mut sum = 0u32;
    for i in 0u32..(x & 31) {
        sum = sum.wrapping_add(i);
    }
    sum
}

#[inline(never)]
fn scaled_counter(x: u32, y: u32) -> u32 {
    let mut sum = 0u32;
    for i in 0u32..(x & 31) {
        sum = sum.wrapping_add(i.wrapping_mul(y));
    }
    sum
}

#[inline(never)]
fn invariant_quotient(x: u32, y: u32) -> u32 {
    let mut sum = 0u32;
    for i in 0u32..(x & 31) {
        sum = sum.wrapping_add(i ^ (y / 37));
    }
    sum
}

#[inline(never)]
fn descending_count(x: u32, y: u32) -> u32 {
    let mut i = x & 31;
    let mut sum = y;
    while i > 0 {
        sum = sum.wrapping_add(i);
        i -= 1;
    }
    sum
}

#[inline(never)]
fn overwrite(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let i: usize = (x & 63) as usize;
    a[i] = x;
    a[i] = y;
    a[i]
}

#[inline(never)]
fn conditional_overwrite(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let i: usize = (x & 63) as usize;
    a[i] = x;
    if y & 1 == 0 {
        a[i] = y
    }
    a[i]
}

#[inline(never)]
fn store_forward(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let i: usize = (x & 63) as usize;
    a[i] = y;
    a[i] ^ x
}

#[inline(never)]
fn write_back(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let i: usize = (x & 63) as usize;
    let v = a[i];
    a[i] = v;
    v ^ y
}

#[inline(never)]
fn repeat_read(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let i: usize = (x & 63) as usize;
    let v = a[i];
    u32::wrapping_add(v, a[i])
}

#[inline(never)]
fn partial_read(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let i: usize = (x & 63) as usize;
    let v = if y & 1 == 0 { a[i] } else { y };
    u32::wrapping_add(v, a[i])
}

#[inline(never)]
fn adjacent_loads(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let i: usize = (x & 63) as usize;
    u32::wrapping_add(a[i], a[i + 1])
}

#[inline(never)]
fn join_bytes(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let i: usize = (x & 63) as usize;
    (a[i] & 255) | ((a[i + 1] & 255) << 8)
}

#[inline(never)]
fn guarded_store(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let i: usize = (x & 63) as usize;
    if y & 1 != 0 {
        a[i] = y
    }
    a[i]
}

#[inline(never)]
fn guarded_load(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let i = (x & 255) as usize;
    if i < a.len() {
        a[i]
    } else {
        y
    }
}

#[inline(never)]
fn overwrite_block(x: u32, y: u32, a: &mut [u32]) -> u32 {
    for i in 0usize..16 {
        a[i] = x
    }
    for i in 0usize..16 {
        a[i] = y
    }
    a[(x & 63) as usize & 15]
}

#[inline(never)]
fn cursor_sum(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let mut sum = 0u32;
    for i in 0usize..(x & 31) as usize {
        sum = u32::wrapping_add(sum, a[i]);
    }
    sum
}

#[inline(never)]
fn invariant_read(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let mut sum = 0u32;
    for i in 0usize..(x & 31) as usize {
        sum = u32::wrapping_add(sum, a[63] ^ i as u32);
    }
    sum
}

#[inline(never)]
fn scaled_index(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let mut sum = 0u32;
    for i in 0usize..(x & 31) as usize {
        sum = u32::wrapping_add(sum, a[i * 3]);
    }
    sum
}

#[inline(never)]
fn cursor_write(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let mut sum = 0u32;
    for i in 0usize..(x & 31) as usize {
        a[i] = y ^ i as u32;
        sum = u32::wrapping_add(sum, a[i]);
    }
    sum
}

#[inline(never)]
fn promote_slot(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let mut sum = 0u32;
    for i in 0usize..(x & 31) as usize {
        a[63] = u32::wrapping_add(a[63], i as u32);
        sum = a[63];
    }
    sum
}

#[inline(never)]
fn stop_at_match(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let mut sum = 0u32;
    for i in 0usize..(x & 31) as usize {
        if a[i] & 15 == y & 15 {
            return sum;
        }
        sum = u32::wrapping_add(sum, a[i]);
    }
    sum
}

#[inline(never)]
fn loop_overwrite(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let mut sum = 0u32;
    for i in 0usize..(x & 31) as usize {
        a[i] = x;
        a[i] = y ^ i as u32;
        sum = u32::wrapping_add(sum, a[i]);
    }
    sum
}

#[inline(never)]
fn wide_index(x: u32, y: u32, a: &mut [u32]) -> u32 {
    let mut sum = 0u32;
    for i in 0u32..(x & 31) {
        sum = u32::wrapping_add(sum, a[i as usize]);
    }
    sum
}

#[inline(never)]
fn add_compare(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_add(23);
    if v < 32768 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn add_literal(x: u32, y: u32) -> u32 {
    x.wrapping_add(23)
}

#[inline(never)]
fn add_self(x: u32, y: u32) -> u32 {
    x.wrapping_add(x)
}

#[inline(never)]
fn add_then_add(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_add(23);
    v.wrapping_add(11)
}

#[inline(never)]
fn add_then_and(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_add(23);
    v & 0x33
}

#[inline(never)]
fn add_then_ashr(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_add(23);
    ((v as i32) >> 7) as u32
}

#[inline(never)]
fn add_then_lshr(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_add(23);
    v >> 7
}

#[inline(never)]
fn add_then_mul(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_add(23);
    v.wrapping_mul(11)
}

#[inline(never)]
fn add_then_or(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_add(23);
    v | 0x33
}

#[inline(never)]
fn add_then_shl(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_add(23);
    v.wrapping_shl(7)
}

#[inline(never)]
fn add_then_sub(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_add(23);
    v.wrapping_sub(11)
}

#[inline(never)]
fn add_then_xor(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_add(23);
    v ^ 0x33
}

#[inline(never)]
fn and_compare(x: u32, y: u32) -> u32 {
    let v: u32 = x & 0xfff0;
    if v < 64 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn and_literal(x: u32, y: u32) -> u32 {
    x & 0xfff0
}

#[inline(never)]
fn and_self(x: u32, y: u32) -> u32 {
    let value: u32 = { x & x };
    value ^ y.rotate_left(3)
}

#[inline(never)]
fn and_then_add(x: u32, y: u32) -> u32 {
    let v: u32 = x & 0xfff0;
    v.wrapping_add(11)
}

#[inline(never)]
fn and_then_and(x: u32, y: u32) -> u32 {
    let v: u32 = x & 0xfff0;
    v & 0x33
}

#[inline(never)]
fn and_then_ashr(x: u32, y: u32) -> u32 {
    let v: u32 = x & 0xfff0;
    ((v as i32) >> 7) as u32
}

#[inline(never)]
fn and_then_lshr(x: u32, y: u32) -> u32 {
    let v: u32 = x & 0xfff0;
    v >> 7
}

#[inline(never)]
fn and_then_mul(x: u32, y: u32) -> u32 {
    let v: u32 = x & 0xfff0;
    v.wrapping_mul(11)
}

#[inline(never)]
fn and_then_or(x: u32, y: u32) -> u32 {
    let v: u32 = x & 0xfff0;
    v | 0x33
}

#[inline(never)]
fn and_then_shl(x: u32, y: u32) -> u32 {
    let v: u32 = x & 0xfff0;
    v.wrapping_shl(7)
}

#[inline(never)]
fn and_then_sub(x: u32, y: u32) -> u32 {
    let v: u32 = x & 0xfff0;
    v.wrapping_sub(11)
}

#[inline(never)]
fn and_then_xor(x: u32, y: u32) -> u32 {
    let v: u32 = x & 0xfff0;
    v ^ 0x33
}

#[inline(never)]
fn ashr_compare(x: u32, y: u32) -> u32 {
    let v: u32 = ((x as i32) >> 7) as u32;
    if v < 32768 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn ashr_literal(x: u32, y: u32) -> u32 {
    ((x as i32) >> 7) as u32
}

#[inline(never)]
fn ashr_then_add(x: u32, y: u32) -> u32 {
    let v: u32 = ((x as i32) >> 7) as u32;
    v.wrapping_add(11)
}

#[inline(never)]
fn ashr_then_and(x: u32, y: u32) -> u32 {
    let v: u32 = ((x as i32) >> 7) as u32;
    v & 0x33
}

#[inline(never)]
fn ashr_then_ashr(x: u32, y: u32) -> u32 {
    let v: u32 = ((x as i32) >> 7) as u32;
    ((v as i32) >> 7) as u32
}

#[inline(never)]
fn ashr_then_lshr(x: u32, y: u32) -> u32 {
    let v: u32 = ((x as i32) >> 7) as u32;
    v >> 7
}

#[inline(never)]
fn ashr_then_mul(x: u32, y: u32) -> u32 {
    let v: u32 = ((x as i32) >> 7) as u32;
    v.wrapping_mul(11)
}

#[inline(never)]
fn ashr_then_or(x: u32, y: u32) -> u32 {
    let v: u32 = ((x as i32) >> 7) as u32;
    v | 0x33
}

#[inline(never)]
fn ashr_then_shl(x: u32, y: u32) -> u32 {
    let v: u32 = ((x as i32) >> 7) as u32;
    v.wrapping_shl(7)
}

#[inline(never)]
fn ashr_then_sub(x: u32, y: u32) -> u32 {
    let v: u32 = ((x as i32) >> 7) as u32;
    v.wrapping_sub(11)
}

#[inline(never)]
fn ashr_then_xor(x: u32, y: u32) -> u32 {
    let v: u32 = ((x as i32) >> 7) as u32;
    v ^ 0x33
}

#[inline(never)]
fn branch_add(x: u32, y: u32) -> u32 {
    if x < y {
        x.wrapping_add(y)
    } else {
        x
    }
}

#[inline(never)]
fn branch_and(x: u32, y: u32) -> u32 {
    if x < y {
        x & y
    } else {
        x
    }
}

#[inline(never)]
fn branch_lshr(x: u32, y: u32) -> u32 {
    if x < y {
        x >> 5
    } else {
        x
    }
}

#[inline(never)]
fn branch_mul(x: u32, y: u32) -> u32 {
    if x < y {
        x.wrapping_mul(y)
    } else {
        x
    }
}

#[inline(never)]
fn branch_or(x: u32, y: u32) -> u32 {
    if x < y {
        x | y
    } else {
        x
    }
}

#[inline(never)]
fn branch_shl(x: u32, y: u32) -> u32 {
    if x < y {
        x.wrapping_shl(5)
    } else {
        x
    }
}

#[inline(never)]
fn branch_sub(x: u32, y: u32) -> u32 {
    if x < y {
        x.wrapping_sub(y)
    } else {
        x
    }
}

#[inline(never)]
fn branch_xor(x: u32, y: u32) -> u32 {
    if x < y {
        x ^ y
    } else {
        x
    }
}

#[inline(never)]
fn commuted_add(x: u32, y: u32) -> u32 {
    let a = x.wrapping_add(y);
    let b = y.wrapping_add(x);
    a.wrapping_add(b)
}

#[inline(never)]
fn commuted_xor(x: u32, y: u32) -> u32 {
    let a = x ^ y;
    let b = y ^ x;
    a.wrapping_add(b)
}

#[inline(never)]
fn lshr_compare(x: u32, y: u32) -> u32 {
    let v: u32 = x >> 4;
    if v < 32768 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn lshr_literal(x: u32, y: u32) -> u32 {
    x >> 4
}

#[inline(never)]
fn lshr_then_add(x: u32, y: u32) -> u32 {
    let v: u32 = x >> 4;
    v.wrapping_add(11)
}

#[inline(never)]
fn lshr_then_and(x: u32, y: u32) -> u32 {
    let v: u32 = x >> 4;
    v & 0x33
}

#[inline(never)]
fn lshr_then_ashr(x: u32, y: u32) -> u32 {
    let v: u32 = x >> 4;
    ((v as i32) >> 7) as u32
}

#[inline(never)]
fn lshr_then_lshr(x: u32, y: u32) -> u32 {
    let v: u32 = x >> 4;
    v >> 7
}

#[inline(never)]
fn lshr_then_mul(x: u32, y: u32) -> u32 {
    let v: u32 = x >> 4;
    v.wrapping_mul(11)
}

#[inline(never)]
fn lshr_then_or(x: u32, y: u32) -> u32 {
    let v: u32 = x >> 4;
    v | 0x33
}

#[inline(never)]
fn lshr_then_shl(x: u32, y: u32) -> u32 {
    let v: u32 = x >> 4;
    v.wrapping_shl(7)
}

#[inline(never)]
fn lshr_then_sub(x: u32, y: u32) -> u32 {
    let v: u32 = x >> 4;
    v.wrapping_sub(11)
}

#[inline(never)]
fn lshr_then_xor(x: u32, y: u32) -> u32 {
    let v: u32 = x >> 4;
    v ^ 0x33
}

#[inline(never)]
fn mul_compare(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_mul(9);
    if v < 32768 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn mul_literal(x: u32, y: u32) -> u32 {
    x.wrapping_mul(9)
}

#[inline(never)]
fn mul_self(x: u32, y: u32) -> u32 {
    x.wrapping_mul(x)
}

#[inline(never)]
fn mul_then_add(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_mul(9);
    v.wrapping_add(11)
}

#[inline(never)]
fn mul_then_and(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_mul(9);
    v & 0x33
}

#[inline(never)]
fn mul_then_ashr(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_mul(9);
    ((v as i32) >> 7) as u32
}

#[inline(never)]
fn mul_then_lshr(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_mul(9);
    v >> 7
}

#[inline(never)]
fn mul_then_mul(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_mul(9);
    v.wrapping_mul(11)
}

#[inline(never)]
fn mul_then_or(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_mul(9);
    v | 0x33
}

#[inline(never)]
fn mul_then_shl(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_mul(9);
    v.wrapping_shl(7)
}

#[inline(never)]
fn mul_then_sub(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_mul(9);
    v.wrapping_sub(11)
}

#[inline(never)]
fn narrow_add(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_add(y);
    v as u8 as u32
}

#[inline(never)]
fn narrow_and(x: u32, y: u32) -> u32 {
    let v: u32 = x & y;
    v as u8 as u32
}

#[inline(never)]
fn narrow_ashr(x: u32, y: u32) -> u32 {
    let v: u32 = ((x as i32) >> 5) as u32;
    v as u8 as u32
}

#[inline(never)]
fn narrow_field(x: u32, y: u32) -> u32 {
    x as u16 as u32
}

#[inline(never)]
fn narrow_lshr(x: u32, y: u32) -> u32 {
    let v: u32 = x >> 5;
    v as u8 as u32
}

#[inline(never)]
fn narrow_mul(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_mul(y);
    v as u8 as u32
}

#[inline(never)]
fn narrow_or(x: u32, y: u32) -> u32 {
    let v: u32 = x | y;
    v as u8 as u32
}

#[inline(never)]
fn narrow_shl(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_shl(5);
    v as u8 as u32
}

#[inline(never)]
fn narrow_sub(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_sub(y);
    v as u8 as u32
}

#[inline(never)]
fn narrow_xor(x: u32, y: u32) -> u32 {
    let v: u32 = x ^ y;
    v as u8 as u32
}

#[inline(never)]
fn or_compare(x: u32, y: u32) -> u32 {
    let v: u32 = x | 0x501;
    if v < 32768 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn or_literal(x: u32, y: u32) -> u32 {
    x | 0x501
}

#[inline(never)]
fn or_then_add(x: u32, y: u32) -> u32 {
    let v: u32 = x | 0x501;
    v.wrapping_add(11)
}

#[inline(never)]
fn or_then_and(x: u32, y: u32) -> u32 {
    let v: u32 = x | 0x501;
    v & 0x33
}

#[inline(never)]
fn or_then_ashr(x: u32, y: u32) -> u32 {
    let v: u32 = x | 0x501;
    ((v as i32) >> 7) as u32
}

#[inline(never)]
fn or_then_lshr(x: u32, y: u32) -> u32 {
    let v: u32 = x | 0x501;
    v >> 7
}

#[inline(never)]
fn or_then_mul(x: u32, y: u32) -> u32 {
    let v: u32 = x | 0x501;
    v.wrapping_mul(11)
}

#[inline(never)]
fn or_then_or(x: u32, y: u32) -> u32 {
    let v: u32 = x | 0x501;
    v | 0x33
}

#[inline(never)]
fn or_then_shl(x: u32, y: u32) -> u32 {
    let v: u32 = x | 0x501;
    v.wrapping_shl(7)
}

#[inline(never)]
fn or_then_sub(x: u32, y: u32) -> u32 {
    let v: u32 = x | 0x501;
    v.wrapping_sub(11)
}

#[inline(never)]
fn or_then_xor(x: u32, y: u32) -> u32 {
    let v: u32 = x | 0x501;
    v ^ 0x33
}

#[inline(never)]
fn shl_compare(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_shl(3);
    if v < 32768 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn shl_literal(x: u32, y: u32) -> u32 {
    x.wrapping_shl(3)
}

#[inline(never)]
fn shl_then_add(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_shl(3);
    v.wrapping_add(11)
}

#[inline(never)]
fn shl_then_and(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_shl(3);
    v & 0x33
}

#[inline(never)]
fn shl_then_ashr(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_shl(3);
    ((v as i32) >> 7) as u32
}

#[inline(never)]
fn shl_then_lshr(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_shl(3);
    v >> 7
}

#[inline(never)]
fn shl_then_mul(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_shl(3);
    v.wrapping_mul(11)
}

#[inline(never)]
fn shl_then_or(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_shl(3);
    v | 0x33
}

#[inline(never)]
fn shl_then_shl(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_shl(3);
    v.wrapping_shl(7)
}

#[inline(never)]
fn shl_then_sub(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_shl(3);
    v.wrapping_sub(11)
}

#[inline(never)]
fn shl_then_xor(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_shl(3);
    v ^ 0x33
}

#[inline(never)]
fn sign_extend(x: u32, y: u32) -> u32 {
    x as i8 as u32
}

#[inline(never)]
fn signed_widen_add(x: u32, y: u32) -> u32 {
    let v = x as i8 as u32;
    v.wrapping_add(y)
}

#[inline(never)]
fn signed_widen_and(x: u32, y: u32) -> u32 {
    let v = x as i8 as u32;
    v & y
}

#[inline(never)]
fn signed_widen_ashr(x: u32, y: u32) -> u32 {
    let v = x as i8 as u32;
    ((v as i32) >> 5) as u32
}

#[inline(never)]
fn signed_widen_lshr(x: u32, y: u32) -> u32 {
    let v = x as i8 as u32;
    v >> 5
}

#[inline(never)]
fn signed_widen_mul(x: u32, y: u32) -> u32 {
    let v = x as i8 as u32;
    v.wrapping_mul(y)
}

#[inline(never)]
fn signed_widen_or(x: u32, y: u32) -> u32 {
    let v = x as i8 as u32;
    v | y
}

#[inline(never)]
fn signed_widen_shl(x: u32, y: u32) -> u32 {
    let v = x as i8 as u32;
    v.wrapping_shl(5)
}

#[inline(never)]
fn signed_widen_sub(x: u32, y: u32) -> u32 {
    let v = x as i8 as u32;
    v.wrapping_sub(y)
}

#[inline(never)]
fn signed_widen_xor(x: u32, y: u32) -> u32 {
    let v = x as i8 as u32;
    v ^ y
}

#[inline(never)]
fn sub_compare(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_sub(13);
    if v < 32768 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn sub_literal(x: u32, y: u32) -> u32 {
    x.wrapping_sub(13)
}

#[inline(never)]
fn sub_then_add(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_sub(13);
    v.wrapping_add(11)
}

#[inline(never)]
fn sub_then_and(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_sub(13);
    v & 0x33
}

#[inline(never)]
fn sub_then_ashr(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_sub(13);
    ((v as i32) >> 7) as u32
}

#[inline(never)]
fn sub_then_lshr(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_sub(13);
    v >> 7
}

#[inline(never)]
fn sub_then_mul(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_sub(13);
    v.wrapping_mul(11)
}

#[inline(never)]
fn sub_then_or(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_sub(13);
    v | 0x33
}

#[inline(never)]
fn sub_then_shl(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_sub(13);
    v.wrapping_shl(7)
}

#[inline(never)]
fn sub_then_sub(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_sub(13);
    v.wrapping_sub(11)
}

#[inline(never)]
fn sub_then_xor(x: u32, y: u32) -> u32 {
    let v: u32 = x.wrapping_sub(13);
    v ^ 0x33
}

#[inline(never)]
fn widen_add(x: u32, y: u32) -> u32 {
    let v = x as u8 as u32;
    v.wrapping_add(y)
}

#[inline(never)]
fn widen_and(x: u32, y: u32) -> u32 {
    let v = x as u8 as u32;
    v & y
}

#[inline(never)]
fn widen_ashr(x: u32, y: u32) -> u32 {
    let v = x as u8 as u32;
    ((v as i32) >> 5) as u32
}

#[inline(never)]
fn widen_lshr(x: u32, y: u32) -> u32 {
    let v = x as u8 as u32;
    v >> 5
}

#[inline(never)]
fn widen_mul(x: u32, y: u32) -> u32 {
    let v = x as u8 as u32;
    v.wrapping_mul(y)
}

#[inline(never)]
fn widen_or(x: u32, y: u32) -> u32 {
    let v = x as u8 as u32;
    v | y
}

#[inline(never)]
fn widen_shl(x: u32, y: u32) -> u32 {
    let v = x as u8 as u32;
    v.wrapping_shl(5)
}

#[inline(never)]
fn widen_sub(x: u32, y: u32) -> u32 {
    let v = x as u8 as u32;
    v.wrapping_sub(y)
}

#[inline(never)]
fn widen_xor(x: u32, y: u32) -> u32 {
    let v = x as u8 as u32;
    v ^ y
}

#[inline(never)]
fn xor_compare(x: u32, y: u32) -> u32 {
    let v: u32 = x ^ 0x3e;
    if v < 32768 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn xor_literal(x: u32, y: u32) -> u32 {
    x ^ 0x3e
}

#[inline(never)]
fn xor_self(x: u32, y: u32) -> u32 {
    let value: u32 = { x ^ x };
    value ^ y.rotate_left(3)
}

#[inline(never)]
fn xor_then_add(x: u32, y: u32) -> u32 {
    let v: u32 = x ^ 0x3e;
    v.wrapping_add(11)
}

#[inline(never)]
fn xor_then_and(x: u32, y: u32) -> u32 {
    let v: u32 = x ^ 0x3e;
    v & 0x33
}

#[inline(never)]
fn xor_then_ashr(x: u32, y: u32) -> u32 {
    let v: u32 = x ^ 0x3e;
    ((v as i32) >> 7) as u32
}

#[inline(never)]
fn xor_then_lshr(x: u32, y: u32) -> u32 {
    let v: u32 = x ^ 0x3e;
    v >> 7
}

#[inline(never)]
fn xor_then_mul(x: u32, y: u32) -> u32 {
    let v: u32 = x ^ 0x3e;
    v.wrapping_mul(11)
}

#[inline(never)]
fn xor_then_or(x: u32, y: u32) -> u32 {
    let v: u32 = x ^ 0x3e;
    v | 0x33
}

#[inline(never)]
fn xor_then_shl(x: u32, y: u32) -> u32 {
    let v: u32 = x ^ 0x3e;
    v.wrapping_shl(7)
}

#[inline(never)]
fn xor_then_sub(x: u32, y: u32) -> u32 {
    let v: u32 = x ^ 0x3e;
    v.wrapping_sub(11)
}

#[inline(never)]
fn xor_then_xor(x: u32, y: u32) -> u32 {
    let v: u32 = x ^ 0x3e;
    v ^ 0x33
}

#[inline(never)]
fn zero_extend(x: u32, y: u32) -> u32 {
    x as u8 as u32
}

#[inline(never)]
fn double_oeq_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a == b;
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ogt_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a > b;
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ogt_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a > b;
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_oge_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a >= b;
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_oge_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a >= b;
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_oge_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a >= b;
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_olt_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b;
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_olt_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b;
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_olt_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b;
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_olt_and_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b;
    let right = a < b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ole_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a <= b;
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ole_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a <= b;
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ole_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a <= b;
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ole_and_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a <= b;
    let right = a < b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ole_and_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a <= b;
    let right = a <= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_and_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a < b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_and_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a <= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_and_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a < b || a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_and_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a < b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_and_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a <= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_and_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a < b || a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_and_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = !a.is_nan() && !b.is_nan();
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_and_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a < b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_and_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a <= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_and_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a < b || a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_and_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = !a.is_nan() && !b.is_nan();
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_and_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = !(a < b || a > b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_and_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a < b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_and_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a <= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_and_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a < b || a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_and_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = !a.is_nan() && !b.is_nan();
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_and_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = !(a < b || a > b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_and_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = !(a <= b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_and_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a < b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_and_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a <= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_and_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a < b || a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_and_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = !a.is_nan() && !b.is_nan();
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_and_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = !(a < b || a > b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_and_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = !(a <= b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_and_uge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = !(a < b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_and_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a < b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_and_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a <= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_and_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a < b || a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_and_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = !a.is_nan() && !b.is_nan();
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_and_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = !(a < b || a > b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_and_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = !(a <= b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_and_uge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = !(a < b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_and_ult(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = !(a >= b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a < b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a <= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a < b || a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !a.is_nan() && !b.is_nan();
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !(a < b || a > b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !(a <= b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_uge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !(a < b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_ult(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !(a >= b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_and_ule(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !(a > b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a < b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a <= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a < b || a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !a.is_nan() && !b.is_nan();
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a < b || a > b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a <= b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_uge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a < b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_ult(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a >= b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_ule(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a > b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_and_une(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a == b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a == b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a >= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a < b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a <= b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a < b || a > b;
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !a.is_nan() && !b.is_nan();
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a < b || a > b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a <= b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_uge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a < b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_ult(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a >= b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_ule(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a > b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_une(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a == b);
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_and_uno(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(!a.is_nan() && !b.is_nan());
    if left && right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_oeq_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a == b;
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ogt_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a > b;
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ogt_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a > b;
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_oge_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a >= b;
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_oge_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a >= b;
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_oge_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a >= b;
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_olt_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b;
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_olt_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b;
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_olt_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b;
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_olt_or_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b;
    let right = a < b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ole_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a <= b;
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ole_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a <= b;
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ole_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a <= b;
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ole_or_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a <= b;
    let right = a < b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ole_or_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a <= b;
    let right = a <= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_or_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a < b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_or_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a <= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_one_or_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = a < b || a > b;
    let right = a < b || a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_or_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a < b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_or_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a <= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_or_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = a < b || a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ord_or_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !a.is_nan() && !b.is_nan();
    let right = !a.is_nan() && !b.is_nan();
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_or_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a < b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_or_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a <= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_or_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = a < b || a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_or_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = !a.is_nan() && !b.is_nan();
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ueq_or_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b || a > b);
    let right = !(a < b || a > b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_or_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a < b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_or_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a <= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_or_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = a < b || a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_or_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = !a.is_nan() && !b.is_nan();
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_or_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = !(a < b || a > b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ugt_or_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a <= b);
    let right = !(a <= b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_or_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a < b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_or_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a <= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_or_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = a < b || a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_or_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = !a.is_nan() && !b.is_nan();
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_or_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = !(a < b || a > b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_or_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = !(a <= b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uge_or_uge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a < b);
    let right = !(a < b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_or_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a < b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_or_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a <= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_or_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = a < b || a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_or_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = !a.is_nan() && !b.is_nan();
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_or_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = !(a < b || a > b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_or_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = !(a <= b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_or_uge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = !(a < b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ult_or_ult(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a >= b);
    let right = !(a >= b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a < b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a <= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = a < b || a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !a.is_nan() && !b.is_nan();
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !(a < b || a > b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !(a <= b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_uge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !(a < b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_ult(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !(a >= b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_ule_or_ule(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a > b);
    let right = !(a > b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a < b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a <= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = a < b || a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !a.is_nan() && !b.is_nan();
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a < b || a > b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a <= b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_uge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a < b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_ult(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a >= b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_ule(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a > b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_une_or_une(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(a == b);
    let right = !(a == b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_oeq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a == b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_ogt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_oge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a >= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_olt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a < b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_ole(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a <= b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_one(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = a < b || a > b;
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_ord(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !a.is_nan() && !b.is_nan();
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_ueq(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a < b || a > b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_ugt(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a <= b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_uge(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a < b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_ult(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a >= b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_ule(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a > b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_une(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(a == b);
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn double_uno_or_uno(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    let left = !(!a.is_nan() && !b.is_nan());
    let right = !(!a.is_nan() && !b.is_nan());
    if left || right {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn xor_lt_gt(x: u32, y: u32) -> u32 {
    let a = x as i32;
    let b = y as i32;
    if (a < b) != (a > b) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn xor_lt_eq(x: u32, y: u32) -> u32 {
    let a = x as i32;
    let b = y as i32;
    if (a < b) != (a == b) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn xor_lt_ne(x: u32, y: u32) -> u32 {
    let a = x as i32;
    let b = y as i32;
    if (a < b) != (a != b) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn xor_le_ge(x: u32, y: u32) -> u32 {
    let a = x as i32;
    let b = y as i32;
    if (a <= b) != (a >= b) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn xor_le_eq(x: u32, y: u32) -> u32 {
    let a = x as i32;
    let b = y as i32;
    if (a <= b) != (a == b) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn xor_le_ne(x: u32, y: u32) -> u32 {
    let a = x as i32;
    let b = y as i32;
    if (a <= b) != (a != b) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn shift_zero(x: u32, y: u32) -> u32 {
    let value: u32 = { (0u8 << (x & 7)) as u32 };
    value ^ y.rotate_left(3)
}

#[inline(never)]
fn cancel_offset(x: u32, y: u32) -> u32 {
    let a = x & 4095;
    let b = y & 4095;
    let c = x >> 16;
    (a + b).wrapping_sub(c + b)
}

#[inline(never)]
fn negate_wide(x: u32, y: u32) -> u32 {
    let z = (-(x.wrapping_neg() as i64)) as u64;
    (z ^ (z >> 32)) as u32
}

#[inline(never)]
fn bound_default(x: u32, y: u32) -> u32 {
    let a = x & 255;
    if a < 41 || a > 197 {
        41
    } else {
        a
    }
}

#[inline(never)]
fn integer_identity(x: u32, y: u32) -> u32 {
    let value: u32 = { x as i32 as u32 };
    value ^ y.rotate_left(3)
}

#[inline(never)]
fn xor_low_byte(x: u32, y: u32) -> u32 {
    ((x as i8 as u64 ^ u64::from(y)) as u8) as u32
}

#[inline(never)]
fn sum_sign_bit(x: u32, y: u32) -> u32 {
    if (x.wrapping_add(1) & 7) == 0 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn opposite_masks(x: u32, y: u32) -> u32 {
    let t = x & !y;
    let u = y & !x;
    t | u
}

#[inline(never)]
fn three_values(x: u32, y: u32) -> u32 {
    let v = x & 63;
    if v == 5 || v == 9 || v == 37 {
        y
    } else {
        x
    }
}

#[inline(never)]
fn zero_mask(x: u32, y: u32) -> u32 {
    if x & 1 == 0 {
        0xffffffff
    } else {
        0
    }
}

#[inline(never)]
fn subtract_scale(x: u32, y: u32) -> u32 {
    x.wrapping_sub(x.wrapping_mul(3))
}

#[inline(never)]
fn add_threshold(x: u32, y: u32) -> u32 {
    if x.wrapping_add(5) >= 19 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn compare_complement(x: u32, y: u32) -> u32 {
    if x <= !x {
        1
    } else {
        0
    }
}

#[inline(never)]
fn mul_magnitudes(x: u32, y: u32) -> u32 {
    (x as i32)
        .wrapping_abs()
        .wrapping_mul((y as i32).wrapping_abs()) as u32
}

#[inline(never)]
fn sign_difference(x: u32, y: u32) -> u32 {
    if ((x as i32) < 0) == ((y as i32) < 0) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn subtract_common(x: u32, y: u32) -> u32 {
    let a = x & 4095;
    let b = y & 4095;
    let c = x >> 16;
    a.wrapping_sub(b).wrapping_sub(c.wrapping_sub(b))
}

#[inline(never)]
fn quotient_negative_test(x: u32, y: u32) -> u32 {
    if (x as i32) / -17 < 17 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn negative_quotient(x: u32, y: u32) -> u32 {
    (-((x as i32) / 3)) as u32
}

#[inline(never)]
fn remainder_product(x: u32, y: u32) -> u32 {
    let d = y | 1;
    let q = x / d;
    x - q * d
}

#[inline(never)]
fn remainder_negated(x: u32, y: u32) -> u32 {
    ((x as i32).wrapping_neg() % (((y >> 1) | 1) as i32)) as u32
}

#[inline(never)]
fn rotate_equality(x: u32, y: u32) -> u32 {
    if (x & 255).rotate_left(3) == 16 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn is_high_bit(x: u32, y: u32) -> u32 {
    if ((x & 255) >> 7) != 0 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn sum_if_positive(x: u32, y: u32) -> u32 {
    if (y as i32) < 0 {
        x.wrapping_sub(y)
    } else {
        x.wrapping_add(y)
    }
}

#[inline(never)]
fn count_if_negative(x: u32, y: u32) -> u32 {
    if x.count_ones() > 1 || x >> 31 != 0 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn unsigned_product_wide(x: u32, y: u32) -> u32 {
    if u64::from(x) * u64::from(y) > 4294967295 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn round_to_single(x: u32, y: u32) -> u32 {
    let a = f32::from_bits((x & 0x807fffff) | 0x3f800000) as f64;
    (a.round() as f32).to_bits()
}

#[inline(never)]
fn outside_normal(x: u32, y: u32) -> u32 {
    let t = f32::from_bits(x).to_bits() & 0x7f800000;
    if t == 0 || t == 0x7f800000 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn sign_toggle(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x & 0xff7fffff) as f64;
    ((a.to_bits() ^ 0x8000000000000000) >> 32) as u32
}

#[inline(never)]
fn floating_int(x: u32, y: u32) -> u32 {
    let a = f32::from_bits((x & 0x807fffff) | 0x46800000);
    (a as i32) as u32
}

#[inline(never)]
fn zero_after_cast(x: u32, y: u32) -> u32 {
    if ((x as i16) as f64).to_bits() == 0 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn ordered_le_branch(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x) as f64;
    let b = f32::from_bits(y) as f64;
    if a == b {
        return y;
    }
    if a < b {
        y
    } else {
        x
    }
}

#[inline(never)]
fn subtract_narrow_negation(x: u32, y: u32) -> u32 {
    let a = f32::from_bits((x & 0x807fffff) | 0x3f800000) as f64;
    let b = f32::from_bits((y & 0x807fffff) | 0x3f800000);
    let t = (-a) as f32;
    (b - t).to_bits() ^ t.to_bits()
}

#[inline(never)]
fn clip_positive(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x & 0xff7fffff);
    (if a > 0.0 { 0.0 } else { a }).to_bits()
}

#[inline(never)]
fn half_if_two(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x & 0xff7fffff) as f64;
    let b = (y & 3) as f64;
    ((if b == 2.0 { a / b } else { a }).to_bits() >> 32) as u32
}

#[inline(never)]
fn minimum_signed(x: u32, y: u32) -> u32 {
    let a = f32::from_bits((x & 0x007fffff) | 0x3f800000);
    let b = f32::from_bits((y & 0x007fffff) | 0xbf800000);
    (if a < b { a } else { b }).to_bits()
}

#[inline(never)]
fn maximum_signed(x: u32, y: u32) -> u32 {
    let a = f32::from_bits((x & 0x007fffff) | 0x3f800000);
    let b = f32::from_bits((y & 0x007fffff) | 0xbf800000);
    (if a > b { a } else { b }).to_bits()
}

#[inline(never)]
fn maximum_finite(x: u32, y: u32) -> u32 {
    let a = f32::from_bits(x & 0xff7fffff);
    let b = f32::from_bits(y & 0xff7fffff);
    (if a > b { a } else { b }).to_bits()
}

#[inline(never)]
fn pow_one(x: u32, y: u32) -> u32 {
    let value: u32 = {
        let a = (x & 255) as f64;
        (1.0f64.powf(a).to_bits() >> 32) as u32
    };
    value ^ y.rotate_left(3)
}

#[inline(never)]
fn pow_zero(x: u32, y: u32) -> u32 {
    let value: u32 = {
        let a = (x & 255) as f64;
        (a.powf(0.0).to_bits() >> 32) as u32
    };
    value ^ y.rotate_left(3)
}

#[inline(never)]
fn exp_byte(x: u32, y: u32) -> u32 {
    let a = (x & 127) as f64;
    (a.exp2().to_bits() >> 32) as u32
}

#[inline(never)]
fn opposite_float_bits(x: u32, y: u32) -> u32 {
    let i = f32::from_bits((x & 0x807fffff) | 0x46800000) as i32;
    let j = f32::from_bits((y & 0x807fffff) | 0x46800000) as i32;
    ((i & !j) | (j & !i)) as u32
}

#[inline(never)]
fn div_49152_gt_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 > -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_49152_ge_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 >= -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_49152_lt_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 < 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_49152_le_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 <= 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_ge_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 >= -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_le_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 <= 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_49152_ne_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 != -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_49152_ne_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 != 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_gt_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 > -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_ge_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 >= -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_lt_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 < 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_le_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 <= 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_ge_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 >= -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_le_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 <= 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_ne_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 != 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_ne_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 != -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_49152_gt_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 > 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_49152_ge_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 >= 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_49152_lt_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 < -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_49152_le_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 <= -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_gt_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 > 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_lt_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 < -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_49152_eq_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 == -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_49152_eq_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 49152 == 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_gt_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 > 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_ge_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 >= 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_lt_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 < -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_le_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 <= -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_gt_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 > 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_lt_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 < -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_eq_49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 == 49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg49152_eq_neg49152(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -49152 == -49152 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_gt_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 > -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_ge_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 >= 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_lt_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 < 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_le_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 <= -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_eq_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 == -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_eq_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 == 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_ne_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 != -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_46340_ne_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 46340 != 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_gt_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 > -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_gt_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 > 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_ge_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 >= -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_ge_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 >= 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_lt_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 < -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_lt_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 < 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_le_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 <= -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_le_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 <= 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_eq_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 == -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_eq_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 == 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_ne_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 != -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_ne_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 != 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_gt_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 > -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_ge_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 >= 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_lt_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 < 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_le_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 <= -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_eq_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 == 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_eq_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 == -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_ne_46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 != 46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg46340_ne_neg46341(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -46340 != -46341 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_gt_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 > 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_gt_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 > -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_ge_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 >= 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_ge_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 >= -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_lt_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 < 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_lt_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 < -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_le_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 <= 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_le_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 <= -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_eq_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 == 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_eq_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 == -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_ne_15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 != 15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_ne_neg15(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 != -15 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_gt_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 > 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_gt_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 > 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_ge_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 >= 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_ge_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 >= 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_lt_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 < 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_lt_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 < 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_le_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 <= 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_le_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 <= 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_eq_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 == 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_eq_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 == 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_neg15_ne_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / -15 != 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn div_15_ne_0(x: u32, y: u32) -> u32 {
    let a = x as i32;
    if a / 15 != 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn xor_floor(x: u32, y: u32) -> u32 {
    let a = x as u8;
    a.min(a ^ 32) as u32
}

#[inline(never)]
fn mask_below(x: u32, y: u32) -> u32 {
    let v = x as u8;
    if (v & 3) >= v {
        1
    } else {
        0
    }
}

#[inline(never)]
fn mask_absorb(x: u32, y: u32) -> u32 {
    (x & y) | !x
}

#[inline(never)]
fn shift_swap(x: u32, y: u32) -> u32 {
    (x >> 12).swap_bytes() ^ (x >> 12)
}

#[inline(never)]
fn byte_pair(x: u32, y: u32) -> u32 {
    if (x & 255) == 23 && (x & 65280) == 1280 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn byte_ne_pair(x: u32, y: u32) -> u32 {
    if (x & 255) != 23 || (x & 65281) != 1281 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn exclusive_or_not(x: u32, y: u32) -> u32 {
    (x & !y) ^ !x
}

#[inline(never)]
fn product_choice(x: u32, y: u32) -> u32 {
    let a = x as u8;
    let p = a.wrapping_mul(7);
    (if y & 1 == 0 { p } else { a }).wrapping_mul(7) as u32
}

#[inline(never)]
fn logical_reuse(x: u32, y: u32) -> u32 {
    let a = x & 1 != 0;
    u32::from(if a { a } else { y & 1 != 0 })
}

#[inline(never)]
fn limit_join(x: u32, y: u32) -> u32 {
    let a = if x == 9 { 9u32 } else { x };
    if a == 9 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn masked_choice(x: u32, y: u32) -> u32 {
    let a = x as i8;
    if a < 0 {
        3
    } else {
        131
    }
}

#[inline(never)]
fn downshift_until(x: u32, y: u32) -> u32 {
    let mut v = x >> 1;
    while v > 8 {
        v >>= 1;
    }
    v
}

#[inline(never)]
fn bool_subtract(x: u32, y: u32) -> u32 {
    let b = if x & 1 == 0 { 0u32 } else { 1u32 };
    51 - b
}

#[inline(never)]
fn mixed_disjunction(x: u32, y: u32) -> u32 {
    if x & 1 == 1 || (y & 255) > (x & 255) || (x & 255) < 11 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn constant_shift_bit(x: u32, y: u32) -> u32 {
    ((13u8 >> (x & 7)) & 1) as u32
}

#[inline(never)]
fn low_mask(x: u32, y: u32) -> u32 {
    let n = x & 31;
    let bit = 1u32 << n;
    (bit - 1) | bit
}

#[inline(never)]
fn logic_xor(x: u32, y: u32) -> u32 {
    let a = x & 1 != 0;
    let b = x & 2 != 0;
    let c = y & 1 != 0;
    if (a && c) != (c || b) {
        1
    } else {
        0
    }
}

#[inline(never)]
fn reachable_extremes(x: u32, y: u32) -> u32 {
    let w = x as i8 as i32;
    match w {
        -129 | -128 | -1 | 0 | 127 | 128 => 1,
        _ => 0,
    }
}

#[inline(never)]
fn two_masks_sum(x: u32, y: u32) -> u32 {
    (x & y).wrapping_add(!x & !y)
}

#[inline(never)]
fn select_magnitude(x: u32, y: u32) -> u32 {
    let a = x as i32;
    let b = y as i32;
    (if x & 1 == 0 {
        a.wrapping_abs()
    } else {
        b.wrapping_abs()
    }) as u32
}

#[inline(never)]
fn shift_signum(x: u32, y: u32) -> u32 {
    let a = x as i32;
    ((a >> 31) | i32::from(a > 0)) as u32
}

#[inline(never)]
fn negated_threshold(x: u32, y: u32) -> u32 {
    let a = x as i32 as i64;
    if 3 - a > 10 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn saturating_candidate(x: u32, y: u32) -> u32 {
    if x < 4294967284 {
        x + 9
    } else {
        4294967295
    }
}

#[inline(never)]
fn signed_difference_test(x: u32, y: u32) -> u32 {
    let a = x as i8;
    let b = y as i8;
    if a.wrapping_sub(b) <= a {
        1
    } else {
        0
    }
}

#[inline(never)]
fn mask_equivalence(x: u32, y: u32) -> u32 {
    let a = x & 15;
    let b = x & 7;
    if b == 0 || a != 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn add_alignment(x: u32, y: u32) -> u32 {
    (x << 2).wrapping_add(47) & 0xfffffff0
}

#[inline(never)]
fn disjoint_ors(x: u32, y: u32) -> u32 {
    ((x as u16 | 0xd555).wrapping_add(y as u16 | 0xaaa9)) as u32
}

#[inline(never)]
fn masked_remainder(x: u32, y: u32) -> u32 {
    if (x & 128) % 6 == 0 {
        x ^ y
    } else {
        x | y
    }
}

#[inline(never)]
fn low_bit_fact(x: u32, y: u32) -> u32 {
    if x & 1 != 0 && x != 0 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn mixed_masks(x: u32, y: u32) -> u32 {
    if (x & 14) != 0 && (x & 3) == 1 {
        1
    } else {
        0
    }
}

#[inline(never)]
fn bool_offsets(x: u32, y: u32) -> u32 {
    let a = u32::from(x & 1 != 0);
    let b = u32::from(y & 1 != 0);
    (a + 1).wrapping_add(b.wrapping_neg())
}

#[derive(Clone, Copy)]
struct Pair {
    first: u32,
    second: u32,
}

struct Packet {
    payload: Pair,
    tag: u32,
}

#[inline(never)]
fn copy_nested_fields(x: u32, y: u32) -> u32 {
    let input = Pair {
        first: x,
        second: y,
    };
    let p = Packet {
        payload: input,
        tag: 1,
    };
    let snapshot = p.payload;
    let mut changed = snapshot;
    changed.second = 4;
    snapshot.first.wrapping_add(p.tag) ^ changed.second ^ p.payload.second
}

#[inline(never)]
fn run_signed_divide_unit(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_divide_unit((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_divide_constant(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_divide_constant((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_divide_power(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_divide_power((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_divide_variable(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_divide_variable((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_remainder_unit(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_remainder_unit((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_remainder_constant(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_remainder_constant((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_remainder_power(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_remainder_power((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_remainder_variable(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_remainder_variable((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_unsigned_divide_unit(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = unsigned_divide_unit((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_unsigned_divide_constant(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = unsigned_divide_constant((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_unsigned_divide_power(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = unsigned_divide_power((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_unsigned_divide_variable(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = unsigned_divide_variable((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_unsigned_remainder_constant(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = unsigned_remainder_constant((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_unsigned_remainder_power(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = unsigned_remainder_power((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_unsigned_remainder_variable(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = unsigned_remainder_variable((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_divisible(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = divisible((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_divisible_signed(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = divisible_signed((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_quotient_remainder(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = quotient_remainder((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_flag_choice(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = flag_choice((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_compare_choice(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = compare_choice((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_choice_chain(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = choice_chain((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_both_limits(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = both_limits((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_either_limit(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = either_limit((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_exclusive_limits(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = exclusive_limits((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_equal_word(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = equal_word((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_equalities(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = equalities((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_unsigned_order(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = unsigned_order((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_boolean_word(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = boolean_word((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_boolean_mask(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = boolean_mask((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lower_word(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lower_word((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_higher_word(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = higher_word((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_guard_return(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = guard_return((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_nested_guard(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = nested_guard((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_range_chain(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = range_chain((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_guarded_choice(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = guarded_choice((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_implied_limit(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = implied_limit((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_offset_limit(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = offset_limit((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_thread_guard(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = thread_guard((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_thread_phi(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = thread_phi((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_index_order(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = index_order((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_choose_masked(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = choose_masked((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_switch_pair(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = switch_pair((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_switch_lookup(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = switch_lookup((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_choose_sum(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = choose_sum((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_choose_difference(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = choose_difference((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_choose_product(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = choose_product((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_order(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_order((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_min(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_min((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_max(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_max((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_high_zeroes(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = high_zeroes((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_high_zeroes_test(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = high_zeroes_test((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_high_zeroes_pair(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = high_zeroes_pair((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_low_zeroes(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = low_zeroes((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_low_zeroes_test(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = low_zeroes_test((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_low_zeroes_pair(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = low_zeroes_pair((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_bit_count(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = bit_count((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_bit_count_test(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = bit_count_test((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_bit_count_pair(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = bit_count_pair((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_reverse_bits(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = reverse_bits((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_reverse_bits_test(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = reverse_bits_test((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_reverse_bits_pair(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = reverse_bits_pair((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_reverse_bytes(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = reverse_bytes((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_reverse_bytes_test(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = reverse_bytes_test((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_reverse_bytes_pair(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = reverse_bytes_pair((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_rotate_parts(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = rotate_parts((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_funnel_left(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = funnel_left((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_funnel_right(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = funnel_right((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_clear_low_bit(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = clear_low_bit((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_not(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_not((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_not(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_not((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_magnitude(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = magnitude((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_saturate_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = saturate_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_saturate_signed_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = saturate_signed_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_saturate_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = saturate_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_saturate_signed_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = saturate_signed_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_carry(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_carry((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_subtract_borrow(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = subtract_borrow((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_multiply_overflow(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = multiply_overflow((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_add_check(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_add_check((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_float_equal(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = float_equal((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ordered_choice(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ordered_choice((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_negation(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_negation((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_abs_negated(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = abs_negated((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_multiply_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = multiply_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_float_roundtrip(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = float_roundtrip((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_tail_sum(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = tail_sum((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_tail_forward(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = tail_forward((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_count_to_limit(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = count_to_limit((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_scaled_counter(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = scaled_counter((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_invariant_quotient(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = invariant_quotient((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_descending_count(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = descending_count((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_overwrite(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = overwrite((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_conditional_overwrite(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = conditional_overwrite((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_store_forward(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = store_forward((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_write_back(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = write_back((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_repeat_read(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = repeat_read((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_partial_read(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = partial_read((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_adjacent_loads(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = adjacent_loads((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_join_bytes(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = join_bytes((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_guarded_store(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = guarded_store((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_guarded_load(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = guarded_load((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_overwrite_block(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = overwrite_block((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_cursor_sum(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = cursor_sum((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_invariant_read(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = invariant_read((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_scaled_index(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = scaled_index((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_cursor_write(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = cursor_write((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_promote_slot(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = promote_slot((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_stop_at_match(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = stop_at_match((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_loop_overwrite(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = loop_overwrite((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_wide_index(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let mut a = Vec::with_capacity(128);
    for _ in 0..128 {
        s = next(s);
        a.push((s >> 32) as u32);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = wide_index((s >> 32) as u32, (s ^ (s >> 31)) as u32, &mut a);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();
    for v in a {
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (ns, h)
}

#[inline(never)]
fn run_add_compare(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_compare((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_literal(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_literal((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_self(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_self((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_then_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_then_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_then_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_then_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_then_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_then_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_then_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_then_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_then_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_then_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_then_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_then_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_then_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_then_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_then_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_then_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_then_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_then_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_compare(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_compare((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_literal(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_literal((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_self(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_self((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_then_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_then_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_then_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_then_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_then_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_then_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_then_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_then_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_then_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_then_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_then_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_then_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_then_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_then_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_then_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_then_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_and_then_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = and_then_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ashr_compare(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ashr_compare((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ashr_literal(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ashr_literal((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ashr_then_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ashr_then_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ashr_then_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ashr_then_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ashr_then_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ashr_then_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ashr_then_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ashr_then_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ashr_then_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ashr_then_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ashr_then_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ashr_then_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ashr_then_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ashr_then_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ashr_then_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ashr_then_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ashr_then_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ashr_then_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_branch_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = branch_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_branch_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = branch_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_branch_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = branch_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_branch_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = branch_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_branch_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = branch_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_branch_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = branch_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_branch_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = branch_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_branch_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = branch_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_commuted_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = commuted_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_commuted_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = commuted_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lshr_compare(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lshr_compare((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lshr_literal(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lshr_literal((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lshr_then_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lshr_then_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lshr_then_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lshr_then_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lshr_then_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lshr_then_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lshr_then_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lshr_then_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lshr_then_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lshr_then_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lshr_then_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lshr_then_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lshr_then_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lshr_then_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lshr_then_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lshr_then_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_lshr_then_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = lshr_then_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_compare(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_compare((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_literal(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_literal((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_self(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_self((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_then_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_then_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_then_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_then_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_then_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_then_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_then_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_then_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_then_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_then_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_then_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_then_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_then_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_then_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_then_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_then_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_narrow_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = narrow_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_narrow_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = narrow_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_narrow_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = narrow_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_narrow_field(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = narrow_field((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_narrow_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = narrow_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_narrow_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = narrow_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_narrow_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = narrow_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_narrow_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = narrow_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_narrow_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = narrow_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_narrow_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = narrow_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_compare(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_compare((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_literal(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_literal((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_then_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_then_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_then_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_then_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_then_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_then_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_then_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_then_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_then_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_then_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_then_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_then_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_then_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_then_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_then_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_then_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_or_then_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = or_then_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shl_compare(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shl_compare((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shl_literal(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shl_literal((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shl_then_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shl_then_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shl_then_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shl_then_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shl_then_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shl_then_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shl_then_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shl_then_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shl_then_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shl_then_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shl_then_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shl_then_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shl_then_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shl_then_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shl_then_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shl_then_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shl_then_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shl_then_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sign_extend(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sign_extend((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_widen_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_widen_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_widen_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_widen_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_widen_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_widen_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_widen_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_widen_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_widen_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_widen_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_widen_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_widen_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_widen_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_widen_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_widen_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_widen_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_widen_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_widen_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sub_compare(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sub_compare((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sub_literal(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sub_literal((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sub_then_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sub_then_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sub_then_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sub_then_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sub_then_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sub_then_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sub_then_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sub_then_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sub_then_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sub_then_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sub_then_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sub_then_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sub_then_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sub_then_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sub_then_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sub_then_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sub_then_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sub_then_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_widen_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = widen_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_widen_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = widen_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_widen_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = widen_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_widen_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = widen_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_widen_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = widen_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_widen_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = widen_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_widen_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = widen_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_widen_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = widen_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_widen_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = widen_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_compare(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_compare((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_literal(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_literal((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_self(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_self((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_then_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_then_add((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_then_and(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_then_and((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_then_ashr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_then_ashr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_then_lshr(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_then_lshr((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_then_mul(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_then_mul((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_then_or(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_then_or((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_then_shl(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_then_shl((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_then_sub(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_then_sub((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_then_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_then_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_zero_extend(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = zero_extend((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_oeq_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_oeq_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ogt_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ogt_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ogt_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ogt_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_oge_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_oge_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_oge_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_oge_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_oge_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_oge_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_olt_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_olt_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_olt_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_olt_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_olt_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_olt_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_olt_and_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_olt_and_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ole_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ole_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ole_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ole_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ole_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ole_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ole_and_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ole_and_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ole_and_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ole_and_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_and_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_and_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_and_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_and_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_and_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_and_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_and_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_and_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_and_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_and_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_and_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_and_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_and_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_and_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_and_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_and_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_and_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_and_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_and_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_and_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_and_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_and_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_and_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_and_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_and_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_and_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_and_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_and_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_and_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_and_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_and_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_and_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_and_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_and_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_and_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_and_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_and_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_and_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_and_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_and_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_and_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_and_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_and_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_and_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_and_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_and_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_and_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_and_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_and_uge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_and_uge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_and_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_and_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_and_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_and_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_and_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_and_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_and_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_and_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_and_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_and_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_and_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_and_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_and_uge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_and_uge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_and_ult(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_and_ult((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_uge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_uge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_ult(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_ult((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_and_ule(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_and_ule((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_uge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_uge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_ult(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_ult((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_ule(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_ule((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_and_une(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_and_une((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_uge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_uge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_ult(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_ult((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_ule(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_ule((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_une(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_une((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_and_uno(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_and_uno((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_oeq_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_oeq_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ogt_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ogt_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ogt_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ogt_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_oge_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_oge_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_oge_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_oge_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_oge_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_oge_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_olt_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_olt_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_olt_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_olt_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_olt_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_olt_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_olt_or_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_olt_or_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ole_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ole_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ole_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ole_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ole_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ole_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ole_or_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ole_or_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ole_or_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ole_or_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_or_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_or_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_or_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_or_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_one_or_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_one_or_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_or_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_or_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_or_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_or_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_or_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_or_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ord_or_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ord_or_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_or_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_or_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_or_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_or_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_or_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_or_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_or_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_or_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ueq_or_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ueq_or_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_or_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_or_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_or_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_or_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_or_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_or_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_or_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_or_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_or_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_or_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ugt_or_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ugt_or_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_or_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_or_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_or_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_or_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_or_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_or_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_or_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_or_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_or_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_or_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_or_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_or_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uge_or_uge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uge_or_uge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_or_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_or_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_or_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_or_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_or_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_or_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_or_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_or_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_or_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_or_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_or_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_or_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_or_uge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_or_uge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ult_or_ult(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ult_or_ult((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_uge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_uge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_ult(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_ult((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_ule_or_ule(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_ule_or_ule((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_uge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_uge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_ult(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_ult((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_ule(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_ule((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_une_or_une(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_une_or_une((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_oeq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_oeq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_ogt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_ogt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_oge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_oge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_olt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_olt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_ole(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_ole((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_ord(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_ord((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_ueq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_ueq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_ugt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_ugt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_uge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_uge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_ult(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_ult((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_ule(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_ule((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_une(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_une((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_double_uno_or_uno(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = double_uno_or_uno((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_lt_gt(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_lt_gt((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_lt_eq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_lt_eq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_lt_ne(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_lt_ne((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_le_ge(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_le_ge((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_le_eq(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_le_eq((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_le_ne(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_le_ne((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shift_zero(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shift_zero((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_cancel_offset(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = cancel_offset((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_negate_wide(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = negate_wide((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_bound_default(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = bound_default((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_integer_identity(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = integer_identity((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_low_byte(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_low_byte((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sum_sign_bit(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sum_sign_bit((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_opposite_masks(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = opposite_masks((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_three_values(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = three_values((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_zero_mask(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = zero_mask((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_subtract_scale(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = subtract_scale((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_threshold(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_threshold((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_compare_complement(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = compare_complement((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mul_magnitudes(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mul_magnitudes((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sign_difference(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sign_difference((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_subtract_common(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = subtract_common((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_quotient_negative_test(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = quotient_negative_test((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_negative_quotient(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = negative_quotient((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_remainder_product(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = remainder_product((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_remainder_negated(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = remainder_negated((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_rotate_equality(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = rotate_equality((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_is_high_bit(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = is_high_bit((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sum_if_positive(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sum_if_positive((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_count_if_negative(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = count_if_negative((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_unsigned_product_wide(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = unsigned_product_wide((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_round_to_single(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = round_to_single((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_outside_normal(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = outside_normal((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_sign_toggle(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = sign_toggle((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_floating_int(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = floating_int((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_zero_after_cast(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = zero_after_cast((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_ordered_le_branch(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = ordered_le_branch((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_subtract_narrow_negation(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = subtract_narrow_negation((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_clip_positive(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = clip_positive((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_half_if_two(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = half_if_two((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_minimum_signed(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = minimum_signed((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_maximum_signed(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = maximum_signed((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_maximum_finite(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = maximum_finite((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_pow_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = pow_one((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_pow_zero(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = pow_zero((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_exp_byte(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = exp_byte((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_opposite_float_bits(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = opposite_float_bits((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_gt_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_gt_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_ge_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_ge_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_lt_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_lt_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_le_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_le_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_ge_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_ge_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_le_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_le_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_ne_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_ne_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_ne_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_ne_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_gt_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_gt_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_ge_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_ge_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_lt_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_lt_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_le_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_le_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_ge_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_ge_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_le_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_le_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_ne_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_ne_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_ne_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_ne_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_gt_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_gt_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_ge_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_ge_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_lt_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_lt_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_le_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_le_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_gt_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_gt_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_lt_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_lt_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_eq_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_eq_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_49152_eq_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_49152_eq_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_gt_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_gt_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_ge_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_ge_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_lt_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_lt_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_le_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_le_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_gt_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_gt_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_lt_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_lt_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_eq_49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_eq_49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg49152_eq_neg49152(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg49152_eq_neg49152((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_gt_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_gt_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_ge_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_ge_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_lt_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_lt_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_le_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_le_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_eq_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_eq_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_eq_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_eq_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_ne_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_ne_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_46340_ne_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_46340_ne_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_gt_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_gt_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_gt_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_gt_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_ge_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_ge_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_ge_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_ge_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_lt_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_lt_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_lt_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_lt_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_le_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_le_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_le_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_le_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_eq_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_eq_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_eq_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_eq_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_ne_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_ne_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_ne_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_ne_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_gt_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_gt_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_ge_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_ge_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_lt_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_lt_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_le_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_le_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_eq_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_eq_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_eq_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_eq_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_ne_46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_ne_46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg46340_ne_neg46341(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg46340_ne_neg46341((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_gt_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_gt_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_gt_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_gt_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_ge_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_ge_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_ge_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_ge_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_lt_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_lt_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_lt_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_lt_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_le_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_le_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_le_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_le_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_eq_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_eq_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_eq_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_eq_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_ne_15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_ne_15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_ne_neg15(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_ne_neg15((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_gt_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_gt_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_gt_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_gt_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_ge_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_ge_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_ge_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_ge_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_lt_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_lt_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_lt_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_lt_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_le_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_le_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_le_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_le_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_eq_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_eq_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_eq_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_eq_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_neg15_ne_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_neg15_ne_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_div_15_ne_0(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = div_15_ne_0((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_xor_floor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = xor_floor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mask_below(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mask_below((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mask_absorb(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mask_absorb((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shift_swap(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shift_swap((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_byte_pair(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = byte_pair((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_byte_ne_pair(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = byte_ne_pair((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_exclusive_or_not(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = exclusive_or_not((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_product_choice(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = product_choice((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_logical_reuse(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = logical_reuse((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_limit_join(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = limit_join((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_masked_choice(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = masked_choice((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_downshift_until(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = downshift_until((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_bool_subtract(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = bool_subtract((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mixed_disjunction(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mixed_disjunction((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_constant_shift_bit(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = constant_shift_bit((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_low_mask(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = low_mask((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_logic_xor(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = logic_xor((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_reachable_extremes(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = reachable_extremes((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_two_masks_sum(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = two_masks_sum((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_select_magnitude(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = select_magnitude((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_shift_signum(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = shift_signum((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_negated_threshold(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = negated_threshold((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_saturating_candidate(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = saturating_candidate((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_signed_difference_test(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = signed_difference_test((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mask_equivalence(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mask_equivalence((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_add_alignment(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = add_alignment((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_disjoint_ors(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = disjoint_ors((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_masked_remainder(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = masked_remainder((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_low_bit_fact(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = low_bit_fact((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_mixed_masks(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = mixed_masks((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_bool_offsets(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = bool_offsets((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn run_copy_nested_fields(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;

    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let v = copy_nested_fields((s >> 32) as u32, (s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    let ns = start.elapsed().as_nanos();

    (ns, h)
}

#[inline(never)]
fn pick<const C: u32>(x: u32) -> u32 {
    x.wrapping_add(C)
}

#[inline(never)]
fn run_dispatch_4(n: u64) -> (u128, u64) {
    const TARGETS: [fn(u32) -> u32; 4] = [pick::<1>, pick::<2>, pick::<3>, pick::<4>];
    let targets = TARGETS.to_vec();
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let run = targets[((s >> 32) % 4) as usize];
        let v = run((s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (start.elapsed().as_nanos(), h)
}

#[inline(never)]
fn run_dispatch_32(n: u64) -> (u128, u64) {
    const TARGETS: [fn(u32) -> u32; 32] = [
        pick::<1>, pick::<2>, pick::<3>, pick::<4>, pick::<5>, pick::<6>, pick::<7>, pick::<8>,
        pick::<9>, pick::<10>, pick::<11>, pick::<12>, pick::<13>, pick::<14>, pick::<15>,
        pick::<16>, pick::<17>, pick::<18>, pick::<19>, pick::<20>, pick::<21>, pick::<22>,
        pick::<23>, pick::<24>, pick::<25>, pick::<26>, pick::<27>, pick::<28>, pick::<29>,
        pick::<30>, pick::<31>, pick::<32>,
    ];
    let targets = TARGETS.to_vec();
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let run = targets[((s >> 32) % 32) as usize];
        let v = run((s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (start.elapsed().as_nanos(), h)
}

#[inline(never)]
fn run_dispatch_252(n: u64) -> (u128, u64) {
    const TARGETS: [fn(u32) -> u32; 252] = [
        pick::<1>,
        pick::<2>,
        pick::<3>,
        pick::<4>,
        pick::<5>,
        pick::<6>,
        pick::<7>,
        pick::<8>,
        pick::<9>,
        pick::<10>,
        pick::<11>,
        pick::<12>,
        pick::<13>,
        pick::<14>,
        pick::<15>,
        pick::<16>,
        pick::<17>,
        pick::<18>,
        pick::<19>,
        pick::<20>,
        pick::<21>,
        pick::<22>,
        pick::<23>,
        pick::<24>,
        pick::<25>,
        pick::<26>,
        pick::<27>,
        pick::<28>,
        pick::<29>,
        pick::<30>,
        pick::<31>,
        pick::<32>,
        pick::<33>,
        pick::<34>,
        pick::<35>,
        pick::<36>,
        pick::<37>,
        pick::<38>,
        pick::<39>,
        pick::<40>,
        pick::<41>,
        pick::<42>,
        pick::<43>,
        pick::<44>,
        pick::<45>,
        pick::<46>,
        pick::<47>,
        pick::<48>,
        pick::<49>,
        pick::<50>,
        pick::<51>,
        pick::<52>,
        pick::<53>,
        pick::<54>,
        pick::<55>,
        pick::<56>,
        pick::<57>,
        pick::<58>,
        pick::<59>,
        pick::<60>,
        pick::<61>,
        pick::<62>,
        pick::<63>,
        pick::<64>,
        pick::<65>,
        pick::<66>,
        pick::<67>,
        pick::<68>,
        pick::<69>,
        pick::<70>,
        pick::<71>,
        pick::<72>,
        pick::<73>,
        pick::<74>,
        pick::<75>,
        pick::<76>,
        pick::<77>,
        pick::<78>,
        pick::<79>,
        pick::<80>,
        pick::<81>,
        pick::<82>,
        pick::<83>,
        pick::<84>,
        pick::<85>,
        pick::<86>,
        pick::<87>,
        pick::<88>,
        pick::<89>,
        pick::<90>,
        pick::<91>,
        pick::<92>,
        pick::<93>,
        pick::<94>,
        pick::<95>,
        pick::<96>,
        pick::<97>,
        pick::<98>,
        pick::<99>,
        pick::<100>,
        pick::<101>,
        pick::<102>,
        pick::<103>,
        pick::<104>,
        pick::<105>,
        pick::<106>,
        pick::<107>,
        pick::<108>,
        pick::<109>,
        pick::<110>,
        pick::<111>,
        pick::<112>,
        pick::<113>,
        pick::<114>,
        pick::<115>,
        pick::<116>,
        pick::<117>,
        pick::<118>,
        pick::<119>,
        pick::<120>,
        pick::<121>,
        pick::<122>,
        pick::<123>,
        pick::<124>,
        pick::<125>,
        pick::<126>,
        pick::<127>,
        pick::<128>,
        pick::<129>,
        pick::<130>,
        pick::<131>,
        pick::<132>,
        pick::<133>,
        pick::<134>,
        pick::<135>,
        pick::<136>,
        pick::<137>,
        pick::<138>,
        pick::<139>,
        pick::<140>,
        pick::<141>,
        pick::<142>,
        pick::<143>,
        pick::<144>,
        pick::<145>,
        pick::<146>,
        pick::<147>,
        pick::<148>,
        pick::<149>,
        pick::<150>,
        pick::<151>,
        pick::<152>,
        pick::<153>,
        pick::<154>,
        pick::<155>,
        pick::<156>,
        pick::<157>,
        pick::<158>,
        pick::<159>,
        pick::<160>,
        pick::<161>,
        pick::<162>,
        pick::<163>,
        pick::<164>,
        pick::<165>,
        pick::<166>,
        pick::<167>,
        pick::<168>,
        pick::<169>,
        pick::<170>,
        pick::<171>,
        pick::<172>,
        pick::<173>,
        pick::<174>,
        pick::<175>,
        pick::<176>,
        pick::<177>,
        pick::<178>,
        pick::<179>,
        pick::<180>,
        pick::<181>,
        pick::<182>,
        pick::<183>,
        pick::<184>,
        pick::<185>,
        pick::<186>,
        pick::<187>,
        pick::<188>,
        pick::<189>,
        pick::<190>,
        pick::<191>,
        pick::<192>,
        pick::<193>,
        pick::<194>,
        pick::<195>,
        pick::<196>,
        pick::<197>,
        pick::<198>,
        pick::<199>,
        pick::<200>,
        pick::<201>,
        pick::<202>,
        pick::<203>,
        pick::<204>,
        pick::<205>,
        pick::<206>,
        pick::<207>,
        pick::<208>,
        pick::<209>,
        pick::<210>,
        pick::<211>,
        pick::<212>,
        pick::<213>,
        pick::<214>,
        pick::<215>,
        pick::<216>,
        pick::<217>,
        pick::<218>,
        pick::<219>,
        pick::<220>,
        pick::<221>,
        pick::<222>,
        pick::<223>,
        pick::<224>,
        pick::<225>,
        pick::<226>,
        pick::<227>,
        pick::<228>,
        pick::<229>,
        pick::<230>,
        pick::<231>,
        pick::<232>,
        pick::<233>,
        pick::<234>,
        pick::<235>,
        pick::<236>,
        pick::<237>,
        pick::<238>,
        pick::<239>,
        pick::<240>,
        pick::<241>,
        pick::<242>,
        pick::<243>,
        pick::<244>,
        pick::<245>,
        pick::<246>,
        pick::<247>,
        pick::<248>,
        pick::<249>,
        pick::<250>,
        pick::<251>,
        pick::<252>,
    ];
    let targets = TARGETS.to_vec();
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let run = targets[((s >> 32) % 252) as usize];
        let v = run((s ^ (s >> 31)) as u32);
        h = h.rotate_left(9) ^ u64::from(v);
    }
    (start.elapsed().as_nanos(), h)
}

#[inline(never)]
fn scaled_add(a: &[f64], b: &mut [f64], count: usize, factor: f64) {
    for i in 0..count {
        b[i] += factor * a[i];
    }
}

#[inline(never)]
fn run_scaled_add(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut a = Vec::with_capacity(64);
    let mut b = Vec::with_capacity(64);
    for _ in 0..64 {
        s = next(s);
        let sign: f64 = if s >> 63 == 0 { 1.0 } else { -1.0 };
        a.push(sign);
        b.push(sign);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let factor: f64 = if s >> 63 == 0 { 0.25 } else { -0.25 };
        scaled_add(&a, &mut b, ((s >> 32) % 65) as usize, factor);
    }
    let ns = start.elapsed().as_nanos();
    let mut h = 0u64;
    for v in b {
        h = h.rotate_left(9) ^ (v.to_bits() as u64);
    }
    (ns, h)
}

#[inline(never)]
fn positive_or_one(a: &[f64], b: &mut [f64], count: usize) {
    for i in 0..count {
        b[i] = if a[i] > 0.0 { a[i] } else { 1.0 };
    }
}

#[inline(never)]
fn run_positive_or_one(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut a = Vec::with_capacity(64);
    let mut b = Vec::with_capacity(64);
    for _ in 0..64 {
        s = next(s);
        let sign: f64 = if s >> 63 == 0 { 1.0 } else { -1.0 };
        a.push(sign);
        b.push(sign);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);

        positive_or_one(&a, &mut b, ((s >> 32) % 65) as usize);
    }
    let ns = start.elapsed().as_nanos();
    let mut h = 0u64;
    for v in b {
        h = h.rotate_left(9) ^ (v.to_bits() as u64);
    }
    (ns, h)
}

#[inline(never)]
fn increment_values(a: &[f64], b: &mut [f64], count: usize) {
    for i in 0..count {
        b[i] += 1.0;
    }
}

#[inline(never)]
fn run_increment_values(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut a = Vec::with_capacity(64);
    let mut b = Vec::with_capacity(64);
    for _ in 0..64 {
        s = next(s);
        let sign: f64 = if s >> 63 == 0 { 1.0 } else { -1.0 };
        a.push(sign);
        b.push(sign);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);

        increment_values(&a, &mut b, ((s >> 32) % 65) as usize);
    }
    let ns = start.elapsed().as_nanos();
    let mut h = 0u64;
    for v in b {
        h = h.rotate_left(9) ^ (v.to_bits() as u64);
    }
    (ns, h)
}

#[inline(never)]
fn element_product(a: &[f32], b: &mut [f32], count: usize) {
    for i in 0..count {
        b[i] *= a[i];
    }
}

#[inline(never)]
fn run_element_product(n: u64) -> (u128, u64) {
    let mut s = 0x9182736455463728u64;
    let mut a = Vec::with_capacity(64);
    let mut b = Vec::with_capacity(64);
    for _ in 0..64 {
        s = next(s);
        let sign: f32 = if s >> 63 == 0 { 1.0 } else { -1.0 };
        a.push(sign);
        b.push(sign);
    }
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);

        element_product(&a, &mut b, ((s >> 32) % 65) as usize);
    }
    let ns = start.elapsed().as_nanos();
    let mut h = 0u64;
    for v in b {
        h = h.rotate_left(9) ^ (v.to_bits() as u64);
    }
    (ns, h)
}

#[inline(never)]
fn excluding_four(x: u8) -> bool {
    (x == 0) != (x != 4)
}

#[inline(never)]
fn repeat_condition(a: bool, b: bool) -> bool {
    let v = if a { true } else { b };
    v || a
}

#[inline(never)]
fn self_quotient(x: u32, y: u32) -> u32 {
    (x / x) ^ y.rotate_left(3)
}

#[inline(never)]
fn count_exit(stop: u32) -> u32 {
    let mut i = 0u32;
    loop {
        let next = i.wrapping_add(1);
        if next == stop {
            return i;
        }
        i = next;
    }
}

#[inline(never)]
fn last_even_index(words: &mut [u32], stop: u64) -> u64 {
    let mut i = 0u64;
    loop {
        words[i as usize] = 0;
        let next = i.wrapping_add(2);
        if next >= stop {
            return i;
        }
        i = next;
    }
}

#[inline(never)]
fn stride_clear(words: &mut [u64], stop: u64) {
    let mut i = 0u64;
    loop {
        words[i as usize] = 0;
        i = i.wrapping_add(2);
        if i == stop {
            return;
        }
    }
}

macro_rules! scalar_timing {
    ($name:ident, $s:ident, $call:expr) => {
        #[inline(never)]
        fn $name(n: u64) -> (u128, u64) {
            let mut $s = 0x9182736455463728u64;
            let mut h = 0u64;
            let start = Instant::now();
            for _ in 0..n {
                $s = next($s);
                h = h.rotate_left(9) ^ u64::from($call);
            }
            (start.elapsed().as_nanos(), h)
        }
    };
}

scalar_timing!(run_excluding_four, s, excluding_four(((s >> 32) & 7) as u8));
scalar_timing!(
    run_repeat_condition,
    s,
    repeat_condition(s >> 63 != 0, (s >> 62) & 1 != 0)
);
scalar_timing!(
    run_self_quotient,
    s,
    self_quotient((s >> 32) as u32 | 1, s as u32)
);
scalar_timing!(run_count_exit, s, count_exit((((s >> 32) & 31) + 1) as u32));

#[inline(never)]
fn run_last_even_index(n: u64) -> (u128, u64) {
    let mut words = vec![1u32; 128];
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        h = h.rotate_left(9) ^ last_even_index(&mut words, (s >> 32) & 127);
    }
    let elapsed = start.elapsed().as_nanos();
    for v in words {
        h = h.rotate_left(9).wrapping_add(u64::from(v));
    }
    (elapsed, h)
}

#[inline(never)]
fn run_stride_clear(n: u64) -> (u128, u64) {
    let mut words = vec![1u64; 128];
    let mut s = 0x9182736455463728u64;
    let mut h = 0u64;
    let start = Instant::now();
    for _ in 0..n {
        s = next(s);
        let stop = (((s >> 32) & 63) + 1) * 2;
        words[stop as usize - 2] = s;
        stride_clear(&mut words, stop);
        h = h.rotate_left(9) ^ words[stop as usize - 2];
    }
    let elapsed = start.elapsed().as_nanos();
    for v in words {
        h = h.rotate_left(9).wrapping_add(v);
    }
    (elapsed, h)
}

#[inline(never)]
fn paired_byte_ranges(x: u8) -> bool {
    x.wrapping_sub(97) > 25 && x.wrapping_sub(65) > 25
}

scalar_timing!(
    run_paired_byte_ranges,
    s,
    paired_byte_ranges((s >> 32) as u8)
);

const CASES: &[(&str, u64, fn(u64) -> (u128, u64))] = &[
    ("signed_divide_unit", 914000, run_signed_divide_unit),
    (
        "signed_divide_constant",
        1875000,
        run_signed_divide_constant,
    ),
    ("signed_divide_power", 1169000, run_signed_divide_power),
    ("signed_divide_variable", 300000, run_signed_divide_variable),
    ("signed_remainder_unit", 1999000, run_signed_remainder_unit),
    (
        "signed_remainder_constant",
        1677000,
        run_signed_remainder_constant,
    ),
    (
        "signed_remainder_power",
        1932000,
        run_signed_remainder_power,
    ),
    (
        "signed_remainder_variable",
        577000,
        run_signed_remainder_variable,
    ),
    ("unsigned_divide_unit", 915000, run_unsigned_divide_unit),
    (
        "unsigned_divide_constant",
        1737000,
        run_unsigned_divide_constant,
    ),
    ("unsigned_divide_power", 2106000, run_unsigned_divide_power),
    (
        "unsigned_divide_variable",
        311000,
        run_unsigned_divide_variable,
    ),
    (
        "unsigned_remainder_constant",
        916000,
        run_unsigned_remainder_constant,
    ),
    (
        "unsigned_remainder_power",
        1954000,
        run_unsigned_remainder_power,
    ),
    (
        "unsigned_remainder_variable",
        504000,
        run_unsigned_remainder_variable,
    ),
    ("divisible", 1987000, run_divisible),
    ("divisible_signed", 931000, run_divisible_signed),
    ("quotient_remainder", 1753000, run_quotient_remainder),
    ("flag_choice", 1065000, run_flag_choice),
    ("compare_choice", 737000, run_compare_choice),
    ("choice_chain", 687000, run_choice_chain),
    ("both_limits", 1935000, run_both_limits),
    ("either_limit", 905000, run_either_limit),
    ("exclusive_limits", 1761000, run_exclusive_limits),
    ("equal_word", 1912000, run_equal_word),
    ("equalities", 1914000, run_equalities),
    ("unsigned_order", 1963000, run_unsigned_order),
    ("boolean_word", 2143000, run_boolean_word),
    ("boolean_mask", 1992000, run_boolean_mask),
    ("lower_word", 1960000, run_lower_word),
    ("higher_word", 2117000, run_higher_word),
    ("guard_return", 2171000, run_guard_return),
    ("nested_guard", 1098000, run_nested_guard),
    ("range_chain", 1725000, run_range_chain),
    ("guarded_choice", 1042000, run_guarded_choice),
    ("implied_limit", 1215000, run_implied_limit),
    ("offset_limit", 1822000, run_offset_limit),
    ("thread_guard", 1223000, run_thread_guard),
    ("thread_phi", 1205000, run_thread_phi),
    ("index_order", 1809000, run_index_order),
    ("choose_masked", 1962000, run_choose_masked),
    ("switch_pair", 567000, run_switch_pair),
    ("switch_lookup", 853000, run_switch_lookup),
    ("choose_sum", 2022000, run_choose_sum),
    ("choose_difference", 1951000, run_choose_difference),
    ("choose_product", 1862000, run_choose_product),
    ("signed_order", 2100000, run_signed_order),
    ("signed_min", 2077000, run_signed_min),
    ("signed_max", 1941000, run_signed_max),
    ("high_zeroes", 2142000, run_high_zeroes),
    ("high_zeroes_test", 1851000, run_high_zeroes_test),
    ("high_zeroes_pair", 1931000, run_high_zeroes_pair),
    ("low_zeroes", 2190000, run_low_zeroes),
    ("low_zeroes_test", 1966000, run_low_zeroes_test),
    ("low_zeroes_pair", 1837000, run_low_zeroes_pair),
    ("bit_count", 1957000, run_bit_count),
    ("bit_count_test", 1989000, run_bit_count_test),
    ("bit_count_pair", 2111000, run_bit_count_pair),
    ("reverse_bits", 1269000, run_reverse_bits),
    ("reverse_bits_test", 1530000, run_reverse_bits_test),
    ("reverse_bits_pair", 969000, run_reverse_bits_pair),
    ("reverse_bytes", 1963000, run_reverse_bytes),
    ("reverse_bytes_test", 1965000, run_reverse_bytes_test),
    ("reverse_bytes_pair", 1954000, run_reverse_bytes_pair),
    ("rotate_parts", 1958000, run_rotate_parts),
    ("funnel_left", 1983000, run_funnel_left),
    ("funnel_right", 1929000, run_funnel_right),
    ("clear_low_bit", 1965000, run_clear_low_bit),
    ("and_not", 1948000, run_and_not),
    ("or_not", 1847000, run_or_not),
    ("magnitude", 1932000, run_magnitude),
    ("saturate_add", 1061000, run_saturate_add),
    ("saturate_signed_add", 1046000, run_saturate_signed_add),
    ("saturate_sub", 1819000, run_saturate_sub),
    ("saturate_signed_sub", 469000, run_saturate_signed_sub),
    ("add_carry", 1710000, run_add_carry),
    ("subtract_borrow", 1976000, run_subtract_borrow),
    ("multiply_overflow", 1692000, run_multiply_overflow),
    ("signed_add_check", 1277000, run_signed_add_check),
    ("float_equal", 1550000, run_float_equal),
    ("ordered_choice", 1639000, run_ordered_choice),
    ("double_negation", 1990000, run_double_negation),
    ("abs_negated", 1649000, run_abs_negated),
    ("multiply_add", 1621000, run_multiply_add),
    ("float_roundtrip", 1733000, run_float_roundtrip),
    ("tail_sum", 550000, run_tail_sum),
    ("tail_forward", 610000, run_tail_forward),
    ("count_to_limit", 591000, run_count_to_limit),
    ("scaled_counter", 608000, run_scaled_counter),
    ("invariant_quotient", 198000, run_invariant_quotient),
    ("descending_count", 587000, run_descending_count),
    ("overwrite", 1155000, run_overwrite),
    ("conditional_overwrite", 1066000, run_conditional_overwrite),
    ("store_forward", 1238000, run_store_forward),
    ("write_back", 1793000, run_write_back),
    ("repeat_read", 1690000, run_repeat_read),
    ("partial_read", 621000, run_partial_read),
    ("adjacent_loads", 1669000, run_adjacent_loads),
    ("join_bytes", 1581000, run_join_bytes),
    ("guarded_store", 615000, run_guarded_store),
    ("guarded_load", 567000, run_guarded_load),
    ("overwrite_block", 528000, run_overwrite_block),
    ("cursor_sum", 216000, run_cursor_sum),
    ("invariant_read", 223000, run_invariant_read),
    ("scaled_index", 190000, run_scaled_index),
    ("cursor_write", 192000, run_cursor_write),
    ("promote_slot", 336000, run_promote_slot),
    ("stop_at_match", 218000, run_stop_at_match),
    ("loop_overwrite", 191000, run_loop_overwrite),
    ("wide_index", 227000, run_wide_index),
    ("add_compare", 2095000, run_add_compare),
    ("add_literal", 2090000, run_add_literal),
    ("add_self", 1980000, run_add_self),
    ("add_then_add", 1962000, run_add_then_add),
    ("add_then_and", 1980000, run_add_then_and),
    ("add_then_ashr", 1960000, run_add_then_ashr),
    ("add_then_lshr", 1967000, run_add_then_lshr),
    ("add_then_mul", 2189000, run_add_then_mul),
    ("add_then_or", 1981000, run_add_then_or),
    ("add_then_shl", 1972000, run_add_then_shl),
    ("add_then_sub", 1962000, run_add_then_sub),
    ("add_then_xor", 1849000, run_add_then_xor),
    ("and_compare", 1963000, run_and_compare),
    ("and_literal", 2163000, run_and_literal),
    ("and_self", 1958000, run_and_self),
    ("and_then_add", 2000000, run_and_then_add),
    ("and_then_and", 1988000, run_and_then_and),
    ("and_then_ashr", 2172000, run_and_then_ashr),
    ("and_then_lshr", 804000, run_and_then_lshr),
    ("and_then_mul", 1962000, run_and_then_mul),
    ("and_then_or", 2143000, run_and_then_or),
    ("and_then_shl", 1961000, run_and_then_shl),
    ("and_then_sub", 2146000, run_and_then_sub),
    ("and_then_xor", 2043000, run_and_then_xor),
    ("ashr_compare", 1916000, run_ashr_compare),
    ("ashr_literal", 1960000, run_ashr_literal),
    ("ashr_then_add", 1838000, run_ashr_then_add),
    ("ashr_then_and", 1960000, run_ashr_then_and),
    ("ashr_then_ashr", 1962000, run_ashr_then_ashr),
    ("ashr_then_lshr", 2149000, run_ashr_then_lshr),
    ("ashr_then_mul", 1993000, run_ashr_then_mul),
    ("ashr_then_or", 1997000, run_ashr_then_or),
    ("ashr_then_shl", 2143000, run_ashr_then_shl),
    ("ashr_then_sub", 1982000, run_ashr_then_sub),
    ("ashr_then_xor", 1956000, run_ashr_then_xor),
    ("branch_add", 2017000, run_branch_add),
    ("branch_and", 1934000, run_branch_and),
    ("branch_lshr", 1963000, run_branch_lshr),
    ("branch_mul", 1904000, run_branch_mul),
    ("branch_or", 2058000, run_branch_or),
    ("branch_shl", 1940000, run_branch_shl),
    ("branch_sub", 2050000, run_branch_sub),
    ("branch_xor", 1925000, run_branch_xor),
    ("commuted_add", 1965000, run_commuted_add),
    ("commuted_xor", 1955000, run_commuted_xor),
    ("lshr_compare", 2139000, run_lshr_compare),
    ("lshr_literal", 1980000, run_lshr_literal),
    ("lshr_then_add", 2170000, run_lshr_then_add),
    ("lshr_then_and", 1957000, run_lshr_then_and),
    ("lshr_then_ashr", 1961000, run_lshr_then_ashr),
    ("lshr_then_lshr", 1962000, run_lshr_then_lshr),
    ("lshr_then_mul", 1963000, run_lshr_then_mul),
    ("lshr_then_or", 1980000, run_lshr_then_or),
    ("lshr_then_shl", 2142000, run_lshr_then_shl),
    ("lshr_then_sub", 2146000, run_lshr_then_sub),
    ("lshr_then_xor", 1805000, run_lshr_then_xor),
    ("mul_compare", 1962000, run_mul_compare),
    ("mul_literal", 2142000, run_mul_literal),
    ("mul_self", 2143000, run_mul_self),
    ("mul_then_add", 2189000, run_mul_then_add),
    ("mul_then_and", 2170000, run_mul_then_and),
    ("mul_then_ashr", 2145000, run_mul_then_ashr),
    ("mul_then_lshr", 2029000, run_mul_then_lshr),
    ("mul_then_mul", 1818000, run_mul_then_mul),
    ("mul_then_or", 2010000, run_mul_then_or),
    ("mul_then_shl", 1961000, run_mul_then_shl),
    ("mul_then_sub", 2015000, run_mul_then_sub),
    ("narrow_add", 1962000, run_narrow_add),
    ("narrow_and", 1960000, run_narrow_and),
    ("narrow_ashr", 1980000, run_narrow_ashr),
    ("narrow_field", 2148000, run_narrow_field),
    ("narrow_lshr", 1842000, run_narrow_lshr),
    ("narrow_mul", 1966000, run_narrow_mul),
    ("narrow_or", 1848000, run_narrow_or),
    ("narrow_shl", 1980000, run_narrow_shl),
    ("narrow_sub", 2008000, run_narrow_sub),
    ("narrow_xor", 2123000, run_narrow_xor),
    ("or_compare", 1964000, run_or_compare),
    ("or_literal", 2144000, run_or_literal),
    ("or_then_add", 2030000, run_or_then_add),
    ("or_then_and", 2162000, run_or_then_and),
    ("or_then_ashr", 1983000, run_or_then_ashr),
    ("or_then_lshr", 2037000, run_or_then_lshr),
    ("or_then_mul", 1979000, run_or_then_mul),
    ("or_then_or", 1955000, run_or_then_or),
    ("or_then_shl", 1846000, run_or_then_shl),
    ("or_then_sub", 2061000, run_or_then_sub),
    ("or_then_xor", 2148000, run_or_then_xor),
    ("shl_compare", 1981000, run_shl_compare),
    ("shl_literal", 2146000, run_shl_literal),
    ("shl_then_add", 2189000, run_shl_then_add),
    ("shl_then_and", 2146000, run_shl_then_and),
    ("shl_then_ashr", 1831000, run_shl_then_ashr),
    ("shl_then_lshr", 2163000, run_shl_then_lshr),
    ("shl_then_mul", 1982000, run_shl_then_mul),
    ("shl_then_or", 2148000, run_shl_then_or),
    ("shl_then_shl", 1963000, run_shl_then_shl),
    ("shl_then_sub", 2040000, run_shl_then_sub),
    ("shl_then_xor", 1981000, run_shl_then_xor),
    ("sign_extend", 1960000, run_sign_extend),
    ("signed_widen_add", 2149000, run_signed_widen_add),
    ("signed_widen_and", 2164000, run_signed_widen_and),
    ("signed_widen_ashr", 1960000, run_signed_widen_ashr),
    ("signed_widen_lshr", 1953000, run_signed_widen_lshr),
    ("signed_widen_mul", 1994000, run_signed_widen_mul),
    ("signed_widen_or", 2136000, run_signed_widen_or),
    ("signed_widen_shl", 2144000, run_signed_widen_shl),
    ("signed_widen_sub", 2165000, run_signed_widen_sub),
    ("signed_widen_xor", 2031000, run_signed_widen_xor),
    ("sub_compare", 2143000, run_sub_compare),
    ("sub_literal", 2141000, run_sub_literal),
    ("sub_then_add", 1889000, run_sub_then_add),
    ("sub_then_and", 1964000, run_sub_then_and),
    ("sub_then_ashr", 2144000, run_sub_then_ashr),
    ("sub_then_lshr", 1958000, run_sub_then_lshr),
    ("sub_then_mul", 2144000, run_sub_then_mul),
    ("sub_then_or", 1981000, run_sub_then_or),
    ("sub_then_shl", 2190000, run_sub_then_shl),
    ("sub_then_sub", 1966000, run_sub_then_sub),
    ("sub_then_xor", 1960000, run_sub_then_xor),
    ("widen_add", 1981000, run_widen_add),
    ("widen_and", 1862000, run_widen_and),
    ("widen_ashr", 2190000, run_widen_ashr),
    ("widen_lshr", 2150000, run_widen_lshr),
    ("widen_mul", 1961000, run_widen_mul),
    ("widen_or", 1983000, run_widen_or),
    ("widen_shl", 1961000, run_widen_shl),
    ("widen_sub", 1961000, run_widen_sub),
    ("widen_xor", 1999000, run_widen_xor),
    ("xor_compare", 2145000, run_xor_compare),
    ("xor_literal", 1819000, run_xor_literal),
    ("xor_self", 1972000, run_xor_self),
    ("xor_then_add", 2145000, run_xor_then_add),
    ("xor_then_and", 1960000, run_xor_then_and),
    ("xor_then_ashr", 1959000, run_xor_then_ashr),
    ("xor_then_lshr", 1999000, run_xor_then_lshr),
    ("xor_then_mul", 1954000, run_xor_then_mul),
    ("xor_then_or", 2006000, run_xor_then_or),
    ("xor_then_shl", 2144000, run_xor_then_shl),
    ("xor_then_sub", 2171000, run_xor_then_sub),
    ("xor_then_xor", 1946000, run_xor_then_xor),
    ("zero_extend", 2002000, run_zero_extend),
    ("double_oeq_and_oeq", 1244000, run_double_oeq_and_oeq),
    ("double_ogt_and_oeq", 1015000, run_double_ogt_and_oeq),
    ("double_ogt_and_ogt", 818000, run_double_ogt_and_ogt),
    ("double_oge_and_oeq", 916000, run_double_oge_and_oeq),
    ("double_oge_and_ogt", 845000, run_double_oge_and_ogt),
    ("double_oge_and_oge", 840000, run_double_oge_and_oge),
    ("double_olt_and_oeq", 1009000, run_double_olt_and_oeq),
    ("double_olt_and_ogt", 1008000, run_double_olt_and_ogt),
    ("double_olt_and_oge", 1008000, run_double_olt_and_oge),
    ("double_olt_and_olt", 774000, run_double_olt_and_olt),
    ("double_ole_and_oeq", 901000, run_double_ole_and_oeq),
    ("double_ole_and_ogt", 1024000, run_double_ole_and_ogt),
    ("double_ole_and_oge", 912000, run_double_ole_and_oge),
    ("double_ole_and_olt", 906000, run_double_ole_and_olt),
    ("double_ole_and_ole", 835000, run_double_ole_and_ole),
    ("double_one_and_oeq", 1013000, run_double_one_and_oeq),
    ("double_one_and_ogt", 864000, run_double_one_and_ogt),
    ("double_one_and_oge", 869000, run_double_one_and_oge),
    ("double_one_and_olt", 870000, run_double_one_and_olt),
    ("double_one_and_ole", 829000, run_double_one_and_ole),
    ("double_one_and_one", 861000, run_double_one_and_one),
    ("double_ord_and_oeq", 1529000, run_double_ord_and_oeq),
    ("double_ord_and_ogt", 877000, run_double_ord_and_ogt),
    ("double_ord_and_oge", 871000, run_double_ord_and_oge),
    ("double_ord_and_olt", 870000, run_double_ord_and_olt),
    ("double_ord_and_ole", 853000, run_double_ord_and_ole),
    ("double_ord_and_one", 448000, run_double_ord_and_one),
    ("double_ord_and_ord", 1395000, run_double_ord_and_ord),
    ("double_ueq_and_oeq", 838000, run_double_ueq_and_oeq),
    ("double_ueq_and_ogt", 946000, run_double_ueq_and_ogt),
    ("double_ueq_and_oge", 857000, run_double_ueq_and_oge),
    ("double_ueq_and_olt", 1014000, run_double_ueq_and_olt),
    ("double_ueq_and_ole", 839000, run_double_ueq_and_ole),
    ("double_ueq_and_one", 951000, run_double_ueq_and_one),
    ("double_ueq_and_ord", 432000, run_double_ueq_and_ord),
    ("double_ueq_and_ueq", 857000, run_double_ueq_and_ueq),
    ("double_ugt_and_oeq", 1026000, run_double_ugt_and_oeq),
    ("double_ugt_and_ogt", 908000, run_double_ugt_and_ogt),
    ("double_ugt_and_oge", 908000, run_double_ugt_and_oge),
    ("double_ugt_and_olt", 1014000, run_double_ugt_and_olt),
    ("double_ugt_and_ole", 913000, run_double_ugt_and_ole),
    ("double_ugt_and_one", 875000, run_double_ugt_and_one),
    ("double_ugt_and_ord", 470000, run_double_ugt_and_ord),
    ("double_ugt_and_ueq", 876000, run_double_ugt_and_ueq),
    ("double_ugt_and_ugt", 843000, run_double_ugt_and_ugt),
    ("double_uge_and_oeq", 892000, run_double_uge_and_oeq),
    ("double_uge_and_ogt", 895000, run_double_uge_and_ogt),
    ("double_uge_and_oge", 874000, run_double_uge_and_oge),
    ("double_uge_and_olt", 909000, run_double_uge_and_olt),
    ("double_uge_and_ole", 883000, run_double_uge_and_ole),
    ("double_uge_and_one", 894000, run_double_uge_and_one),
    ("double_uge_and_ord", 468000, run_double_uge_and_ord),
    ("double_uge_and_ueq", 873000, run_double_uge_and_ueq),
    ("double_uge_and_ugt", 1490000, run_double_uge_and_ugt),
    ("double_uge_and_uge", 818000, run_double_uge_and_uge),
    ("double_ult_and_oeq", 1013000, run_double_ult_and_oeq),
    ("double_ult_and_ogt", 1020000, run_double_ult_and_ogt),
    ("double_ult_and_oge", 909000, run_double_ult_and_oge),
    ("double_ult_and_olt", 908000, run_double_ult_and_olt),
    ("double_ult_and_ole", 858000, run_double_ult_and_ole),
    ("double_ult_and_one", 840000, run_double_ult_and_one),
    ("double_ult_and_ord", 471000, run_double_ult_and_ord),
    ("double_ult_and_ueq", 847000, run_double_ult_and_ueq),
    ("double_ult_and_ugt", 1572000, run_double_ult_and_ugt),
    ("double_ult_and_uge", 1570000, run_double_ult_and_uge),
    ("double_ult_and_ult", 829000, run_double_ult_and_ult),
    ("double_ule_and_oeq", 897000, run_double_ule_and_oeq),
    ("double_ule_and_ogt", 891000, run_double_ule_and_ogt),
    ("double_ule_and_oge", 897000, run_double_ule_and_oge),
    ("double_ule_and_olt", 894000, run_double_ule_and_olt),
    ("double_ule_and_ole", 909000, run_double_ule_and_ole),
    ("double_ule_and_one", 837000, run_double_ule_and_one),
    ("double_ule_and_ord", 462000, run_double_ule_and_ord),
    ("double_ule_and_ueq", 1408000, run_double_ule_and_ueq),
    ("double_ule_and_ugt", 1547000, run_double_ule_and_ugt),
    ("double_ule_and_uge", 1439000, run_double_ule_and_uge),
    ("double_ule_and_ult", 1453000, run_double_ule_and_ult),
    ("double_ule_and_ule", 780000, run_double_ule_and_ule),
    ("double_une_and_oeq", 1375000, run_double_une_and_oeq),
    ("double_une_and_ogt", 857000, run_double_une_and_ogt),
    ("double_une_and_oge", 897000, run_double_une_and_oge),
    ("double_une_and_olt", 869000, run_double_une_and_olt),
    ("double_une_and_ole", 886000, run_double_une_and_ole),
    ("double_une_and_one", 913000, run_double_une_and_one),
    ("double_une_and_ord", 1332000, run_double_une_and_ord),
    ("double_une_and_ueq", 881000, run_double_une_and_ueq),
    ("double_une_and_ugt", 1499000, run_double_une_and_ugt),
    ("double_une_and_uge", 1364000, run_double_une_and_uge),
    ("double_une_and_ult", 1431000, run_double_une_and_ult),
    ("double_une_and_ule", 1438000, run_double_une_and_ule),
    ("double_une_and_une", 1240000, run_double_une_and_une),
    ("double_uno_and_oeq", 1724000, run_double_uno_and_oeq),
    ("double_uno_and_ogt", 1704000, run_double_uno_and_ogt),
    ("double_uno_and_oge", 1682000, run_double_uno_and_oge),
    ("double_uno_and_olt", 1696000, run_double_uno_and_olt),
    ("double_uno_and_ole", 1719000, run_double_uno_and_ole),
    ("double_uno_and_one", 611000, run_double_uno_and_one),
    ("double_uno_and_ord", 1405000, run_double_uno_and_ord),
    ("double_uno_and_ueq", 337000, run_double_uno_and_ueq),
    ("double_uno_and_ugt", 1301000, run_double_uno_and_ugt),
    ("double_uno_and_uge", 1426000, run_double_uno_and_uge),
    ("double_uno_and_ult", 1432000, run_double_uno_and_ult),
    ("double_uno_and_ule", 1338000, run_double_uno_and_ule),
    ("double_uno_and_une", 1247000, run_double_uno_and_une),
    ("double_uno_and_uno", 1256000, run_double_uno_and_uno),
    ("double_oeq_or_oeq", 1150000, run_double_oeq_or_oeq),
    ("double_ogt_or_oeq", 1609000, run_double_ogt_or_oeq),
    ("double_ogt_or_ogt", 818000, run_double_ogt_or_ogt),
    ("double_oge_or_oeq", 1611000, run_double_oge_or_oeq),
    ("double_oge_or_ogt", 1569000, run_double_oge_or_ogt),
    ("double_oge_or_oge", 641000, run_double_oge_or_oge),
    ("double_olt_or_oeq", 1575000, run_double_olt_or_oeq),
    ("double_olt_or_ogt", 846000, run_double_olt_or_ogt),
    ("double_olt_or_oge", 1553000, run_double_olt_or_oge),
    ("double_olt_or_olt", 506000, run_double_olt_or_olt),
    ("double_ole_or_oeq", 1594000, run_double_ole_or_oeq),
    ("double_ole_or_ogt", 1596000, run_double_ole_or_ogt),
    ("double_ole_or_oge", 1574000, run_double_ole_or_oge),
    ("double_ole_or_olt", 845000, run_double_ole_or_olt),
    ("double_ole_or_ole", 536000, run_double_ole_or_ole),
    ("double_one_or_oeq", 550000, run_double_one_or_oeq),
    ("double_one_or_ogt", 548000, run_double_one_or_ogt),
    ("double_one_or_oge", 558000, run_double_one_or_oge),
    ("double_one_or_olt", 689000, run_double_one_or_olt),
    ("double_one_or_ole", 558000, run_double_one_or_ole),
    ("double_one_or_one", 550000, run_double_one_or_one),
    ("double_ord_or_oeq", 725000, run_double_ord_or_oeq),
    ("double_ord_or_ogt", 308000, run_double_ord_or_ogt),
    ("double_ord_or_oge", 558000, run_double_ord_or_oge),
    ("double_ord_or_olt", 560000, run_double_ord_or_olt),
    ("double_ord_or_ole", 548000, run_double_ord_or_ole),
    ("double_ord_or_one", 242000, run_double_ord_or_one),
    ("double_ord_or_ord", 759000, run_double_ord_or_ord),
    ("double_ueq_or_oeq", 548000, run_double_ueq_or_oeq),
    ("double_ueq_or_ogt", 539000, run_double_ueq_or_ogt),
    ("double_ueq_or_oge", 538000, run_double_ueq_or_oge),
    ("double_ueq_or_olt", 607000, run_double_ueq_or_olt),
    ("double_ueq_or_ole", 642000, run_double_ueq_or_ole),
    ("double_ueq_or_one", 734000, run_double_ueq_or_one),
    ("double_ueq_or_ord", 772000, run_double_ueq_or_ord),
    ("double_ueq_or_ueq", 773000, run_double_ueq_or_ueq),
    ("double_ugt_or_oeq", 1545000, run_double_ugt_or_oeq),
    ("double_ugt_or_ogt", 852000, run_double_ugt_or_ogt),
    ("double_ugt_or_oge", 1524000, run_double_ugt_or_oge),
    ("double_ugt_or_olt", 1457000, run_double_ugt_or_olt),
    ("double_ugt_or_ole", 1154000, run_double_ugt_or_ole),
    ("double_ugt_or_one", 850000, run_double_ugt_or_one),
    ("double_ugt_or_ord", 1424000, run_double_ugt_or_ord),
    ("double_ugt_or_ueq", 855000, run_double_ugt_or_ueq),
    ("double_ugt_or_ugt", 845000, run_double_ugt_or_ugt),
    ("double_uge_or_oeq", 1554000, run_double_uge_or_oeq),
    ("double_uge_or_ogt", 1511000, run_double_uge_or_ogt),
    ("double_uge_or_oge", 1515000, run_double_uge_or_oge),
    ("double_uge_or_olt", 1196000, run_double_uge_or_olt),
    ("double_uge_or_ole", 1712000, run_double_uge_or_ole),
    ("double_uge_or_one", 1005000, run_double_uge_or_one),
    ("double_uge_or_ord", 1659000, run_double_uge_or_ord),
    ("double_uge_or_ueq", 868000, run_double_uge_or_ueq),
    ("double_uge_or_ugt", 1527000, run_double_uge_or_ugt),
    ("double_uge_or_uge", 791000, run_double_uge_or_uge),
    ("double_ult_or_oeq", 1558000, run_double_ult_or_oeq),
    ("double_ult_or_ogt", 1520000, run_double_ult_or_ogt),
    ("double_ult_or_oge", 1181000, run_double_ult_or_oge),
    ("double_ult_or_olt", 1471000, run_double_ult_or_olt),
    ("double_ult_or_ole", 1531000, run_double_ult_or_ole),
    ("double_ult_or_one", 877000, run_double_ult_or_one),
    ("double_ult_or_ord", 1675000, run_double_ult_or_ord),
    ("double_ult_or_ueq", 813000, run_double_ult_or_ueq),
    ("double_ult_or_ugt", 1521000, run_double_ult_or_ugt),
    ("double_ult_or_uge", 1717000, run_double_ult_or_uge),
    ("double_ult_or_ult", 839000, run_double_ult_or_ult),
    ("double_ule_or_oeq", 1560000, run_double_ule_or_oeq),
    ("double_ule_or_ogt", 1221000, run_double_ule_or_ogt),
    ("double_ule_or_oge", 1690000, run_double_ule_or_oge),
    ("double_ule_or_olt", 1514000, run_double_ule_or_olt),
    ("double_ule_or_ole", 1504000, run_double_ule_or_ole),
    ("double_ule_or_one", 1596000, run_double_ule_or_one),
    ("double_ule_or_ord", 1686000, run_double_ule_or_ord),
    ("double_ule_or_ueq", 1302000, run_double_ule_or_ueq),
    ("double_ule_or_ugt", 1720000, run_double_ule_or_ugt),
    ("double_ule_or_uge", 1694000, run_double_ule_or_uge),
    ("double_ule_or_ult", 1512000, run_double_ule_or_ult),
    ("double_ule_or_ule", 819000, run_double_ule_or_ule),
    ("double_une_or_oeq", 1353000, run_double_une_or_oeq),
    ("double_une_or_ogt", 1402000, run_double_une_or_ogt),
    ("double_une_or_oge", 1667000, run_double_une_or_oge),
    ("double_une_or_olt", 1492000, run_double_une_or_olt),
    ("double_une_or_ole", 1627000, run_double_une_or_ole),
    ("double_une_or_one", 419000, run_double_une_or_one),
    ("double_une_or_ord", 1615000, run_double_une_or_ord),
    ("double_une_or_ueq", 987000, run_double_une_or_ueq),
    ("double_une_or_ugt", 1478000, run_double_une_or_ugt),
    ("double_une_or_uge", 1665000, run_double_une_or_uge),
    ("double_une_or_ult", 1478000, run_double_une_or_ult),
    ("double_une_or_ule", 1677000, run_double_une_or_ule),
    ("double_une_or_une", 1205000, run_double_une_or_une),
    ("double_uno_or_oeq", 1322000, run_double_uno_or_oeq),
    ("double_uno_or_ogt", 740000, run_double_uno_or_ogt),
    ("double_uno_or_oge", 736000, run_double_uno_or_oge),
    ("double_uno_or_olt", 749000, run_double_uno_or_olt),
    ("double_uno_or_ole", 713000, run_double_uno_or_ole),
    ("double_uno_or_one", 437000, run_double_uno_or_one),
    ("double_uno_or_ord", 1464000, run_double_uno_or_ord),
    ("double_uno_or_ueq", 438000, run_double_uno_or_ueq),
    ("double_uno_or_ugt", 1456000, run_double_uno_or_ugt),
    ("double_uno_or_uge", 1432000, run_double_uno_or_uge),
    ("double_uno_or_ult", 1483000, run_double_uno_or_ult),
    ("double_uno_or_ule", 1433000, run_double_uno_or_ule),
    ("double_uno_or_une", 1249000, run_double_uno_or_une),
    ("double_uno_or_uno", 1290000, run_double_uno_or_uno),
    ("xor_lt_gt", 1776000, run_xor_lt_gt),
    ("xor_lt_eq", 1879000, run_xor_lt_eq),
    ("xor_lt_ne", 1866000, run_xor_lt_ne),
    ("xor_le_ge", 1813000, run_xor_le_ge),
    ("xor_le_eq", 1871000, run_xor_le_eq),
    ("xor_le_ne", 1820000, run_xor_le_ne),
    ("shift_zero", 1851000, run_shift_zero),
    ("cancel_offset", 1706000, run_cancel_offset),
    ("negate_wide", 1913000, run_negate_wide),
    ("bound_default", 1957000, run_bound_default),
    ("integer_identity", 1978000, run_integer_identity),
    ("xor_low_byte", 2121000, run_xor_low_byte),
    ("sum_sign_bit", 2048000, run_sum_sign_bit),
    ("opposite_masks", 2190000, run_opposite_masks),
    ("three_values", 619000, run_three_values),
    ("zero_mask", 2170000, run_zero_mask),
    ("subtract_scale", 2151000, run_subtract_scale),
    ("add_threshold", 1857000, run_add_threshold),
    ("compare_complement", 1851000, run_compare_complement),
    ("mul_magnitudes", 1631000, run_mul_magnitudes),
    ("sign_difference", 1773000, run_sign_difference),
    ("subtract_common", 1871000, run_subtract_common),
    (
        "quotient_negative_test",
        1898000,
        run_quotient_negative_test,
    ),
    ("negative_quotient", 1810000, run_negative_quotient),
    ("remainder_product", 820000, run_remainder_product),
    ("remainder_negated", 800000, run_remainder_negated),
    ("rotate_equality", 1847000, run_rotate_equality),
    ("is_high_bit", 2143000, run_is_high_bit),
    ("sum_if_positive", 1874000, run_sum_if_positive),
    ("count_if_negative", 1758000, run_count_if_negative),
    ("unsigned_product_wide", 1687000, run_unsigned_product_wide),
    ("round_to_single", 1160000, run_round_to_single),
    ("outside_normal", 1404000, run_outside_normal),
    ("sign_toggle", 1751000, run_sign_toggle),
    ("floating_int", 1462000, run_floating_int),
    ("zero_after_cast", 1671000, run_zero_after_cast),
    ("ordered_le_branch", 1716000, run_ordered_le_branch),
    (
        "subtract_narrow_negation",
        1331000,
        run_subtract_narrow_negation,
    ),
    ("clip_positive", 1988000, run_clip_positive),
    ("half_if_two", 630000, run_half_if_two),
    ("minimum_signed", 1651000, run_minimum_signed),
    ("maximum_signed", 1565000, run_maximum_signed),
    ("maximum_finite", 1676000, run_maximum_finite),
    ("pow_one", 1176000, run_pow_one),
    ("pow_zero", 1168000, run_pow_zero),
    ("exp_byte", 576000, run_exp_byte),
    ("opposite_float_bits", 792000, run_opposite_float_bits),
    ("div_49152_gt_neg49152", 2166000, run_div_49152_gt_neg49152),
    ("div_49152_ge_neg49152", 2069000, run_div_49152_ge_neg49152),
    ("div_49152_lt_49152", 2164000, run_div_49152_lt_49152),
    ("div_49152_le_49152", 1001000, run_div_49152_le_49152),
    ("div_46340_ge_neg46341", 1002000, run_div_46340_ge_neg46341),
    ("div_46340_le_46341", 2162000, run_div_46340_le_46341),
    ("div_49152_ne_neg49152", 2141000, run_div_49152_ne_neg49152),
    ("div_49152_ne_49152", 988000, run_div_49152_ne_49152),
    (
        "div_neg49152_gt_neg49152",
        944000,
        run_div_neg49152_gt_neg49152,
    ),
    (
        "div_neg49152_ge_neg49152",
        1806000,
        run_div_neg49152_ge_neg49152,
    ),
    ("div_neg49152_lt_49152", 1809000, run_div_neg49152_lt_49152),
    ("div_neg49152_le_49152", 1810000, run_div_neg49152_le_49152),
    (
        "div_neg46340_ge_neg46341",
        1714000,
        run_div_neg46340_ge_neg46341,
    ),
    ("div_neg46340_le_46341", 1809000, run_div_neg46340_le_46341),
    ("div_neg49152_ne_49152", 1772000, run_div_neg49152_ne_49152),
    (
        "div_neg49152_ne_neg49152",
        1817000,
        run_div_neg49152_ne_neg49152,
    ),
    ("div_49152_gt_49152", 2123000, run_div_49152_gt_49152),
    ("div_49152_ge_49152", 2145000, run_div_49152_ge_49152),
    ("div_49152_lt_neg49152", 1001000, run_div_49152_lt_neg49152),
    ("div_49152_le_neg49152", 981000, run_div_49152_le_neg49152),
    ("div_46340_gt_46341", 2148000, run_div_46340_gt_46341),
    ("div_46340_lt_neg46341", 957000, run_div_46340_lt_neg46341),
    ("div_49152_eq_neg49152", 2148000, run_div_49152_eq_neg49152),
    ("div_49152_eq_49152", 969000, run_div_49152_eq_49152),
    ("div_neg49152_gt_49152", 958000, run_div_neg49152_gt_49152),
    ("div_neg49152_ge_49152", 1775000, run_div_neg49152_ge_49152),
    (
        "div_neg49152_lt_neg49152",
        1777000,
        run_div_neg49152_lt_neg49152,
    ),
    (
        "div_neg49152_le_neg49152",
        1773000,
        run_div_neg49152_le_neg49152,
    ),
    ("div_neg46340_gt_46341", 941000, run_div_neg46340_gt_46341),
    (
        "div_neg46340_lt_neg46341",
        944000,
        run_div_neg46340_lt_neg46341,
    ),
    ("div_neg49152_eq_49152", 1828000, run_div_neg49152_eq_49152),
    (
        "div_neg49152_eq_neg49152",
        454000,
        run_div_neg49152_eq_neg49152,
    ),
    ("div_46340_gt_neg46341", 1723000, run_div_46340_gt_neg46341),
    ("div_46340_ge_46341", 1736000, run_div_46340_ge_46341),
    ("div_46340_lt_46341", 1729000, run_div_46340_lt_46341),
    ("div_46340_le_neg46341", 1753000, run_div_46340_le_neg46341),
    ("div_46340_eq_neg46341", 1785000, run_div_46340_eq_neg46341),
    ("div_46340_eq_46341", 1771000, run_div_46340_eq_46341),
    ("div_46340_ne_neg46341", 1787000, run_div_46340_ne_neg46341),
    ("div_46340_ne_46341", 1801000, run_div_46340_ne_46341),
    ("div_15_gt_neg15", 1723000, run_div_15_gt_neg15),
    ("div_15_gt_15", 1672000, run_div_15_gt_15),
    ("div_15_ge_neg15", 1640000, run_div_15_ge_neg15),
    ("div_15_ge_15", 1669000, run_div_15_ge_15),
    ("div_15_lt_neg15", 1720000, run_div_15_lt_neg15),
    ("div_15_lt_15", 1678000, run_div_15_lt_15),
    ("div_15_le_neg15", 1723000, run_div_15_le_neg15),
    ("div_15_le_15", 1667000, run_div_15_le_15),
    ("div_15_eq_neg15", 1753000, run_div_15_eq_neg15),
    ("div_15_eq_15", 1570000, run_div_15_eq_15),
    ("div_15_ne_neg15", 1771000, run_div_15_ne_neg15),
    ("div_15_ne_15", 1735000, run_div_15_ne_15),
    (
        "div_neg46340_gt_neg46341",
        1684000,
        run_div_neg46340_gt_neg46341,
    ),
    ("div_neg46340_ge_46341", 1606000, run_div_neg46340_ge_46341),
    ("div_neg46340_lt_46341", 1592000, run_div_neg46340_lt_46341),
    (
        "div_neg46340_le_neg46341",
        1700000,
        run_div_neg46340_le_neg46341,
    ),
    ("div_neg46340_eq_46341", 1713000, run_div_neg46340_eq_46341),
    (
        "div_neg46340_eq_neg46341",
        1704000,
        run_div_neg46340_eq_neg46341,
    ),
    ("div_neg46340_ne_46341", 1670000, run_div_neg46340_ne_46341),
    (
        "div_neg46340_ne_neg46341",
        1705000,
        run_div_neg46340_ne_neg46341,
    ),
    ("div_neg15_gt_15", 1680000, run_div_neg15_gt_15),
    ("div_neg15_gt_neg15", 1618000, run_div_neg15_gt_neg15),
    ("div_neg15_ge_15", 1675000, run_div_neg15_ge_15),
    ("div_neg15_ge_neg15", 1627000, run_div_neg15_ge_neg15),
    ("div_neg15_lt_15", 1620000, run_div_neg15_lt_15),
    ("div_neg15_lt_neg15", 1642000, run_div_neg15_lt_neg15),
    ("div_neg15_le_15", 1676000, run_div_neg15_le_15),
    ("div_neg15_le_neg15", 1626000, run_div_neg15_le_neg15),
    ("div_neg15_eq_15", 1715000, run_div_neg15_eq_15),
    ("div_neg15_eq_neg15", 1533000, run_div_neg15_eq_neg15),
    ("div_neg15_ne_15", 1734000, run_div_neg15_ne_15),
    ("div_neg15_ne_neg15", 1673000, run_div_neg15_ne_neg15),
    ("div_neg15_gt_0", 1642000, run_div_neg15_gt_0),
    ("div_15_gt_0", 1677000, run_div_15_gt_0),
    ("div_neg15_ge_0", 1626000, run_div_neg15_ge_0),
    ("div_15_ge_0", 1609000, run_div_15_ge_0),
    ("div_neg15_lt_0", 1630000, run_div_neg15_lt_0),
    ("div_15_lt_0", 1679000, run_div_15_lt_0),
    ("div_neg15_le_0", 1624000, run_div_neg15_le_0),
    ("div_15_le_0", 1674000, run_div_15_le_0),
    ("div_neg15_eq_0", 1660000, run_div_neg15_eq_0),
    ("div_15_eq_0", 1602000, run_div_15_eq_0),
    ("div_neg15_ne_0", 1653000, run_div_neg15_ne_0),
    ("div_15_ne_0", 1733000, run_div_15_ne_0),
    ("xor_floor", 1959000, run_xor_floor),
    ("mask_below", 1816000, run_mask_below),
    ("mask_absorb", 1521000, run_mask_absorb),
    ("shift_swap", 1522000, run_shift_swap),
    ("byte_pair", 1656000, run_byte_pair),
    ("byte_ne_pair", 1608000, run_byte_ne_pair),
    ("exclusive_or_not", 2133000, run_exclusive_or_not),
    ("product_choice", 1478000, run_product_choice),
    ("logical_reuse", 1044000, run_logical_reuse),
    ("limit_join", 1659000, run_limit_join),
    ("masked_choice", 1451000, run_masked_choice),
    ("downshift_until", 201000, run_downshift_until),
    ("bool_subtract", 1657000, run_bool_subtract),
    ("mixed_disjunction", 496000, run_mixed_disjunction),
    ("constant_shift_bit", 1800000, run_constant_shift_bit),
    ("low_mask", 1903000, run_low_mask),
    ("logic_xor", 1530000, run_logic_xor),
    ("reachable_extremes", 1205000, run_reachable_extremes),
    ("two_masks_sum", 1450000, run_two_masks_sum),
    ("select_magnitude", 1129000, run_select_magnitude),
    ("shift_signum", 1540000, run_shift_signum),
    ("negated_threshold", 1748000, run_negated_threshold),
    ("saturating_candidate", 1840000, run_saturating_candidate),
    (
        "signed_difference_test",
        1448000,
        run_signed_difference_test,
    ),
    ("mask_equivalence", 1854000, run_mask_equivalence),
    ("add_alignment", 2143000, run_add_alignment),
    ("disjoint_ors", 1461000, run_disjoint_ors),
    ("masked_remainder", 1826000, run_masked_remainder),
    ("low_bit_fact", 2016000, run_low_bit_fact),
    ("mixed_masks", 1818000, run_mixed_masks),
    ("bool_offsets", 1855000, run_bool_offsets),
    ("copy_nested_fields", 700000, run_copy_nested_fields),
    ("dispatch_4", 388000, run_dispatch_4),
    ("dispatch_32", 248000, run_dispatch_32),
    ("dispatch_252", 169000, run_dispatch_252),
    ("scaled_add", 133000, run_scaled_add),
    ("positive_or_one", 112000, run_positive_or_one),
    ("increment_values", 146000, run_increment_values),
    ("element_product", 125000, run_element_product),
    ("excluding_four", 2000000, run_excluding_four),
    ("repeat_condition", 1200000, run_repeat_condition),
    ("self_quotient", 1500000, run_self_quotient),
    ("count_exit", 500000, run_count_exit),
    ("last_even_index", 130000, run_last_even_index),
    ("stride_clear", 150000, run_stride_clear),
    ("paired-byte-ranges", 1400000, run_paired_byte_ranges),
];

fn next(s: u64) -> u64 {
    s.wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(arg) = args.next() else {
        std::process::exit(2)
    };
    if arg == "list" {
        for (name, rounds, _) in CASES {
            println!("{name}\t{rounds}");
        }
        return;
    }
    let Some(only) = args.next() else {
        std::process::exit(2)
    };
    let Ok(n) = arg.parse::<u64>() else {
        std::process::exit(2)
    };
    if n == 0 {
        std::process::exit(2);
    }
    for &(name, _, run) in CASES {
        if name == only {
            let (ns, h) = run(n);
            let ps = ns * 1000 / u128::from(n);
            println!("{name}\t{ps}\t{h:016x}");
            return;
        }
    }
    std::process::exit(2);
}
