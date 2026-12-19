//! Geometric gaps between independently sampled bytes.

pub struct Sampler {
    state: u64,
    until_hit: u64,
    /// ln(1 - 1/mean): the log probability that one byte is not sampled.
    log_miss: f64,
}

pub fn near_miss(peak: u64, limit: u64, threshold: u64) -> bool {
    limit != 0 && u128::from(peak) * 100 >= u128::from(limit) * u128::from(threshold)
}

impl Sampler {
    /// A sampler taking one byte in `mean_bytes` on average. A mean of one
    /// takes every byte.
    pub fn new(seed: u64, mean_bytes: u64) -> Self {
        let mut sampler = Self {
            state: seed,
            until_hit: 0,
            log_miss: (-1.0 / mean_bytes as f64).ln_1p(),
        };
        sampler.next_gap();
        sampler
    }

    fn next_gap(&mut self) {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        // Use an open lower endpoint so ln never sees zero.
        let unit = ((mixed >> 11) + 1) as f64 * (1.0 / (1u64 << 53) as f64);
        self.until_hit = (unit.ln() / self.log_miss).floor() as u64 + 1;
    }

    /// The probability that at least one of this allocation's bytes hits.
    /// A later allocation starts with independent trials even after a hit.
    pub fn include(&mut self, bytes: u64) -> Option<f64> {
        if bytes < self.until_hit {
            self.until_hit -= bytes;
            return None;
        }
        self.next_gap();
        Some(-(bytes as f64 * self.log_miss).exp_m1())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_misses_include_eighty_five_percent_and_exclude_seventy_five() {
        assert!(near_miss(85, 100, 80));
        assert!(near_miss(80, 100, 80));
        assert!(!near_miss(75, 100, 80));
        assert!(!near_miss(0, 0, 80));
        assert!(near_miss(u64::MAX, u64::MAX, 100));
        assert!(!near_miss(80, 100, 81));
    }

    #[test]
    fn byte_interval_estimate_respects_inclusion_probability() {
        // One samples every allocation; the others are sparser than some sizes.
        for mean in [1u64, 4096, 512 * 1024] {
            let mean_bytes = mean as f64;
            let mut sampler = Sampler::new(12345, mean);
            assert!((sampler.log_miss.exp_m1() + 1.0 / mean_bytes).abs() < 1e-18);
            let mut total = 0u64;
            let mut estimated = 0.0;
            let mut variance = 0.0;
            for bytes in [4_096, 256 * 1024, 2 * 1024 * 1024]
                .into_iter()
                .cycle()
                .take(30_000)
            {
                total += bytes;
                let size = bytes as f64;
                let probability = 1.0 - (1.0 - 1.0 / mean_bytes).powf(size);
                variance += size * size * (1.0 - probability) / probability;
                if let Some(inclusion) = sampler.include(bytes) {
                    assert!((inclusion - probability).abs() < 1e-12);
                    estimated += size / inclusion;
                }
            }
            // Horvitz-Thompson variance for independent Bernoulli inclusion.
            let error = (estimated - total as f64).abs();
            assert!(
                error <= 6.0 * variance.sqrt(),
                "mean {mean}: estimated {estimated}, exact {total}"
            );
            assert_eq!(sampler.include(0), None);
        }
    }
}
