use std::{env, fmt::Write, time::Instant};
struct Entry {
    key: usize,
    flags: usize,
    size: usize,
    name: String,
}
struct Link {
    name: String,
    key: usize,
    flags: usize,
    size: usize,
    next: Option<Box<Link>>,
}
struct Sample {
    masked: Vec<u8>,
    busy: Vec<u8>,
    status: Vec<u8>,
    blanks: Vec<u8>,
    bytes: Vec<u8>,
    rows: Vec<Entry>,
    head: Option<Box<Link>>,
    test: fn(u8) -> bool,
    target: usize,
}
fn next(s: usize) -> usize {
    let a = s ^ (s << 13);
    let b = a ^ (a >> 7);
    b ^ (b << 17)
}
fn exact(x: u8) -> bool {
    x == 255
}
fn high(x: u8) -> bool {
    x >= 128
}
fn sample(id: usize) -> Sample {
    let mut s = next(741019 + id);
    let stop = match id % 4 {
        0 => 2,
        1 => 127,
        2 => 255,
        _ => s % 255,
    };
    let mut bytes = Vec::with_capacity(255);
    let mut rows = Vec::with_capacity(255);
    for i in 0..255 {
        s = next(s);
        let x = if i == stop { 255 } else { (s >> 32) & 127 };
        let key = if i == stop { 4096 } else { i * 8 + 1 };
        let flags = if i == stop {
            255
        } else if id & 4 == 0 {
            i & 15
        } else {
            x
        };
        bytes.push(x as u8);
        rows.push(Entry {
            key,
            flags,
            size: (s & 63) + 1,
            name: if flags == 0 {
                ".".into()
            } else if flags == 1 {
                "..".into()
            } else if flags == 2 {
                ".meta".into()
            } else if flags & 7 == 0 {
                format!("db/item-{key}")
            } else {
                format!("item-{key}")
            },
        });
    }
    let mut head = None;
    for r in rows.iter().rev() {
        head = Some(Box::new(Link {
            name: r.name.clone(),
            key: r.key,
            flags: r.flags,
            size: r.size,
            next: head,
        }));
    }
    Sample {
        masked: bytes
            .iter()
            .map(|&x| if x == 255 { 128 } else { x })
            .collect(),
        busy: bytes
            .iter()
            .map(|&x| if x == 255 { 0 } else { x + 128 })
            .collect(),
        status: (0..255).map(|i| if i == stop { 2 } else { 1 }).collect(),
        blanks: (0..255).map(|i| if i == stop { 65 } else { 32 }).collect(),
        bytes,
        rows,
        head,
        test: match s % 5 {
            0 => exact,
            1 => high,
            2 => is_missing,
            3 => is_end,
            _ => is_reserved,
        },
        target: stop,
    }
}
fn mix(h: usize, x: usize) -> usize {
    (h ^ x).wrapping_mul(1099511628211)
}
fn hash_bytes(data: &[u8]) -> usize {
    data.iter()
        .fold(14695981039346656037, |h, &x| mix(h, x as usize))
}
fn width(x: u8) -> Result<usize, u8> {
    if x > 127 {
        return Err(x);
    }
    if x == 9 {
        return Ok(4);
    }
    Ok(if x < 32 { 0 } else { 1 })
}
fn packed(x: u8) -> Option<usize> {
    if x == 255 {
        return None;
    }
    Some(if x < 64 { 1 } else { 2 })
}
#[inline(never)]
fn label_equal(name: &str, target: &str) -> bool {
    if let Some((_, suffix)) = name.split_once('/') {
        return label_equal(suffix, target);
    }
    if name.len() != target.len() {
        return false;
    }
    for (x, y) in name.bytes().zip(target.bytes()) {
        if !x.eq_ignore_ascii_case(&y) {
            return false;
        }
    }
    true
}
fn read_byte(data: &[u8], at: &mut usize) -> Option<u8> {
    let x = *data.get(*at)?;
    *at += 1;
    Some(x)
}
fn read_entry<'a>(rows: &'a [Entry], at: &mut usize) -> Option<&'a Entry> {
    let row = rows.get(*at)?;
    *at += 1;
    Some(row)
}
fn field(data: &[u8], at: &mut usize) -> Option<usize> {
    if *at == data.len() {
        return None;
    }
    let start = *at;
    while *at < data.len() && data[*at] >= 16 {
        *at += 1
    }
    let size = *at - start;
    if *at < data.len() {
        *at += 1
    }
    Some(size)
}
fn chunk<'a>(data: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    if *at == data.len() {
        return None;
    }
    let start = *at;
    *at = (*at + 16).min(data.len());
    Some(&data[start..*at])
}

fn blank(x: u8) -> bool {
    x == 32 || x == 9
}

#[inline(never)]
fn skip_blanks(c: &Sample) -> (usize, usize) {
    for (i, &x) in c.blanks.iter().enumerate() {
        if !blank(x) {
            return (i + 1, i);
        }
    }
    (c.blanks.len(), c.blanks.len())
}

#[inline(never)]
fn callback_find(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    for &x in &c.bytes {
        n += 1;
        if (c.test)(x) {
            return (n, n - 1);
        }
    }
    (n, c.bytes.len())
}

#[inline(never)]
fn copy_ascii(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf = Vec::new();
    for &x in &c.bytes {
        n += 1;
        if high(x) {
            break;
        }
        buf.push(x);
    }
    (n, hash_bytes(&buf))
}

#[inline(never)]
fn match_label(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    for row in &c.rows {
        n += 1;
        if label_equal(&row.name, "ITEM-4096") {
            return (n, row.key);
        }
    }
    (n, 0)
}

#[inline(never)]
fn pack_fields(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut total = 0usize;
    for &x in &c.bytes {
        n += 1;
        let Some(size) = packed(x) else { break };
        total += size;
    }
    (n, total)
}

#[inline(never)]
fn read_partial(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut total = 0usize;
    for &x in &c.bytes {
        n += 1;
        match transfer(x) {
            Err(0) => continue,
            Err(_) => break,
            Ok(size) => total += size,
        }
    }
    (n, total)
}

#[inline(never)]
fn cell_width(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut total = 0usize;
    for &x in &c.bytes {
        n += 1;
        let Ok(size) = width(x) else { break };
        total += size;
    }
    (n, total)
}

#[inline(never)]
fn read_line(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf = Vec::new();
    let mut at = 0usize;
    while let Some(x) = read_byte(&c.bytes, &mut at) {
        n += 1;
        if x == 255 {
            break;
        }
        buf.push(x);
    }
    (n, hash_bytes(&buf))
}

#[inline(never)]
fn sift_down(c: &Sample) -> (usize, usize) {
    let mut heap = vec![65usize; 63];
    let mut n = 0;
    for row in &c.rows {
        heap[0] = row.size;
        let mut i = 0;
        while i * 2 + 1 < heap.len() {
            n += 1;
            let mut child = i * 2 + 1;
            if child + 1 < heap.len() && heap[child + 1] > heap[child] {
                child += 1
            }
            if heap[i] >= heap[child] {
                break;
            }
            heap.swap(i, child);
            i = child;
        }
    }
    (n, sum_keys(heap))
}
#[inline(never)]
fn drain_chunks(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut buf = Vec::new();
    while let Some(part) = chunk(&c.bytes, &mut at) {
        n += 1;
        buf.extend_from_slice(part);
    }
    (n, hash_bytes(&buf))
}

#[inline(never)]
fn select_entries(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut total = 0usize;
    while let Some(row) = read_entry(&c.rows, &mut at) {
        n += 1;
        if row.flags & 3 != 0 {
            continue;
        }
        if row.size > 12 {
            total += row.size;
        }
    }
    (n, total)
}

#[inline(never)]
fn discard_line(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    while let Some(x) = read_byte(&c.bytes, &mut at) {
        n += 1;
        if x == 255 {
            break;
        }
    }
    (n, at)
}

#[inline(never)]
fn consume_spaces(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    while let Some(x) = read_byte(&c.blanks, &mut at) {
        n += 1;
        if x != 32 {
            break;
        }
    }
    (n, at)
}

#[inline(never)]
fn drain_events(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut total = 0usize;
    while let Some(x) = read_byte(&c.bytes, &mut at) {
        n += 1;
        if x == 0 {
            break;
        }
        total += usize::from(x);
    }
    (n, total)
}

#[inline(never)]
fn option_stream(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut total = 0usize;
    while let Some(x) = read_byte(&c.bytes, &mut at) {
        n += 1;
        total = match x & 3 {
            0 => total | 1,
            1 => total & 254,
            2 => total ^ 2,
            _ => total + 4,
        };
    }
    (n, total)
}

#[inline(never)]
fn longest_line(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut total = 0usize;
    while let Some(size) = field(&c.bytes, &mut at) {
        n += 1;
        if size > total {
            total = size;
        }
    }
    (n, total)
}

#[inline(never)]
fn count_lines(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut total = 0usize;
    while let Some(x) = read_byte(&c.bytes, &mut at) {
        n += 1;
        if x == 10 {
            total += 1;
        }
    }
    (n, total)
}

#[inline(never)]
fn split_fields(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut total = 0usize;
    while let Some(size) = field(&c.bytes, &mut at) {
        n += 1;
        total = mix(total, size);
    }
    (n, total)
}

#[inline(never)]
fn class_counts(c: &Sample) -> (usize, usize) {
    let mut bins = vec![0usize; 12];
    let mut at = 0;
    while let Some(x) = read_byte(&c.bytes, &mut at) {
        let k = if x.is_ascii_digit() {
            usize::from(x - 48)
        } else if blank(x) || x == 10 {
            10
        } else {
            11
        };
        bins[k] += 1;
    }
    (at, bins.into_iter().fold(0, mix))
}

#[inline(never)]
fn find_feature(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    while let Some(row) = read_entry(&c.rows, &mut at) {
        n += 1;
        if row.flags & 128 != 0 {
            return (n, row.key);
        }
    }
    (n, 0)
}

#[inline(never)]
fn parent_marker(c: &Sample) -> (usize, usize) {
    let mut cur = c.head.as_deref();
    let mut n = 0usize;
    while let Some(node) = cur {
        n += 1;
        if node.flags == 255 {
            return (n, node.key);
        }
        cur = node.next.as_deref();
    }
    (n, 0)
}

#[inline(never)]
fn chain_key(c: &Sample) -> (usize, usize) {
    let mut cur = c.head.as_deref();
    let mut n = 0usize;
    while let Some(node) = cur {
        n += 1;
        if node.key == 4096 {
            return (n, node.size);
        }
        cur = node.next.as_deref();
    }
    (n, 0)
}

#[inline(never)]
fn chain_range(c: &Sample) -> (usize, usize) {
    let mut cur = c.head.as_deref();
    let mut n = 0usize;
    while let Some(node) = cur {
        n += 1;
        if node.key <= 4096 && 4096 < node.key + node.size {
            return (n, node.key);
        }
        cur = node.next.as_deref();
    }
    (n, 0)
}

#[inline(never)]
fn chain_name(c: &Sample) -> (usize, usize) {
    let mut cur = c.head.as_deref();
    let mut n = 0usize;
    while let Some(node) = cur {
        n += 1;
        if node.name == "item-4096" {
            return (n, node.size);
        }
        cur = node.next.as_deref();
    }
    (n, 0)
}

#[inline(never)]
fn chain_live(c: &Sample) -> (usize, usize) {
    let mut cur = c.head.as_deref();
    let mut n = 0usize;
    while let Some(node) = cur {
        n += 1;
        if node.flags & 1 != 0 && node.key == 4096 {
            return (n, node.size);
        }
        cur = node.next.as_deref();
    }
    (n, 0)
}

#[inline(never)]
fn chain_flags(c: &Sample) -> (usize, usize) {
    let mut cur = c.head.as_deref();
    let mut n = 0usize;
    while let Some(node) = cur {
        n += 1;
        if node.flags & 131 == 131 {
            return (n, node.key);
        }
        cur = node.next.as_deref();
    }
    (n, 0)
}

#[inline(never)]
fn chain_attempt(c: &Sample) -> (usize, usize) {
    let mut cur = c.head.as_deref();
    let mut n = 0usize;
    while let Some(node) = cur {
        n += 1;
        if node.flags & 1 != 0 && (c.test)(node.flags as u8) {
            return (n, node.key);
        }
        cur = node.next.as_deref();
    }
    (n, 0)
}

#[inline(never)]
fn chain_budget(c: &Sample) -> (usize, usize) {
    let mut cur = c.head.as_deref();
    let mut n = 0usize;
    let mut total = 0usize;
    while let Some(node) = cur {
        n += 1;
        total += node.size;
        if total >= c.target * 32 {
            break;
        }
        cur = node.next.as_deref();
    }
    (n, total)
}

#[inline(never)]
fn chain_count(c: &Sample) -> (usize, usize) {
    let mut cur = c.head.as_deref();
    let mut n = 0usize;
    let mut keys = Vec::new();
    while let Some(node) = cur {
        n += 1;
        keys.push(node.key);
        if n >= c.target {
            break;
        }
        cur = node.next.as_deref();
    }
    (n, sum_keys(keys))
}

fn sum_keys(keys: Vec<usize>) -> usize {
    keys.into_iter().fold(0, mix)
}

#[inline(never)]
fn poll_ready(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    for &x in &c.bytes {
        n += 1;
        if x & 128 != 0 {
            return (n, usize::from(x));
        }
    }
    (n, 0)
}

#[inline(never)]
fn poll_clear(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    for &x in &c.busy {
        n += 1;
        if x & 128 == 0 {
            return (n, usize::from(x));
        }
    }
    (n, 0)
}

#[inline(never)]
fn poll_mask(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    for &x in &c.masked {
        n += 1;
        if x & 131 == 128 && x & 12 == 0 {
            return (n, usize::from(x));
        }
    }
    (n, 0)
}

#[inline(never)]
fn poll_status(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    for &x in &c.status {
        n += 1;
        if x != 1 {
            return (n, usize::from(x));
        }
    }
    (n, 0)
}

#[inline(never)]
fn poll_error(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    for &x in &c.bytes {
        n += 1;
        if x == 0 {
            return (n, 256);
        }
        if x & 128 != 0 {
            return (n, usize::from(x));
        }
    }
    (n, 0)
}

#[inline(never)]
fn retry_open(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut left = 96usize;
    for &x in &c.bytes {
        n += 1;
        if x == 255 {
            return (n, n);
        }
        if x & 3 == 0 {
            continue;
        }
        left -= 1;
        if left == 0 {
            break;
        }
    }
    (n, 0)
}

#[inline(never)]
fn retry_transfer(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut total = 0usize;
    for &x in &c.bytes {
        n += 1;
        if x == 255 || x == 0 {
            break;
        }
        total += usize::from(x);
        if total >= 8192 {
            break;
        }
    }
    (n, total)
}

#[inline(never)]
fn retry_backoff(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut delay = 1usize;
    for &x in &c.bytes {
        n += 1;
        if x & 7 == 0 {
            return (n, delay);
        }
        delay *= 2;
        if delay > 128 {
            break;
        }
    }
    (n, 0)
}

#[inline(never)]
fn retry_action(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    for &x in &c.bytes {
        n += 1;
        if x & 15 == 0 {
            return (n, n);
        }
        if n == 16 {
            break;
        }
    }
    (n, 0)
}

#[inline(never)]
fn undo_handles(c: &Sample) -> (usize, usize) {
    let mut handles = Vec::new();
    let mut n = 0;
    for row in &c.rows {
        n += 1;
        if row.flags == 255 {
            break;
        }
        handles.push(row.key);
    }
    let mut h = 0;
    while let Some(key) = handles.pop() {
        h = mix(h, key)
    }
    (n, h)
}

#[inline(never)]
fn copy_names(c: &Sample) -> (usize, usize) {
    let mut held: Vec<String> = Vec::new();
    let mut n = 0;
    for row in &c.rows {
        n += 1;
        if row.flags == 255 {
            break;
        }
        held.push(row.name.clone())
    }
    let mut h = 0;
    while let Some(item) = held.pop() {
        h = mix(h, hash_bytes(item.as_bytes()))
    }
    (n, h)
}

#[inline(never)]
fn split_owned(c: &Sample) -> (usize, usize) {
    let mut held: Vec<Vec<u8>> = Vec::new();
    let mut n = 0;
    let mut start = 0;
    for &x in &c.bytes {
        n += 1;
        if x == 255 {
            break;
        }
        if x < 16 {
            held.push(c.bytes[start..n - 1].to_vec());
            start = n;
        }
    }
    let mut h = 0;
    while let Some(item) = held.pop() {
        h = mix(h, hash_bytes(&item))
    }
    (n, h)
}

#[inline(never)]
fn alloc_rows(c: &Sample) -> (usize, usize) {
    let mut held: Vec<Vec<u8>> = Vec::new();
    let mut n = 0;
    for &x in &c.bytes {
        n += 1;
        if x == 255 {
            break;
        }
        held.push(vec![x; 64])
    }
    let mut h = 0;
    while let Some(item) = held.pop() {
        h = mix(h, item[0] as usize)
    }
    (n, h)
}

#[inline(never)]
fn alloc_pairs(c: &Sample) -> (usize, usize) {
    let mut held: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut n = 0;
    for &x in &c.bytes {
        n += 1;
        if x == 0 {
            continue;
        }
        let key = vec![x; 16];
        if x == 255 {
            break;
        }
        held.push((key, vec![x; x as usize]));
    }
    let mut h = 0;
    while let Some(item) = held.pop() {
        h = mix(h, item.0[0] as usize + item.1.len())
    }
    (n, h)
}

#[inline(never)]
fn open_views(c: &Sample) -> (usize, usize) {
    let mut held: Vec<Vec<u8>> = Vec::new();
    let mut n = 0;
    for row in &c.rows {
        n += 1;
        let page = vec![row.flags as u8; row.size];
        if page[0] == 255 {
            break;
        }
        held.push(page);
    }
    let mut h = 0;
    while let Some(item) = held.pop() {
        h = mix(h, item[0] as usize + item.len())
    }
    (n, h)
}

#[inline(never)]
fn number_names(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..c.rows.len() {
        count += 1;
        write!(out, "{} {}\n", i, c.rows[i].name).unwrap();
    }
    (count, out)
}

#[inline(never)]
fn active_rows(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..c.rows.len() {
        count += 1;
        let row = &c.rows[i];
        if row.flags & 1 == 0 {
            continue;
        }
        write!(out, "{} {} {}\n", i, row.key, row.name).unwrap();
    }
    (count, out)
}

#[inline(never)]
fn name_pairs(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..17 {
        count += 1;
        write!(out, "{} {}\n", c.rows[i].name, c.rows[i + 1].name).unwrap();
    }
    (count, out)
}

#[inline(never)]
fn emit_names(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..c.rows.len() {
        count += 1;
        write!(out, "{}\n", c.rows[i].name).unwrap();
    }
    (count, out)
}

#[inline(never)]
fn decimal_list(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..c.rows.len() {
        count += 1;
        write!(out, "{} ", c.rows[i].key).unwrap();
    }
    (count, out)
}

#[inline(never)]
fn padded_numbers(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..10 {
        count += 1;
        write!(out, "{:03}", c.rows[i].key).unwrap();
    }
    (count, out)
}

#[inline(never)]
fn address_rows(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..c.rows.len() {
        count += 1;
        let row = &c.rows[i];
        if row.flags == 255 {
            break;
        }
        write!(out, "{} {:x} {}\n", i, row.key, row.name).unwrap();
    }
    (count, out)
}

#[inline(never)]
fn hex_bytes(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..32 {
        count += 1;
        write!(out, "{:02x}", c.bytes[i]).unwrap();
    }
    (count, out)
}

#[inline(never)]
fn number_rows(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..c.rows.len() {
        count += 1;
        write!(out, "row {} = {}\n", i, c.rows[i].key).unwrap();
    }
    (count, out)
}

#[inline(never)]
fn hex_dump(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..c.bytes.len() {
        count += 1;
        write!(out, "{:02X} ", c.bytes[i]).unwrap();
    }
    (count, out)
}

#[inline(never)]
fn filter_peers(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..c.rows.len() {
        count += 1;
        let row = &c.rows[i];
        if row.flags & 1 == 0 {
            continue;
        }
        if row.flags & 2 != 0 {
            continue;
        }
        write!(out, "{},{},{}\n", row.name, row.key, row.size).unwrap();
    }
    (count, out)
}

#[inline(never)]
fn bit_picture(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let word = c.rows[0].size * 257;
    for i in (0..16).rev() {
        out.push_str(if (word >> i) & 1 == 0 { ". " } else { "X " });
    }
    (16, out)
}

#[inline(never)]
fn wrap_columns(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut col = 0;
    for &x in &c.bytes {
        if col == 40 {
            out.push('\n');
            col = 0
        }
        out.push(char::from(x));
        if x == 10 {
            col = 0
        } else {
            col += 1
        }
    }
    (c.bytes.len(), out)
}

fn format_run(
    cases: &[Sample],
    rounds: usize,
    work: fn(&Sample) -> (usize, String),
) -> (usize, usize, usize) {
    let (mut elapsed, mut units, mut h) = (0, 0, 0);
    for i in 0..rounds {
        let c = &cases[i % cases.len()];
        let start = Instant::now();
        let (n, text) = work(c);
        elapsed += start.elapsed().as_nanos() as usize;
        units += n;
        h = mix(mix(h, n), hash_bytes(text.as_bytes()));
    }
    (elapsed, units, h)
}

struct Slot {
    data: Option<Vec<u8>>,
    other: Option<Vec<u8>>,
    tag: usize,
}
fn release_run(
    cases: &[Sample],
    rounds: usize,
    work: fn(&mut [Slot]) -> (usize, usize),
    size: usize,
    sparse: bool,
    paired: bool,
    sentinel: bool,
) -> (usize, usize, usize) {
    let (mut elapsed, mut units, mut h) = (0, 0, 0);
    for i in 0..rounds {
        let c = &cases[i % cases.len()];
        let mut slots = Vec::with_capacity(size);
        for j in 0..size {
            let row = &c.rows[j];
            let empty = (sparse && row.flags & 1 == 0) || (sentinel && c.target == j);
            let data = (!empty).then(|| vec![c.bytes[j]; row.size]);
            let other = paired.then(|| vec![c.bytes[j]; 24]);
            slots.push(Slot {
                data,
                other,
                tag: row.key,
            });
        }
        let start = Instant::now();
        let (n, value) = work(&mut slots);
        elapsed += start.elapsed().as_nanos() as usize;
        units += n;
        h = mix(mix(h, n), value);
        for slot in &slots {
            if let Some(data) = &slot.data {
                h = mix(h, data.len())
            }
            if let Some(other) = &slot.other {
                h = mix(h, other.len())
            }
        }
    }
    (elapsed, units, h)
}

fn free_rows(slots: &mut [Slot]) -> (usize, usize) {
    let mut h = 0;
    for (i, slot) in slots.iter_mut().enumerate() {
        h = mix(h, i);
        slot.data = None;
    }
    (slots.len(), h)
}

fn free_short(slots: &mut [Slot]) -> (usize, usize) {
    let mut h = 0;
    for group in slots.chunks_exact_mut(5) {
        for slot in group {
            h = mix(h, slot.tag);
            slot.data = None;
        }
    }
    (slots.len(), h)
}
fn free_sparse(slots: &mut [Slot]) -> (usize, usize) {
    let mut h = 0;
    for slot in slots.iter_mut() {
        let Some(data) = &slot.data else { continue };
        h = mix(h, data[0] as usize);
        slot.data = None;
    }
    (slots.len(), h)
}

fn free_pairs(slots: &mut [Slot]) -> (usize, usize) {
    let mut h = 0;
    for slot in slots.iter_mut() {
        h = mix(h, slot.tag);
        slot.data = None;
        slot.other = None;
    }
    (slots.len(), h)
}

fn free_reverse(slots: &mut [Slot]) -> (usize, usize) {
    let mut h = 0;
    for slot in slots.iter_mut().rev() {
        h = mix(h, slot.tag);
        slot.data = None;
    }
    (slots.len(), h)
}

fn free_until(slots: &mut [Slot]) -> (usize, usize) {
    let mut h = 0;
    for (j, slot) in slots.iter_mut().enumerate() {
        let Some(data) = &slot.data else {
            return (j + 1, h);
        };
        h = mix(h, data[0] as usize);
        slot.data = None;
    }
    (slots.len(), h)
}

fn free_fields(slots: &mut [Slot]) -> (usize, usize) {
    let mut h = 0;
    for slot in slots.iter_mut() {
        h = mix(h, slot.tag);
        slot.data = None;
    }
    (slots.len(), h)
}

fn free_reverse_pairs(slots: &mut [Slot]) -> (usize, usize) {
    let mut h = 0;
    for slot in slots.iter_mut().rev() {
        h = mix(h, slot.tag);
        slot.other = None;
        slot.data = None;
    }
    (slots.len(), h)
}

#[inline(never)]
fn visit_defined(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    for row in &c.rows {
        n += 1;
        if row.flags & 1 == 0 {
            continue;
        }
        if (c.test)(c.bytes[n - 1]) {
            return (n, row.key);
        }
    }
    (n, 0)
}

#[inline(never)]
fn reverse_terms(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    for j in 0usize..c.rows.len() {
        n += 1;
        let row = &c.rows[c.rows.len() - 1 - j];
        if row.flags & 1 == 0 {
            continue;
        }
        if row.key == 4096 || row.size == 1 {
            return (n, row.key);
        }
    }
    (n, 0)
}

#[inline(never)]
fn select_targets(c: &Sample) -> (usize, usize) {
    let mut cur = c.head.as_deref();
    let mut n = 0usize;
    let mut total = 0usize;
    while let Some(node) = cur {
        n += 1;
        if node.flags & 3 == 1 && node.size > 24 {
            total += node.key;
        }
        cur = node.next.as_deref();
    }
    (n, total)
}

#[inline(never)]
fn filter_entries(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut total = 0usize;
    for row in &c.rows {
        n += 1;
        if row.name == "." || row.name == ".." {
            continue;
        }
        if row.flags & 1 == 0 && row.name.as_bytes()[0] == 46 {
            continue;
        }
        total += row.size;
    }
    (n, total)
}

#[inline(never)]
fn find_endpoint(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    for row in &c.rows {
        n += 1;
        if row.flags & 1 == 0 {
            continue;
        }
        if row.key == 4096 && row.size > 8 {
            return (n, row.key);
        }
    }
    (n, 0)
}

#[inline(never)]
fn check_cross(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut total = 0usize;
    for y in 0usize..15 {
        for x in 0usize..15 {
            n += 1;
            if c.bytes[y * 15 + x] == 7 || c.bytes[x * 15 + y] == 7 {
                total += 1;
                break;
            }
        }
    }
    (n, total)
}

#[inline(never)]
fn row_nonzero(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut total = 0usize;
    for y in 0usize..15 {
        for x in 0usize..15 {
            n += 1;
            if c.bytes[y * 15 + x] & 16 != 0 {
                total += 1;
                break;
            }
        }
    }
    (n, total)
}

#[inline(never)]
fn column_equal(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut total = 0usize;
    for y in 0usize..14 {
        for x in 0usize..15 {
            n += 1;
            if (c.bytes[y * 15 + x] & 1) != (c.bytes[(y + 1) * 15 + x] & 1) {
                total += 1;
                break;
            }
        }
    }
    (n, total)
}

#[inline(never)]
fn board_conflicts(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut total = 0usize;
    for y in 0usize..63 {
        for x in 0usize..63 - y {
            n += 1;
            let a = &c.rows[y];
            let b = &c.rows[y + x + 1];
            let dx = x + 1;
            let dy = if a.size > b.size {
                a.size - b.size
            } else {
                b.size - a.size
            };
            if dy == 0 || dy == dx {
                total += 1;
            }
        }
    }
    (n, total)
}

#[inline(never)]
fn paint_edges(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf = vec![0u8; 225];
    for y in 0usize..15 {
        for x in 0usize..4 {
            n += 1;
            let left = c.bytes[y] & 15;
            let right = c.bytes[15 + y] & 15;
            let lo: usize = usize::from(left);
            let hi: usize = usize::from(right);
            if lo >= x && lo - x < 15 {
                buf[y * 15 + lo - x] = 192;
            }
            if hi + x < 15 {
                buf[y * 15 + hi + x] = 192;
            }
        }
    }
    (n, hash_bytes(&buf))
}

#[inline(never)]
fn grid_marks(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf = vec![0u8; 225];
    for y in 0usize..15 {
        for x in 0usize..15 {
            for k in 0usize..14 {
                n += 1;
                if c.rows[k].size % 15 == y && c.rows[k].flags % 15 == x {
                    buf[y * 15 + x] = 1;
                }
            }
        }
    }
    (n, hash_bytes(&buf))
}

fn transfer(x: u8) -> Result<usize, u8> {
    if x == 0 || x == 255 {
        Err(x)
    } else {
        Ok(x as usize)
    }
}

fn is_missing(x: u8) -> bool {
    x & 240 == 240
}
fn is_end(x: u8) -> bool {
    x >= 192
}
fn is_reserved(x: u8) -> bool {
    x & 192 == 192
}

fn response(data: &[u8], i: usize) -> u8 {
    data[i]
}

fn response_byte(c: &Sample) -> (usize, usize) {
    for i in 0..255 {
        let status = response(&c.busy, i);
        if status & 128 == 0 {
            return (i + 1, usize::from(status));
        }
    }
    (255, 256)
}

fn write_count(part: &[u8]) -> usize {
    part.iter().position(|&x| x == 255).unwrap_or(part.len())
}

fn short_write(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut total = 0usize;
    while let Some(part) = chunk(&c.bytes, &mut at) {
        n += 1;
        let accepted = write_count(part);
        total += accepted;
        if accepted != part.len() {
            break;
        }
    }
    (n, total)
}

fn fixed_values(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..c.rows.len() {
        count += 1;
        let value = c.rows[i].key as f64 / 256.0;
        write!(out, "{:.4} ", value).unwrap();
    }
    (count, out)
}

fn help_rows(c: &Sample) -> (usize, String) {
    let mut out = String::new();
    let mut count = 0;
    for i in 0..c.rows.len() - 1 {
        count += 1;
        let row = &c.rows[i];
        if row.flags & 1 == 0 {
            continue;
        }
        write!(out, "{:<14} {}\n", row.name, c.rows[i + 1].name).unwrap();
    }
    (count, out)
}

fn run(
    cases: &[Sample],
    rounds: usize,
    work: fn(&Sample) -> (usize, usize),
) -> (usize, usize, usize) {
    let mut units = 0;
    let mut h = 0;
    let start = Instant::now();
    for i in 0..rounds {
        let (n, value) = work(&cases[i % cases.len()]);
        units += n;
        h = mix(mix(h, n), value);
    }
    (start.elapsed().as_nanos() as usize, units, h)
}

fn main() {
    let mut args = env::args().skip(1);
    let arg = args.next().unwrap();
    if arg == "list" {
        for row in [
            "skip_blanks\t51168",
            "callback_find\t11840",
            "copy_ascii\t10080",
            "match_label\t1568",
            "pack_fields\t33440",
            "read_partial\t25088",
            "cell_width\t23936",
            "read_line\t5952",
            "sift_down\t960",
            "drain_chunks\t7328",
            "select_entries\t7552",
            "discard_line\t25888",
            "consume_spaces\t25824",
            "drain_events\t41408",
            "option_stream\t3360",
            "longest_line\t10112",
            "count_lines\t19424",
            "split_fields\t10528",
            "class_counts\t5696",
            "find_feature\t24704",
            "parent_marker\t10464",
            "chain_key\t9920",
            "chain_range\t9888",
            "chain_name\t7584",
            "chain_live\t9088",
            "chain_flags\t10272",
            "chain_attempt\t8576",
            "chain_budget\t10752",
            "chain_count\t5248",
            "poll_ready\t48288",
            "poll_clear\t45088",
            "poll_mask\t35264",
            "poll_status\t44672",
            "poll_error\t74816",
            "retry_open\t24288",
            "retry_transfer\t55264",
            "retry_backoff\t239456",
            "retry_action\t188288",
            "undo_handles\t5856",
            "copy_names\t1152",
            "split_owned\t4512",
            "alloc_rows\t1696",
            "alloc_pairs\t768",
            "open_views\t1248",
            "number_names\t544",
            "active_rows\t544",
            "name_pairs\t10752",
            "emit_names\t1856",
            "decimal_list\t640",
            "padded_numbers\t10240",
            "address_rows\t544",
            "hex_bytes\t4416",
            "number_rows\t352",
            "hex_dump\t480",
            "filter_peers\t864",
            "bit_picture\t17952",
            "wrap_columns\t3392",
            "free_rows\t2624",
            "free_short\t2528",
            "free_sparse\t2720",
            "free_pairs\t1312",
            "free_reverse\t2656",
            "free_until\t3392",
            "free_fields\t2560",
            "free_reverse_pairs\t1280",
            "visit_defined\t9888",
            "reverse_terms\t24448",
            "select_targets\t4256",
            "filter_entries\t5504",
            "find_endpoint\t20384",
            "check_cross\t13760",
            "row_nonzero\t68224",
            "column_equal\t59776",
            "board_conflicts\t960",
            "paint_edges\t8736",
            "grid_marks\t672",
            "response_byte\t26208",
            "short_write\t48128",
            "fixed_values\t256",
            "help_rows\t352",
        ] {
            println!("{row}");
        }
        return;
    }
    let rounds: usize = arg.parse().unwrap();
    assert!(rounds > 0);
    let name = args.next().unwrap();
    let cases: Vec<_> = (0..32).map(sample).collect();
    let (ns, units, h) = match name.as_str() {
        "skip_blanks" => run(&cases, rounds, skip_blanks),
        "callback_find" => run(&cases, rounds, callback_find),
        "copy_ascii" => run(&cases, rounds, copy_ascii),
        "match_label" => run(&cases, rounds, match_label),
        "pack_fields" => run(&cases, rounds, pack_fields),
        "read_partial" => run(&cases, rounds, read_partial),
        "cell_width" => run(&cases, rounds, cell_width),
        "read_line" => run(&cases, rounds, read_line),
        "sift_down" => run(&cases, rounds, sift_down),
        "drain_chunks" => run(&cases, rounds, drain_chunks),
        "select_entries" => run(&cases, rounds, select_entries),
        "discard_line" => run(&cases, rounds, discard_line),
        "consume_spaces" => run(&cases, rounds, consume_spaces),
        "drain_events" => run(&cases, rounds, drain_events),
        "option_stream" => run(&cases, rounds, option_stream),
        "longest_line" => run(&cases, rounds, longest_line),
        "count_lines" => run(&cases, rounds, count_lines),
        "split_fields" => run(&cases, rounds, split_fields),
        "class_counts" => run(&cases, rounds, class_counts),
        "find_feature" => run(&cases, rounds, find_feature),
        "parent_marker" => run(&cases, rounds, parent_marker),
        "chain_key" => run(&cases, rounds, chain_key),
        "chain_range" => run(&cases, rounds, chain_range),
        "chain_name" => run(&cases, rounds, chain_name),
        "chain_live" => run(&cases, rounds, chain_live),
        "chain_flags" => run(&cases, rounds, chain_flags),
        "chain_attempt" => run(&cases, rounds, chain_attempt),
        "chain_budget" => run(&cases, rounds, chain_budget),
        "chain_count" => run(&cases, rounds, chain_count),
        "poll_ready" => run(&cases, rounds, poll_ready),
        "poll_clear" => run(&cases, rounds, poll_clear),
        "poll_mask" => run(&cases, rounds, poll_mask),
        "poll_status" => run(&cases, rounds, poll_status),
        "poll_error" => run(&cases, rounds, poll_error),
        "retry_open" => run(&cases, rounds, retry_open),
        "retry_transfer" => run(&cases, rounds, retry_transfer),
        "retry_backoff" => run(&cases, rounds, retry_backoff),
        "retry_action" => run(&cases, rounds, retry_action),
        "undo_handles" => run(&cases, rounds, undo_handles),
        "copy_names" => run(&cases, rounds, copy_names),
        "split_owned" => run(&cases, rounds, split_owned),
        "alloc_rows" => run(&cases, rounds, alloc_rows),
        "alloc_pairs" => run(&cases, rounds, alloc_pairs),
        "open_views" => run(&cases, rounds, open_views),
        "number_names" => format_run(&cases, rounds, number_names),
        "active_rows" => format_run(&cases, rounds, active_rows),
        "name_pairs" => format_run(&cases, rounds, name_pairs),
        "emit_names" => format_run(&cases, rounds, emit_names),
        "decimal_list" => format_run(&cases, rounds, decimal_list),
        "padded_numbers" => format_run(&cases, rounds, padded_numbers),
        "address_rows" => format_run(&cases, rounds, address_rows),
        "hex_bytes" => format_run(&cases, rounds, hex_bytes),
        "number_rows" => format_run(&cases, rounds, number_rows),
        "hex_dump" => format_run(&cases, rounds, hex_dump),
        "filter_peers" => format_run(&cases, rounds, filter_peers),
        "bit_picture" => format_run(&cases, rounds, bit_picture),
        "wrap_columns" => format_run(&cases, rounds, wrap_columns),
        "free_rows" => release_run(&cases, rounds, free_rows, 255, false, false, false),
        "free_short" => release_run(&cases, rounds, free_short, 255, false, false, false),
        "free_sparse" => release_run(&cases, rounds, free_sparse, 255, true, false, false),
        "free_pairs" => release_run(&cases, rounds, free_pairs, 255, false, true, false),
        "free_reverse" => release_run(&cases, rounds, free_reverse, 255, false, false, false),
        "free_until" => release_run(&cases, rounds, free_until, 255, false, false, true),
        "free_fields" => release_run(&cases, rounds, free_fields, 255, false, false, false),
        "free_reverse_pairs" => {
            release_run(&cases, rounds, free_reverse_pairs, 255, false, true, false)
        }
        "visit_defined" => run(&cases, rounds, visit_defined),
        "reverse_terms" => run(&cases, rounds, reverse_terms),
        "select_targets" => run(&cases, rounds, select_targets),
        "filter_entries" => run(&cases, rounds, filter_entries),
        "find_endpoint" => run(&cases, rounds, find_endpoint),
        "check_cross" => run(&cases, rounds, check_cross),
        "row_nonzero" => run(&cases, rounds, row_nonzero),
        "column_equal" => run(&cases, rounds, column_equal),
        "board_conflicts" => run(&cases, rounds, board_conflicts),
        "paint_edges" => run(&cases, rounds, paint_edges),
        "grid_marks" => run(&cases, rounds, grid_marks),
        "response_byte" => run(&cases, rounds, response_byte),
        "short_write" => run(&cases, rounds, short_write),
        "fixed_values" => format_run(&cases, rounds, fixed_values),
        "help_rows" => format_run(&cases, rounds, help_rows),
        _ => std::process::exit(2),
    };
    println!("{name}\t{}\t{h:016x}", ns * 1000 / units);
}
