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
    fixed: Vec<u8>,
    text: Vec<u8>,
    numbers: Vec<u8>,
    lines: Vec<String>,
    args: Vec<String>,
    wire: Vec<u8>,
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
    let mut fixed = String::new();
    let mut text = String::new();
    let mut numbers = String::new();
    let mut lines = Vec::new();
    let mut args = Vec::new();
    let mut wire = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let size = row.size;
        let code = row.flags % 8;
        let name = &row.name;
        if i == stop {
            text.push_str("</end>!");
            fixed.push_str("x,");
            numbers.push_str("x,");
            lines.push("END".into());
            args.push("--bad".into());
            wire.push(255);
        } else {
            match code {
                0 => text.push_str(" /*skip*/ "),
                1 => text.push_str(" #note\n"),
                2 => text.push_str("'a b' "),
                3 => text.push_str("\"name\" "),
                4 => text.push_str("([a-z]*) "),
                _ => write!(text, "db/{name}={size}% ").unwrap(),
            }
            write!(fixed, "{size}.{code}0,").unwrap();
            write!(numbers, "{code}{},", size % 8).unwrap();
            lines.push(format!("{name}={size}\r\n"));
            match code {
                0 => args.push("--wide".into()),
                1 => {
                    args.push("--size".into());
                    args.push(size.to_string());
                }
                _ => args.push(name.clone()),
            }
            wire.push(code as u8);
            wire.push((1 + size % 5) as u8);
            for j in 0..1 + size % 5 {
                wire.push((size + j) as u8);
            }
        }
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
        fixed: fixed.into_bytes(),
        text: text.into_bytes(),
        numbers: numbers.into_bytes(),
        lines,
        args,
        wire,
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

fn word(x: u8) -> usize {
    usize::from(x)
}
fn at_bytes(data: &[u8], i: usize, text: &str) -> bool {
    data[i..].starts_with(text.as_bytes())
}
#[inline(never)]
fn copy_to_marker(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut out = String::new();
    for line in &c.lines {
        n += 1;
        if line == "END" {
            break;
        };
        out.push_str(line)
    }
    (n, hash_bytes(out.as_bytes()))
}
#[inline(never)]
fn grow_read(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut cap = 8usize;
    let size = 1 + c.target;
    loop {
        n += 1;
        let mut path: Vec<u8> = vec![0; cap];
        let copied = std::cmp::min(cap, size);
        for j in 0usize..copied {
            path[j] = c.text[j]
        }
        if copied < cap {
            return (n, hash_bytes(&path[0..copied]));
        };
        cap *= 2;
        if cap > 1024 {
            break;
        }
    }
    (n, 0)
}
#[inline(never)]
fn clean_lines(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for line in &c.lines {
        n += 1;
        let mut end = line.len();
        while end > 0 && (line.as_bytes()[end - 1] == 10 || line.as_bytes()[end - 1] == 13) {
            end -= 1
        }
        h = mix(h, hash_bytes(&line.as_bytes()[0..end]))
    }
    (n, h)
}
#[inline(never)]
fn reverse_line(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut pos = c.text.len();
    while pos > 0 {
        n += 1;
        pos -= 1;
        if c.text[pos] == 10 {
            break;
        }
    }
    (n, pos)
}
#[inline(never)]
fn grow_line(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    let mut at = 0usize;
    let mut window = 4usize;
    while at < c.text.len() {
        n += 1;
        let end = std::cmp::min(at + window, c.text.len());
        while at < end {
            let x = c.text[at];
            at += 1;
            buf.push(x);
            if x == 10 {
                return (n, hash_bytes(&buf));
            }
        }
        window *= 2
    }
    (n, hash_bytes(&buf))
}
#[inline(never)]
fn retry_format(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let out = String::new();
    let mut cap = 4usize;
    let row = &c.rows[c.target % c.rows.len()];
    loop {
        n += 1;
        let mut message = String::with_capacity(cap);
        write!(message, "{} at {}", row.name, row.key).unwrap();
        if message.len() <= cap {
            return (n, message);
        }
        cap *= 2;
        if cap > 1024 {
            break;
        }
    }
    (n, out)
}
#[inline(never)]
fn bounded_line(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    for &x in &c.text {
        n += 1;
        if x == 10 || n > 160 {
            break;
        };
        if x != 13 {
            buf.push(x)
        }
    }
    (n, hash_bytes(&buf))
}
#[inline(never)]
fn path_prefixes(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for i in 0usize..c.text.len() {
        n += 1;
        if c.text[i] == 33 {
            break;
        };
        if c.text[i] == 47 && i > 0 {
            let start = if i < 16 { 0usize } else { i - 16 };
            h = mix(h, hash_bytes(&c.text[start..i]))
        }
    }
    (n, h)
}
#[inline(never)]
fn argument_bytes(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for arg in &c.args {
        n += 1;
        if arg == "--bad" {
            break;
        };
        h += arg.len() + 1
    }
    (n, h)
}
#[inline(never)]
fn chunk_digest(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut h = 0usize;
    while let Some(part) = chunk(&c.bytes, &mut at) {
        n += 1;
        h = mix(h, hash_bytes(part))
    }
    (n, h)
}
#[inline(never)]
fn duplicate_stream(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    let mut log: Vec<u8> = Vec::new();
    while let Some(part) = chunk(&c.bytes, &mut at) {
        n += 1;
        buf.extend_from_slice(part);
        log.extend_from_slice("> ".as_bytes());
        log.extend_from_slice(part)
    }
    (n, mix(hash_bytes(&buf), hash_bytes(&log)))
}
#[inline(never)]
fn replay_pages(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for row in &c.rows {
        n += 1;
        if row.flags == 255 {
            break;
        };
        if row.flags & 3 == 0 {
            continue;
        };
        h += row.size * (1 + row.key / 64)
    }
    (n, h)
}
#[inline(never)]
fn inflate_runs(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    let mut at = 0usize;
    while at + 1 < c.bytes.len() {
        n += 1;
        let run = c.bytes[at];
        if run == 255 {
            break;
        };
        let x = c.bytes[at + 1];
        for _j in 0usize..word(run & 15) + 1 {
            buf.push(x)
        }
        at += 2
    }
    (n, hash_bytes(&buf))
}
#[inline(never)]
fn accept_headers(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut headers: Vec<String> = Vec::new();
    for line in &c.lines {
        n += 1;
        if line == "END" || !line.ends_with("\n") {
            break;
        };
        headers.push(line.to_owned())
    }
    (n, line_digest(headers))
}
fn line_digest(lines: Vec<String>) -> usize {
    lines
        .iter()
        .fold(0, |h, s| mix(h, hash_bytes(s.as_bytes())))
}
#[inline(never)]
fn aligned_blocks(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut h = 0usize;
    while at + 2 <= c.bytes.len() {
        n += 1;
        let tag = c.bytes[at];
        let size = word(c.bytes[at + 1] & 15);
        at += 2;
        if tag == 255 || at + size > c.bytes.len() {
            break;
        };
        h = mix(h, word(tag) ^ hash_bytes(&c.bytes[at..at + size]));
        at += size + size % 2
    }
    (n, h)
}
fn update_bytes(part: &[u8], dst: &mut Vec<u8>) -> usize {
    let mut used = 0;
    for &x in part {
        if x == 255 {
            break;
        }
        dst.push(x ^ 32);
        used += 1;
    }
    used
}
#[inline(never)]
fn block_update(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    while let Some(part) = chunk(&c.bytes, &mut at) {
        n += 1;
        if update_bytes(part, &mut buf) != part.len() {
            break;
        }
    }
    (n, hash_bytes(&buf))
}
fn decimal(data: &[u8], at: &mut usize) -> Option<usize> {
    let start = *at;
    let mut value = 0;
    while *at < data.len() {
        let x = data[*at];
        if !x.is_ascii_digit() {
            break;
        }
        value = value * 10 + word(x - 48);
        *at += 1;
    }
    (*at != start).then_some(value)
}
#[inline(never)]
fn number_tokens(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut keys: Vec<usize> = Vec::new();
    while at < c.numbers.len() {
        n += 1;
        let Some(value) = decimal(&c.numbers, &mut at) else {
            break;
        };
        keys.push(value);
        if at == c.numbers.len() || c.numbers[at] != 44 {
            break;
        };
        at += 1
    }
    (n, sum_keys(keys))
}
#[inline(never)]
fn escape_quotes(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    for &x in &c.text {
        n += 1;
        if buf.len() + 3 > 1024 {
            break;
        };
        if x == 34 || x == 37 || x == 39 {
            buf.push(37);
            buf.push(48 + x / 16);
            buf.push(48 + x % 16)
        } else {
            buf.push(x)
        }
    }
    (n, hash_bytes(&buf))
}
#[inline(never)]
fn quoted_fields(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut quote = 0u8;
    let mut buf: Vec<u8> = Vec::new();
    for &x in &c.text {
        n += 1;
        if x == 33 {
            break;
        };
        if quote == x {
            quote = 0
        } else if quote == 0 && (x == 34 || x == 39) {
            quote = x
        } else if quote == 0 && x == 32 {
            buf.push(0)
        } else {
            buf.push(x)
        }
    }
    (n, hash_bytes(&buf))
}
#[inline(never)]
fn unquoted_word(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    while at < c.text.len() {
        n += 1;
        let x = c.text[at];
        if x == 34 || x == 39 {
            at += 1;
            while at < c.text.len() && c.text[at] != x {
                at += 1
            }
        } else if x == 100 && at_bytes(&c.text, at, "db/") {
            break;
        };
        at += 1
    }
    (n, at)
}
#[inline(never)]
fn glob_syntax(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    let mut bracket = false;
    let mut depth = 0usize;
    for &x in &c.text {
        n += 1;
        if x == 33 {
            break;
        };
        if x == 91 {
            bracket = true
        } else if x == 93 {
            bracket = false
        } else if x == 40 {
            depth += 1
        } else if x == 41 && depth > 0 {
            depth -= 1
        } else if !bracket && (x == 42 || x == 63) {
            h += 1 + depth
        }
    }
    (n, h)
}
#[inline(never)]
fn octal_options(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut h = 0usize;
    while at < c.numbers.len() {
        n += 1;
        let mut value = 0usize;
        if c.numbers[at] == 44 {
            at += 1;
            continue;
        };
        while at < c.numbers.len() && c.numbers[at] != 44 {
            let x = c.numbers[at];
            if x < 48 || x > 55 {
                return (n, h);
            };
            value = value * 8 + word(x - 48);
            at += 1
        }
        h = mix(h, value);
        at += 1
    }
    (n, h)
}
#[inline(never)]
fn column_offset(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for &x in &c.bytes {
        n += 1;
        if x == 255 {
            break;
        };
        if x & 3 == 0 {
            h += 8
        } else if x & 3 == 1 {
            h += 4
        } else {
            h += word(x >> 2) + 1
        }
    }
    (n, h)
}
#[inline(never)]
fn split_pairs(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut entries: Vec<Vec<u8>> = Vec::new();
    for line in &c.lines {
        n += 1;
        let data = line.as_bytes();
        let mut pos = 0usize;
        while pos < data.len() && data[pos] != 61 {
            pos += 1
        }
        if pos == data.len() || n > 192 {
            break;
        };
        entries.push(data[0..pos].to_owned());
        entries.push(data[pos + 1..data.len()].to_owned())
    }
    (n, entries_digest(entries))
}
fn entries_digest(entries: Vec<Vec<u8>>) -> usize {
    entries.iter().fold(0, |h, v| mix(h, hash_bytes(v)))
}
#[inline(never)]
fn tagged_spans(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut h = 0usize;
    while at < c.text.len() {
        n += 1;
        let start = at;
        while at < c.text.len() && c.text[at] != 47 {
            at += 1
        }
        h += at - start;
        if at == c.text.len() {
            break;
        };
        if at_bytes(&c.text, at, "/end>") {
            break;
        };
        at += 1
    }
    (n, h)
}
#[inline(never)]
fn skip_comments(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut h = 0usize;
    while at < c.text.len() {
        n += 1;
        if blank(c.text[at]) {
            at += 1;
            continue;
        };
        if c.text[at] == 35 {
            while at < c.text.len() && c.text[at] != 10 {
                at += 1
            }
        } else if at_bytes(&c.text, at, "/*") {
            at += 2;
            while at < c.text.len() && !at_bytes(&c.text, at, "*/") {
                at += 1
            }
            at += 2
        } else {
            h += 1;
            at += 1
        }
    }
    (n, h)
}
#[inline(never)]
fn replacement_offsets(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut keys: Vec<usize> = Vec::new();
    let mut at = 0usize;
    while at < c.text.len() {
        n += 1;
        if at_bytes(&c.text, at, "item-") {
            keys.push(at);
            at += 5
        } else {
            at += 1
        }
    }
    (n, sum_keys(keys))
}
#[inline(never)]
fn pattern_positions(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut keys: Vec<usize> = Vec::new();
    let first = c.target < 50;
    for i in 0usize..c.text.len() {
        n += 1;
        if c.text[i] != 100 || !at_bytes(&c.text, i, "db/") {
            continue;
        };
        keys.push(i);
        if first {
            break;
        }
    }
    (n, sum_keys(keys))
}
#[inline(never)]
fn prefix_search(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let pattern = "db/db/".as_bytes();
    let fallback = [0usize, 0usize, 0usize, 1usize, 2usize, 3usize];
    let mut matched = 0usize;
    for &x in &c.text {
        n += 1;
        while matched > 0 && pattern[matched] != x {
            matched = fallback[matched - 1]
        }
        if pattern[matched] == x {
            matched += 1
        };
        if matched == pattern.len() {
            return (n, n - matched);
        }
    }
    (n, n)
}
#[inline(never)]
fn end_tag(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let limit = c.text.len() - 5;
    for i in 0usize..limit {
        n += 1;
        if c.text[i] != 60 || c.text[i + 1] != 47 {
            continue;
        };
        if c.text[i + 2] != 101 || c.text[i + 3] != 110 {
            continue;
        };
        if c.text[i + 4] == 100 && c.text[i + 5] == 62 {
            return (n, i);
        }
    }
    (n, limit)
}
#[inline(never)]
fn scan_quoted(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut classes = vec![0u8; 256];
    classes[34] = 1;
    classes[39] = 1;
    classes[35] = 2;
    while at < c.text.len() {
        n += 1;
        let x = c.text[at];
        let class = classes[word(x)];
        if class == 2 {
            break;
        };
        at += 1;
        if class == 1 {
            while at < c.text.len() && c.text[at] != x {
                at += 1
            }
            at += 1
        }
    }
    (n, at)
}
#[inline(never)]
fn decimal_scan(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut h = 0usize;
    while at < c.fixed.len() {
        n += 1;
        let Some(value) = decimal(&c.fixed, &mut at) else {
            break;
        };
        let mut scaled = value * 100;
        if at < c.fixed.len() && c.fixed[at] == 46 {
            at += 1;
            let Some(frac) = decimal(&c.fixed, &mut at) else {
                break;
            };
            scaled += frac
        };
        h += scaled;
        if at == c.fixed.len() || c.fixed[at] != 44 {
            break;
        };
        at += 1
    }
    (n, h)
}
#[inline(never)]
fn first_number(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut value = 0usize;
    for arg in &c.args {
        n += 1;
        if arg == "--bad" {
            break;
        };
        let mut pos = 0usize;
        if let Some(num) = decimal(arg.as_bytes(), &mut pos) {
            value = num;
            break;
        }
    }
    (n, value)
}
#[inline(never)]
fn parse_descriptor(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for row in &c.rows {
        n += 1;
        if !label_equal(&row.name, "item-4096") {
            continue;
        };
        let kind = row.flags & 7;
        if kind == 7 && row.size > 1 {
            h = row.size * 8 + row.flags / 8
        } else {
            h = row.key
        };
        break;
    }
    (n, h)
}
#[inline(never)]
fn encode_sections(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    for row in &c.rows {
        n += 1;
        if buf.len() + row.size + 2 > 4096 {
            return (n, 0);
        };
        buf.push((row.flags) as u8);
        if row.flags & 1 != 0 {
            buf.push((row.size) as u8);
            buf.extend_from_slice(&c.bytes[0..row.size])
        }
    }
    (n, hash_bytes(&buf))
}
#[inline(never)]
fn palette_values(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut keys: Vec<usize> = Vec::new();
    while at < c.numbers.len() {
        n += 1;
        let mut pixel = 0usize;
        for _channel in 0usize..3 {
            let Some(value) = decimal(&c.numbers, &mut at) else {
                return (n, sum_keys(keys));
            };
            if value > 255 || at == c.numbers.len() || c.numbers[at] != 44 {
                return (n, sum_keys(keys));
            };
            pixel = pixel * 256 + value;
            at += 1
        }
        keys.push(pixel)
    }
    (n, sum_keys(keys))
}
#[inline(never)]
fn validate_switches(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for arg in &c.args {
        n += 1;
        if !arg.starts_with("-") {
            continue;
        };
        if arg != "--wide" && arg != "--size" {
            return (n, n);
        };
        h += 1
    }
    (n, h)
}
#[inline(never)]
fn option_values(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut h = 0usize;
    while at < c.args.len() {
        n += 1;
        let arg = &c.args[at];
        at += 1;
        if arg == "--wide" {
            h |= 256
        } else if arg == "--size" {
            if at == c.args.len() {
                break;
            };
            let mut pos = 0usize;
            let Some(size) = decimal(c.args[at].as_bytes(), &mut pos) else {
                break;
            };
            h = (h & 256) | size;
            at += 1
        } else if arg.starts_with("-") {
            break;
        }
    }
    (n, h)
}
#[inline(never)]
fn nullable_fields(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut pos = 16usize;
    let mut h = 0usize;
    for i in 0usize..128 {
        n += 1;
        let bit = i % 8;
        if (word(c.bytes[i / 8]) >> bit) & 1 == 0 {
            continue;
        };
        if pos >= c.bytes.len() {
            break;
        };
        let len = word(c.bytes[pos] & 7);
        pos += 1;
        if pos + len > c.bytes.len() {
            break;
        };
        h = mix(h, hash_bytes(&c.bytes[pos..pos + len]));
        pos += len
    }
    (n, h)
}
fn consume_option(args: &[String], pos: usize) -> usize {
    match args[pos].as_str() {
        "--size" if pos + 1 < args.len() => 2,
        "--bad" | "--size" => 0,
        _ => 1,
    }
}
#[inline(never)]
fn delegated_options(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut h = 0usize;
    while at < c.args.len() {
        n += 1;
        let used = consume_option(&c.args, at);
        if used == 0 {
            break;
        };
        at += used;
        h = mix(h, hash_bytes(c.args[at - 1].as_bytes()))
    }
    (n, h)
}
#[inline(never)]
fn read_metadata(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut width = 0usize;
    let mut height = 0usize;
    for line in &c.lines {
        n += 1;
        if line == "END" {
            break;
        };
        let data = line.as_bytes();
        let mut pos = 0usize;
        while pos < data.len() && data[pos] != 61 {
            pos += 1
        }
        if pos == data.len() {
            continue;
        };
        pos += 1;
        let Some(v) = decimal(data, &mut pos) else {
            break;
        };
        if line.starts_with("db/") {
            width = v
        } else if line.starts_with("item-") {
            height = v
        }
    }
    (n, mix(width, height))
}
#[inline(never)]
fn read_records(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut at = 0usize;
    let mut h = 0usize;
    while at + 2 <= c.wire.len() {
        n += 1;
        let tag = c.wire[at];
        let len = word(c.wire[at + 1]);
        at += 2;
        if tag == 255 || at + len > c.wire.len() {
            break;
        };
        if tag == 5 && len >= 2 {
            h = word(c.wire[at]) * 256 + word(c.wire[at + 1]);
            break;
        };
        at += len
    }
    (n, h)
}
#[inline(never)]
fn attribute_pairs(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut keys: Vec<usize> = Vec::new();
    for row in &c.rows {
        n += 1;
        if row.flags == 255 {
            break;
        };
        if row.flags & 1 != 0 {
            keys.push(row.key);
            if row.flags & 2 != 0 {
                keys.push(row.size)
            }
        }
    }
    (n, sum_keys(keys))
}
#[inline(never)]
fn consume_pair(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut args = c.args.to_owned();
    let mut h = 0usize;
    for i in 0usize..args.len() - 1 {
        n += 1;
        if args[i] != "--size" {
            continue;
        };
        let mut pos = 0usize;
        let Some(v) = decimal(args[i + 1].as_bytes(), &mut pos) else {
            break;
        };
        h += v;
        args[i] = String::new();
        args[i + 1] = String::new()
    }
    (n, mix(h, line_digest(args)))
}
#[inline(never)]
fn countdown(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    let mut left = c.target % 25 + 1;
    while left > 0 {
        n += 1;
        write!(out, "waiting {:02}\r", left).unwrap();
        left -= 1
    }
    (n, out)
}
#[inline(never)]
fn hex_lines(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for &x in &c.bytes {
        n += 1;
        write!(out, "0x{:02x} ", x).unwrap();
        if n % 16 == 0 {
            out.push_str("\n")
        }
    }
    (n, out)
}
#[inline(never)]
fn mode_names(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    let mut wide = false;
    for arg in &c.args {
        n += 1;
        if arg == "--bad" {
            break;
        };
        if arg == "--wide" {
            wide = true;
            continue;
        };
        if arg == "--size" {
            wide = false;
            continue;
        };
        if wide {
            out.push_str("long: ")
        };
        write!(out, "{}\n", arg).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn span_rows(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for row in &c.rows {
        n += 1;
        if row.flags == 255 {
            break;
        };
        let end = row.key + row.size;
        write!(out, "{}..{} {}\n", row.key, end, row.name).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn prefix_lines(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for line in &c.lines {
        n += 1;
        write!(out, "trace> {}", line).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn entry_types(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for row in &c.rows {
        n += 1;
        let kind = row.flags & 15;
        write!(out, "{} type={}\n", row.name, kind).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn message_rows(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for row in &c.rows {
        n += 1;
        let subnet = row.key >> 8;
        let host = row.key & 255;
        let port = row.size + 8000;
        write!(out, "10.0.{}.{}:{} {}\n", subnet, host, port, row.name).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn wrap_bytes(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for &x in &c.bytes {
        n += 1;
        out.push(char::from(x));
        if n % 20 == 0 {
            out.push_str(" | ")
        }
    }
    (n, out)
}
#[inline(never)]
fn sized_lines(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for line in &c.lines {
        n += 1;
        let size = line.len();
        write!(out, "{}: {}", size, line).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn signal_rows(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    let count = 16 + c.target;
    for i in 0usize..count {
        n += 1;
        write!(out, "pin{} = input{} & mask{}\n", i, i, i).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn constant_label(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    let label = &c.rows[0].name;
    for i in 0usize..c.rows.len() {
        n += 1;
        write!(out, "{:04} {}\n", i, label).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn error_names(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for row in &c.rows {
        n += 1;
        if row.flags & 3 != 0 {
            continue;
        };
        write!(out, "cannot read {} ({})\n", row.name, row.size).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn bracket_trace(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    let mut depth = 0usize;
    for &x in &c.text {
        n += 1;
        if x == 91 {
            depth += 1
        };
        if depth > 0 {
            out.push(char::from(x));
            if x == 93 {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
        }
    }
    (n, out)
}
#[inline(never)]
fn nonzero_values(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for &x in &c.bytes {
        n += 1;
        if x == 0 {
            continue;
        };
        let raw: f64 = (x) as f64;
        let value = raw / 16.0;
        write!(out, "{:.4}\n", value).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn suggest_rows(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for line in &c.lines {
        n += 1;
        if line == "END" {
            break;
        };
        let prefix = if line.starts_with("db/") {
            "local"
        } else {
            "shared"
        };
        write!(out, "try {}/{}", prefix, line).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn opcode_rows(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    let ops = ["load", "move", "push", "stop"];
    for &x in &c.bytes {
        n += 1;
        let op = word(x >> 6);
        let reg = x & 7;
        let name = &ops[op];
        if x & 32 == 0 {
            write!(out, "{} r{}\n", name, reg).unwrap()
        } else {
            let src = (x >> 3) & 3;
            write!(out, "{} r{},r{}\n", name, reg, src).unwrap()
        }
    }
    (n, out)
}
#[inline(never)]
fn coordinate_labels(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    let mut x: f64 = 0.0;
    for row in &c.rows {
        n += 1;
        let width: f64 = (row.size) as f64;
        let y = width / 4.0;
        write!(out, "({:.2},{:.2}) {}\n", x, y, row.name).unwrap();
        x += width / 2.0
    }
    (n, out)
}
#[inline(never)]
fn geometry_rows(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for i in 0usize..c.bytes.len() / 6 {
        n += 1;
        let at = i * 6;
        let mut value = 0usize;
        for j in 0usize..4 {
            value = value * 256 + word(c.bytes[at + j])
        }
        let width = 1usize << word(c.bytes[at + 4] & 15);
        let height = 1usize << word(c.bytes[at + 5] & 15);
        write!(out, "{} {}x{}\n", value, width, height).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn four_digits(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for i in 0usize..4 {
        n += 1;
        let digit = c.bytes[i] % 10;
        write!(out, "{}", digit).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn report_files(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for row in &c.rows {
        n += 1;
        if row.flags & 7 == 0 {
            write!(out, "failed {}\n", row.name).unwrap();
            continue;
        };
        let mut count = 0usize;
        for j in 0usize..row.size {
            if c.bytes[j] == 10 {
                count += 1
            }
        }
        write!(out, "{}: {} lines\n", row.name, count).unwrap()
    }
    (n, out)
}
#[inline(never)]
fn named_registers(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for row in &c.rows {
        n += 1;
        let value = c.bytes[row.size];
        write!(out, "{} = {:02x}\n", row.name, value).unwrap();
        if row.name == "item-4096" {
            break;
        }
    }
    (n, out)
}
#[inline(never)]
fn print_ancestors(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        write!(out, "{}: {} ({})\n", node.key, node.name, node.size).unwrap();
        cur = &node.next
    }
    (n, out)
}
#[inline(never)]
fn numbered_messages(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for row in &c.rows {
        n += 1;
        write!(out, "{} {}\n", n, row.name).unwrap();
        if row.flags == 255 {
            break;
        }
    }
    (n, out)
}
#[inline(never)]
fn visible_columns(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    let mut first = true;
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        if node.flags & 1 == 0 {
            cur = &node.next;
            continue;
        };
        if !first {
            out.push_str(", ")
        };
        write!(out, "\"{}\"", node.name).unwrap();
        first = false;
        cur = &node.next
    }
    (n, out)
}
#[inline(never)]
fn spaced_grid(c: &Sample) -> (usize, String) {
    let mut n = 0usize;
    let mut out = String::new();
    for y in 0usize..15 {
        for i in 0usize..17 {
            n += 1;
            let x = 65u8 + c.bytes[y * 17 + i] % 26;
            out.push(char::from(x));
            if i != 16 {
                out.push_str(" ")
            } else {
                out.push_str("\n")
            }
        }
    }
    (n, out)
}
#[inline(never)]
fn jump_state(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut power = c.target + 1;
    let mut factor = c.rows[0].size + 1;
    let mut value = c.rows[1].size;
    while power != 0 {
        n += 1;
        if power & 1 != 0 {
            value = value.wrapping_mul(factor)
        };
        factor = factor.wrapping_mul(factor);
        power = power >> 1
    }
    (n, value)
}
#[inline(never)]
fn guess_bounds(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let secret = c.target % 128;
    let mut low = 0usize;
    let mut high = 255usize;
    for &x in &c.bytes {
        n += 1;
        let guess = word(x);
        if guess == secret {
            break;
        };
        if guess < secret {
            low = std::cmp::max(low, guess + 1)
        } else {
            high = std::cmp::min(high, guess - 1)
        }
    }
    (n, mix(low, high))
}
#[inline(never)]
fn select_rank(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut data = c.bytes.to_owned();
    let mut lo = 0usize;
    let mut hi = data.len();
    let rank = c.target % hi;
    while lo < hi {
        n += 1;
        let pivot = data[hi - 1];
        let mut split = lo;
        for i in lo..hi - 1 {
            if data[i] < pivot {
                data.swap(split, i);
                split += 1
            }
        }
        data.swap(split, hi - 1);
        if rank == split {
            break;
        };
        if rank < split {
            hi = split
        } else {
            lo = split + 1
        }
    }
    (n, word(data[rank]))
}
#[inline(never)]
fn power_index(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let target = c.target * 32 + 2;
    let base = c.rows[0].size % 4 + 2;
    let mut value = 1usize;
    while value < target {
        n += 1;
        value *= base
    }
    (n, value)
}
#[inline(never)]
fn edit_choice(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    let mut removed = 0usize;
    for &x in &c.bytes {
        n += 1;
        if x == 255 {
            break;
        };
        if x == 8 || x == 127 {
            if let Some(ch) = buf.pop() {
                removed += word(ch)
            }
        } else if x >= 32 {
            buf.push(x)
        }
    }
    (n, mix(removed, hash_bytes(&buf)))
}
#[inline(never)]
fn menu_choice(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for &x in &c.bytes {
        n += 1;
        if x == 49 || x == 50 || x == 113 || x == 255 {
            h = word(x);
            break;
        }
    }
    (n, h)
}
fn properties(c: &Sample) -> Vec<usize> {
    c.rows.iter().map(|row| row.flags).collect()
}
#[inline(never)]
fn session_touch(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut values = properties(c);
    for i in 0usize..c.rows.len() {
        n += 1;
        if c.rows[i].key == 4096 {
            values[i] = 9000 + c.target;
            break;
        }
    }
    (n, sum_keys(values))
}
#[inline(never)]
fn configure_ports(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut keys: Vec<usize> = Vec::new();
    let template = c.rows[0].size;
    for i in 0usize..c.rows.len() {
        n += 1;
        let row = &c.rows[i];
        let mut config = template | 512;
        if row.flags & 1 != 0 {
            config = (config & 512) | row.size
        };
        if row.flags == 255 {
            break;
        };
        keys.push(config)
    }
    (n, sum_keys(keys))
}
#[inline(never)]
fn two_groups(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut found = 0usize;
    for i in 0usize..2 {
        n += 1;
        let slot = c.rows[i].size;
        if c.bytes[slot] & 1 != 0 {
            found = i + 1;
            break;
        }
    }
    (n, found)
}
#[inline(never)]
fn connect_pairs(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for j in 0usize..c.rows.len() / 2 {
        n += 1;
        let a = &c.rows[j * 2];
        let b = &c.rows[j * 2 + 1];
        if a.flags == 255 || b.flags == 255 {
            break;
        };
        if a.name == b.name {
            continue;
        };
        h = mix(mix(h, a.key), b.key)
    }
    (n, h)
}
#[inline(never)]
fn enable_flags(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut values = properties(c);
    for i in 0usize..c.rows.len() {
        n += 1;
        if c.rows[i].size > 32 && values[i] & 1 == 0 {
            values[i] |= 1
        }
    }
    (n, sum_keys(values))
}
#[inline(never)]
fn numeric_entries(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for i in 0usize..c.args.len() {
        n += 1;
        let data = c.args[i].as_bytes();
        if c.bytes[i % c.bytes.len()] & 1 == 0 {
            continue;
        };
        let mut pos = 0usize;
        if let Some(value) = decimal(data, &mut pos) {
            if pos == data.len() {
                h += c.rows[value].size
            }
        }
    }
    (n, h)
}
#[inline(never)]
fn accepted_ranges(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut keys: Vec<usize> = Vec::new();
    let mut inside = false;
    for i in 0usize..c.bytes.len() {
        n += 1;
        let accepted = !(c.test)(c.bytes[i]) && c.bytes[i] >= 32;
        if accepted != inside {
            keys.push(i);
            inside = accepted
        }
    }
    if inside {
        keys.push(c.bytes.len())
    };
    (n, sum_keys(keys))
}
#[inline(never)]
fn set_named(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut values = properties(c);
    let mut found = false;
    for i in 0usize..c.rows.len() {
        n += 1;
        if c.rows[i].name == "item-4096" {
            values[i] = 900;
            found = true;
            break;
        }
    }
    if !found {
        values.push(900)
    };
    (n, sum_keys(values))
}
#[inline(never)]
fn resolve_paths(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for line in &c.lines {
        n += 1;
        if line == "END" {
            break;
        };
        let base = if line.starts_with("db/") {
            1usize
        } else {
            2usize
        };
        h = mix(h, c.rows[base].key + line.len())
    }
    (n, h)
}
#[inline(never)]
fn level_sweep(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    let mut level = 0usize;
    let mut up = true;
    for &x in &c.bytes {
        n += 1;
        if x == 255 {
            break;
        };
        if level == 0 {
            up = true
        } else if level == 31 {
            up = false
        };
        if up {
            level += 1
        } else {
            level -= 1
        };
        h += level * word(x)
    }
    (n, h)
}
#[inline(never)]
fn queue_room(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    let needed = c.rows[0].size;
    for &x in &c.busy {
        n += 1;
        if word(x) + needed > 128 {
            continue;
        };
        buf.extend_from_slice(&c.bytes[0..needed]);
        break;
    }
    (n, hash_bytes(&buf))
}
#[inline(never)]
fn send_retry(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for &x in &c.bytes {
        n += 1;
        if x == 255 {
            break;
        };
        if x & 7 == 0 {
            h += 1;
            continue;
        };
        if x == 17 {
            return (n, 0);
        };
        h += word(x)
    }
    (n, h)
}
#[inline(never)]
fn exchange(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for i in 0usize..c.bytes.len() / 3 {
        n += 1;
        let pos = i * 3;
        if c.bytes[pos] == 255 {
            break;
        };
        if c.bytes[pos + 1] == 255 {
            continue;
        };
        if c.bytes[pos + 2] == 255 {
            return (n, 1);
        };
        h += 1
    }
    (n, h)
}
#[inline(never)]
fn tone_codes(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    let low = [697usize, 770usize, 852usize, 941usize];
    let high = [1209usize, 1336usize, 1477usize, 1633usize];
    for &x in &c.bytes {
        n += 1;
        let mut key = 16usize;
        if x >= 48 && x <= 57 {
            key = word(x - 48)
        } else if x >= 65 && x <= 68 {
            key = word(x - 65) + 10
        };
        if key < 16 {
            h = mix(h, low[key / 4] * 2000 + high[key % 4])
        }
    }
    (n, h)
}
#[inline(never)]
fn check_state(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for row in &c.rows {
        n += 1;
        if row.flags == 255 || row.size == 64 {
            h = row.key;
            break;
        }
    }
    (n, h)
}
#[inline(never)]
fn small_entries(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for row in &c.rows {
        n += 1;
        if row.flags == 255 {
            break;
        };
        if row.flags & 7 != 2 || row.size >= 24 {
            continue;
        };
        h += row.size
    }
    (n, h)
}
#[inline(never)]
fn page_cleanup(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for row in &c.rows {
        n += 1;
        if row.flags & 1 == 0 {
            continue;
        };
        if row.size < 8 {
            h += 1;
            continue;
        };
        if row.flags & 2 != 0 {
            h += row.size
        }
    }
    (n, h)
}
fn walk_directory_visit(c: &Sample, i: usize) -> (usize, usize) {
    if i >= c.rows.len() {
        return (0, 0);
    };
    let mut n = 1usize;
    let mut h = c.rows[i].size;
    for child in i * 2 + 1..i * 2 + 3 {
        if child >= c.rows.len() {
            break;
        };
        if c.rows[child].flags & 7 == 0 {
            continue;
        };
        let (count, size) = walk_directory_visit(c, child);
        n += count;
        h += size
    }
    (n, h)
}
#[inline(never)]
fn walk_directory(c: &Sample) -> (usize, usize) {
    walk_directory_visit(c, 0)
}
fn shared_walk_visit(c: &Sample, i: usize, seen: &mut [u8]) -> (usize, usize) {
    if i >= c.rows.len() {
        return (0, 0);
    };
    let mut n = 1usize;
    if seen[i] != 0 {
        return (1, 0);
    };
    seen[i] = 1;
    let mut h = c.rows[i].key;
    for child in i * 2 + 1..i * 2 + 3 {
        let (count, value) = shared_walk_visit(c, child, seen);
        n += count;
        h += value
    }
    (n, h)
}
#[inline(never)]
fn shared_walk(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut seen = vec![0u8; c.rows.len()];
    let mut h = 0usize;
    for i in 0usize..8 {
        let (count, value) = shared_walk_visit(c, 7 - i, &mut seen);
        n += count;
        h += value
    }
    (n, h)
}
fn clear_tree_visit(c: &Sample, i: usize) -> (usize, usize) {
    if i >= c.rows.len() {
        return (0, 0);
    };
    let mut n = 1usize;
    let mut h = 1usize;
    for child in i * 2 + 1..i * 2 + 3 {
        if child >= c.rows.len() {
            break;
        };
        let (count, status) = clear_tree_visit(c, child);
        n += count;
        if status == 0 {
            return (n, 0);
        };
        h = mix(h, status)
    }
    if c.rows[i].flags == 255 {
        return (n, 0);
    };
    (n, mix(h, c.rows[i].key))
}
#[inline(never)]
fn clear_tree(c: &Sample) -> (usize, usize) {
    clear_tree_visit(c, 0)
}
fn release_node(slots: &mut [Slot], i: usize) -> (usize, usize) {
    if i >= slots.len() {
        return (0, 0);
    }
    let mut n = 1;
    let mut h = 0;
    for child in i * 2 + 1..i * 2 + 3 {
        let (count, value) = release_node(slots, child);
        n += count;
        h = mix(h, value);
    }
    if let Some(data) = &slots[i].data {
        h = mix(h, word(data[0]));
        slots[i].data = None;
    }
    (n, h)
}
#[inline(never)]
fn drop_tree(slots: &mut [Slot]) -> (usize, usize) {
    release_node(slots, 0)
}
fn next_links(size: usize) -> Vec<usize> {
    (1..=size).collect()
}
#[inline(never)]
fn unlink_key(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let size = c.rows.len();
    let mut links = next_links(size);
    let mut i = 0usize;
    let mut prev = size;
    let mut head = 0usize;
    while i < size {
        n += 1;
        if c.rows[i].key == 4096 {
            if prev == size {
                head = links[i]
            } else {
                links[prev] = links[i]
            };
            break;
        };
        prev = i;
        i = links[i]
    }
    (n, mix(head, sum_keys(links)))
}
#[inline(never)]
fn inspect_chain(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        if node.flags == 255 {
            break;
        };
        if node.flags & 7 == 0 {
            cur = &node.next;
            continue;
        };
        h += node.size;
        cur = &node.next
    }
    (n, h)
}
#[inline(never)]
fn face_links(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut i = 0usize;
    let mut h = 0usize;
    while i < c.rows.len() {
        n += 1;
        let row = &c.rows[i];
        if row.flags == 255 {
            break;
        };
        let step = if row.flags & 1 == 0 { 1usize } else { 2usize };
        i += step;
        if row.flags & 4 == 0 {
            continue;
        };
        h = mix(h, row.key)
    }
    (n, h)
}
#[inline(never)]
fn named_group(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        if node.flags & 7 != 7 {
            cur = &node.next;
            continue;
        };
        if node.name == "item-4096" {
            h = node.size;
            break;
        };
        cur = &node.next
    }
    (n, h)
}
#[inline(never)]
fn other_owner(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    let owner = c.rows[0].key / 128;
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        if node.key / 128 != owner {
            h = node.key;
            break;
        };
        cur = &node.next
    }
    (n, h)
}
#[inline(never)]
fn bounded_parent(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        if node.flags == 255 || n == 32 {
            h = node.key;
            break;
        };
        cur = &node.next
    }
    (n, h)
}
#[inline(never)]
fn composite_key(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        if node.size > 8 && node.key == 4096 && node.name == "item-4096" {
            h = node.flags;
            break;
        };
        cur = &node.next
    }
    (n, h)
}
#[inline(never)]
fn drain_chain(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut left = c.target * 32;
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        if left < node.size {
            return (n, mix(node.key, left));
        };
        left -= node.size;
        cur = &node.next
    }
    (n, left)
}
#[inline(never)]
fn circular_find(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let size = c.rows.len();
    let mut links = next_links(size);
    let mut i = 0usize;
    links[size - 1] = 0;
    let mut h = 0usize;
    loop {
        n += 1;
        i = links[i];
        if c.rows[i].flags == 255 {
            h = c.rows[i].key;
            break;
        };
        if i == 0 {
            break;
        }
    }
    (n, h)
}
fn verify_tree_visit(c: &Sample, i: usize) -> (usize, usize) {
    if i >= c.rows.len() {
        return (0, 0);
    };
    let mut n = 1usize;
    let mut pos = i;
    loop {
        if c.rows[pos].flags == 255 {
            return (n, 0);
        };
        let left = pos * 2 + 1;
        if left >= c.rows.len() {
            break;
        };
        let (count, good) = verify_tree_visit(c, left);
        n += count;
        if good == 0 {
            return (n, 0);
        };
        pos = left + 1;
        if pos >= c.rows.len() {
            break;
        };
        n += 1
    }
    (n, 1)
}
#[inline(never)]
fn verify_tree(c: &Sample) -> (usize, usize) {
    verify_tree_visit(c, 0)
}
#[inline(never)]
fn filter_path(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        if c.bytes[node.size] & 3 == 0 && node.name.starts_with("db/") {
            h = node.key;
            break;
        };
        cur = &node.next
    }
    (n, h)
}
#[inline(never)]
fn append_chain(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let size = c.rows.len();
    let mut links = next_links(size);
    let mut i = 0usize;
    let mut values = properties(c);
    while i < size {
        n += 1;
        if c.rows[i].key == 4096 {
            values[i] = 1;
            break;
        };
        if links[i] == size {
            values.push(1);
            links.push(size + 1);
            break;
        };
        i = links[i]
    }
    (n, mix(sum_keys(links), sum_keys(values)))
}
#[inline(never)]
fn probe_chain(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        if node.flags == 255 {
            break;
        };
        h = mix(h, c.rows[node.size].key);
        cur = &node.next
    }
    (n, h)
}
#[inline(never)]
fn backward_path(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf = vec![0u8; 512];
    let mut start = 512usize;
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        let data = node.name.as_bytes();
        if data.len() + 1 > start {
            break;
        };
        start -= data.len() + 1;
        buf[start] = 47;
        for j in 0usize..data.len() {
            buf[start + 1 + j] = data[j]
        }
        cur = &node.next
    }
    (n, hash_bytes(&buf[start..512]))
}
#[inline(never)]
fn tree_lookup(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut lo = 0usize;
    let mut hi = c.rows.len();
    let key = c.target * 8 + 1;
    let mut h = 0usize;
    while lo < hi {
        n += 1;
        let mid = (lo + hi) / 2;
        let row = &c.rows[mid];
        let order_key = if row.key == 4096 {
            mid * 8 + 1
        } else {
            row.key
        };
        if order_key < key {
            lo = mid + 1
        } else if order_key > key {
            hi = mid
        } else {
            if row.name == "item-4096" {
                h = row.size
            };
            break;
        }
    }
    (n, h)
}
#[inline(never)]
fn mark_operands(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut live = c.status.to_owned();
    live[254] = 3;
    for j in 0usize..c.rows.len() {
        n += 1;
        let i = c.rows.len() - j - 1;
        if live[i] == 1 {
            live[i] = 0;
            continue;
        };
        if i > 0 {
            let dep = c.rows[i].size % i;
            live[dep] = 3;
            if c.rows[i].flags & 1 != 0 {
                live[i - 1] = 3
            }
        }
    }
    (n, hash_bytes(&live))
}
#[inline(never)]
fn copy_addresses(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    let mut cur = &c.head;
    loop {
        let here = cur;
        let Some(node) = here else {
            break;
        };
        n += 1;
        if node.flags & 1 == 0 {
            cur = &node.next;
            continue;
        };
        buf.extend_from_slice(node.name.as_bytes());
        buf.push(0);
        cur = &node.next
    }
    (n, hash_bytes(&buf))
}
fn validate_rules_visit(c: &Sample, i: usize) -> (usize, usize) {
    if i >= c.rows.len() {
        return (0, 0);
    };
    let mut n = 1usize;
    let mut h = 1usize;
    for child in i * 2 + 1..i * 2 + 3 {
        if child >= c.rows.len() {
            break;
        };
        let row = &c.rows[child];
        if row.name == "." {
            continue;
        };
        if row.flags == 255 {
            return (n, 0);
        };
        let (count, good) = validate_rules_visit(c, child);
        n += count;
        if good == 0 {
            return (n, 0);
        };
        h += good
    }
    (n, h)
}
#[inline(never)]
fn validate_rules(c: &Sample) -> (usize, usize) {
    validate_rules_visit(c, 0)
}
fn patch_tree_visit(c: &Sample, i: usize, values: &mut [usize]) -> (usize, usize) {
    if i >= c.rows.len() {
        return (0, 0);
    };
    let mut n = 1usize;
    let kind = c.rows[i].flags & 3;
    if kind == 1 {
        values[i] += 16
    } else if kind == 2 {
        values[i] = c.rows[i].key
    };
    let mut h = values[i];
    for child in i * 2 + 1..i * 2 + 3 {
        let (count, value) = patch_tree_visit(c, child, values);
        n += count;
        h = mix(h, value)
    }
    (n, h)
}
#[inline(never)]
fn patch_tree(c: &Sample) -> (usize, usize) {
    let mut values = properties(c);
    let (n, value) = patch_tree_visit(c, 0, &mut values);
    (n, mix(value, sum_keys(values)))
}
fn flood_region_visit(c: &Sample, i: usize, seen: &mut [u8]) -> (usize, usize) {
    if i >= c.rows.len() {
        return (0, 0);
    };
    let mut n = 1usize;
    if seen[i] != 0 || c.bytes[i] >= 100 {
        return (1, 0);
    };
    seen[i] = 1;
    let mut h = 1usize;
    for dir in 0usize..4 {
        let mut next_pos = i;
        if dir == 0 && i % 17 != 0 {
            next_pos -= 1
        } else if dir == 1 && i % 17 != 16 {
            next_pos += 1
        } else if dir == 2 && i >= 17 {
            next_pos -= 17
        } else if dir == 3 && i + 17 < seen.len() {
            next_pos += 17
        } else {
            continue;
        };
        let (count, value) = flood_region_visit(c, next_pos, seen);
        n += count;
        h += value
    }
    (n, h)
}
#[inline(never)]
fn flood_region(c: &Sample) -> (usize, usize) {
    let mut seen = vec![0; c.bytes.len()];
    flood_region_visit(c, 0, &mut seen)
}
#[inline(never)]
fn detach_active(slots: &mut [Slot]) -> (usize, usize) {
    let mut h = 0usize;
    for i in 0usize..slots.len() {
        if let Some(data) = &slots[i].data {
            if data[0] & 1 != 0 {
                h = mix(h, slots[i].tag)
            }
        };
        slots[i].data = None;
        slots[i].other = None
    }
    (slots.len(), h)
}
#[inline(never)]
fn release_except(slots: &mut [Slot]) -> (usize, usize) {
    let mut h = 0usize;
    let Some(data) = &slots[0].data else {
        return (1, 0);
    };
    let pending = word(data[0]) % slots.len();
    for i in 0usize..slots.len() {
        if i == pending {
            continue;
        };
        h = mix(h, slots[i].tag);
        slots[i].data = None
    }
    (slots.len(), h)
}
#[inline(never)]
fn close_slots(slots: &mut [Slot]) -> (usize, usize) {
    let mut failed = 0usize;
    for i in 0usize..slots.len() {
        let Some(data) = &slots[i].data else {
            continue;
        };
        if data[0] & 7 == 1 {
            failed += 1
        };
        slots[i].data = None
    }
    (slots.len(), failed)
}
#[inline(never)]
fn unique_names(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut names = c.args.to_owned();
    let mut end = 0usize;
    for i in 0usize..names.len() {
        n += 1;
        if end != 0 && names[i] == names[end - 1] {
            names[i] = String::new();
            continue;
        };
        if i != end {
            names.swap(i, end)
        };
        end += 1
    }
    let mut h = 0usize;
    for i in 0usize..end {
        h = mix(h, hash_bytes(names[i].as_bytes()))
    }
    (n, h)
}
#[inline(never)]
fn merge_unique(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut heap: Vec<usize> = Vec::new();
    for row in &c.rows {
        let mut pos = heap.len();
        heap.push(row.size);
        while pos > 0 {
            let parent = (pos - 1) / 2;
            if heap[parent] <= heap[pos] {
                break;
            };
            heap.swap(pos, parent);
            pos = parent
        }
    }
    let mut keys: Vec<usize> = Vec::new();
    while let Some(last) = heap.pop() {
        n += 1;
        let key = if heap.len() == 0 { last } else { heap[0] };
        if keys.len() == 0 || keys[keys.len() - 1] != key {
            keys.push(key)
        };
        if heap.len() == 0 {
            break;
        };
        heap[0] = last;
        let mut pos = 0usize;
        while pos * 2 + 1 < heap.len() {
            let mut small = pos * 2 + 1;
            if small + 1 < heap.len() && heap[small + 1] < heap[small] {
                small += 1
            };
            if heap[pos] <= heap[small] {
                break;
            };
            heap.swap(pos, small);
            pos = small
        }
    }
    (n, sum_keys(keys))
}
#[inline(never)]
fn merge_bins(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut bins = vec![0u8; 16];
    for row in &c.rows {
        n += 1;
        if row.flags == 255 {
            break;
        };
        if row.flags & 1 == 0 {
            continue;
        };
        for i in 0usize..16 {
            let value = c.bytes[row.size + i];
            if value > bins[i] {
                bins[i] = value
            }
        }
    }
    (n, hash_bytes(&bins))
}
#[inline(never)]
fn channel_error(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut sums = vec![0usize; 4];
    for y in 0usize..60 {
        for x in 0usize..4 {
            n += 1;
            let a = word(c.bytes[y * 4 + x]);
            let b = word(c.bytes[y * 4 + x + 4]);
            let d = if a > b { a - b } else { b - a };
            sums[x] += d * d
        }
    }
    (n, sum_keys(sums))
}
#[inline(never)]
fn diagonal_sum(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for y in 0usize..15 {
        for x in 0usize..15 {
            n += 1;
            if x == y || x + y == 14 {
                h += word(c.bytes[y * 15 + x])
            }
        }
    }
    (n, h)
}
#[inline(never)]
fn project_rows(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut sums = vec![0usize; 15];
    let mut buf = vec![0u8; 255];
    for y in 0usize..15 {
        for x in 0usize..17 {
            n += 1;
            let at = y * 17 + x;
            let value = c.bytes[at];
            if value < 32 {
                continue;
            };
            sums[y] += word(value);
            buf[at] = value
        }
    }
    (n, mix(sum_keys(sums), hash_bytes(&buf)))
}
#[inline(never)]
fn bit_runs(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut bins = vec![0usize; 32];
    let mut prev = word(c.bytes[0] & 1);
    let mut run = 0usize;
    for &x in &c.bytes {
        for bit in 0usize..8 {
            n += 1;
            let value = (word(x) >> bit) & 1;
            if value != prev {
                bins[prev * 16 + run] += 1;
                prev = value;
                run = 0
            };
            run = std::cmp::min(15, run + 1)
        }
    }
    bins[prev * 16 + run] += 1;
    (n, sum_keys(bins))
}
#[inline(never)]
fn neighbors(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for y in 0usize..15 {
        for x in 0usize..17 {
            n += 1;
            let i = y * 17 + x;
            if x > 0 && c.bytes[i] > c.bytes[i - 1] {
                h += 1
            };
            if y > 0 && c.bytes[i] == c.bytes[i - 17] {
                h += 1
            }
        }
    }
    (n, h)
}
#[inline(never)]
fn close_pitch(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for y in 0usize..15 {
        for x in 0usize..15 {
            n += 1;
            let a: f64 = (c.rows[x].size) as f64;
            let b: f64 = (c.rows[15 + y].size) as f64;
            if (a / b - 1.0).abs() < 0.05 {
                h += 1
            }
        }
    }
    (n, h)
}
#[inline(never)]
fn place_square(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let side = 15usize;
    let mut cells = vec![0usize; side * side];
    let mut x = c.target % side;
    let mut y = 0usize;
    for value in 1usize..side * side + 1 {
        n += 1;
        cells[y * side + x] = value;
        let nx = (x + 1) % side;
        let ny = (y + side - 1) % side;
        if cells[ny * side + nx] == 0 {
            x = nx;
            y = ny
        } else {
            y = (y + 1) % side
        }
    }
    (n, sum_keys(cells))
}
#[inline(never)]
fn diagonal_product(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut h = 0usize;
    for y in 0usize..15 {
        for x in 0usize..17 {
            n += 1;
            if x + 3 >= 17 || y + 3 >= 15 {
                continue;
            };
            let mut product = 1usize;
            for j in 0usize..4 {
                product *= word(c.bytes[(y + j) * 17 + x + j])
            }
            h = std::cmp::max(h, product)
        }
    }
    (n, h)
}
#[inline(never)]
fn cosine_grid(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut keys: Vec<usize> = Vec::new();
    let scale: f64 = (c.rows[0].size) as f64;
    for y in 0usize..8 {
        for x in 0usize..8 {
            n += 1;
            let phase: f64 = ((x * 2 + 1) * y) as f64;
            let value = (phase * 0.19634954084936207).cos() * scale;
            let rounded: usize = ((value).abs()).round() as usize;
            if value < 0.0 {
                keys.push(rounded + 128)
            } else {
                keys.push(rounded)
            }
        }
    }
    (n, sum_keys(keys))
}
#[inline(never)]
fn pixel_unpack(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    let stride = if c.target & 1 == 0 { 3usize } else { 4usize };
    for y in 0usize..4 {
        for x in 0usize..15 {
            n += 1;
            let pos = y * 15 + x;
            let i = pos * stride;
            buf.push(c.bytes[i]);
            buf.push(c.bytes[i + 1]);
            buf.push(c.bytes[i + 2]);
            if stride == 4 {
                buf.push(c.bytes[i + 3])
            } else {
                buf.push(255)
            }
        }
    }
    (n, hash_bytes(&buf))
}
#[inline(never)]
fn expand_pairs(c: &Sample) -> (usize, usize) {
    let mut n = 0usize;
    let mut buf: Vec<u8> = Vec::new();
    let mut stack: Vec<u8> = Vec::new();
    let mut left: Vec<u8> = Vec::new();
    let mut right: Vec<u8> = Vec::new();
    for i in 0usize..128 {
        let limit = if i < 96 { 64u8 } else { 96u8 };
        left.push(c.bytes[i] % limit);
        right.push(c.bytes[i + 64] % limit)
    }
    for &code in &c.bytes {
        if code == 255 {
            n += 1;
            break;
        };
        stack.push(code);
        while let Some(x) = stack.pop() {
            n += 1;
            if x < 64 {
                buf.push(x)
            } else {
                let i = word(x);
                stack.push(right[i]);
                stack.push(left[i])
            }
        }
    }
    (n, hash_bytes(&buf))
}
fn main() {
    let mut args = env::args().skip(1);
    let arg = args.next().unwrap();
    if arg == "list" {
        for row in [
            "copy_to_marker\t1120",
            "grow_read\t12672",
            "clean_lines\t960",
            "reverse_line\t48992",
            "grow_line\t12320",
            "retry_format\t11680",
            "bounded_line\t13216",
            "path_prefixes\t1088",
            "argument_bytes\t10848",
            "chunk_digest\t13376",
            "duplicate_stream\t3424",
            "replay_pages\t10688",
            "inflate_runs\t1120",
            "accept_headers\t832",
            "aligned_blocks\t9248",
            "block_update\t7744",
            "number_tokens\t4160",
            "escape_quotes\t1152",
            "quoted_fields\t544",
            "unquoted_word\t33824",
            "glob_syntax\t736",
            "octal_options\t7744",
            "column_offset\t11008",
            "split_pairs\t640",
            "tagged_spans\t4352",
            "skip_comments\t256",
            "replacement_offsets\t416",
            "pattern_positions\t1120",
            "prefix_search\t416",
            "end_tag\t7424",
            "scan_quoted\t34816",
            "decimal_scan\t2912",
            "first_number\t152288",
            "parse_descriptor\t1408",
            "encode_sections\t1184",
            "palette_values\t4064",
            "validate_switches\t7072",
            "option_values\t5952",
            "nullable_fields\t3488",
            "delegated_options\t2048",
            "read_metadata\t1280",
            "read_records\t138304",
            "attribute_pairs\t4416",
            "consume_pair\t416",
            "countdown\t12480",
            "hex_lines\t608",
            "mode_names\t1888",
            "span_rows\t608",
            "prefix_lines\t1216",
            "entry_types\t512",
            "message_rows\t224",
            "wrap_bytes\t3552",
            "sized_lines\t512",
            "signal_rows\t416",
            "constant_label\t480",
            "error_names\t1344",
            "bracket_trace\t18240",
            "nonzero_values\t288",
            "suggest_rows\t1728",
            "opcode_rows\t384",
            "coordinate_labels\t128",
            "geometry_rows\t1056",
            "four_digits\t32320",
            "report_files\t256",
            "named_registers\t928",
            "print_ancestors\t320",
            "numbered_messages\t928",
            "visible_columns\t1728",
            "spaced_grid\t2176",
            "jump_state\t236512",
            "guess_bounds\t16352",
            "select_rank\t2080",
            "power_index\t213056",
            "edit_choice\t4544",
            "menu_choice\t61152",
            "session_touch\t3232",
            "configure_ports\t4736",
            "two_groups\t149696",
            "connect_pairs\t6528",
            "enable_flags\t1696",
            "numeric_entries\t1696",
            "accepted_ranges\t1600",
            "set_named\t2816",
            "resolve_paths\t6272",
            "level_sweep\t12896",
            "queue_room\t20352",
            "send_retry\t21920",
            "exchange\t50016",
            "tone_codes\t6016",
            "check_state\t32224",
            "small_entries\t11648",
            "page_cleanup\t5728",
            "walk_directory\t3744",
            "shared_walk\t1536",
            "clear_tree\t3552",
            "drop_tree\t864",
            "unlink_key\t5024",
            "inspect_chain\t7200",
            "face_links\t7136",
            "named_group\t6720",
            "other_owner\t88448",
            "bounded_parent\t59552",
            "composite_key\t6816",
            "drain_chain\t8160",
            "circular_find\t9344",
            "verify_tree\t8224",
            "filter_path\t27520",
            "append_chain\t2048",
            "probe_chain\t5824",
            "backward_path\t2912",
            "tree_lookup\t146240",
            "mark_operands\t4160",
            "copy_addresses\t1216",
            "validate_rules\t4064",
            "patch_tree\t832",
            "flood_region\t672",
            "detach_active\t64576",
            "release_except\t2240",
            "close_slots\t2880",
            "unique_names\t384",
            "merge_unique\t384",
            "merge_bins\t1792",
            "channel_error\t7200",
            "diagonal_sum\t14368",
            "project_rows\t2976",
            "bit_runs\t448",
            "neighbors\t9856",
            "close_pitch\t4576",
            "place_square\t3104",
            "diagonal_product\t5664",
            "cosine_grid\t2624",
            "pixel_unpack\t3456",
            "expand_pairs\t928",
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
        "copy_to_marker" => run(&cases, rounds, copy_to_marker),
        "grow_read" => run(&cases, rounds, grow_read),
        "clean_lines" => run(&cases, rounds, clean_lines),
        "reverse_line" => run(&cases, rounds, reverse_line),
        "grow_line" => run(&cases, rounds, grow_line),
        "retry_format" => format_run(&cases, rounds, retry_format),
        "bounded_line" => run(&cases, rounds, bounded_line),
        "path_prefixes" => run(&cases, rounds, path_prefixes),
        "argument_bytes" => run(&cases, rounds, argument_bytes),
        "chunk_digest" => run(&cases, rounds, chunk_digest),
        "duplicate_stream" => run(&cases, rounds, duplicate_stream),
        "replay_pages" => run(&cases, rounds, replay_pages),
        "inflate_runs" => run(&cases, rounds, inflate_runs),
        "accept_headers" => run(&cases, rounds, accept_headers),
        "aligned_blocks" => run(&cases, rounds, aligned_blocks),
        "block_update" => run(&cases, rounds, block_update),
        "number_tokens" => run(&cases, rounds, number_tokens),
        "escape_quotes" => run(&cases, rounds, escape_quotes),
        "quoted_fields" => run(&cases, rounds, quoted_fields),
        "unquoted_word" => run(&cases, rounds, unquoted_word),
        "glob_syntax" => run(&cases, rounds, glob_syntax),
        "octal_options" => run(&cases, rounds, octal_options),
        "column_offset" => run(&cases, rounds, column_offset),
        "split_pairs" => run(&cases, rounds, split_pairs),
        "tagged_spans" => run(&cases, rounds, tagged_spans),
        "skip_comments" => run(&cases, rounds, skip_comments),
        "replacement_offsets" => run(&cases, rounds, replacement_offsets),
        "pattern_positions" => run(&cases, rounds, pattern_positions),
        "prefix_search" => run(&cases, rounds, prefix_search),
        "end_tag" => run(&cases, rounds, end_tag),
        "scan_quoted" => run(&cases, rounds, scan_quoted),
        "decimal_scan" => run(&cases, rounds, decimal_scan),
        "first_number" => run(&cases, rounds, first_number),
        "parse_descriptor" => run(&cases, rounds, parse_descriptor),
        "encode_sections" => run(&cases, rounds, encode_sections),
        "palette_values" => run(&cases, rounds, palette_values),
        "validate_switches" => run(&cases, rounds, validate_switches),
        "option_values" => run(&cases, rounds, option_values),
        "nullable_fields" => run(&cases, rounds, nullable_fields),
        "delegated_options" => run(&cases, rounds, delegated_options),
        "read_metadata" => run(&cases, rounds, read_metadata),
        "read_records" => run(&cases, rounds, read_records),
        "attribute_pairs" => run(&cases, rounds, attribute_pairs),
        "consume_pair" => run(&cases, rounds, consume_pair),
        "countdown" => format_run(&cases, rounds, countdown),
        "hex_lines" => format_run(&cases, rounds, hex_lines),
        "mode_names" => format_run(&cases, rounds, mode_names),
        "span_rows" => format_run(&cases, rounds, span_rows),
        "prefix_lines" => format_run(&cases, rounds, prefix_lines),
        "entry_types" => format_run(&cases, rounds, entry_types),
        "message_rows" => format_run(&cases, rounds, message_rows),
        "wrap_bytes" => format_run(&cases, rounds, wrap_bytes),
        "sized_lines" => format_run(&cases, rounds, sized_lines),
        "signal_rows" => format_run(&cases, rounds, signal_rows),
        "constant_label" => format_run(&cases, rounds, constant_label),
        "error_names" => format_run(&cases, rounds, error_names),
        "bracket_trace" => format_run(&cases, rounds, bracket_trace),
        "nonzero_values" => format_run(&cases, rounds, nonzero_values),
        "suggest_rows" => format_run(&cases, rounds, suggest_rows),
        "opcode_rows" => format_run(&cases, rounds, opcode_rows),
        "coordinate_labels" => format_run(&cases, rounds, coordinate_labels),
        "geometry_rows" => format_run(&cases, rounds, geometry_rows),
        "four_digits" => format_run(&cases, rounds, four_digits),
        "report_files" => format_run(&cases, rounds, report_files),
        "named_registers" => format_run(&cases, rounds, named_registers),
        "print_ancestors" => format_run(&cases, rounds, print_ancestors),
        "numbered_messages" => format_run(&cases, rounds, numbered_messages),
        "visible_columns" => format_run(&cases, rounds, visible_columns),
        "spaced_grid" => format_run(&cases, rounds, spaced_grid),
        "jump_state" => run(&cases, rounds, jump_state),
        "guess_bounds" => run(&cases, rounds, guess_bounds),
        "select_rank" => run(&cases, rounds, select_rank),
        "power_index" => run(&cases, rounds, power_index),
        "edit_choice" => run(&cases, rounds, edit_choice),
        "menu_choice" => run(&cases, rounds, menu_choice),
        "session_touch" => run(&cases, rounds, session_touch),
        "configure_ports" => run(&cases, rounds, configure_ports),
        "two_groups" => run(&cases, rounds, two_groups),
        "connect_pairs" => run(&cases, rounds, connect_pairs),
        "enable_flags" => run(&cases, rounds, enable_flags),
        "numeric_entries" => run(&cases, rounds, numeric_entries),
        "accepted_ranges" => run(&cases, rounds, accepted_ranges),
        "set_named" => run(&cases, rounds, set_named),
        "resolve_paths" => run(&cases, rounds, resolve_paths),
        "level_sweep" => run(&cases, rounds, level_sweep),
        "queue_room" => run(&cases, rounds, queue_room),
        "send_retry" => run(&cases, rounds, send_retry),
        "exchange" => run(&cases, rounds, exchange),
        "tone_codes" => run(&cases, rounds, tone_codes),
        "check_state" => run(&cases, rounds, check_state),
        "small_entries" => run(&cases, rounds, small_entries),
        "page_cleanup" => run(&cases, rounds, page_cleanup),
        "walk_directory" => run(&cases, rounds, walk_directory),
        "shared_walk" => run(&cases, rounds, shared_walk),
        "clear_tree" => run(&cases, rounds, clear_tree),
        "drop_tree" => release_run(&cases, rounds, drop_tree, 255, true, false, false),
        "unlink_key" => run(&cases, rounds, unlink_key),
        "inspect_chain" => run(&cases, rounds, inspect_chain),
        "face_links" => run(&cases, rounds, face_links),
        "named_group" => run(&cases, rounds, named_group),
        "other_owner" => run(&cases, rounds, other_owner),
        "bounded_parent" => run(&cases, rounds, bounded_parent),
        "composite_key" => run(&cases, rounds, composite_key),
        "drain_chain" => run(&cases, rounds, drain_chain),
        "circular_find" => run(&cases, rounds, circular_find),
        "verify_tree" => run(&cases, rounds, verify_tree),
        "filter_path" => run(&cases, rounds, filter_path),
        "append_chain" => run(&cases, rounds, append_chain),
        "probe_chain" => run(&cases, rounds, probe_chain),
        "backward_path" => run(&cases, rounds, backward_path),
        "tree_lookup" => run(&cases, rounds, tree_lookup),
        "mark_operands" => run(&cases, rounds, mark_operands),
        "copy_addresses" => run(&cases, rounds, copy_addresses),
        "validate_rules" => run(&cases, rounds, validate_rules),
        "patch_tree" => run(&cases, rounds, patch_tree),
        "flood_region" => run(&cases, rounds, flood_region),
        "detach_active" => release_run(&cases, rounds, detach_active, 2, true, true, false),
        "release_except" => release_run(&cases, rounds, release_except, 255, false, false, false),
        "close_slots" => release_run(&cases, rounds, close_slots, 255, true, false, false),
        "unique_names" => run(&cases, rounds, unique_names),
        "merge_unique" => run(&cases, rounds, merge_unique),
        "merge_bins" => run(&cases, rounds, merge_bins),
        "channel_error" => run(&cases, rounds, channel_error),
        "diagonal_sum" => run(&cases, rounds, diagonal_sum),
        "project_rows" => run(&cases, rounds, project_rows),
        "bit_runs" => run(&cases, rounds, bit_runs),
        "neighbors" => run(&cases, rounds, neighbors),
        "close_pitch" => run(&cases, rounds, close_pitch),
        "place_square" => run(&cases, rounds, place_square),
        "diagonal_product" => run(&cases, rounds, diagonal_product),
        "cosine_grid" => run(&cases, rounds, cosine_grid),
        "pixel_unpack" => run(&cases, rounds, pixel_unpack),
        "expand_pairs" => run(&cases, rounds, expand_pairs),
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
