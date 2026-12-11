//! Compact deterministic replay tokens and script wire codec for `--sim` (P1 §5.3).
//!
//! Token format:
//! `hsim1:<build_digest_short>:<root_seed_hex>:<skew_mode>:<base32_sparse_overrides>`
//!
//! Kept in `hirsel-core-ids` with zero simulator dependencies so the CLI,
//! test runner, and `sim-world` runtime share one exact parser/encoder without
//! pulling `hirsel-rt-sim` into production builds.
use crate::ContentHash;
use std::collections::BTreeMap;

/// Token format version prefix.
pub const SIM_TOKEN_PREFIX: &str = "hsim1";

/// Canonical lowercase base32 alphabet (RFC 4648 without padding).
const BASE32_ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// Payload wire format version byte.
const PAYLOAD_VERSION: u8 = 1;
/// Flag bit indicating that crossing-point skew overrides are explicitly specified
/// (missing crossing steps default to `0ns` instead of drawing from the RNG).
const FLAG_EXPLICIT_SKEW_MAP: u8 = 1 << 0;

/// Sparse preemption and crossing-point clock-skew overrides for deterministic replay.
#[derive(Clone, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SimScriptPayload {
    /// Sparse overrides relative to the greedy baseline (`decision_step -> chosen_index`).
    pub overrides: BTreeMap<u64, u16>,
    /// Explicit crossing-point clock-skew deltas (`crossing_step -> delta_ns`).
    pub skew_overrides: BTreeMap<u64, u64>,
    /// When true, `skew_overrides` replaces RNG skew draws completely (absent steps = `0ns`).
    pub use_explicit_skew_map: bool,
}

impl SimScriptPayload {
    /// Encode as a compact binary payload (version + flags + delta-varint maps).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(PAYLOAD_VERSION);
        let flags = if self.use_explicit_skew_map {
            FLAG_EXPLICIT_SKEW_MAP
        } else {
            0
        };
        out.push(flags);
        write_varint(&mut out, self.overrides.len() as u64);
        let mut prev_step = 0u64;
        for (&step, &index) in &self.overrides {
            write_varint(&mut out, step - prev_step);
            write_varint(&mut out, u64::from(index));
            prev_step = step;
        }
        if self.use_explicit_skew_map {
            write_varint(&mut out, self.skew_overrides.len() as u64);
            let mut prev_skew_step = 0u64;
            for (&step, &delta_ns) in &self.skew_overrides {
                write_varint(&mut out, step - prev_skew_step);
                write_varint(&mut out, delta_ns);
                prev_skew_step = step;
            }
        }
        out
    }

    /// Decode from the compact binary payload.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let mut cursor = 0usize;
        let version = read_byte(bytes, &mut cursor)?;
        if version != PAYLOAD_VERSION {
            return Err(format!("unsupported sim script payload version {version}"));
        }
        let flags = read_byte(bytes, &mut cursor)?;
        if flags & !FLAG_EXPLICIT_SKEW_MAP != 0 {
            return Err(format!("unknown sim script payload flags 0x{flags:02x}"));
        }
        let use_explicit_skew_map = flags & FLAG_EXPLICIT_SKEW_MAP != 0;
        let override_count = read_varint(bytes, &mut cursor)?;
        if override_count > 1_000_000 {
            return Err("sim script override count exceeds limit".into());
        }
        let mut overrides = BTreeMap::new();
        let mut step = 0u64;
        for i in 0..override_count {
            let delta = read_varint(bytes, &mut cursor)?;
            if i > 0 && delta == 0 {
                return Err("non-monotonic override step in sim script".into());
            }
            step = step
                .checked_add(delta)
                .ok_or_else(|| "sim script override step overflow".to_owned())?;
            let raw_idx = read_varint(bytes, &mut cursor)?;
            let idx =
                u16::try_from(raw_idx).map_err(|_| "sim script override index exceeds u16")?;
            overrides.insert(step, idx);
        }
        let mut skew_overrides = BTreeMap::new();
        if use_explicit_skew_map {
            let skew_count = read_varint(bytes, &mut cursor)?;
            if skew_count > 1_000_000 {
                return Err("sim script skew override count exceeds limit".into());
            }
            let mut skew_step = 0u64;
            for i in 0..skew_count {
                let delta = read_varint(bytes, &mut cursor)?;
                if i > 0 && delta == 0 {
                    return Err("non-monotonic skew step in sim script".into());
                }
                skew_step = skew_step
                    .checked_add(delta)
                    .ok_or_else(|| "sim script skew step overflow".to_owned())?;
                let delta_ns = read_varint(bytes, &mut cursor)?;
                skew_overrides.insert(skew_step, delta_ns);
            }
        }
        if cursor != bytes.len() {
            return Err("trailing bytes in sim script payload".into());
        }
        Ok(Self {
            overrides,
            skew_overrides,
            use_explicit_skew_map,
        })
    }

    /// Encode as lowercase base32 for `HIRSEL_TEST_SIM_SCRIPT` and `SimScheduleToken`.
    pub fn encode_base32(&self) -> String {
        base32_encode(&self.to_bytes())
    }

    /// Decode from lowercase base32.
    pub fn decode_base32(text: &str) -> Result<Self, String> {
        let bytes = base32_decode(text)?;
        Self::from_bytes(&bytes)
    }
}

/// Configuration for world-level cross-Unit `--sim` test execution (P1 §1.6, §4.3, §5.2–5.3).
#[derive(Clone, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SimRunConfig {
    /// Whether world-level cross-Unit `--sim` execution is active.
    pub sim_world: bool,
    /// Optional explicit `--sim-skew` (`"off"` | `"bounded"` | `"adversarial"`).
    pub skew: Option<String>,
    /// Optional explicit `--sim-strategy` (`"pct"` | `"pct2"` | `"pct3"` | `"pct4"` | `"uniform"` | `"adversarial"`).
    pub strategy: Option<String>,
    /// Whether automatic 2-phase schedule minimization is enabled on failure (default `true`).
    pub minimize: bool,
    /// Optional `--sim-replay <token>` parsed schedule token.
    pub replay: Option<SimScheduleToken>,
    /// `--allow-build-drift`: allow `--sim-replay` when the current build digest differs.
    pub allow_build_drift: bool,
    /// `--allow-host-grants`: downgrade `SimHostGrant` refusal to `host-nondeterministic` (uncached).
    pub allow_host_grants: bool,
}

impl SimRunConfig {
    /// Execution-affecting subset for test cache identity keys (excludes `minimize` and `allow_build_drift`).
    pub fn cache_key_tuple(
        &self,
    ) -> (
        bool,
        Option<&str>,
        Option<&str>,
        Option<&SimScheduleToken>,
        bool,
    ) {
        (
            self.sim_world,
            self.skew.as_deref(),
            self.strategy.as_deref(),
            self.replay.as_ref(),
            self.allow_host_grants,
        )
    }
}

/// Canonical replay token for a `--sim` failure (`P1 §5.3`).
#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SimScheduleToken {
    /// First 16 lowercase hex chars of the build digest.
    pub build_digest_short: String,
    /// Root simulation seed.
    pub root_seed: u64,
    /// Skew mode name: `"off"`, `"bounded"`, or `"adversarial"`.
    pub skew_mode: String,
    /// Sparse schedule and skew overrides.
    pub payload: SimScriptPayload,
}

impl SimScheduleToken {
    /// Short 16-hex-char build digest identifier derived from a `ContentHash`.
    pub fn short_digest(digest: &ContentHash) -> String {
        crate::hex::encode(&digest.0[..8])
    }

    /// Render the canonical `hsim1:...` token string.
    pub fn encode(&self) -> String {
        format!(
            "{SIM_TOKEN_PREFIX}:{}:{:016x}:{}:{}",
            self.build_digest_short,
            self.root_seed,
            self.skew_mode,
            self.payload.encode_base32()
        )
    }

    /// Parse a `hsim1:<build_digest_short>:<root_seed_hex>:<skew_mode>:<base32_sparse_overrides>` token.
    pub fn parse(text: &str) -> Result<Self, String> {
        let parts: Vec<&str> = text.split(':').collect();
        if parts.len() != 5 {
            return Err(format!(
                "invalid --sim-replay token `{text}`: expected `hsim1:<build_digest_short>:<root_seed_hex>:<skew_mode>:<base32>`"
            ));
        }
        if parts[0] != SIM_TOKEN_PREFIX {
            return Err(format!(
                "invalid --sim-replay token `{text}`: unsupported prefix `{}` (expected `{SIM_TOKEN_PREFIX}`)",
                parts[0]
            ));
        }
        let digest = parts[1];
        if digest.len() != 16
            || !digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(format!(
                "invalid --sim-replay token: build digest `{digest}` must be 16 lowercase hex chars"
            ));
        }
        let seed_hex = parts[2];
        if seed_hex.len() != 16
            || !seed_hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(format!(
                "invalid --sim-replay token: root seed `{seed_hex}` must be 16 lowercase hex chars"
            ));
        }
        let root_seed = u64::from_str_radix(seed_hex, 16)
            .map_err(|_| format!("invalid --sim-replay root seed `{seed_hex}`"))?;
        let skew_mode = parts[3];
        if !matches!(skew_mode, "off" | "bounded" | "adversarial") {
            return Err(format!(
                "invalid --sim-replay skew mode `{skew_mode}` (expected off, bounded, or adversarial)"
            ));
        }
        let payload = SimScriptPayload::decode_base32(parts[4])?;
        Ok(Self {
            build_digest_short: digest.to_owned(),
            root_seed,
            skew_mode: skew_mode.to_owned(),
            payload,
        })
    }

    /// Verify that the token's build digest matches `actual_short` unless `allow_build_drift` is set.
    pub fn verify_build_digest(
        &self,
        actual_short: &str,
        allow_build_drift: bool,
    ) -> Result<(), String> {
        if self.build_digest_short == actual_short || allow_build_drift {
            return Ok(());
        }
        Err(format!(
            "refusing --sim-replay token for build `{}` against current build `{actual_short}` (pass --allow-build-drift to replay anyway)",
            self.build_digest_short
        ))
    }
}

fn read_byte(bytes: &[u8], cursor: &mut usize) -> Result<u8, String> {
    let b = *bytes
        .get(*cursor)
        .ok_or_else(|| "unexpected end of sim script payload".to_owned())?;
    *cursor += 1;
    Ok(b)
}

fn write_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn read_varint(bytes: &[u8], cursor: &mut usize) -> Result<u64, String> {
    let mut value = 0u64;
    let mut shift = 0u32;
    loop {
        let byte = read_byte(bytes, cursor)?;
        if shift >= 64 || (shift == 63 && (byte & 0x7f) > 1) {
            return Err("varint overflow in sim script payload".into());
        }
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
        shift += 7;
    }
}

fn base32_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() * 8).div_ceil(5));
    let mut acc = 0u32;
    let mut bits = 0u32;
    for &b in bytes {
        acc = (acc << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(BASE32_ALPHABET[((acc >> bits) & 0x1f) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(BASE32_ALPHABET[((acc << (5 - bits)) & 0x1f) as usize] as char);
    }
    out
}

fn base32_decode(text: &str) -> Result<Vec<u8>, String> {
    if text.is_empty() {
        return Err("empty base32 payload in sim schedule token".into());
    }
    let mut out = Vec::with_capacity((text.len() * 5) / 8);
    let mut acc = 0u32;
    let mut bits = 0u32;
    for byte in text.bytes() {
        let val = match byte {
            b'a'..=b'z' => u32::from(byte - b'a'),
            b'2'..=b'7' => u32::from(byte - b'2' + 26),
            _ => {
                return Err(format!(
                    "invalid base32 character `{}` in sim schedule token",
                    byte as char
                ));
            }
        };
        acc = (acc << 5) | val;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    if bits > 0 && (acc & ((1 << bits) - 1)) != 0 {
        return Err("non-zero trailing padding bits in base32 sim schedule token".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_token_round_trips_with_sparse_and_skew_overrides() {
        let mut overrides = BTreeMap::new();
        overrides.insert(0, 1);
        overrides.insert(7, 2);
        overrides.insert(42, 0);
        let mut skew_overrides = BTreeMap::new();
        skew_overrides.insert(3, 50_000);
        skew_overrides.insert(19, 1_250_000);
        let token = SimScheduleToken {
            build_digest_short: "0123456789abcdef".into(),
            root_seed: 0xfeed_face_cafe_0042,
            skew_mode: "bounded".into(),
            payload: SimScriptPayload {
                overrides,
                skew_overrides,
                use_explicit_skew_map: true,
            },
        };
        let encoded = token.encode();
        assert!(encoded.starts_with("hsim1:0123456789abcdef:feedfacecafe0042:bounded:"));
        let parsed = SimScheduleToken::parse(&encoded).expect("parse token");
        assert_eq!(parsed, token);
        assert!(
            parsed
                .verify_build_digest("0123456789abcdef", false)
                .is_ok()
        );
        assert!(
            parsed
                .verify_build_digest("ffffffffffffffff", false)
                .is_err()
        );
        assert!(parsed.verify_build_digest("ffffffffffffffff", true).is_ok());
    }

    #[test]
    fn schedule_token_rejects_malformed_inputs() {
        for bad in [
            "",
            "hsim2:0123456789abcdef:0000000000000001:off:aeaq",
            "hsim1:0123:0000000000000001:off:aeaq",
            "hsim1:0123456789abcdef:1:off:aeaq",
            "hsim1:0123456789abcdef:0000000000000001:bogus:aeaq",
            "hsim1:0123456789abcdef:0000000000000001:off:INVALID!",
        ] {
            assert!(SimScheduleToken::parse(bad).is_err(), "{bad}");
        }
    }
}
