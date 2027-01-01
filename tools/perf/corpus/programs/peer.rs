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

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args[0] == "list" {
        print!("binary_sum\t76\ntree_sort\t20\nquick_sort\t26\nbitonic_sort\t20\ngravity_walk\t32\npath_match\t15\nackermann\t28\nfibonacci\t51\ntakeuchi\t15\nprefix_flips\t14\ntilings\t76\nexpressions\t45\nheap_sort\t20\nbubble_sort\t21\nconnect_four\t17\ndomino_game\t684\nmove_search\t23\nanagram_count\t8\nblock_sort\t14\nquad_edges\t62\ninsertion_tour\t12\nspanning_tree\t11\nfield_gather\t74\npatient_queues\t18\nepoch_stalls\t27\nassociative_recall\t98\ntrellis\t29\npair_force\t10\npole_sum\t59\nenergy_grid\t20\nsturm_roots\t11\npolynomial_roots\t54\nlimb_fibonacci\t90\nlist_reverse\t195\nlist_filter\t207\nhash_probe\t67\nhash_merge\t92\nword_frequency\t33\ntoggle_calls\t51\ntoggle_alloc\t93\ncongruential\t111\nsix_loops\t60\nreverse_copy\t120\nreverse_accumulate\t347\nconcatenate\t210\nreversed_lines\t192\ncolumn_sum\t97\nword_count\t122\ndictionary\t127\nmoments\t328\nskip_search\t419\napprox_match\t312\nlowercase\t165\nduplicate_xor\t646\ncount_bits\t49\nbit_reverse\t111\nfeedback_register\t371\nreflected_crc\t84\n");
        return;
    }
    let reps: usize = args[0].parse().unwrap();
    assert!(reps > 0);
    let name = &args[1];
    let (n, program): (usize, fn(&[usize], usize) -> usize) = match name.as_str() {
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
