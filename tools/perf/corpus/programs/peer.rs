fn advance(x: usize) -> usize {
    let y = x ^ (x << 13);
    let z = y ^ (y >> 7);
    z ^ (z << 17)
}
fn mix(h: usize, v: usize) -> usize {
    (h ^ v).wrapping_mul(1099511628211)
}
fn real(x: usize) -> f64 {
    x as f64
}
fn bits(x: f64) -> usize {
    x.to_bits() as usize
}
fn root(x: f64) -> f64 {
    x.sqrt()
}
fn shl(x: usize, n: usize) -> usize {
    x << n
}
fn shr(x: usize, n: usize) -> usize {
    x >> n
}
fn single(x: usize) -> f32 {
    x as f32
}
fn widen(x: f32) -> f64 {
    x as f64
}
fn single_bits(x: f32) -> usize {
    x.to_bits() as usize
}
fn absolute(x: f64) -> f64 {
    x.abs()
}
fn narrow(x: f64) -> f32 {
    x as f32
}
fn fold(xs: &[usize]) -> usize {
    let mut h = 0usize;
    for i in 0..xs.len() {
        h = mix(h, xs[i]);
    }
    h
}
fn fold_real(xs: &[f64]) -> usize {
    let mut h = 0usize;
    for i in 0..xs.len() {
        h = mix(h, bits(xs[i]));
    }
    h
}
fn tree_sum(nodes: &[usize], index: usize, end: usize) -> usize {
    if index >= end {
        return 0;
    }
    nodes[index] + tree_sum(nodes, index * 2, end) + tree_sum(nodes, index * 2 + 1, end)
}
fn visit_order(keys: &[usize], left: &[usize], right: &[usize], at: usize, h: usize) -> usize {
    if at == 0 {
        return h;
    }
    let before = visit_order(keys, left, right, left[at], h);
    visit_order(keys, left, right, right[at], mix(before, keys[at]))
}
fn partitions(x: &mut [usize], lo: usize, hi: usize) {
    if hi <= lo + 1 {
        return;
    }
    let pivot = x[(lo + hi) / 2];
    let mut l = lo;
    let mut r = hi;
    while l < r {
        while x[l] < pivot {
            l += 1;
        }
        while x[r - 1] > pivot {
            r -= 1;
        }
        if l < r {
            x.swap(l, r - 1);
            l += 1;
            r -= 1;
        }
    }
    if lo < r {
        partitions(x, lo, r);
    }
    if l < hi {
        partitions(x, l, hi);
    }
}
fn weigh(b: &[usize], i: usize, n: usize, x: f64, y: f64, w: f64) -> f64 {
    let dx = x - real(b[i] & 255);
    let dy = y - real((b[i] >> 8) & 255);
    let d = dx * dx + dy * dy + 0.125;
    if i * 4 + 4 >= n || w * w < 0.25 * d {
        return w * w / root(d);
    }
    let mut potential = 0.0f64;
    for j in 1..5 {
        potential += weigh(b, i * 4 + j, n, x, y, w * 0.5);
    }
    potential
}
fn ack(m: usize, n: usize) -> usize {
    if m == 0 {
        return n + 1;
    }
    if n == 0 {
        return ack(m - 1, 1);
    }
    ack(m - 1, ack(m, n - 1))
}
fn fib(n: usize) -> usize {
    if n < 2 {
        return 1;
    }
    fib(n - 1) + fib(n - 2)
}
fn tak(x: usize, y: usize, z: usize) -> usize {
    if x <= y {
        return z;
    }
    tak(tak(x - 1, y, z), tak(y - 1, z, x), tak(z - 1, x, y))
}
fn permutations(p: &mut [usize], tmp: &mut [usize], n: usize) -> usize {
    if n == 1 {
        for i in 0..p.len() {
            tmp[i] = p[i];
        }
        let mut count = 0usize;
        while tmp[0] != 0 {
            let end = tmp[0];
            for j in 0..(end + 1) / 2 {
                tmp.swap(j, end - j);
            }
            count += 1;
        }
        return count;
    }
    let mut best = 0usize;
    for i in 0..n {
        p.swap(i, n - 1);
        let v = permutations(p, tmp, n - 1);
        if v > best {
            best = v;
        }
        p.swap(i, n - 1);
    }
    best
}
fn sift(x: &mut [usize], start: usize, end: usize) {
    let mut j = start;
    while j * 2 + 1 < end {
        let mut c = j * 2 + 1;
        if c + 1 < end && x[c] < x[c + 1] {
            c += 1;
        }
        if x[c] <= x[j] {
            return;
        }
        x.swap(c, j);
        j = c;
    }
}
fn pack(board: usize, depth: usize) -> usize {
    if depth == 0 {
        return 1;
    }
    let mut pos = 0usize;
    while (board >> pos) & 1 != 0 {
        pos += 1;
    }
    let mut ways = 0usize;
    if pos % 6 < 5 && (board & shl(3, pos)) == 0 {
        ways += pack(board | shl(3, pos), depth - 1);
    }
    if pos < 24 && (board & shl(65, pos)) == 0 {
        ways += pack(board | shl(65, pos), depth - 1);
    }
    ways
}
fn expression(x: &mut [usize], n: usize, target: usize) -> usize {
    if n == 1 {
        return if x[0] == target { 1 } else { 0 };
    }
    let mut count = 0usize;
    for i in 0..n {
        for j in i + 1..n {
            let u = x[i];
            let v = x[j];
            x[j] = x[n - 1];
            x[i] = u + v;
            count += expression(x, n - 1, target);
            x[i] = u * v;
            count += expression(x, n - 1, target);
            if u > v {
                x[i] = u - v;
                count += expression(x, n - 1, target);
            }
            x[i] = u;
            x[j] = v;
        }
    }
    count
}
fn label_path(a: &[usize], node: usize, pattern: usize, left: usize) -> usize {
    if left == 0 {
        return 1;
    }
    let mut n = 0usize;
    for j in 0..4 {
        let dest = a[node * 4 + j] & 2047;
        if a[8192 + dest] & 3 == pattern & 3 {
            n += label_path(a, dest, pattern >> 2, left - 1);
        }
    }
    n
}
fn merge_dir(x: &mut [usize], i: usize, n: usize, up: bool) {
    if n == 1 {
        return;
    }
    let m = n / 2;
    for j in i..i + m {
        if (x[j] > x[j + m]) == up {
            x.swap(j, j + m);
        }
    }
    merge_dir(x, i, m, up);
    merge_dir(x, i + m, m, up);
}
fn bitonic(x: &mut [usize], i: usize, n: usize, up: bool) {
    if n > 1 {
        bitonic(x, i, n / 2, true);
        bitonic(x, i + n / 2, n / 2, false);
        merge_dir(x, i, n, up);
    }
}
fn wins(stones: usize) -> bool {
    for d in 1..9 {
        if d == 1 || d >= 6 {
            let pair = stones & shr(stones, d);
            if pair & shr(pair, 2 * d) != 0 {
                return true;
            }
        }
    }
    false
}
fn connect(own: usize, opp: usize, depth: usize) -> usize {
    if wins(opp) {
        return 0;
    }
    if depth == 0 {
        return 1;
    }
    let mut best = 0usize;
    for col in 0..7 {
        let cell = (own | opp) + shl(1, col * 7);
        let bit = (cell ^ (own | opp)) & cell & shl(63, col * 7);
        if bit != 0 {
            let score = 2 - connect(opp, own | bit, depth - 1);
            if score == 2 {
                return 2;
            }
            if score > best {
                best = score;
            }
        }
    }
    best
}
fn domino(open: usize, vertical: bool, depth: usize) -> usize {
    if depth == 0 {
        return 0;
    }
    let step = if vertical { 5usize } else { 1usize };
    for i in 0..25 - step {
        if vertical || i % 5 != 4 {
            let mask = shl(1, i) | shl(1, i + step);
            if open & mask == mask && domino(open ^ mask, !vertical, depth - 1) == 0 {
                return 1;
            }
        }
    }
    0
}
fn rule_search(x: usize, last: usize, d: usize, table: &[usize]) -> usize {
    if d == 0 {
        return x & 65535;
    }
    let mut h = 0usize;
    for op in 0..3 {
        if op != last {
            let mut y = 0usize;
            for j in 0..9 {
                let id = shr(x, 4 * j) & 15;
                y = y | shl(table[16 * op + id] & 15, 4 * j);
            }
            h += rule_search(y, op, d - 1, table);
        }
    }
    h
}
fn anagrams(letters: usize, words: &[usize], start: usize) -> usize {
    if letters == 0 {
        return 1;
    }
    let mut ways = 0usize;
    for i in start..words.len() {
        let m = words[i];
        if (m & letters) == m {
            ways += anagrams(letters ^ m, words, i + 1);
        }
    }
    ways
}
fn rotate_less(a: &[usize], s: usize, i: usize, j: usize) -> bool {
    for k in 0..512 {
        let x = a[s + ((i + k) & 511)] & 15;
        let y = a[s + ((j + k) & 511)] & 15;
        if x != y {
            return x < y;
        }
    }
    false
}
fn perimeter_at(a: &[usize], base: usize, x: usize, y: usize, n: usize) -> usize {
    if n == 1 {
        let i = base + x + 66 * y;
        if a[i] & 1 == 0 {
            return 0;
        }
        let mut edges = 4usize;
        for d in 0..2 {
            let step = if d == 0 { 1usize } else { 66usize };
            edges -= a[i - step] & 1;
            edges -= a[i + step] & 1;
        }
        return edges;
    }
    let m = n / 2;
    perimeter_at(a, base, x, y, m)
        + perimeter_at(a, base, x + m, y, m)
        + perimeter_at(a, base, x, y + m, m)
        + perimeter_at(a, base, x + m, y + m, m)
}
fn tour_cost(a: &[usize], s: usize, i: usize, j: usize) -> f64 {
    let dx = real(a[s + i] & 1023) - real(a[s + j] & 1023);
    let dy = real(a[s + 512 + i] & 1023) - real(a[s + 512 + j] & 1023);
    dx * dx + dy * dy
}
fn slot(keys: &[usize], key: usize) -> usize {
    let mut j = (key * 2654435761) & 8191;
    while keys[j] != 0 && keys[j] != key {
        j = (j + 1) & 8191;
    }
    j
}
fn toggle(state: usize, limit: usize) -> usize {
    if state % limit == limit - 1 {
        if state < limit {
            limit
        } else {
            0
        }
    } else {
        state + 1
    }
}
fn lower(c: usize) -> usize {
    if c >= 65 && c <= 90 {
        c + 32
    } else {
        c
    }
}
fn smooth(t: f64) -> f64 {
    t * t * t * (t * (6.0 * t - 15.0) + 10.0)
}
fn lerp(x: f64, y: f64, t: f64) -> f64 {
    x + t * (y - x)
}
fn gradient(k: usize, x: f64, y: f64) -> f64 {
    let dx = if k & 1 == 0 { x } else { -x };
    if k & 2 == 0 {
        dx + y
    } else {
        dx - y
    }
}
fn sine_poly(x: f64) -> f64 {
    let w = x * x;
    x * (1.0
        - w * (1.0 / 6.0
            - w * (1.0 / 120.0
                - w * (1.0 / 5040.0
                    - w * (1.0 / 362880.0 - w * (1.0 / 39916800.0 - w / 6227020800.0))))))
}
fn cosine_poly(x: f64) -> f64 {
    let w = x * x;
    1.0 - w
        * (0.5
            - w * (1.0 / 24.0
                - w * (1.0 / 720.0
                    - w * (1.0 / 40320.0 - w * (1.0 / 3628800.0 - w / 479001600.0)))))
}
fn spectral_entry(i: usize, j: usize) -> f64 {
    let k = i + j;
    1.0 / real(k * (k + 1) / 2 + i + 1)
}
fn key_order(x: &mut [f64], lo: usize, hi: usize) {
    if hi <= lo + 1 {
        return;
    }
    let pivot = x[(lo + hi) / 2];
    let mut l = lo;
    let mut r = hi;
    while l < r {
        while x[l] < pivot {
            l += 1;
        }
        while x[r - 1] > pivot {
            r -= 1;
        }
        if l < r {
            x.swap(l, r - 1);
            l += 1;
            r -= 1;
        }
    }
    if lo < r {
        key_order(x, lo, r);
    }
    if l < hi {
        key_order(x, l, hi);
    }
}
fn parse_group(a: &[usize], i: usize, depth: usize) -> usize {
    let kind = a[i] & 3;
    if depth == 0 || kind == 0 {
        return a[i] & 255;
    }
    let inner = parse_group(a, i + 1, depth - 1);
    if kind == 1 {
        return mix(42, inner);
    }
    if kind == 2 {
        return mix(inner, a[i + 1] & 31);
    }
    mix(40, inner)
}
fn rotate32(x: usize, n: usize) -> usize {
    let w = x & 4294967295;
    (shl(w, n) & 4294967295) | shr(w, 32 - n)
}
fn round_word(x: usize) -> usize {
    ((x + 71) * 257 + 11) & 4294967295
}
fn clamp_sample(x: usize) -> usize {
    if x > 65535 {
        65535
    } else {
        x
    }
}
fn adjust_step(step: usize, level: usize) -> usize {
    let value = if level < 4 {
        step * 10 / 11
    } else {
        step * (12 + 2 * (level - 4)) / 10
    };
    if value < 7 {
        7
    } else if value > 32767 {
        32767
    } else {
        value
    }
}
fn predict(x: usize, step: usize, code: usize) -> usize {
    let delta = ((2 * (code & 7) + 1) * step) / 8;
    if code & 8 == 0 {
        clamp_sample(x + delta)
    } else if x < delta {
        0
    } else {
        x - delta
    }
}
fn signed_cosine(angle: usize) -> f64 {
    let t = angle % 144;
    let v = if t > 72 { 144 - t } else { t };
    if v <= 36 {
        cosine_poly(real(v) * 0.04363323129985824)
    } else {
        -cosine_poly(real(72 - v) * 0.04363323129985824)
    }
}
fn butterfly(x: &mut [usize], i: usize, j: usize, k: usize, l: usize) {
    x[j] = x[j] ^ rotate32(x[i] + x[l], 7);
    x[k] = x[k] ^ rotate32(x[j] + x[i], 9);
    x[l] = x[l] ^ rotate32(x[k] + x[j], 13);
    x[i] = x[i] ^ rotate32(x[l] + x[k], 18);
}

fn binary_sum(a: &[usize], s: usize) -> usize {
    tree_sum(a, 1, 8192 + s % 2)
}

fn tree_sort(a: &[usize], s: usize) -> usize {
    let mut left = vec![0usize; 2049];
    let mut right = vec![0usize; 2049];
    let mut keys = vec![0usize; 2049];
    keys[1] = a[s];
    for i in 2..2049 {
        let key = a[s + i];
        keys[i] = key;
        let mut j = 1usize;
        while j != 0 {
            if key < keys[j] {
                if left[j] == 0 {
                    left[j] = i;
                    break;
                }
                j = left[j];
            } else {
                if right[j] == 0 {
                    right[j] = i;
                    break;
                }
                j = right[j];
            }
        }
    }
    visit_order(&keys, &left, &right, 1, 0)
}

fn quick_sort(a: &[usize], s: usize) -> usize {
    let mut x = vec![0usize; 2048];
    for i in 0..2048 {
        x[i] = a[s + i];
    }
    partitions(&mut x, 0, 2048);
    fold(&x)
}

fn bitonic_sort(a: &[usize], s: usize) -> usize {
    let mut x = vec![0usize; 1024];
    for i in 0..1024 {
        x[i] = a[s + i];
    }
    bitonic(&mut x, 0, 1024, true);
    fold(&x)
}

fn gravity_walk(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..128 {
        let v = a[s + i];
        h = mix(
            h,
            bits(weigh(
                a,
                0,
                5461,
                real(v & 255),
                real((v >> 8) & 255),
                256.0,
            )),
        );
    }
    h
}

fn path_match(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for node in 0..1024 {
        h = mix(h, label_path(a, node, a[s + node], 9));
    }
    h
}

fn ackermann(_a: &[usize], s: usize) -> usize {
    ack(3, 5 + s % 2)
}

fn fibonacci(_a: &[usize], s: usize) -> usize {
    fib(21 + s % 3)
}

fn takeuchi(_a: &[usize], s: usize) -> usize {
    tak(18 + s % 3, 12, 6)
}

fn prefix_flips(_a: &[usize], s: usize) -> usize {
    let mut p = vec![0usize; 7];
    let mut tmp = vec![0usize; 7];
    for i in 0..7 {
        p[i] = (i + s) % 7;
    }
    permutations(&mut p, &mut tmp, 7)
}

fn tilings(_a: &[usize], s: usize) -> usize {
    pack(shl(3, 6 * (s % 5)), 14)
}

fn expressions(a: &[usize], s: usize) -> usize {
    let mut x = vec![0usize; 5];
    for j in 0..5 {
        x[j] = 1 + a[s + j] % 9;
    }
    expression(&mut x, 5, 30 + s % 20)
}

fn heap_sort(a: &[usize], s: usize) -> usize {
    let mut x = vec![0usize; 4096];
    for i in 0..4096 {
        x[i] = a[s + i];
    }
    for i in 0..2048 {
        sift(&mut x, 2047 - i, 4096);
    }
    for i in 1..4096 {
        x.swap(0, 4096 - i);
        sift(&mut x, 0, 4096 - i);
    }
    fold(&x)
}

fn bubble_sort(a: &[usize], s: usize) -> usize {
    let mut x = vec![0usize; 384];
    for i in 0..384 {
        x[i] = a[s + i];
    }
    for i in 1..384 {
        for j in 0..384 - i {
            if x[j] > x[j + 1] {
                x.swap(j, j + 1);
            }
        }
    }
    fold(&x)
}

fn connect_four(_a: &[usize], s: usize) -> usize {
    connect(shl(1, 7 * (s % 7)), shl(1, 7 * ((s + 1) % 7)), 5)
}

fn domino_game(_a: &[usize], s: usize) -> usize {
    domino(33554431 ^ shl(1, s % 25), true, 5)
}

fn move_search(a: &[usize], s: usize) -> usize {
    rule_search(a[s], 3, 11, a)
}

fn anagram_count(a: &[usize], s: usize) -> usize {
    let mut words = vec![0usize; 80];
    for i in 0..80 {
        let v = a[s + i];
        words[i] = shl(1, v % 12) | shl(1, (v >> 9) % 12) | shl(1, (v >> 18) % 12);
    }
    anagrams(4095, &words, 0)
}

fn block_sort(a: &[usize], s: usize) -> usize {
    let mut order = vec![0usize; 512];
    for i in 0..512 {
        let mut j = i;
        while j > 0 && rotate_less(a, s, i, order[j - 1]) {
            order[j] = order[j - 1];
            j -= 1;
        }
        order[j] = i;
    }
    let mut h = 0usize;
    for i in 0..512 {
        h = mix(h, a[s + ((order[i] + 511) & 511)] & 15);
    }
    h
}

fn quad_edges(a: &[usize], s: usize) -> usize {
    perimeter_at(a, s, 1, 1, 64)
}

fn insertion_tour(a: &[usize], s: usize) -> usize {
    let mut links = vec![0usize; 192];
    for i in 1..192 {
        let mut j = 0usize;
        let mut best = 1.0e12f64;
        let mut pos = 0usize;
        for _ in 0..i {
            let k = links[j];
            let d = root(tour_cost(a, s, i, j)) + root(tour_cost(a, s, i, k))
                - root(tour_cost(a, s, j, k));
            if d < best {
                best = d;
                pos = j;
            }
            j = k;
        }
        links[i] = links[pos];
        links[pos] = i;
    }
    fold(&links)
}

fn spanning_tree(a: &[usize], s: usize) -> usize {
    let mut cost = vec![4294967296usize; 256];
    cost[0] = 0;
    let mut total = 0usize;
    for _ in 0..256 {
        let mut best = 4294967297usize;
        let mut at = 0usize;
        for j in 0..256 {
            if cost[j] < best {
                best = cost[j];
                at = j;
            }
        }
        total += best;
        cost[at] = 4294967297;
        for j in 0..256 {
            let w = a[s + ((at + 1) * (j + 1) % 8191)];
            if cost[j] != 4294967297 && w < cost[j] {
                cost[j] = w;
            }
        }
    }
    total
}

fn field_gather(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..2048 {
        let mut field = real(a[s + i]);
        for j in 0..8 {
            let edge = a[8 * i + j];
            field -= real(edge & 255) * real(a[s + ((edge >> 8) & 2047)]) / 2048.0;
        }
        h = mix(h, bits(field));
    }
    h
}

fn patient_queues(a: &[usize], s: usize) -> usize {
    let mut heads = vec![0usize; 64];
    let mut links = vec![0usize; 4097];
    let mut delay = vec![0usize; 4097];
    for i in 1..4097 {
        let j = a[s + i] & 63;
        links[i] = heads[j];
        heads[j] = i;
        delay[i] = 1 + (a[i] & 7);
    }
    for _ in 0..8 {
        for k in 0..64 {
            let mut j = heads[k];
            heads[k] = 0;
            while j != 0 {
                let after = links[j];
                delay[j] -= 1;
                let mut dest = k;
                if delay[j] == 0 {
                    dest = k / 2;
                    delay[j] = 4;
                }
                links[j] = heads[dest];
                heads[dest] = j;
                j = after;
            }
        }
    }
    mix(fold(&heads), mix(fold(&links), fold(&delay)))
}

fn epoch_stalls(a: &[usize], s: usize) -> usize {
    let mut end = vec![0usize; 4097];
    for i in 1..4097 {
        let mut start = end[i - 1] / 2;
        for k in 0..4 {
            let t = end[a[s + i * 4 + k] % i];
            if t > start {
                start = t;
            }
        }
        end[i] = start + (a[i] & 255);
    }
    fold(&end)
}

fn associative_recall(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..256 {
        let mut v = 0.0f64;
        for j in 0..96 {
            if a[s + j] & 1 != 0 {
                v += real(a[i * 96 + j] & 255) - 127.5;
            }
        }
        h = mix(h, if v > 0.0 { 1 } else { 0 });
    }
    h
}

fn trellis(a: &[usize], s: usize) -> usize {
    let mut metric = vec![0.0f64; 128];
    let mut prev = 0usize;
    for t in 0..512 {
        let next = 64 - prev;
        for state in 0..64 {
            let i = prev + state / 2;
            let d = real(a[s + 4 * t + (state & 3)] & 255);
            let l = metric[i] + d;
            let r = metric[i + 32] + 255.0 - d;
            metric[next + state] = if l < r { l } else { r };
        }
        prev = next;
    }
    fold_real(&metric)
}

fn pair_force(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..192 {
        let mut acc = 0.0f64;
        for j in 0..192 {
            let d = tour_cost(a, s, i, j) / 4096.0;
            if d > 0.01 && d < 16.0 {
                let inverse = 1.0 / d;
                let cube = inverse * inverse * inverse;
                acc += 24.0 * inverse * cube * (2.0 * cube - 1.0);
            }
        }
        h = mix(h, bits(acc));
    }
    h
}

fn pole_sum(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..1024 {
        let e = real(a[s + i] & 65535) / 65536.0;
        let base = (a[s + i] >> 16) & 4080;
        let mut total = 0.0f64;
        for j in base..base + 16 {
            let dx = e - real(a[j] & 65535) / 65536.0;
            let width = real(1 + (a[j] >> 16)) / 65536.0;
            total += width / (dx * dx + width * width);
        }
        h = mix(h, bits(total));
    }
    h
}

fn energy_grid(a: &[usize], s: usize) -> usize {
    let mut grid = vec![0usize; 4097];
    for i in 1..4097 {
        grid[i] = grid[i - 1] + 1 + (a[i] & 255);
    }
    let mut h = 0usize;
    for i in 0..2048 {
        let x = a[s + i] % grid[4096];
        let mut l = 0usize;
        let mut r = 4096usize;
        while r - l > 1 {
            let m = (l + r) / 2;
            if grid[m] > x {
                r = m;
            } else {
                l = m;
            }
        }
        let y =
            real(a[l]) + (real(a[r]) - real(a[l])) * real(x - grid[l]) / real(grid[r] - grid[l]);
        h = mix(h, bits(y));
    }
    h
}

fn sturm_roots(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for rank in 0..32 {
        let mut low = 0.0f64;
        let mut high = 5.0f64;
        for _ in 0..36 {
            let mid = (low + high) * 0.5;
            let mut v = 1.0f64;
            let mut below = 0usize;
            for j in 0..32 {
                v = 2.0 + real(a[s + j] & 255) / 256.0 - mid - 0.125 / v;
                if v < 0.0 {
                    below += 1;
                }
                if v == 0.0 {
                    v = 1.0e-24;
                }
            }
            if below > rank {
                high = mid;
            } else {
                low = mid;
            }
        }
        h = mix(h, bits(low));
    }
    h
}

fn polynomial_roots(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..256 {
        let mut x = 1.0f64;
        for _ in 0..10 {
            let mut y = 1.0f64;
            let mut derivative = 0.0f64;
            for j in 0..8 {
                derivative = derivative * x + y;
                y = y * x + real(a[s + 8 * i + 7 - j] & 15) / 64.0;
            }
            x -= (y - 1.0) / derivative;
        }
        h = mix(h, bits(x));
    }
    h
}

fn limb_fibonacci(_a: &[usize], s: usize) -> usize {
    let mut x = vec![0usize; 64];
    let mut y = vec![0usize; 64];
    y[0] = 1;
    for i in 0..1024 + s % 4 {
        let mut carry = 0usize;
        for j in 0..1 + i / 40 {
            let v = x[j] + y[j] + carry;
            carry = v / 1000000000;
            x[j] = y[j];
            y[j] = v % 1000000000;
        }
    }
    fold(&y)
}

fn list_reverse(a: &[usize], s: usize) -> usize {
    let mut prev = vec![0usize; 4097];
    let mut next = vec![0usize; 4097];
    for i in 1..4097 {
        prev[i] = i - 1;
        next[i - 1] = i;
    }
    let mut i = 1usize;
    while i != 0 {
        let j = next[i];
        next[i] = prev[i];
        prev[i] = j;
        i = j;
    }
    let mut h = 0usize;
    i = 4096;
    while i != 0 {
        h = mix(h, a[s + i]);
        i = next[i];
    }
    h
}

fn list_filter(a: &[usize], s: usize) -> usize {
    let mut next = vec![0usize; 4097];
    let mut head = 0usize;
    for i in 1..4097 {
        next[i] = head;
        head = i;
    }
    let mut kept = 0usize;
    while head != 0 {
        let j = next[head];
        if a[s + head] < 2147483648 {
            next[head] = kept;
            kept = head;
        }
        head = j;
    }
    let mut h = 0usize;
    while kept != 0 {
        h = mix(h, a[s + kept]);
        kept = next[kept];
    }
    h
}

fn hash_probe(a: &[usize], s: usize) -> usize {
    let mut keys = vec![0usize; 8192];
    for i in 0..4096 {
        let key = a[i] + 1;
        let j = slot(&keys, key);
        keys[j] = key;
    }
    let mut hits = 0usize;
    for i in 0..4096 {
        let k = a[s + i] + 1;
        if keys[slot(&keys, k)] == k {
            hits += 1;
        }
    }
    hits
}

fn hash_merge(a: &[usize], s: usize) -> usize {
    let mut keys = vec![0usize; 8192];
    let mut counts = vec![0usize; 8192];
    for i in 0..4096 {
        let key = (a[s + i] & 4095) + 1;
        let j = slot(&keys, key);
        keys[j] = key;
        counts[j] += a[i];
    }
    fold(&counts)
}

fn word_frequency(a: &[usize], s: usize) -> usize {
    let mut keys = vec![0usize; 8192];
    let mut counts = vec![0usize; 8192];
    let mut key = 1usize;
    for i in 0..16384 {
        let c = a[s + i] & 31;
        if c >= 26 || key >= 32768 {
            let j = slot(&keys, key);
            keys[j] = key;
            counts[j] += 1;
            key = 1;
        } else {
            key = key * 32 + c;
        }
    }
    fold(&counts)
}

fn toggle_calls(_a: &[usize], s: usize) -> usize {
    let limit = 2 + s % 5;
    let mut value = 0usize;
    let mut h = 0usize;
    for _ in 0..8192 {
        value = toggle(value, limit);
        h += value / limit;
    }
    h
}

fn toggle_alloc(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..1024 {
        let size = 1 + (a[s + i] & 7);
        let mut states = vec![0usize; size];
        for j in 0..states.len() {
            states[j] = toggle(a[j] % 6, 3);
        }
        h = mix(h, fold(&states));
    }
    h
}

fn congruential(_a: &[usize], s: usize) -> usize {
    let mut x = s;
    for _ in 0..8192 {
        x = (3877 * x + 29573) % 139968;
    }
    x
}

fn six_loops(_a: &[usize], s: usize) -> usize {
    let n = 6 + s % 3;
    let mut x = 0usize;
    for _ in 0..n {
        for _ in 0..n {
            for _ in 0..n {
                for _ in 0..n {
                    for _ in 0..n {
                        for _ in 0..n {
                            x += 1;
                        }
                    }
                }
            }
        }
    }
    x
}

fn reverse_copy(_a: &[usize], s: usize) -> usize {
    let mut x = vec![0usize; 8192];
    let mut y = vec![0usize; 8192];
    for i in 0..8192 {
        x[i] = s + i;
    }
    for i in 0..8192 {
        let j = 8191 - i;
        y[j] = x[j];
    }
    fold(&y)
}

fn reverse_accumulate(a: &[usize], s: usize) -> usize {
    let mut y = vec![0usize; 1024];
    for _ in 0..8 {
        for i in 0..1024 {
            let j = 1023 - i;
            y[j] += a[s + j];
        }
    }
    fold(&y)
}

fn concatenate(a: &[usize], s: usize) -> usize {
    let mut p = Vec::new();
    for i in 0..512 {
        for j in 0..8 {
            p.push(a[s + i + j] & 255);
        }
    }
    fold(&p)
}

fn reversed_lines(a: &[usize], s: usize) -> usize {
    let mut p = Vec::new();
    p.push(0usize);
    for i in 0..8192 {
        if a[s + i] & 31 == 0 {
            p.push(i + 1);
        }
    }
    p.push(8192);
    let mut h = 0usize;
    for i in 1..p.len() {
        let j = p.len() - i;
        for k in p[j - 1]..p[j] {
            h = mix(h, a[s + k] & 255);
        }
    }
    h
}

fn column_sum(a: &[usize], s: usize) -> usize {
    let mut sum = 0usize;
    for i in 0..4096 {
        let mut v = 0usize;
        for j in 0..6 {
            v = v * 10 + a[s + i * 6 + j] % 10;
        }
        sum += v;
    }
    sum
}

fn word_count(a: &[usize], s: usize) -> usize {
    let mut space = true;
    let mut words = 0usize;
    let mut lines = 0usize;
    for i in 0..16384 {
        let c = a[s + i] & 127;
        if c == 10 {
            lines += 1;
        }
        let blank = c == 32 || c == 9 || c == 10;
        if space && !blank {
            words += 1;
        }
        space = blank;
    }
    mix(lines, words)
}

fn dictionary(a: &[usize], s: usize) -> usize {
    let mut keys = vec![0usize; 8192];
    for i in 0..2048 {
        let k = (a[i] & 4095) + 1;
        let j = slot(&keys, k);
        keys[j] = k;
    }
    let mut h = 0usize;
    for i in 0..4096 {
        let k = (a[s + i] & 4095) + 1;
        if keys[slot(&keys, k)] == 0 {
            h = mix(h, k);
        }
    }
    h
}

fn moments(a: &[usize], s: usize) -> usize {
    let mut sum = 0.0f64;
    for i in 0..4096 {
        sum += real(a[s + i]);
    }
    let mean = sum / 4096.0;
    let mut m2 = 0.0f64;
    let mut m3 = 0.0f64;
    let mut m4 = 0.0f64;
    for i in 0..4096 {
        let d = real(a[s + i]) - mean;
        m2 += d * d;
        m3 += d * d * d;
        m4 += d * d * d * d;
    }
    mix(bits(mean), mix(bits(m2), mix(bits(m3), bits(m4))))
}

fn skip_search(a: &[usize], s: usize) -> usize {
    let mut shift = vec![8usize; 256];
    for i in 0..7 {
        shift[a[s + i] & 255] = 7 - i;
    }
    let mut p = 0usize;
    let mut hits = 0usize;
    while p <= 16376 {
        let mut j = 8usize;
        while j > 0 && a[p + j - 1] & 255 == a[s + j - 1] & 255 {
            j -= 1;
        }
        if j == 0 {
            hits += 1;
        }
        p += shift[a[p + 7] & 255];
    }
    hits
}

fn approx_match(a: &[usize], s: usize) -> usize {
    let mut mask = vec![0usize; 16];
    for i in 0..5 {
        let c = a[s + i] & 15;
        mask[c] = mask[c] | shl(1, i);
    }
    let mut exact = 0usize;
    let mut near = 0usize;
    let mut hits = 0usize;
    for i in 0..8192 {
        let m = mask[a[i] & 15];
        let step = shl(exact, 1) | 1;
        near = ((shl(near, 1) | 1) & m) | step;
        exact = step & m;
        hits += (near >> 4) & 1;
    }
    hits
}

fn lowercase(a: &[usize], s: usize) -> usize {
    let mut x = vec![0usize; 8192];
    for i in 0..8192 {
        x[i] = lower(a[s + i] & 127);
    }
    fold(&x)
}

fn duplicate_xor(_a: &[usize], s: usize) -> usize {
    let mut v = s;
    for i in 0..8192 {
        v = v ^ i ^ ((i * 73 + s) & 8191);
    }
    v
}

fn count_bits(a: &[usize], s: usize) -> usize {
    let mut n = 0usize;
    for i in 0..4096 {
        let mut w = a[s + i];
        while w != 0 {
            w = w & (w - 1);
            n += 1;
        }
    }
    n
}

fn bit_reverse(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..8192 {
        let x = a[s + i];
        let b = ((x & 1431655765) << 1) | ((x >> 1) & 1431655765);
        let c = ((b & 858993459) << 2) | ((b >> 2) & 858993459);
        let d = ((c & 252645135) << 4) | ((c >> 4) & 252645135);
        let e = ((d & 16711935) << 8) | ((d >> 8) & 16711935);
        h = mix(h, ((e & 65535) << 16) | (e >> 16));
    }
    h
}

fn feedback_register(a: &[usize], s: usize) -> usize {
    let mut state = s;
    for i in 0..4096 {
        let feedback = (state >> 31) ^ (state >> 21) ^ (state >> 1) ^ state;
        state = ((state * 2) & 4294967295) ^ (feedback & 1) ^ a[i];
    }
    state
}

fn reflected_crc(a: &[usize], s: usize) -> usize {
    let mut table = vec![0usize; 256];
    for i in 0..256 {
        let mut x = i;
        for _ in 0..8 {
            x = (x >> 1) ^ if x & 1 != 0 { 3988292384 } else { 0 };
        }
        table[i] = x;
    }
    let mut crc = 4294967295usize;
    for i in 0..16384 {
        crc = (crc >> 8) ^ table[(crc ^ a[s + i]) & 255];
    }
    crc ^ 4294967295
}

fn pivot_lu(a: &[usize], s: usize) -> usize {
    let mut x = vec![0.0f32; 1024];
    for i in 0..1024 {
        x[i] = single(a[s + i] & 255);
        if (i / 32 + 1) % 32 == i % 32 {
            x[i] += 8192.0;
        }
    }
    for k in 0..32 {
        let mut p = k;
        for i in k + 1..32 {
            if absolute(widen(x[i * 32 + k])) > absolute(widen(x[p * 32 + k])) {
                p = i;
            }
        }
        for j in 0..32 {
            x.swap(k * 32 + j, p * 32 + j);
        }
        for i in k + 1..32 {
            let f = x[i * 32 + k] / x[k * 32 + k];
            x[i * 32 + k] = f;
            for j in k + 1..32 {
                let v = f * x[k * 32 + j];
                x[i * 32 + j] -= v;
            }
        }
    }
    let mut h = 0usize;
    for i in 0..1024 {
        h = mix(h, single_bits(x[i]));
    }
    h
}

fn stencil_product(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for z in 0..12 {
        for y in 0..12 {
            for x in 0..12 {
                let i = s + x + 14 * y + 196 * z;
                let mut v = 0.0f64;
                for dz in 0..3 {
                    for dy in 0..3 {
                        for dx in 0..3 {
                            v += real(a[i + dx + 14 * dy + 196 * dz])
                                * real(a[dx + 3 * dy + 9 * dz] & 255);
                        }
                    }
                }
                h = mix(h, bits(v));
            }
        }
    }
    h
}

fn neighbor_average(a: &[usize], s: usize) -> usize {
    let mut out = vec![0.0f64; 4096];
    for z in 1..17 {
        for y in 1..17 {
            for x in 1..17 {
                let i = s + x + 18 * y + 324 * z;
                out[x - 1 + 16 * (y - 1) + 256 * (z - 1)] = real(
                    a[i] + a[i - 1] + a[i + 1] + a[i - 18] + a[i + 18] + a[i - 324] + a[i + 324],
                ) / 7.0;
            }
        }
    }
    fold_real(&out)
}

fn red_black(a: &[usize], s: usize) -> usize {
    let mut x = vec![0.0f64; 5832];
    for i in 0..5832 {
        x[i] = real(a[s + i]);
    }
    for color in 0..2 {
        for z in 1..17 {
            for y in 1..17 {
                for k in 0..8 {
                    let i = 1 + 2 * k + ((color + z + y) & 1) + 18 * y + 324 * z;
                    x[i] = (x[i - 1] + x[i + 1] + x[i - 18] + x[i + 18] + x[i - 324] + x[i + 324]
                        - real(a[i]))
                        / 6.0;
                }
            }
        }
    }
    fold_real(&x)
}

fn pressure_step(a: &[usize], s: usize) -> usize {
    let mut error = 0.0f64;
    for z in 1..17 {
        for y in 1..17 {
            for x in 1..17 {
                let i = s + x + 18 * y + 324 * z;
                let axial =
                    real(a[i - 1] + a[i + 1] + a[i - 18] + a[i + 18] + a[i - 324] + a[i + 324]);
                let cross = real(a[i + 19] + a[i - 19]) - real(a[i + 17] + a[i - 17]);
                let r = (axial + 0.125 * cross) / 6.0 - real(a[i]);
                error += r * r;
            }
        }
    }
    bits(error)
}

fn flux_sweep(a: &[usize], s: usize) -> usize {
    let mut flux = vec![0.0f32; 128];
    for i in 0..64 {
        for j in 0..128 {
            let k = s + 128 * i + j;
            let source =
                single(a[k] & 255) + 0.25 * (single(a[k + 2] & 255) - single(a[k + 1] & 255));
            let t = single(a[k] >> 24) / 256.0;
            flux[j] += (source - flux[j]) * t;
        }
    }
    let mut h = 0usize;
    for i in 0..128 {
        h = mix(h, single_bits(flux[i]));
    }
    h
}

fn homogeneous_points(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..2048 {
        for j in 0..4 {
            let mut v = real(a[4 * j + 3]);
            for k in 0..3 {
                v += real(a[4 * j + k]) * real(a[s + 3 * i + k]);
            }
            h = mix(h, bits(v));
        }
    }
    h
}

fn edge_gradient(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for y in 1..65 {
        for x in 1..65 {
            let i = s + y * 66 + x;
            let dx = real(a[i + 1]) - real(a[i - 1]);
            let dy = real(a[i + 66]) - real(a[i - 66]);
            h = mix(h, bits(root(dx * dx + dy * dy)));
        }
    }
    h
}

fn similar_area(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for y in 3usize..67 {
        for x in 3usize..67 {
            let i = s + 70 * y + x;
            let mut count = 0usize;
            for r in 0..7 {
                for c in 0..7 {
                    if r * r + c * c + 18 <= 10 + 6 * (r + c) {
                        let v = a[i + 70 * r + c - 213] & 255;
                        let center = a[i] & 255;
                        if v + 20 > center && center + 20 > v {
                            count += 1;
                        }
                    }
                }
            }
            h = mix(h, count);
        }
    }
    h
}

fn integer_root(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..4096 {
        let mut v = a[s + i];
        let mut r = 0usize;
        let mut b = 1073741824usize;
        while b > 0 {
            let trial = r + b;
            r /= 2;
            if v >= trial {
                v -= trial;
                r += b;
            }
            b /= 4;
        }
        h = mix(h, r);
    }
    h
}

fn sphere_hits(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..1024 {
        let mut nearest = 2048.0f64;
        let x = real(a[s + i] & 255);
        let y = real((a[s + i] >> 8) & 255);
        for j in 0..32 {
            let dx = x - real(a[j] & 255);
            let dy = y - real(a[j + 32] & 255);
            let d = 1024.0 - dx * dx - dy * dy;
            if d > 0.0 {
                let t = 64.0 + real(a[64 + j] & 255) - root(d);
                if t < nearest {
                    nearest = t;
                }
            }
        }
        h = mix(h, bits(nearest));
    }
    h
}

fn circumcenter(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..4096 {
        let j = a[s + i] & 4095;
        let x = real(a[j] & 255);
        let y = real(a[j + 1] & 255);
        let u = real(a[j + 2] & 255);
        let v = real(a[j + 3] & 255);
        let det = 2.0 * (x * v - y * u);
        if absolute(det) > 0.0 {
            let l = x * x + y * y;
            let r = u * u + v * v;
            h = mix(h, bits((v * l - y * r) / det));
            h = mix(h, bits((x * r - u * l) / det));
        }
    }
    h
}

fn constrained_load(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..1024 {
        let price = real(a[s + i] & 255) / 256.0;
        let mut p = 0.5f64;
        let mut q = 0.25f64;
        for _ in 0..12 {
            p += 0.1 * (1.0 / (1.0 + p) - price);
            q += 0.1 * (1.0 / (1.0 + q) - 0.75 * price);
            let scale = root(p * p + q * q);
            if scale > 1.0 {
                p /= scale;
                q /= scale;
            }
        }
        h = mix(h, mix(bits(p), bits(q)));
    }
    h
}

fn blocked_product(a: &[usize], s: usize) -> usize {
    let mut x = vec![0.0f32; 1024];
    for bi in 0..4 {
        for bj in 0..4 {
            for bk in 0..4 {
                for ii in 0..8 {
                    let i = bi * 8 + ii;
                    for jj in 0..8 {
                        let j = bj * 8 + jj;
                        let mut t = 0.0f32;
                        for kk in 0..8 {
                            let k = bk * 8 + kk;
                            t += single(a[s + 32 * i + k]) * single(a[32 * k + j]);
                        }
                        x[32 * i + j] += t;
                    }
                }
            }
        }
    }
    let mut h = 0usize;
    for i in 0..1024 {
        h = mix(h, single_bits(x[i]));
    }
    h
}

fn integer_product(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..32 {
        for j in 0..32 {
            let mut v = 0usize;
            for k in 0..32 {
                v += (a[s + 32 * i + k] & 255) * (a[32 * k + j] & 255);
            }
            h = mix(h, v);
        }
    }
    h
}

fn single_product(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..32 {
        for j in 0..32 {
            let mut v = 0.0f32;
            for k in 0..32 {
                v += single(a[s + 32 * i + k]) * single(a[32 * k + j]);
            }
            h = mix(h, single_bits(v));
        }
    }
    h
}

fn matrix_four(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for t in 0..256 {
        for i in 0..4 {
            for j in 0..4 {
                let mut v = 0.0f64;
                for k in 0..4 {
                    v += real(a[s + t * 16 + 4 * i + k]) * real(a[t * 16 + 4 * k + j]);
                }
                h = mix(h, bits(v));
            }
        }
    }
    h
}

fn spectral_power(a: &[usize], s: usize) -> usize {
    let mut x = vec![0.0f64; 96];
    let mut y = vec![0.0f64; 96];
    for i in 0..96 {
        x[i] = real(a[s + i]);
    }
    for _ in 0..3 {
        for i in 0..96 {
            let mut sum = 0.0f64;
            for j in 0..96 {
                sum += spectral_entry(i, j) * x[j];
            }
            y[i] = sum;
        }
        for i in 0..96 {
            let mut sum = 0.0f64;
            for j in 0..96 {
                sum += spectral_entry(j, i) * y[j];
            }
            x[i] = sum;
        }
    }
    fold_real(&x)
}

fn repeated_divide(a: &[usize], s: usize) -> usize {
    let mut x = vec![0.0f64; 2048];
    let mut y = vec![0.0f64; 2048];
    for i in 0..2048 {
        x[i] = real(a[s + i]);
        y[i] = 1.0 + real(a[i] & 255) / 4096.0;
    }
    for _ in 0..16 {
        for i in 0..2048 {
            x[i] /= y[i];
        }
    }
    fold_real(&x)
}

fn widened_dot(a: &[usize], s: usize) -> usize {
    let mut total = 0.0f64;
    for i in 0..4096 {
        total += widen(single(a[s + i])) * widen(single(a[i]));
    }
    bits(total)
}

fn gradient_noise(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..4096 {
        let p = a[s + i];
        let x = real(p & 255) / 256.0;
        let y = real((p >> 8) & 255) / 256.0;
        let j = (p >> 16) & 4095;
        let u = smooth(x);
        let lo = lerp(gradient(a[j], x, y), gradient(a[j + 1], x - 1.0, y), u);
        let hi = lerp(
            gradient(a[j + 64], x, y - 1.0),
            gradient(a[j + 65], x - 1.0, y - 1.0),
            u,
        );
        h = mix(h, bits(lerp(lo, hi, smooth(y))));
    }
    h
}

fn circle_fraction(a: &[usize], s: usize) -> usize {
    let mut hits = 0usize;
    for i in 0..8192 {
        let x = single(a[s + i] & 65535) / 65536.0;
        let y = single(a[s + i] >> 16) / 65536.0;
        if x * x + y * y <= 1.0 {
            hits += 1;
        }
    }
    hits
}

fn partial_series(_a: &[usize], s: usize) -> usize {
    let mut h = 0.0f64;
    let mut sq = 0.0f64;
    let mut alt = 0.0f64;
    let mut inv = 0.0f64;
    let mut sign = 1.0f64;
    for i in 1..8193 {
        let x = real(s + i);
        h += 1.0 / x;
        sq += 1.0 / (x * x);
        alt += sign / x;
        sign = -sign;
        inv += 1.0 / root(x);
    }
    mix(mix(bits(h), bits(sq)), mix(bits(alt), bits(inv)))
}

fn orbit_anomaly(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..1024 {
        let mean = real(a[s + i] & 255) / 256.0;
        let e = real(a[i] & 255) / 1024.0;
        let mut v = mean;
        for _ in 0..5 {
            v -= (v - e * sine_poly(v) - mean) / (1.0 - e * cosine_poly(v));
        }
        h = mix(h, bits(v));
    }
    h
}

fn lens_trace(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..1024 {
        let mut y = real(a[s + i] & 255) / 256.0;
        let mut slope = 0.0f64;
        let mut index = 1.0f64;
        for j in 0..12 {
            let next = 1.0 + real(a[j] & 255) / 512.0;
            let radius = 10.0 + real(a[j + 12] & 255);
            slope = (index * slope - y * (next - index) / radius) / next;
            y += slope * 0.25;
            index = next;
        }
        h = mix(h, bits(y));
    }
    h
}

fn rational_integral(_a: &[usize], s: usize) -> usize {
    let mut sum = 0.0f64;
    for i in 0..4096 {
        let x = real(s + i) / 8192.0;
        sum += (1.0 + x * (2.0 + 3.0 * x)) / (1.0 + x * (1.0 + x * (2.0 + x)));
    }
    bits(sum)
}

fn alternating_integral(_a: &[usize], s: usize) -> usize {
    let mut sum = 0.0f64;
    for i in 0..4096 {
        sum += (if i & 1 == 0 { 1.0 } else { -1.0 }) / (2.0 * real(i) + 1.0 + real(s));
    }
    bits(sum)
}

fn sine_integral(_a: &[usize], s: usize) -> usize {
    let mut sum = 0.0f64;
    for i in 0..4096 {
        let x = real(s + i) / 8192.0;
        sum += sine_poly(x);
    }
    bits(sum)
}

fn cosine_integral(_a: &[usize], s: usize) -> usize {
    let mut sum = 0.0f64;
    for i in 0..4096 {
        let x = real(s + i) / 8192.0;
        sum += cosine_poly(x);
    }
    bits(sum)
}

fn tangent_integral(_a: &[usize], s: usize) -> usize {
    let mut sum = 0.0f64;
    for i in 0..4096 {
        let x = real(s + i) / 8192.0;
        sum += sine_poly(x) / cosine_poly(x);
    }
    bits(sum)
}

fn sine_cosine(_a: &[usize], s: usize) -> usize {
    let mut sum = 0.0f64;
    for i in 0..4096 {
        let x = real(s + i) / 8192.0;
        sum += sine_poly(x) * cosine_poly(x);
    }
    bits(sum)
}

fn reciprocal_integral(_a: &[usize], s: usize) -> usize {
    let mut sum = 0.0f64;
    for i in 0..4096 {
        let x = real(s + i) / 8192.0;
        sum += 1.0 / (x + 1.0) + x / (x * x + 1.0) + x * x / (x * x * x + 1.0);
    }
    bits(sum)
}

fn weighted_sine(_a: &[usize], s: usize) -> usize {
    let mut sum = 0.0f64;
    for i in 0..4096 {
        let x = real(s + i) / 8192.0;
        sum += cosine_poly(x) * cosine_poly(x) * sine_poly(x);
    }
    bits(sum)
}

fn instruction_search(a: &[usize], s: usize) -> usize {
    let mut accepted = 0usize;
    for code in 0..4096 {
        let mut valid = true;
        for j in 0..16 {
            let x = a[s + j] & 255;
            let mut v = x;
            for p in 0..4 {
                let op = shr(code, 3 * p) & 7;
                v = if op == 0 {
                    v >> 1
                } else if op == 1 {
                    (v * 2) & 255
                } else if op == 2 {
                    v ^ x
                } else if op == 3 {
                    v & 3
                } else if op == 4 {
                    v | x
                } else if op == 5 {
                    v & 252
                } else if op == 6 {
                    v ^ 1
                } else {
                    v
                };
            }
            if v != ((x & 3) ^ 1) {
                valid = false;
                break;
            }
        }
        if valid {
            accepted += 1;
        }
    }
    accepted
}

fn jump_moves(a: &[usize], s: usize) -> usize {
    let mut score = 0usize;
    let mut cells = vec![0usize; 169];
    for b in 0..64 {
        for y in 2usize..11 {
            for x in 2usize..11 {
                if x + y >= 8 && x + y <= 16 {
                    cells[y * 13 + x] = 1 + a[s + 169 * b + y * 13 + x] % 3;
                }
            }
        }
        for y in 2usize..11 {
            for x in 2usize..11 {
                let i = y * 13 + x;
                if cells[i] != 2 {
                    continue;
                }
                for dy in 0..5 {
                    for dx in 0..5 {
                        if dx + dy < 2 || dx + dy > 6 {
                            continue;
                        }
                        let j = i + 13 * dy + dx - 28;
                        if cells[j] != 1 {
                            continue;
                        }
                        if dx >= 1 && dx <= 3 && dy >= 1 && dy <= 3 && dx + dy >= 3 && dx + dy <= 5
                        {
                            score += 1;
                        }
                        for d in 0..6 {
                            let step = if d == 0 {
                                0usize
                            } else if d == 1 {
                                1usize
                            } else if d == 2 {
                                12usize
                            } else if d == 3 {
                                14usize
                            } else if d == 4 {
                                25usize
                            } else {
                                26usize
                            };
                            if cells[j + step - 13] == 3 {
                                score += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    score
}

fn stream_stats(a: &[usize], s: usize) -> usize {
    let mut low = 255usize;
    let mut high = 0usize;
    let mut sum = 0usize;
    let mut product = 1usize;
    for i in 0..16384 {
        let v = a[(i + s) & 16383] & 255;
        if v < low {
            low = v;
        }
        if v > high {
            high = v;
        }
        sum += v;
        product = product * (v + 1) % 65521;
    }
    mix(mix(low, high), mix(sum, product))
}

fn placement_cost(a: &[usize], s: usize) -> usize {
    let mut total = 0usize;
    for i in 0..4096 {
        for axis in 0..2 {
            let mut lo = 65535usize;
            let mut hi = 0usize;
            for j in 0..6 {
                let pin = a[s + 6 * i + j] & 4095;
                let v = a[2 * pin + axis] & 65535;
                if v < lo {
                    lo = v;
                }
                if v > hi {
                    hi = v;
                }
            }
            total += hi - lo;
        }
    }
    total
}

fn symbol_addresses(a: &[usize], s: usize) -> usize {
    let mut keys = vec![0usize; 8192];
    let mut address = vec![0usize; 8192];
    let mut pc = 0usize;
    for i in 0..4096 {
        let k = a[s + i] + 1;
        let j = slot(&keys, k);
        keys[j] = k;
        address[j] = pc;
        pc += 1 + (k & 3);
    }
    let mut h = 0usize;
    for i in 0..4096 {
        let k = a[s + (a[i] & 4095)] + 1;
        h = mix(h, address[slot(&keys, k)]);
    }
    h
}

fn grammar_closure(a: &[usize], s: usize) -> usize {
    let mut reach = vec![0usize; 64];
    for i in 0..64 {
        reach[i] = shl(1, a[s + i] & 63) | shl(1, a[s + i + 64] & 63);
    }
    for k in 0..64 {
        let mask = shl(1, k);
        let more = reach[k];
        for i in 0..64 {
            if reach[i] & mask != 0 {
                reach[i] = reach[i] | more;
            }
        }
    }
    fold(&reach)
}

fn declarators(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..4096 {
        h = mix(h, parse_group(a, s + i, 16));
    }
    h
}

fn lexical_tokens(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    let mut i = 0usize;
    while i < 16384 {
        let c = a[s + i] & 63;
        i += 1;
        let mut value = c;
        while i < 16384 && c < 36 {
            let t = a[s + i] & 63;
            if t >= 36 || (c < 10 && t >= 10) {
                break;
            }
            value = (value * 37 + t) & 4294967295;
            i += 1;
        }
        h = mix(h, value);
    }
    h
}

fn token_classes(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..8192 {
        let v = a[s + i];
        let kind = v & 7;
        let op = (v >> 3) & 7;
        let t = if kind == 0 {
            43 + op % 3
        } else if kind == 1 {
            42 + op % 5
        } else if kind == 2 {
            60 + op % 6
        } else {
            v >> 8
        };
        h = mix(h, t);
    }
    h
}

fn common_opponents(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..32 {
        for j in 0..32 {
            let mask = a[s + i] & a[s + j];
            let mut score = 0usize;
            for team in 0..32 {
                if shr(mask, team) & 1 != 0 {
                    score += a[32 * i + team] & 63;
                }
            }
            h = mix(h, score);
        }
    }
    h
}

fn group_liberties(a: &[usize], s: usize) -> usize {
    let mut mark = vec![0usize; 441];
    let mut stack = vec![0usize; 441];
    let mut h = 0usize;
    for row in 1..20 {
        for col in 1..20 {
            let start = row * 21 + col;
            let stone = a[s + start] % 3;
            if stone == 0 {
                continue;
            }
            let mut count = 0usize;
            let mut n = 1usize;
            stack[0] = start;
            mark[start] = start;
            while n > 0 {
                n -= 1;
                let i = stack[n];
                for k in 0..4 {
                    let j = if k == 0 {
                        i - 1
                    } else if k == 1 {
                        i + 1
                    } else if k == 2 {
                        i - 21
                    } else {
                        i + 21
                    };
                    if j < 21 || j >= 420 || j % 21 == 0 || j % 21 == 20 || mark[j] == start {
                        continue;
                    }
                    mark[j] = start;
                    let c = a[s + j] % 3;
                    if c == 0 {
                        count += 1;
                    } else if c == stone {
                        stack[n] = j;
                        n += 1;
                    }
                }
            }
            h = mix(h, count);
        }
    }
    h
}

fn relocations(a: &[usize], s: usize) -> usize {
    let mut data = vec![0usize; 4096];
    for i in 0..4096 {
        let j = a[s + i] & 4095;
        let addr = a[a[i] & 255] & 16777215;
        data[j] = (data[j] + addr) & 16777215;
    }
    fold(&data)
}

fn plot_transform(a: &[usize], s: usize) -> usize {
    let mut last = 0usize;
    let mut h = 0usize;
    for i in 0..4096 {
        let x = (a[s + i] & 65535) * 1200 / 65536;
        let y = 1200 - (a[s + i] >> 16) * 1200 / 65536;
        let p = x * 1201 + y;
        if p != last {
            h = mix(h, p);
            last = p;
        }
    }
    h
}

fn register_machine(a: &[usize], s: usize) -> usize {
    let mut regs = vec![0usize; 16];
    let mut mem = vec![0usize; 1024];
    for i in 0..8192 {
        let inst = a[s + i];
        let r = inst & 15;
        let v = regs[(inst >> 4) & 15];
        let op = (inst >> 8) & 3;
        let addr = (inst >> 10) & 1023;
        if op == 0 {
            regs[r] = (regs[r] + v) & 16777215;
        } else if op == 1 {
            regs[r] = v ^ addr;
        } else if op == 2 {
            regs[r] = mem[addr];
        } else {
            mem[addr] = v;
        }
    }
    mix(fold(&regs), fold(&mem))
}

fn alias_expand(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..4096 {
        let mut j = i;
        for _ in 0..16 {
            let v = a[s + j];
            if v & 7 == 0 {
                break;
            }
            j = v & 4095;
        }
        h = mix(h, j);
    }
    h
}

fn column_widths(a: &[usize], s: usize) -> usize {
    let mut widths = vec![0usize; 32];
    for i in 0..256 {
        for j in 0..32 {
            let width = a[s + 32 * i + j] & 255;
            if width > widths[j] {
                widths[j] = width;
            }
        }
    }
    fold(&widths)
}

fn decimal_multiply(a: &[usize], s: usize) -> usize {
    let mut digits = vec![0usize; 256];
    for i in 0..128 {
        let mut carry = 0usize;
        for j in 0..128 {
            let value = digits[i + j] + a[s + i] % 10 * (a[j] % 10) + carry;
            digits[i + j] = value % 10;
            carry = value / 10;
        }
        digits[i + 128] = carry;
    }
    fold(&digits)
}

fn sparse_prim(a: &[usize], s: usize) -> usize {
    let mut best = vec![65536usize; 512];
    best[0] = 0;
    let mut h = 0usize;
    for _ in 0..512 {
        let mut cost = 65537usize;
        let mut v = 0usize;
        for i in 0..512 {
            if best[i] < cost {
                cost = best[i];
                v = i;
            }
        }
        best[v] = 65537;
        h += cost;
        for j in 0..8 {
            let edge = a[s + 8 * v + j];
            let w = if j == 0 { (v + 1) & 511 } else { edge & 511 };
            let c = edge >> 16;
            if best[w] != 65537 && c < best[w] {
                best[w] = c;
            }
        }
    }
    h
}

fn partition_gains(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..4096 {
        let mut outside = 0usize;
        for j in 0..6 {
            let dst = a[s + i * 6 + j] & 4095;
            if (a[i] ^ a[dst]) & 1 != 0 {
                outside += 1;
            }
        }
        h = mix(h, 2 * outside);
    }
    h
}

fn maze_wave(a: &[usize], s: usize) -> usize {
    let mut q = vec![0usize; 4096];
    let mut dist = vec![0usize; 4096];
    dist[0] = 1;
    let mut read = 0usize;
    let mut end = 1usize;
    while read < end {
        let v = q[read];
        read += 1;
        for k in 0..4 {
            if (k == 0 && v % 64 == 63)
                || (k == 1 && v % 64 == 0)
                || (k == 2 && v >= 4032)
                || (k == 3 && v < 64)
            {
                continue;
            }
            let j = if k == 0 {
                v + 1
            } else if k == 1 {
                v - 1
            } else if k == 2 {
                v + 64
            } else {
                v - 64
            };
            if dist[j] == 0 && a[s + j] & 7 != 0 {
                dist[j] = dist[v] + 1;
                q[end] = j;
                end += 1;
            }
        }
    }
    fold(&dist)
}

fn float_sort(a: &[usize], s: usize) -> usize {
    let mut x = vec![0.0f64; 2048];
    for i in 0..2048 {
        x[i] = real(a[s + i]);
    }
    key_order(&mut x, 0, 2048);
    fold_real(&x)
}

fn unrolled_hash(a: &[usize], s: usize) -> usize {
    let mut total = 0usize;
    for i in 0..8192 {
        total += round_word(round_word(round_word(a[s + i])));
    }
    total
}

fn constant_sum(a: &[usize], s: usize) -> usize {
    let mut total = 0usize;
    for i in 0..8192 {
        total += a[s + i] * (9 + 5 * 3 - 7);
    }
    total
}

fn invariant_sum(a: &[usize], s: usize) -> usize {
    let mut total = 0usize;
    for i in 0..8192 {
        total += a[i] * (3 + s * 5);
    }
    total
}

fn float_sum(a: &[usize], s: usize) -> usize {
    let mut total = 0.0f64;
    for i in 0..8192 {
        total += real(a[s + i]);
    }
    bits(total)
}

fn weighted_bases(a: &[usize], s: usize) -> usize {
    let mut x = s;
    let mut h = 0usize;
    for _ in 0..8192 {
        x = (x * 3877 + 29573) % 139968;
        let mut k = 0usize;
        let mut p = 0usize;
        while k < 3 {
            p += 25000 + a[k] % 20000;
            if x < p {
                break;
            }
            k += 1;
        }
        h = mix(h, k);
    }
    h
}

fn prefix_code(a: &[usize], s: usize) -> usize {
    let mut count = vec![0usize; 511];
    let mut parent = vec![0usize; 511];
    for i in 0..8192 {
        let j = a[s + i] & 255;
        count[j] += 1;
    }
    for node in 256usize..511 {
        for _ in 0..2 {
            let mut best = 8193usize;
            let mut pos = 0usize;
            for j in 0..node {
                if parent[j] == 0 && count[j] < best {
                    best = count[j];
                    pos = j;
                }
            }
            parent[pos] = node;
            count[node] += best;
        }
    }
    fold(&parent)
}

fn record_update(a: &[usize], s: usize) -> usize {
    let mut fields = vec![0usize; 256];
    let mut p = s & 255;
    for i in 0..8192 {
        let q = a[i] & 255;
        fields[q] = fields[p] + 1;
        if q & 3 == 0 {
            fields[q] = a[s + i] & 31;
        } else {
            fields[q] += 5;
        }
        p = q;
    }
    fold(&fields)
}

fn floating_records(a: &[usize], s: usize) -> usize {
    let mut fields = vec![0.0f64; 256];
    let mut p = s & 255;
    for i in 0..8192 {
        let q = a[i] & 255;
        fields[q] = fields[p] + 1.0;
        if q & 3 == 0 {
            fields[q] = real(a[s + i] & 31);
        } else {
            fields[q] = fields[q] * 0.75 + 5.0;
        }
        p = q;
    }
    fold_real(&fields)
}

fn poisoned_board(_a: &[usize], s: usize) -> usize {
    let mut win = vec![0usize; 4096];
    let n = 13 + s % 4;
    for x in 1..n {
        for y in 0..x + 1 {
            for z in 0..y + 1 {
                let i = x * 256 + y * 16 + z;
                for k in 0..x {
                    let b = if k < y { k } else { y };
                    let c = if k < z { k } else { z };
                    if (k > 0 && win[k * 256 + b * 16 + c] == 0)
                        || (k < y && win[x * 256 + k * 16 + c] == 0)
                        || (k < z && win[x * 256 + y * 16 + k] == 0)
                    {
                        win[i] = 1;
                        break;
                    }
                }
            }
        }
    }
    fold(&win)
}

fn maximum(a: &[usize], s: usize) -> usize {
    let mut m = 0.0f64;
    for i in 0..8192 {
        let v = real(a[s + i]);
        if v > m {
            m = v;
        }
    }
    bits(m)
}

fn stable_record_sort(a: &[usize], s: usize) -> usize {
    let mut rows: Vec<_> = (0..32768)
        .map(|i| ((a[(i + s) & 32767] >> 20) as u32, i as u32))
        .collect();
    rows.sort_by_key(|row| row.0);
    rows.iter().fold(0, |h, &(key, ordinal)| {
        mix(h, ((key as usize) << 32) | ordinal as usize)
    })
}

fn sort_unique(a: &[usize], s: usize) -> usize {
    let mut x = vec![0usize; 2048];
    for i in 0..2048 {
        x[i] = a[s + i] & 1023;
    }
    partitions(&mut x, 0, 2048);
    let mut h = 0usize;
    for i in 0..2048 {
        if i == 0 || x[i] != x[i - 1] {
            h = mix(h, x[i]);
        }
    }
    h
}

fn opcode_dispatch(a: &[usize], s: usize) -> usize {
    let mut sum = 0usize;
    for i in 0..16384 {
        let op = a[s + i] & 7;
        sum += match op {
            0 => 3,
            1 => 7,
            2 => 2,
            3 => 6,
            4 => 1,
            5 => 5,
            6 => 4,
            _ => 0,
        };
    }
    sum
}

fn parameter_update(a: &[usize], s: usize) -> usize {
    let mut x = real(a[s]);
    let mut y = real(a[s + 1]);
    let mut z = real(a[s + 2]);
    let mut t = real(a[s + 3]);
    for _ in 0..8192 {
        x = (x + y + z - t) * 0.5;
        y = (x + y - z + t) * 0.5;
        z = (x - y + z + t) * 0.5;
        t = (-x + y + z + t) * 0.5;
    }
    mix(mix(bits(x), bits(y)), mix(bits(z), bits(t)))
}

fn audio_transform(a: &[usize], s: usize) -> usize {
    let mut weights = vec![0.0f64; 648];
    for k in 0..18 {
        for j in 0..36 {
            weights[36 * k + j] = signed_cosine((2 * j + 19) * (2 * k + 1));
        }
    }
    let mut h = 0usize;
    for frame in 0..128 {
        for k in 0..18 {
            let mut sum = 0.0f64;
            for j in 0..36 {
                sum += weights[36 * k + j] * real(a[s + 18 * frame + j]);
            }
            h = mix(h, bits(sum));
        }
    }
    h
}

fn line_breaks(a: &[usize], s: usize) -> usize {
    let mut cost = vec![0usize; 2049];
    for i in 1..2049 {
        let mut width = 0usize;
        let mut best = 999999999usize;
        let mut j = i;
        while j > 0 {
            j -= 1;
            width += 1 + (a[s + j] & 15);
            if width > 80 {
                break;
            }
            let penalty = cost[j] + (80 - width) * (80 - width);
            if penalty < best {
                best = penalty;
            }
        }
        cost[i] = best;
    }
    cost[2048]
}

fn complex_fft(a: &[usize], s: usize) -> usize {
    let mut x = vec![0.0f32; 1024];
    let mut y = vec![0.0f32; 1024];
    for i in 0..1024 {
        x[i] = single(a[s + i]);
        y[i] = single(a[i]);
    }
    let mut twiddle_re = vec![0.0f32; 512];
    let mut twiddle_im = vec![0.0f32; 512];
    for i in 0..512 {
        let angle = real(i) * 3.141592653589793 / 512.0;
        twiddle_re[i] = narrow(cosine_poly(angle));
        twiddle_im[i] = narrow(sine_poly(angle));
    }
    let mut width = 1usize;
    while width < 1024 {
        let mut base = 0usize;
        while base < 1024 {
            for j in 0..width {
                let twiddle = j * 512 / width;
                let c = twiddle_re[twiddle];
                let d = twiddle_im[twiddle];
                let i = base + j;
                let k = i + width;
                let u = x[k] * c + y[k] * d;
                let v = y[k] * c - x[k] * d;
                x[k] = x[i] - u;
                y[k] = y[i] - v;
                x[i] += u;
                y[i] += v;
            }
            base += 2 * width;
        }
        width *= 2;
    }
    let mut h = 0usize;
    for i in 0..1024 {
        h = mix(h, mix(single_bits(x[i]), single_bits(y[i])));
    }
    h
}

fn adaptive_decode(a: &[usize], s: usize) -> usize {
    let mut x = 32768usize;
    let mut step = 7usize;
    let mut h = 0usize;
    for i in 0..8192 {
        let code = a[s + i] & 15;
        x = predict(x, step, code);
        step = adjust_step(step, code & 7);
        h = mix(h, x);
    }
    h
}

fn adaptive_encode(a: &[usize], s: usize) -> usize {
    let mut x = 32768usize;
    let mut step = 7usize;
    let mut h = 0usize;
    for i in 0..8192 {
        let sample = a[s + i] & 65535;
        let delta = if sample >= x { sample - x } else { x - sample };
        let ratio = delta * 4 / step;
        let level = if ratio > 7 { 7usize } else { ratio };
        let code = if x > sample { level + 8 } else { level };
        x = predict(x, step, code);
        step = adjust_step(step, level);
        h = mix(h, code);
    }
    h
}

fn predictor_taps(a: &[usize], s: usize) -> usize {
    let mut weights = vec![32768usize; 6];
    let mut h = 0usize;
    for i in 6usize..8198 {
        let mut value = 0usize;
        for j in 0..6 {
            let v = a[s + i - j - 1] & 65535;
            value += v * weights[j];
            let agreement = if (a[s + i] ^ v) & 32768 == 0 {
                256usize
            } else {
                0usize
            };
            weights[j] = clamp_sample(weights[j] * 255 / 256 + agreement);
        }
        h = mix(h, value);
    }
    h
}

fn pitch_lag(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for frame in 0..64 {
        let start = s + 120 + 40 * frame;
        let mut best = 0usize;
        let mut pick = 0usize;
        for lag in 40..121 {
            let mut dot = 0usize;
            for i in 0..40 {
                dot += (a[start + i] & 32767) * (a[start + i - lag] & 32767);
            }
            if dot > best {
                best = dot;
                pick = lag;
            }
        }
        h = mix(h, pick);
    }
    h
}

fn beam_sum(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..1024 {
        let mut x = 0.0f32;
        let mut y = 0.0f32;
        for j in 0..12 {
            let k = s + 24 * i + 2 * j;
            let re = single(a[k]);
            let im = single(a[k + 1]);
            let w = single(a[j]);
            let v = single(a[j + 12]);
            x += re * w - im * v;
            y += re * v + im * w;
        }
        h = mix(h, mix(single_bits(x), single_bits(y)));
    }
    h
}

fn inverse_blocks(a: &[usize], s: usize) -> usize {
    let mut basis = vec![0.0f64; 64];
    for j in 0..8 {
        for k in 0..8 {
            let angle = ((2 * j + 1) * k) % 32;
            let t = if angle > 16 { 32 - angle } else { angle };
            basis[8 * j + k] = if k == 0 {
                0.3535533905932738
            } else {
                0.5 * cosine_poly(real(t) * 0.19634954084936207)
            };
        }
    }
    let mut h = 0usize;
    let mut tmp = vec![0.0f64; 64];
    for b in 0..64 {
        for i in 0..8 {
            for j in 0..8 {
                let mut v = 0.0f64;
                for k in 0..8 {
                    v += real(a[s + 64 * b + 8 * i + k] & 255) * basis[8 * j + k];
                }
                tmp[8 * i + j] = v;
            }
        }
        for i in 0..8 {
            for j in 0..8 {
                let mut v = 0.0f64;
                for k in 0..8 {
                    v += tmp[8 * k + j] * basis[8 * i + k];
                }
                h = mix(h, bits(v));
            }
        }
    }
    h
}

fn disparity_codes(a: &[usize], s: usize) -> usize {
    let mut codes = vec![0usize; 512];
    for i in 0..256 {
        let mut value = i;
        let mut ones = 0usize;
        for _ in 0..8 {
            ones += value & 1;
            value /= 2;
        }
        let w = if ones > 4 { 1023 - i } else { i };
        codes[i] = w;
        codes[i + 256] = 1023 - w;
    }
    let mut disparity = 0usize;
    let mut h = 0usize;
    for i in 0..16384 {
        let code = codes[disparity + (a[s + i] & 255)];
        disparity = if code < 512 { 256 } else { 0 };
        h = mix(h, code);
    }
    h
}

fn stream_permutation(a: &[usize], s: usize) -> usize {
    let mut state = vec![0usize; 256];
    for i in 0..256 {
        state[i] = (i + s) & 255;
    }
    let mut h = 0usize;
    let mut j = 0usize;
    for k in 1..8193 {
        let i = k & 255;
        j = (j + state[i]) & 255;
        state.swap(i, j);
        let v = state[(state[i] + state[j]) & 255];
        h = mix(h, (a[k] & 255) ^ v);
    }
    h
}

fn word_feedback(a: &[usize], s: usize) -> usize {
    let mut state = s;
    let mut h = 0usize;
    let mut key = vec![0usize; 16];
    for j in 0..16 {
        key[j] = a[j] & 65535;
    }
    for i in 0..2048 {
        let b = a[s + i] & 255;
        let mut mask = 0usize;
        for j in 0..16 {
            let x = state ^ key[j];
            state = (x * 20021 + state * 346 + j + 1) & 65535;
            mask = mask ^ state;
            key[j] = key[j] ^ (b * 257);
        }
        h = mix(h, (mask ^ (mask >> 8) ^ b) & 255);
    }
    h
}

fn feistel_boxes(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..512 {
        let mut l = a[s + i];
        let mut r = a[s + 512 + i];
        for round in 0..16 {
            let mut f = 0usize;
            for j in 0..8 {
                let index = (rotate32(r, 4 * j + 1) ^ a[512 + 8 * round + j]) & 63;
                f = f ^ a[64 * j + index];
            }
            let next = l ^ f;
            l = r;
            r = next;
        }
        h = mix(h, mix(l, r));
    }
    h
}

fn feistel_words(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for i in 0..512 {
        let mut l = a[s + i];
        let mut r = a[s + i + 512];
        for round in 0..16 {
            let w = l ^ a[1024 + round];
            let t = a[w >> 24] + a[256 + ((w >> 16) & 255)];
            let f = ((t ^ a[512 + ((w >> 8) & 255)]) + a[768 + (w & 255)]) & 4294967295;
            l = r ^ f;
            r = w;
        }
        h = mix(h, mix(l, r));
    }
    h
}

fn message_schedule(a: &[usize], s: usize) -> usize {
    let mut words = vec![0usize; 80];
    let mut h = 0usize;
    for i in 0..512 {
        for j in 0..16 {
            words[j] = a[s + 16 * i + j];
        }
        for j in 16usize..80 {
            words[j] = words[j - 3] ^ words[j - 8] ^ words[j - 14] ^ words[j - 16];
        }
        h = mix(h, fold(&words));
    }
    h
}

fn rotating_add(a: &[usize], s: usize) -> usize {
    let mut x = a[s];
    let mut y = a[s + 1];
    let mut z = a[s + 2];
    let mut w = a[s + 3];
    for i in 0..512 {
        for j in 0..16 {
            let f = (y & z) | ((y ^ 4294967295) & w);
            let n = if j % 4 == 0 {
                7usize
            } else if j % 4 == 1 {
                12usize
            } else if j % 4 == 2 {
                17usize
            } else {
                22usize
            };
            let v = rotate32(x + f + a[j] + a[s + 16 * i + j], n);
            x = w;
            w = z;
            z = y;
            y = (y + v) & 4294967295;
        }
    }
    mix(mix(x, y), mix(z, w))
}

fn column_rounds(a: &[usize], s: usize) -> usize {
    let mut x = vec![0usize; 16];
    let mut h = 0usize;
    for i in 0..128 {
        for j in 0..16 {
            x[j] = a[s + i * 16 + j];
        }
        for _ in 0..10 {
            for j in 0..4 {
                butterfly(
                    &mut x,
                    5 * j,
                    (5 * j + 4) % 16,
                    (5 * j + 8) % 16,
                    (5 * j + 12) % 16,
                );
            }
            for j in 0..4 {
                butterfly(
                    &mut x,
                    5 * j,
                    4 * j + (j + 1) % 4,
                    4 * j + (j + 2) % 4,
                    4 * j + (j + 3) % 4,
                );
            }
        }
        h = mix(h, fold(&x));
    }
    h
}

fn signed_word(x: usize) -> i64 {
    x as i64
}
fn word_bits(x: i64) -> usize {
    x as usize
}
fn magnitude(x: i64) -> i64 {
    if x < 0 {
        -x
    } else {
        x
    }
}
fn sign(x: i64) -> i64 {
    if x < 0 {
        -1
    } else if x > 0 {
        1
    } else {
        0
    }
}
fn wrap_sample(x: i64) -> i64 {
    ((x + 32768) & 65535) - 32768
}
fn adaptive_block(a: &[usize], s: usize, decode: bool) -> usize {
    let mut taps = vec![0i64; 4];
    taps[0] = 256;
    taps[1] = -64;
    taps[2] = 32;
    let mut history = vec![0i64; 8];
    let mut h = 0usize;
    for i in 0..4096 {
        let sample = signed_word(a[s + i] & 65535) - 32768;
        let base = history[(i + 3) & 7];
        let mut estimate = 128i64;
        for j in 0..4 {
            estimate += taps[j] * (history[(i + 7 - j) & 7] - base);
        }
        let prediction = if i == 0 {
            0i64
        } else if i <= 4 {
            history[i - 1]
        } else {
            base + (estimate >> 8)
        };
        let delta = if decode {
            sample
        } else {
            wrap_sample(sample - prediction)
        };
        let value = if decode {
            wrap_sample(prediction + delta)
        } else {
            sample
        };
        if i > 4 && delta != 0 {
            let mut budget = magnitude(delta);
            for k in 0..4 {
                let diff = history[(i + 4 + k) & 7] - base;
                taps[3 - k] += sign(diff) * sign(delta);
                budget -= signed_word(k + 1) * (magnitude(diff) >> 8);
                if budget <= 0 {
                    break;
                }
            }
        }
        history[i & 7] = value;
        h = mix(h, word_bits(if decode { value } else { delta }));
    }
    h
}
fn block_transform(src: &[i64], dst: &mut [i64], inverse: bool) {
    for i in 0..4 {
        let x = src[4 * i];
        let y = src[4 * i + 1];
        let z = src[4 * i + 2];
        let w = src[4 * i + 3];
        if inverse {
            let even = x + z;
            let odd = x - z;
            let outer = y + (w >> 1);
            let inner = (y >> 1) - w;
            dst[i] = even + outer;
            dst[4 + i] = odd + inner;
            dst[8 + i] = odd - inner;
            dst[12 + i] = even - outer;
        } else {
            let outside = x + w;
            let inside = y + z;
            let outer = x - w;
            let inner = y - z;
            dst[i] = outside + inside;
            dst[4 + i] = 2 * outer + inner;
            dst[8 + i] = outside - inside;
            dst[12 + i] = outer - 2 * inner;
        }
    }
}
fn pixel(x: i64) -> i64 {
    if x < 0 {
        0
    } else if x > 255 {
        255
    } else {
        x
    }
}
fn filter_boundary(frame: &mut [i64], q: usize, stride: usize) {
    let p = q - stride;
    let left = frame[p];
    let right = frame[q];
    let outer_l = frame[p - stride];
    let outer_r = frame[q + stride];
    if magnitude(left - right) < 32
        && magnitude(left - outer_l) < 12
        && magnitude(right - outer_r) < 12
    {
        let change = (4 * (right - left) + outer_l - outer_r + 4) >> 3;
        let clipped = if change < -4 {
            -4i64
        } else if change > 4 {
            4i64
        } else {
            change
        };
        frame[p] = pixel(left + clipped);
        frame[q] = pixel(right - clipped);
    }
}
fn motion_candidate(a: &[usize], source: usize, reference: usize) -> usize {
    let mut best = 16321i64;
    let mut pick = 0usize;
    for dy in 0..5 {
        for dx in 0..5 {
            let offset = dy * 68 + dx;
            let mut distance = 0i64;
            for y in 0..8 {
                for x in 0..8 {
                    distance += magnitude(
                        signed_word(a[source + 64 * y + x] & 255)
                            - signed_word(a[reference + offset + 68 * y + x] & 255),
                    );
                }
                if distance >= best {
                    break;
                }
            }
            if distance < best {
                best = distance;
                pick = offset;
            }
        }
    }
    pick
}
fn put_code(buffer: &mut [usize], start: usize, value: usize) -> usize {
    let code = value + 1;
    let mut prefix = 0usize;
    let mut v = code;
    while v > 1 {
        v /= 2;
        prefix += 1;
    }
    let mut pos = start + prefix;
    for j in 0..prefix + 1 {
        let bit = shr(code, prefix - j) & 1;
        buffer[pos / 8] = buffer[pos / 8] | shl(bit, 7 - pos % 8);
        pos += 1;
    }
    pos
}
fn cosine_phase(i: usize) -> f64 {
    let t = i % 256;
    let phase = if t > 128 { 256 - t } else { t };
    if phase <= 64 {
        cosine_poly(real(phase) * 0.02454369260617026)
    } else {
        -cosine_poly(real(128 - phase) * 0.02454369260617026)
    }
}
fn reconstruct_audio(a: &[usize], s: usize) -> usize {
    adaptive_block(a, s, true)
}

fn predict_audio(a: &[usize], s: usize) -> usize {
    adaptive_block(a, s, false)
}

fn reconstruct_video(a: &[usize], s: usize) -> usize {
    let mut frame = vec![0i64; 4096];
    let mut coeff = vec![0i64; 16];
    let mut tmp = vec![0i64; 16];
    for by in 0..16 {
        for bx in 0..16 {
            let pos = by * 256 + bx * 4;
            let shift = a[s + pos] % 5;
            let reference = s + 8192 + by * 272 + bx * 4 + shift;
            for k in 0..16 {
                let raw = a[s + pos + k % 4 + (k / 4) * 64];
                coeff[k] = (signed_word(raw & 15) - 8) * 16;
            }
            block_transform(&coeff, &mut tmp, true);
            block_transform(&tmp, &mut coeff, true);
            for y in 0..4 {
                for x in 0..4 {
                    let predicted = signed_word(a[reference + 68 * y + x] & 255);
                    frame[pos + 64 * y + x] = pixel(predicted + ((coeff[4 * y + x] + 32) >> 6));
                }
            }
        }
    }
    for i in 0..64 {
        for b in 1..16 {
            filter_boundary(&mut frame, i * 64 + b * 4, 1);
        }
    }
    for i in 0..64 {
        for b in 1..16 {
            filter_boundary(&mut frame, b * 256 + i, 64);
        }
    }
    let mut h = 0usize;
    for i in 0..4096 {
        h = mix(h, word_bits(frame[i]));
    }
    h
}

fn encode_video(a: &[usize], s: usize) -> usize {
    let mut packet = vec![0usize; 16384];
    let mut cursor = 0usize;
    let mut residual = vec![0i64; 16];
    let mut tmp = vec![0i64; 16];
    for by in 0..8 {
        for bx in 0..8 {
            let source = s + by * 512 + bx * 8;
            let reference = s + 8192 + by * 544 + bx * 8;
            let shift = motion_candidate(a, source, reference);
            cursor = put_code(&mut packet, cursor, shift % 68);
            cursor = put_code(&mut packet, cursor, shift / 68);
            for part in 0..4 {
                let row = 4 * (part / 2);
                let col = 4 * (part % 2);
                for k in 0..16 {
                    let y = row + k / 4;
                    let x = col + k % 4;
                    residual[k] = signed_word(a[source + 64 * y + x] & 255)
                        - signed_word(a[reference + shift + 68 * y + x] & 255);
                }
                block_transform(&residual, &mut tmp, false);
                block_transform(&tmp, &mut residual, false);
                let mut zeros = 0usize;
                for k in 0..16 {
                    let c = residual[k];
                    let level = word_bits((magnitude(c) + 16) / 32);
                    if level == 0 {
                        zeros += 1;
                    } else {
                        cursor = put_code(&mut packet, cursor, zeros + 1);
                        let signed_level = if c < 0 { level * 2 } else { level * 2 - 1 };
                        cursor = put_code(&mut packet, cursor, signed_level);
                        zeros = 0;
                    }
                }
                cursor = put_code(&mut packet, cursor, 0);
            }
        }
    }
    let mut h = cursor;
    for i in 0..(cursor + 7) / 8 {
        h = mix(h, packet[i]);
    }
    h
}

fn windowed_spectrum(a: &[usize], s: usize) -> usize {
    let mut basis = vec![0.0f64; 2048];
    let mut window = vec![0.0f64; 64];
    for j in 0..64 {
        window[j] = cosine_phase(2 * j + 193);
        for k in 0..32 {
            basis[k * 64 + j] = cosine_phase((2 * j + 33) * (2 * k + 1));
        }
    }
    let mut samples = vec![0.0f64; 64];
    let mut h = 0usize;
    for block in 0..128 {
        for j in 0..64 {
            samples[j] = (real(a[s + block * 32 + j] & 65535) - 32768.0) * window[j];
        }
        let mut energy = 0.0f64;
        for k in 0..32 {
            let mut sum = 0.0f64;
            for j in 0..64 {
                sum += basis[64 * k + j] * samples[j];
            }
            energy += sum * sum;
            h = mix(h, bits(sum));
            if k % 4 == 3 {
                h = mix(h, bits(energy));
                energy = 0.0;
            }
        }
    }
    h
}

fn instruction(op: usize, dst: usize, left: usize, right: usize) -> usize {
    op + dst * 256 + left * 65536 + right * 16777216
}
fn intern_token(text: &[usize], start: usize, heads: &mut [usize], links: &mut [usize]) -> usize {
    let len = 3 + (text[start] & 3);
    let mut hash = len;
    for i in 0..len {
        hash = (hash ^ ((hash << 5) + (hash >> 2) + (text[start + len - i] & 255))) & 4294967295;
    }
    let bucket = hash & 255;
    let mut id = heads[bucket];
    while id != 0 {
        let other = id - 1;
        if (text[start] & 3) == (text[other] & 3) {
            let mut j = 0usize;
            while j < len && (text[start + j + 1] & 255) == (text[other + j + 1] & 255) {
                j += 1;
            }
            if j == len {
                return id;
            }
        }
        id = links[id];
    }
    let fresh = start + 1;
    links[fresh] = heads[bucket];
    heads[bucket] = fresh;
    fresh
}
fn table_index(keys: &[usize], key: usize) -> usize {
    let mut slot = ((key ^ (key >> 5)) * 37) & 1023;
    while keys[slot] != 0 && keys[slot] != key {
        slot = (slot + 1) & 1023;
    }
    slot
}
fn run_registers(code: &[usize], input: &[usize], s: usize) -> usize {
    let mut regs = vec![0usize; 8];
    let mut heads = vec![0usize; 256];
    let mut links = vec![0usize; 4097];
    let mut keys = vec![0usize; 1024];
    let mut values = vec![0usize; 1024];
    let mut pc = 0usize;
    while pc < code.len() {
        let word = code[pc];
        pc += 1;
        let dst = (word >> 8) & 255;
        let left = (word >> 16) & 255;
        let right = word >> 24;
        match word & 255 {
            0 => {
                regs[dst] = left;
            }
            1 => {
                regs[dst] = input[s + 4096 + regs[left]] & 511;
            }
            2 => {
                regs[dst] = intern_token(input, regs[left] * 8, &mut heads, &mut links);
            }
            3 => {
                regs[dst] = values[table_index(&keys, regs[left])];
            }
            4 => {
                let slot = table_index(&keys, regs[left]);
                keys[slot] = regs[left];
                values[slot] = regs[dst];
            }
            5 => {
                regs[dst] = regs[left] + regs[right];
            }
            6 => {
                regs[dst] = regs[left] * regs[right];
            }
            7 => {
                if regs[dst] < 4096 {
                    pc = left;
                }
            }
            _ => {
                return mix(regs[dst], mix(fold(&keys), fold(&values)));
            }
        }
    }
    0
}
fn describe_expression(tags: &[usize], lhs: &[usize], rhs: &[usize], id: usize) -> usize {
    let kind = tags[id];
    if kind < 2 {
        return mix(kind, lhs[id]);
    }
    let left = describe_expression(tags, lhs, rhs, lhs[id]);
    let right = describe_expression(tags, lhs, rhs, rhs[id]);
    mix(kind, mix(left, right))
}
fn substitute_term(nodes: &[usize], i: usize, depth: usize, free: usize, out: &mut Vec<usize>) {
    let tag = nodes[i];
    if tag < 16 {
        if tag == depth {
            out.push(free + depth);
        } else if tag > depth {
            out.push(tag - 1);
        } else {
            out.push(tag);
        }
    } else if tag == 16 {
        out.push(16);
        substitute_term(nodes, 2 * i, depth + 1, free, out);
    } else {
        out.push(17);
        substitute_term(nodes, 2 * i, depth, free, out);
        substitute_term(nodes, 2 * i + 1, depth, free, out);
    }
}
fn lookup_binding(
    name: usize,
    env: usize,
    frames: &[usize],
    symbols: &[usize],
    values: &[usize],
) -> usize {
    let mut frame = env;
    while frame != 0 {
        let mut cell = frames[2 * frame];
        while cell != 0 {
            if symbols[2 * cell] == name {
                return values[cell];
            }
            cell = symbols[2 * cell + 1];
        }
        frame = frames[2 * frame + 1];
    }
    0
}
fn eval_form(
    a: &[usize],
    base: usize,
    i: usize,
    env: usize,
    frames: &[usize],
    symbols: &[usize],
    values: &[usize],
) -> usize {
    let word = a[base + i];
    if i >= 8 {
        return lookup_binding(word & 63, env, frames, symbols, values);
    }
    let left = eval_form(a, base, 2 * i, env, frames, symbols, values);
    if word & 3 == 0 && left == 0 {
        return 0;
    }
    let right = eval_form(a, base, 2 * i + 1, env, frames, symbols, values);
    if word & 1 == 0 {
        left + right
    } else {
        left ^ right
    }
}
fn register_histogram(a: &[usize], s: usize) -> usize {
    let load = 0usize;
    let read = 1usize;
    let intern = 2usize;
    let get = 3usize;
    let set = 4usize;
    let add = 5usize;
    let multiply = 6usize;
    let branch = 7usize;
    let halt = 8usize;
    let code = vec![
        instruction(load, 0, 0, 0),
        instruction(load, 1, 1, 0),
        instruction(load, 2, 0, 0),
        instruction(load, 3, 2, 0),
        instruction(read, 4, 0, 0),
        instruction(intern, 4, 4, 0),
        instruction(get, 5, 4, 0),
        instruction(add, 6, 5, 1),
        instruction(set, 6, 4, 0),
        instruction(multiply, 7, 5, 3),
        instruction(add, 7, 7, 1),
        instruction(add, 2, 2, 7),
        instruction(add, 0, 0, 1),
        instruction(branch, 0, 4, 0),
        instruction(halt, 2, 0, 0),
    ];
    run_registers(&code, a, s)
}

fn stack_expressions(a: &[usize], s: usize) -> usize {
    let mut tags = vec![0usize; 64];
    let mut lhs = vec![0usize; 64];
    let mut rhs = vec![0usize; 64];
    let mut stack = vec![0usize; 32];
    let mut h = 0usize;
    for block in 0..512 {
        let mut depth = 0usize;
        for pc in 0..31 {
            let word = a[s + 32 * block + pc];
            let op = word & 7;
            if depth < 2 || (depth < 31 - pc && op < 4) {
                if depth > 0 && op == 3 {
                    stack[depth] = stack[depth - 1];
                } else {
                    tags[pc] = op & 1;
                    lhs[pc] = (word >> 8) & 255;
                    stack[depth] = pc;
                }
                depth += 1;
            } else {
                depth -= 1;
                tags[pc] = 2 + (op & 3);
                lhs[pc] = stack[depth - 1];
                rhs[pc] = stack[depth];
                stack[depth - 1] = pc;
            }
        }
        h = mix(h, describe_expression(&tags, &lhs, &rhs, stack[0]));
    }
    h
}

fn beta_reduce(a: &[usize], s: usize) -> usize {
    let mut nodes = vec![0usize; 128];
    let mut output = Vec::new();
    for term in 0..128 {
        let base = s + 128 * term;
        for j in 1..128 {
            let v = a[base + j];
            nodes[j] = if j >= 64 || v & 15 == 0 {
                v % 8
            } else if v & 3 == 1 {
                16usize
            } else {
                17usize
            };
        }
        substitute_term(&nodes, 1, 0, a[base] % 6, &mut output);
    }
    fold(&output)
}

fn lexical_eval(a: &[usize], s: usize) -> usize {
    let mut frames = vec![0usize; 130];
    let mut symbols = vec![0usize; 514];
    let mut values = vec![0usize; 257];
    for frame in 1..65 {
        frames[2 * frame] = 4 * frame;
        frames[2 * frame + 1] = frame / 2;
        for j in 0..4 {
            let cell = 4 * frame - j;
            symbols[2 * cell] = a[s + cell] & 63;
            symbols[2 * cell + 1] = if j == 3 { 0usize } else { cell - 1 };
            values[cell] = a[cell];
        }
    }
    let mut h = 0usize;
    for i in 0..512 {
        h = mix(
            h,
            eval_form(
                a,
                s + 16 * i,
                1,
                32 + (a[i] & 31),
                &frames,
                &symbols,
                &values,
            ),
        );
    }
    h
}

fn close_items(initial: usize, lhs: &[usize], length: &[usize], body: &[usize]) -> usize {
    let mut items = initial;
    let mut pending = initial;
    while pending != 0 {
        let mut next = 0usize;
        for rule in 0..lhs.len() {
            for dot in 0..length[rule] {
                if pending & shl(1, 4 * rule + dot) == 0 {
                    continue;
                }
                let symbol = body[3 * rule + dot];
                if symbol < 4 {
                    for j in 0..lhs.len() {
                        if lhs[j] == symbol {
                            next = next | shl(1, 4 * j);
                        }
                    }
                }
            }
        }
        pending = next ^ (next & items);
        items = items | next;
    }
    items
}
fn item_graph(
    lhs: &[usize],
    length: &[usize],
    body: &[usize],
    states: &mut [usize],
    edges: &mut [usize],
) -> usize {
    states[0] = close_items(1, lhs, length, body);
    let mut n = 1usize;
    let mut i = 0usize;
    let mut moves = vec![0usize; 16];
    while i < n {
        for symbol in 0..16 {
            moves[symbol] = 0;
        }
        for rule in 0..lhs.len() {
            for dot in 0..length[rule] {
                let item = 4 * rule + dot;
                if states[i] & shl(1, item) != 0 {
                    let symbol = body[3 * rule + dot];
                    moves[symbol] = moves[symbol] | shl(1, item + 1);
                }
            }
        }
        for symbol in 0..16 {
            if moves[symbol] == 0 {
                continue;
            }
            let target = close_items(moves[symbol], lhs, length, body);
            let mut j = 0usize;
            while j < n && states[j] != target {
                j += 1;
            }
            if j == n {
                states[n] = target;
                n += 1;
            }
            edges[16 * i + symbol] = 1 + j;
        }
        i += 1;
    }
    n
}
fn assign_actions(
    lhs: &[usize],
    length: &[usize],
    body: &[usize],
    states: &[usize],
    edges: &mut [usize],
    n: usize,
) {
    let mut first = vec![0usize; 16];
    for t in 4usize..16 {
        first[t] = shl(1, t);
    }
    let mut changed = true;
    while changed {
        changed = false;
        for j in 0..lhs.len() {
            let symbol = lhs[j];
            let old = first[symbol];
            let next = old | first[body[3 * j]];
            if next != old {
                first[symbol] = next;
                changed = true;
            }
        }
    }
    let mut look = vec![0usize; 64 * n];
    look[0] = first[4];
    changed = true;
    while changed {
        changed = false;
        for state in 0..n {
            for rule in 0..lhs.len() {
                for dot in 0..length[rule] {
                    let item = 4 * rule + dot;
                    if states[state] & shl(1, item) == 0 {
                        continue;
                    }
                    let symbol = body[3 * rule + dot];
                    let follow = look[64 * state + item];
                    let target = edges[state * 16 + symbol] - 1;
                    let at = target * 64 + item + 1;
                    let old = look[at];
                    if old | follow != old {
                        look[at] = old | follow;
                        changed = true;
                    }
                    if symbol < 4 {
                        let tail = if dot + 1 < length[rule] {
                            first[body[3 * rule + dot + 1]]
                        } else {
                            follow
                        };
                        for j in 0..lhs.len() {
                            if lhs[j] == symbol {
                                let index = state * 64 + 4 * j;
                                let previous = look[index];
                                if previous | tail != previous {
                                    look[index] = previous | tail;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    for i in 0..n {
        for rule in 0..lhs.len() {
            let item = 4 * rule + length[rule];
            let follow = look[64 * i + item];
            for terminal in 4usize..16 {
                if follow & shl(1, terminal) != 0 {
                    edges[16 * i + terminal] = 64 + rule;
                }
            }
        }
    }
}
fn parse_tokens(tokens: &[usize], lhs: &[usize], length: &[usize], actions: &[usize]) -> usize {
    let mut stack = vec![0usize; 64];
    let mut top = 0usize;
    let mut pos = 0usize;
    let mut trace = 0usize;
    while pos < tokens.len() {
        let action = actions[16 * stack[top] + tokens[pos]];
        if action == 0 {
            return 0;
        }
        trace = mix(trace, action);
        if action == 64 {
            return trace;
        }
        if action < 64 {
            top += 1;
            stack[top] = action - 1;
            pos += 1;
        } else {
            let rule = action - 64;
            top -= length[rule];
            let target = actions[16 * stack[top] + lhs[rule]];
            top += 1;
            stack[top] = target - 1;
        }
    }
    0
}
fn item_closure(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for pass in 0..16 {
        let word = a[s + pass];
        let separator = 7 + word % 4;
        let token = 11 + ((word >> 4) % 4);
        let lhs = vec![0usize, 1, 1, 2, 2, 3, 3, 3];
        let length = vec![1usize, 2, 0, 2, 0, 1, 1, 3];
        let body = vec![
            1usize, 0, 0, 3, 2, 0, 0, 0, 0, separator, 1, 0, 0, 0, 0, token, 0, 0, 6, 0, 0, 4, 1, 5,
        ];
        let mut states = vec![0usize; 64];
        let mut edges = vec![0usize; 1024];
        let n = item_graph(&lhs, &length, &body, &mut states, &mut edges);
        for i in 0..n {
            let mut reductions = 0usize;
            for j in 0..lhs.len() {
                if states[i] & shl(1, 4 * j + length[j]) != 0 {
                    reductions = reductions | shl(1, j);
                }
            }
            h = mix(h, mix(states[i], reductions));
            for t in 0..16 {
                h = mix(h, edges[16 * i + t]);
            }
        }
    }
    h
}

fn parser_tables(a: &[usize], s: usize) -> usize {
    let mut h = 0usize;
    for pass in 0..8 {
        let w = a[s + pass];
        let add = 6 + w % 2;
        let product = 8 + ((w >> 4) % 2);
        let atom = 12 + ((w >> 8) % 4);
        let lhs = vec![0usize, 1, 1, 2, 2, 3, 3, 3];
        let length = vec![1usize, 3, 1, 3, 1, 3, 1, 1];
        let body = vec![
            1usize, 0, 0, 1, add, 2, 2, 0, 0, 2, product, 3, 3, 0, 0, 10, 1, 11, 5, 0, 0, atom, 0,
            0,
        ];
        let mut states = vec![0usize; 64];
        let mut actions = vec![0usize; 1024];
        let n = item_graph(&lhs, &length, &body, &mut states, &mut actions);
        assign_actions(&lhs, &length, &body, &states, &mut actions, n);
        let input = vec![10usize, atom, add, 5, 11, product, 5, add, atom, 4];
        let trace = parse_tokens(&input, &lhs, &length, &actions);
        h = mix(h, trace);
        for i in 0..n * 16 {
            h = mix(h, actions[i]);
        }
    }
    h
}

fn tree_cover(a: &[usize], s: usize) -> usize {
    let mut costs = vec![1000000usize; 8192];
    let mut choice = vec![0usize; 8192];
    for step in 1..2048 {
        let node = 2048 - step;
        let row = 4 * node;
        let opcode = a[s + node] & 3;
        if node >= 1024 {
            costs[row + opcode] = 1;
            choice[row + opcode] = 1 + opcode;
        } else {
            for rule in 0..8 {
                let spec = a[8 * opcode + rule];
                let left = spec & 3;
                let right = (spec >> 2) & 3;
                let target = row + ((spec >> 4) & 3);
                let c = costs[row * 2 + left] + costs[row * 2 + 4 + right] + 1 + ((spec >> 6) & 3);
                if c < costs[target] {
                    choice[target] = rule + 5;
                    costs[target] = c;
                }
            }
        }
        let mut progress = true;
        while progress {
            progress = false;
            for k in 0..4 {
                let dst = row + (k + 1) % 4;
                let cost = costs[row + k] + 1 + (a[32 + k] & 3);
                if cost < costs[dst] {
                    choice[dst] = 13 + k;
                    costs[dst] = cost;
                    progress = true;
                }
            }
        }
    }
    mix(fold(&costs), fold(&choice))
}

fn dispatch_coverage(a: &[usize], s: usize) -> usize {
    let mut dispatch = vec![0usize; 4096];
    let mut coverage = vec![0usize; 96];
    for k in 0..96 {
        let left = a[s + k] & 31;
        let right = a[s + 128 + k] & 31;
        for i in 0..64 {
            let mut parent = i;
            while parent > left {
                parent = (parent - 1) / 2;
            }
            if parent != left {
                continue;
            }
            for j in 0..64 {
                let mut ancestor = j;
                while ancestor > right {
                    ancestor = (ancestor - 1) / 2;
                }
                let pos = 64 * i + j;
                if ancestor == right && dispatch[pos] == 0 {
                    dispatch[pos] = 1 + k;
                    coverage[k] += 1;
                }
            }
        }
    }
    let mut holes = 0usize;
    for i in 0..4096 {
        if dispatch[i] == 0 {
            holes += 1;
        }
    }
    mix(holes, mix(fold(&dispatch), fold(&coverage)))
}

fn dereference(term: usize, tags: &[usize], bindings: &[usize]) -> usize {
    let mut t = term;
    while tags[t] < 8 && bindings[tags[t]] != 0 {
        t = bindings[tags[t]];
    }
    t
}
fn has_variable(id: usize, term: usize, tags: &[usize], bindings: &[usize]) -> bool {
    let t = dereference(term, tags, bindings);
    if tags[t] < 16 {
        return tags[t] == id;
    }
    has_variable(id, t * 2, tags, bindings) || has_variable(id, t * 2 + 1, tags, bindings)
}
fn unify_pair(a: usize, b: usize, tags: &[usize], bindings: &mut [usize]) -> bool {
    let x = dereference(a, tags, bindings);
    let y = dereference(b, tags, bindings);
    let u = tags[x];
    let v = tags[y];
    if x == y || (u == v && u < 16) {
        return true;
    }
    if u < 8 {
        if has_variable(u, y, tags, bindings) {
            return false;
        }
        bindings[u] = y;
        return true;
    }
    if v < 8 {
        if has_variable(v, x, tags, bindings) {
            return false;
        }
        bindings[v] = x;
        return true;
    }
    if u != v {
        return false;
    }
    unify_pair(x * 2, y * 2, tags, bindings) && unify_pair(x * 2 + 1, y * 2 + 1, tags, bindings)
}
fn token_equal(x: usize, y: usize) -> bool {
    if x == y {
        return true;
    }
    if x < 256 || y < 256 {
        return false;
    }
    let diff = if x > y { x - y } else { y - x };
    diff <= 2 || diff * 1000 <= x
}
fn frontier(left: &[usize], right: &[usize]) -> usize {
    let n = left.len();
    let center = 2 * n + 1;
    let mut best = vec![0usize; 4 * n + 3];
    for edits in 0..2 * n + 1 {
        for j in 0..edits + 1 {
            let diag = center - edits + 2 * j;
            let mut x = if j == 0 || (j < edits && best[diag - 1] < best[diag + 1]) {
                best[diag + 1]
            } else {
                best[diag - 1] + 1
            };
            let mut y = x + center - diag;
            while x < n && y < n && token_equal(left[x], right[y]) {
                x += 1;
                y += 1;
            }
            best[diag] = x;
            if x == n && y == n {
                return edits;
            }
        }
    }
    2 * n
}
fn extend_text(a: &[usize], left: usize, right: usize, limit: usize, back: bool) -> usize {
    let mut score = 0i64;
    let mut high = 0i64;
    let mut best = 0usize;
    for step in 0..limit {
        let x = if back { left - step - 1 } else { left + step };
        let y = if back { right - step - 1 } else { right + step };
        if a[x] & 7 == a[y] & 7 {
            score += 2;
        } else {
            score -= 3;
        }
        if score > high {
            high = score;
            best = step + 1;
        }
        if high - score > 9 {
            break;
        }
    }
    best * 256 + word_bits(high)
}
fn pattern_scan(a: &[usize], s: usize) -> usize {
    let mut edges = vec![0usize; 16384];
    let mut failures = vec![0usize; 1024];
    let mut hits = vec![0usize; 1024];
    let mut next = 1usize;
    for id in 0..128 {
        let mut node = 0usize;
        let start = a[s + id] % 16000;
        for j in 0..3 + id % 5 {
            let index = node * 16 + (a[start + j] & 15);
            if edges[index] == 0 {
                edges[index] = next;
                next += 1;
            }
            node = edges[index];
        }
        hits[node] += 1;
    }
    let mut queue = vec![0usize; 1024];
    let mut front = 0usize;
    let mut end = 1usize;
    while front < end {
        let parent = queue[front];
        front += 1;
        for c in 0..16 {
            let child = edges[parent * 16 + c];
            if child == 0 {
                continue;
            }
            if parent != 0 {
                let mut fallback = failures[parent];
                while fallback != 0 && edges[fallback * 16 + c] == 0 {
                    fallback = failures[fallback];
                }
                let suffix = edges[fallback * 16 + c];
                failures[child] = suffix;
                let inherited = hits[suffix];
                hits[child] += inherited;
            }
            queue[end] = child;
            end += 1;
        }
    }
    let mut state = 0usize;
    let mut h = 0usize;
    for i in 0..16384 {
        let c = a[i] & 15;
        while state != 0 && edges[16 * state + c] == 0 {
            state = failures[state];
        }
        state = edges[16 * state + c];
        if hits[state] > 0 {
            h = mix(h, mix(i, hits[state]));
        }
    }
    h
}

fn text_extensions(a: &[usize], s: usize) -> usize {
    let mut heads = vec![0usize; 4096];
    let mut links = vec![0usize; 4097];
    let mut h = 0usize;
    for pass in 0..2 {
        let start = s + pass * 8192;
        let mut word = 0usize;
        for i in 0..4096 {
            word = ((word << 3) | (a[start + i] & 7)) & 4095;
            if i < 3 {
                continue;
            }
            if pass == 0 {
                links[i + 1] = heads[word];
                heads[word] = i + 1;
            } else {
                let mut j = heads[word];
                while j != 0 {
                    let smaller = if j < i + 1 { j } else { i + 1 };
                    let larger = if j > i + 1 { j } else { i + 1 };
                    let left = extend_text(a, s + j - 4, start + i - 3, smaller - 4, true);
                    let right = extend_text(a, s + j, start + i + 1, 4096 - larger, false);
                    h = mix(h, mix(left, right));
                    j = links[j];
                }
            }
        }
    }
    h
}

fn term_queries(a: &[usize], s: usize) -> usize {
    let mut tags = vec![0usize; 8192];
    let mut heads = vec![0usize; 16];
    let mut links = vec![0usize; 768];
    for i in 0..768 {
        let pos = 1024 + i;
        let symbol = a[s + pos] & 15;
        tags[pos] = 16 + symbol;
        for branch in 0..2 {
            let child = pos * 2 + branch;
            let v = a[s + child];
            tags[child] = if v & 3 == 0 {
                16 + ((v >> 8) & 3)
            } else {
                (v >> 8) & 15
            };
            tags[child * 2] = a[s + child * 2] & 15;
            tags[child * 2 + 1] = a[s + child * 2 + 1] & 15;
        }
        if i < 512 {
            links[i] = heads[symbol];
            heads[symbol] = i + 1;
        }
    }
    let mut bindings = vec![0usize; 8];
    let mut h = 0usize;
    for q in 512..768 {
        let query = 1024 + q;
        let mut candidate = heads[tags[query] - 16];
        while candidate != 0 {
            let id = candidate - 1;
            for j in 0..8 {
                bindings[j] = 0;
            }
            if unify_pair(query, 1024 + id, &tags, &mut bindings) {
                h = mix(h, mix(query, id));
            }
            candidate = links[id];
        }
    }
    h
}

fn rewrite_predicates(a: &[usize], s: usize) -> usize {
    let mut path = vec![0usize; 256];
    let mut tests = vec![0usize; 256];
    for rule in 0..64 {
        let mut node = 1usize;
        for j in 0..4 {
            let i = 4 * rule + j;
            path[i] = node;
            tests[i] = a[s + i] & 15;
            node = node * 2 + ((a[s + i] >> 4) & 1);
        }
    }
    let mut h = 0usize;
    let mut captured = vec![0usize; 4];
    for tree in 0..1024 {
        let base = s + 16 * tree;
        for rule in 0..64 {
            for j in 0..4 {
                captured[j] = 0;
            }
            let mut match_ok = true;
            for k in 0..4 {
                let i = 4 * rule + k;
                let op = tests[i];
                let value = 1 + (a[base + path[i]] & 7);
                if op < 8 {
                    if value != op + 1 {
                        match_ok = false;
                        break;
                    }
                } else if op < 12 {
                    let slot = op - 8;
                    if captured[slot] != 0 && captured[slot] != value {
                        match_ok = false;
                        break;
                    }
                    captured[slot] = value;
                }
            }
            if match_ok {
                h = mix(h, mix(rule, fold(&captured)));
                break;
            }
        }
    }
    h
}

fn tolerant_diff(a: &[usize], s: usize) -> usize {
    let mut left = vec![0usize; 512];
    let mut right = vec![0usize; 512];
    let mut h = 0usize;
    for block in 0..8 {
        for i in 0..512 {
            let token = a[s + 512 * block + i];
            let v = if token & 1 == 0 {
                token & 255
            } else {
                256 + (token & 65535)
            };
            left[i] = v;
            right[i] = if token % 13 == 0 {
                token & 31
            } else if v >= 256 {
                v + token % 4
            } else {
                v
            };
        }
        h = mix(h, frontier(&left, &right));
    }
    h
}

struct Reading {
    at: usize,
    unknown: usize,
}

fn next_symbol(text: &[u8], r: &mut Reading) -> u8 {
    while r.at < text.len() && text[r.at] == b' ' {
        r.at += 1;
    }
    if r.at < text.len() {
        text[r.at]
    } else {
        0
    }
}

fn read_factor(text: &[u8], r: &mut Reading) -> usize {
    let c = next_symbol(text, r);
    if c == b'x' {
        r.at += 1;
        return r.unknown;
    }
    if c == b'(' {
        r.at += 1;
        let v = read_sum(text, r);
        if next_symbol(text, r) == b')' {
            r.at += 1;
        }
        return v;
    }
    let mut v = 0usize;
    while r.at < text.len() && text[r.at] >= b'0' && text[r.at] <= b'9' {
        v = v
            .wrapping_mul(10)
            .wrapping_add((text[r.at] - b'0') as usize);
        r.at += 1;
    }
    v
}

fn read_product(text: &[u8], r: &mut Reading) -> usize {
    let mut v = read_factor(text, r);
    while next_symbol(text, r) == b'*' {
        r.at += 1;
        v = v.wrapping_mul(read_factor(text, r));
    }
    v
}

fn read_sum(text: &[u8], r: &mut Reading) -> usize {
    let mut v = read_product(text, r);
    loop {
        let c = next_symbol(text, r);
        if c == b'+' {
            r.at += 1;
            v = v.wrapping_add(read_product(text, r));
        } else if c == b'-' {
            r.at += 1;
            v = v.wrapping_sub(read_product(text, r));
        } else {
            break;
        }
    }
    v
}

fn read_formula(a: &[usize], s: usize) -> usize {
    let mut text: Vec<u8> = Vec::with_capacity(8192);
    let mut depth = 0usize;
    for i in 0..512 {
        let w = a[s + i];
        if i > 0 {
            text.push(b' ');
            text.push(if w & 3 == 0 {
                b'*'
            } else if w & 3 == 1 {
                b'-'
            } else {
                b'+'
            });
            text.push(b' ');
        }
        if (w >> 2) & 3 == 0 && depth < 8 {
            text.push(b'(');
            depth += 1;
        }
        if (w >> 4) & 15 == 0 {
            text.push(b'x');
        } else {
            let mut left = (w >> 8) & 65535;
            while left > 0 {
                text.push(b'0' + (left % 10) as u8);
                left /= 10;
            }
        }
        if (w >> 24) & 3 == 0 && depth > 0 {
            text.push(b')');
            depth -= 1;
        }
    }
    for _ in 0..depth {
        text.push(b')');
    }
    let mut h = 0usize;
    for i in 0..8 {
        let mut r = Reading {
            at: 0,
            unknown: a[i],
        };
        h = mix(h, read_sum(&text, &mut r));
    }
    h
}

struct Version {
    key: usize,
    left: Option<std::rc::Rc<Version>>,
    right: Option<std::rc::Rc<Version>>,
}
fn with_key(at: &Option<std::rc::Rc<Version>>, key: usize) -> std::rc::Rc<Version> {
    use std::rc::Rc;
    let Some(v) = at else {
        return Rc::new(Version { key, left: None, right: None });
    };
    if key < v.key {
        let left = with_key(&v.left, key);
        Rc::new(Version { key: v.key, left: Some(left), right: v.right.clone() })
    } else if key > v.key {
        let right = with_key(&v.right, key);
        Rc::new(Version { key: v.key, left: v.left.clone(), right: Some(right) })
    } else {
        v.clone()
    }
}
fn nearest(v: &Version, key: usize) -> usize {
    if v.key == key {
        key
    } else if key < v.key {
        below(&v.left, key, v.key)
    } else {
        below(&v.right, key, v.key)
    }
}
fn below(at: &Option<std::rc::Rc<Version>>, key: usize, last: usize) -> usize {
    match at {
        Some(v) => nearest(v, key),
        None => last,
    }
}
fn path_copies(a: &[usize], s: usize) -> usize {
    let mut versions = Vec::with_capacity(1024);
    let mut tree = None;
    for i in 0..1024 {
        let next = with_key(&tree, a[s + i] & 65535);
        versions.push(next.clone());
        tree = Some(next);
    }
    let mut h = 0;
    for i in 0..1024 {
        h = mix(h, nearest(&versions[a[i] & 1023], a[s + i + 1024] & 65535));
    }
    h
}
fn window_index(a: &[usize], s: usize) -> usize {
    let mut places = std::collections::HashMap::with_capacity(512);
    let mut h = 0;
    for i in 0..4096 {
        if i >= 512 {
            places.remove(&(a[s + i - 512] & 16383));
        }
        let key = a[s + i] & 16383;
        h = mix(h, places.get(&key).copied().unwrap_or(4096));
        places.insert(key, i);
    }
    mix(h, places.len())
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args[0] == "list" {
        print!("reconstruct_audio\t28\npredict_audio\t27\nreconstruct_video\t95\nencode_video\t11\nwindowed_spectrum\t16\nregister_histogram\t11\nstack_expressions\t13\nbeta_reduce\t43\nlexical_eval\t22\nread_formula\t50\nitem_closure\t94\nparser_tables\t51\ntree_cover\t29\ndispatch_coverage\t21\npattern_scan\t20\ntext_extensions\t15\nterm_queries\t11\nrewrite_predicates\t35\ntolerant_diff\t8\nbinary_sum\t76\ntree_sort\t20\nquick_sort\t26\nbitonic_sort\t20\ngravity_walk\t32\npath_match\t15\nackermann\t28\nfibonacci\t51\ntakeuchi\t15\nprefix_flips\t14\ntilings\t76\nexpressions\t45\nheap_sort\t20\nbubble_sort\t21\nconnect_four\t17\ndomino_game\t684\nmove_search\t23\nanagram_count\t8\nblock_sort\t14\nquad_edges\t62\ninsertion_tour\t12\nspanning_tree\t11\nfield_gather\t74\npatient_queues\t18\nepoch_stalls\t27\nassociative_recall\t98\ntrellis\t29\npair_force\t10\npole_sum\t59\nenergy_grid\t20\nsturm_roots\t11\npolynomial_roots\t54\nlimb_fibonacci\t90\nlist_reverse\t195\nlist_filter\t207\nhash_probe\t67\nhash_merge\t92\nword_frequency\t33\ntoggle_calls\t51\ntoggle_alloc\t93\ncongruential\t111\nsix_loops\t60\nreverse_copy\t120\nreverse_accumulate\t347\nconcatenate\t210\nreversed_lines\t192\ncolumn_sum\t97\nword_count\t122\ndictionary\t127\nmoments\t328\nskip_search\t419\napprox_match\t312\nlowercase\t165\nduplicate_xor\t646\ncount_bits\t49\nbit_reverse\t111\nfeedback_register\t371\nreflected_crc\t84\npivot_lu\t244\nstencil_product\t48\nneighbor_average\t167\nred_black\t138\npressure_step\t124\nflux_sweep\t124\nhomogeneous_points\t111\nedge_gradient\t197\nsimilar_area\t4\ninteger_root\t13\nsphere_hits\t44\ncircumcenter\t125\nconstrained_load\t15\nblocked_product\t75\ninteger_product\t85\nsingle_product\t70\nmatrix_four\t159\nspectral_power\t28\nrepeated_divide\t126\nwidened_dot\t347\ngradient_noise\t26\ncircle_fraction\t305\npartial_series\t54\norbit_anomaly\t31\nlens_trace\t35\nrational_integral\t362\nalternating_integral\t454\nsine_integral\t157\ncosine_integral\t87\ntangent_integral\t47\nsine_cosine\t74\nreciprocal_integral\t165\nweighted_sine\t66\ninstruction_search\t37\njump_moves\t20\nstream_stats\t46\nplacement_cost\t31\nsymbol_addresses\t37\ngrammar_closure\t386\ndeclarators\t24\nlexical_tokens\t37\ntoken_classes\t84\ncommon_opponents\t31\ngroup_liberties\t48\nrelocations\t217\nplot_transform\t347\nregister_machine\t39\nalias_expand\t31\ncolumn_widths\t177\ndecimal_multiply\t38\nsparse_prim\t15\npartition_gains\t105\nmaze_wave\t44\nfloat_sort\t19\nunrolled_hash\t151\nconstant_sum\t340\ninvariant_sum\t233\nfloat_sum\t416\nweighted_bases\t34\nprefix_code\t14\nrecord_update\t132\nfloating_records\t112\npoisoned_board\t153\nmaximum\t467\nsort_unique\t21\nstable_record_sort\t8\nopcode_dispatch\t109\nparameter_update\t32\naudio_transform\t20\nline_breaks\t57\ncomplex_fft\t96\nadaptive_decode\t37\nadaptive_encode\t33\npredictor_taps\t13\npitch_lag\t10\nbeam_sum\t59\ninverse_blocks\t40\ndisparity_codes\t73\nstream_permutation\t126\nword_feedback\t33\nfeistel_boxes\t47\nfeistel_words\t106\nmessage_schedule\t25\nrotating_add\t97\ncolumn_rounds\t54\npath_copies\t24\nwindow_index\t60\ngenerated_bytes\t80\nrow_products\t60\nring_threshold\t100\nbit_walk\t50\n");
        return;
    }
    let reps: usize = args[0].parse().unwrap();
    assert!(reps > 0);
    let name = &args[1];
    let (n, program): (usize, fn(&[usize], usize) -> usize) = match name.as_str() {
        "reconstruct_audio" => (4096, reconstruct_audio),
        "predict_audio" => (4096, predict_audio),
        "reconstruct_video" => (4096, reconstruct_video),
        "encode_video" => (4096, encode_video),
        "windowed_spectrum" => (128, windowed_spectrum),
        "register_histogram" => (4096, register_histogram),
        "stack_expressions" => (512, stack_expressions),
        "beta_reduce" => (128, beta_reduce),
        "lexical_eval" => (512, lexical_eval),
        "read_formula" => (4096, read_formula),
        "item_closure" => (16, item_closure),
        "parser_tables" => (8, parser_tables),
        "tree_cover" => (2047, tree_cover),
        "dispatch_coverage" => (4096, dispatch_coverage),
        "pattern_scan" => (16384, pattern_scan),
        "text_extensions" => (4096, text_extensions),
        "term_queries" => (256, term_queries),
        "rewrite_predicates" => (1024, rewrite_predicates),
        "tolerant_diff" => (4096, tolerant_diff),
        "binary_sum" => (8191, binary_sum),
        "tree_sort" => (2048, tree_sort),
        "quick_sort" => (2048, quick_sort),
        "bitonic_sort" => (1024, bitonic_sort),
        "gravity_walk" => (128, gravity_walk),
        "path_match" => (1024, path_match),
        "ackermann" => (1, ackermann),
        "fibonacci" => (1, fibonacci),
        "takeuchi" => (1, takeuchi),
        "prefix_flips" => (5040, prefix_flips),
        "tilings" => (1, tilings),
        "expressions" => (1, expressions),
        "heap_sort" => (4096, heap_sort),
        "bubble_sort" => (384, bubble_sort),
        "connect_four" => (1, connect_four),
        "domino_game" => (1, domino_game),
        "move_search" => (3072, move_search),
        "anagram_count" => (80, anagram_count),
        "block_sort" => (512, block_sort),
        "quad_edges" => (4096, quad_edges),
        "insertion_tour" => (192, insertion_tour),
        "spanning_tree" => (256, spanning_tree),
        "field_gather" => (2048, field_gather),
        "patient_queues" => (4096, patient_queues),
        "epoch_stalls" => (4096, epoch_stalls),
        "associative_recall" => (256, associative_recall),
        "trellis" => (512, trellis),
        "pair_force" => (192, pair_force),
        "pole_sum" => (1024, pole_sum),
        "energy_grid" => (2048, energy_grid),
        "sturm_roots" => (32, sturm_roots),
        "polynomial_roots" => (256, polynomial_roots),
        "limb_fibonacci" => (1024, limb_fibonacci),
        "list_reverse" => (4096, list_reverse),
        "list_filter" => (4096, list_filter),
        "hash_probe" => (4096, hash_probe),
        "hash_merge" => (4096, hash_merge),
        "word_frequency" => (16384, word_frequency),
        "toggle_calls" => (8192, toggle_calls),
        "toggle_alloc" => (1024, toggle_alloc),
        "congruential" => (8192, congruential),
        "six_loops" => (1, six_loops),
        "reverse_copy" => (8192, reverse_copy),
        "reverse_accumulate" => (8192, reverse_accumulate),
        "concatenate" => (4096, concatenate),
        "reversed_lines" => (8192, reversed_lines),
        "column_sum" => (4096, column_sum),
        "word_count" => (16384, word_count),
        "dictionary" => (4096, dictionary),
        "moments" => (4096, moments),
        "skip_search" => (16384, skip_search),
        "approx_match" => (8192, approx_match),
        "lowercase" => (8192, lowercase),
        "duplicate_xor" => (8192, duplicate_xor),
        "count_bits" => (4096, count_bits),
        "bit_reverse" => (8192, bit_reverse),
        "feedback_register" => (4096, feedback_register),
        "reflected_crc" => (16384, reflected_crc),
        "pivot_lu" => (32, pivot_lu),
        "stencil_product" => (1728, stencil_product),
        "neighbor_average" => (4096, neighbor_average),
        "red_black" => (4096, red_black),
        "pressure_step" => (4096, pressure_step),
        "flux_sweep" => (8192, flux_sweep),
        "homogeneous_points" => (2048, homogeneous_points),
        "edge_gradient" => (4096, edge_gradient),
        "similar_area" => (4096, similar_area),
        "integer_root" => (4096, integer_root),
        "sphere_hits" => (1024, sphere_hits),
        "circumcenter" => (4096, circumcenter),
        "constrained_load" => (1024, constrained_load),
        "blocked_product" => (1024, blocked_product),
        "integer_product" => (1024, integer_product),
        "single_product" => (1024, single_product),
        "matrix_four" => (256, matrix_four),
        "spectral_power" => (96, spectral_power),
        "repeated_divide" => (32768, repeated_divide),
        "widened_dot" => (4096, widened_dot),
        "gradient_noise" => (4096, gradient_noise),
        "circle_fraction" => (8192, circle_fraction),
        "partial_series" => (8192, partial_series),
        "orbit_anomaly" => (1024, orbit_anomaly),
        "lens_trace" => (1024, lens_trace),
        "rational_integral" => (4096, rational_integral),
        "alternating_integral" => (4096, alternating_integral),
        "sine_integral" => (4096, sine_integral),
        "cosine_integral" => (4096, cosine_integral),
        "tangent_integral" => (4096, tangent_integral),
        "sine_cosine" => (4096, sine_cosine),
        "reciprocal_integral" => (4096, reciprocal_integral),
        "weighted_sine" => (4096, weighted_sine),
        "instruction_search" => (4096, instruction_search),
        "jump_moves" => (64, jump_moves),
        "stream_stats" => (16384, stream_stats),
        "placement_cost" => (4096, placement_cost),
        "symbol_addresses" => (4096, symbol_addresses),
        "grammar_closure" => (64, grammar_closure),
        "declarators" => (4096, declarators),
        "lexical_tokens" => (16384, lexical_tokens),
        "token_classes" => (8192, token_classes),
        "common_opponents" => (1024, common_opponents),
        "group_liberties" => (361, group_liberties),
        "relocations" => (4096, relocations),
        "plot_transform" => (4096, plot_transform),
        "register_machine" => (8192, register_machine),
        "alias_expand" => (4096, alias_expand),
        "column_widths" => (8192, column_widths),
        "decimal_multiply" => (128, decimal_multiply),
        "sparse_prim" => (512, sparse_prim),
        "partition_gains" => (4096, partition_gains),
        "maze_wave" => (4096, maze_wave),
        "float_sort" => (2048, float_sort),
        "unrolled_hash" => (8192, unrolled_hash),
        "constant_sum" => (8192, constant_sum),
        "invariant_sum" => (8192, invariant_sum),
        "float_sum" => (8192, float_sum),
        "weighted_bases" => (8192, weighted_bases),
        "prefix_code" => (256, prefix_code),
        "record_update" => (8192, record_update),
        "floating_records" => (8192, floating_records),
        "poisoned_board" => (4096, poisoned_board),
        "maximum" => (8192, maximum),
        "sort_unique" => (2048, sort_unique),
        "stable_record_sort" => (32768, stable_record_sort),
        "opcode_dispatch" => (16384, opcode_dispatch),
        "parameter_update" => (8192, parameter_update),
        "audio_transform" => (128, audio_transform),
        "line_breaks" => (2048, line_breaks),
        "complex_fft" => (1024, complex_fft),
        "adaptive_decode" => (8192, adaptive_decode),
        "adaptive_encode" => (8192, adaptive_encode),
        "predictor_taps" => (8192, predictor_taps),
        "pitch_lag" => (64, pitch_lag),
        "beam_sum" => (1024, beam_sum),
        "inverse_blocks" => (64, inverse_blocks),
        "disparity_codes" => (16384, disparity_codes),
        "stream_permutation" => (8192, stream_permutation),
        "word_feedback" => (2048, word_feedback),
        "feistel_boxes" => (512, feistel_boxes),
        "feistel_words" => (512, feistel_words),
        "message_schedule" => (512, message_schedule),
        "rotating_add" => (512, rotating_add),
        "column_rounds" => (128, column_rounds),
        "path_copies" => (1024, path_copies),
        "window_index" => (4096, window_index),
        "bit_walk" => (32768, bit_walk),
        "ring_threshold" => (16384, ring_threshold),
        "row_products" => (36864, row_products),
        "generated_bytes" => (32768, generated_bytes),
        _ => std::process::exit(2),
    };
    let mut state = 594143usize;
    let words: Vec<_> = (0..32768)
        .map(|_| {
            state = advance(state);
            state >> 32
        })
        .collect();
    let start = std::time::Instant::now();
    let mut digest = 0;
    for i in 0..reps {
        digest = mix(digest, program(&words, words[i & 32767] & 4095));
    }
    let ps = start.elapsed().as_nanos() * 1000 / (reps * n) as u128;
    println!("{name}\t{ps}\t{digest:016x}");
}

fn generated_bytes(a: &[usize], s: usize) -> usize {
    let n = 32768 + (s & 31);
    let mut x = a[s] as u32;
    let bytes: Vec<u8> = (0..n)
        .map(|_| {
            x = x.wrapping_mul(1103515245).wrapping_add(12345);
            (x >> 24) as u8
        })
        .collect();
    let mut h = x as usize;
    for i in 0..512 {
        h = mix(h, bytes[64 * i + (s & 63)] as usize);
    }
    h
}

fn row_products(a: &[usize], s: usize) -> usize {
    let n = 64 + (s & 7);
    let mut left = Vec::with_capacity(n * 24);
    let mut right = Vec::with_capacity(n * 24);
    for i in 0..n * 24 {
        left.push(real(a[s + i]) - 2147483648.0);
        right.push(real(a[s + 2048 + i]) - 2147483648.0);
    }
    let mut h = 0;
    for i in 0..24 {
        for j in 0..24 {
            let mut total = 0.0;
            let x = i * n;
            let y = j * n;
            for k in 0..n {
                total += left[x + k] * right[y + k];
            }
            h = mix(h, bits(total));
        }
    }
    h
}

fn ring_threshold(a: &[usize], s: usize) -> usize {
    let n = 253 + (s & 7);
    let mut row: Vec<u8> = (0..n).map(|i| (a[s + i] & 15) as u8).collect();
    let mut out = vec![0u8; n];
    let mut h = 0;
    for j in 0..64 {
        for i in 0..n {
            let prev = if i == 0 { n - 1 } else { i - 1 };
            let next = if i + 1 == n { 0 } else { i + 1 };
            let sum = row[prev] + row[next];
            out[i] = if sum > 16 || (sum == 16 && row[i] > 4) { 13 } else { 3 };
        }
        h = mix(h, out[j] as usize);
        std::mem::swap(&mut row, &mut out);
    }
    h
}

struct BranchNode {
    low: u32,
    high: u32,
}

fn bit_walk(a: &[usize], s: usize) -> usize {
    let states: Vec<BranchNode> = (0..256)
        .map(|i| {
            let v = a[s + i];
            BranchNode { low: (v & 255) as u32, high: ((v >> 8) & 255) as u32 }
        })
        .collect();
    let data: Vec<u8> = (0..4096).map(|i| a[s + 256 + i] as u8).collect();
    let mut state = 0u32;
    let mut hash = 0;
    for i in 0..32768 {
        let shift = (i & 7) as u8;
        let bit = (data[i >> 3] >> shift) & 1;
        state = if bit != 0 { states[state as usize].high } else { states[state as usize].low };
        hash = mix(hash, state as usize);
    }
    hash
}
