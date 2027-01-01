fn shortest_paths_i32(distances: &mut [i32], side: usize) {
    for via in 0..side {
        for row in 0..side {
            for col in 0..side {
                let p = row * side + col;
                distances[p] =
                    distances[p].min(distances[row * side + via] + distances[via * side + col]);
            }
        }
    }
}
fn interval_score_i32(scores: &mut [i32], symbols: &[u8], side: usize) {
    for left in (0..side).rev() {
        for right in left + 1..side {
            let p = left * side + right;
            let mut best = scores[p - 1].max(scores[p + side]);
            let gain = i32::from(right > left + 1 && symbols[left] + symbols[right] == 3);
            best = best.max(scores[p + side - 1] + gain);
            for split in left + 1..right {
                best = best.max(scores[left * side + split] + scores[(split + 1) * side + right]);
            }
            scores[p] = best;
        }
    }
}
pub fn run(paths: bool, side: usize, rounds: usize) -> (u64, u64) {
    let n = side * side;
    let mut state = 305419896u64;
    let mut original = Vec::with_capacity(n);
    let mut symbols = Vec::with_capacity(side);
    for i in 0..n {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let weight = (state >> 56) as i32 + 1;
        original.push(if paths && i % side != i / side {
            weight
        } else {
            0
        });
        if i < side {
            symbols.push((state >> 62) as u8);
        }
    }
    let mut values = original.clone();
    let mut ns = 0;
    let mut digest = 14695981039346656037u64;
    for round in 0..rounds {
        values.copy_from_slice(&original);
        let k = round % side;
        symbols.swap(k, (k + 1) % side);
        let start = std::time::Instant::now();
        if paths {
            shortest_paths_i32(&mut values, side);
        } else {
            interval_score_i32(&mut values, &symbols, side);
        }
        ns += start.elapsed().as_nanos() as u64;
        for x in &values {
            digest = (digest ^ *x as u64).wrapping_mul(1099511628211);
        }
    }
    (ns, digest)
}
