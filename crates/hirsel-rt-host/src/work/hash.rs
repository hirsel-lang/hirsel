use super::*;
use crate::{crc, crc32, crc32c, sha1, sha256, sha512, xxh3};

macro_rules! checksum {
    ($name:ident, $word:ty, $row:ident, $update:path) => {
        /// # Safety
        /// The running task owns the flushed context and an aligned, private
        /// checksum word disjoint from the immutable input span.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            context: *mut Context,
            state: *mut $word,
            data: *const u8,
            bytes: u64,
            site: u64,
        ) -> u8 {
            // SAFETY: the kernel returns before each switch.
            unsafe {
                u8::from(!run_work(context, table::$row, bytes, site, |part| {
                    let ptr = data.add(part.start as usize);
                    state.write($update(state.read(), ptr, part.end - part.start));
                }))
            }
        }
    };
}

checksum!(hirsel_core_crc32_work, u32, CRC32, crc32::hirsel_core_crc32);
checksum!(
    hirsel_core_crc32c_work,
    u32,
    CRC32C,
    crc32c::hirsel_core_crc32c
);
checksum!(
    hirsel_core_crc64nvme_work,
    u64,
    CRC64,
    crc::hirsel_core_crc64nvme
);

/// # Safety
/// The running task owns the flushed context and private five-word state
/// disjoint from the immutable input, which may be null when empty.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_sha1_blocks_work(
    context: *mut Context,
    state: *mut u32,
    data: *const u8,
    bytes: u64,
    site: u64,
) -> u8 {
    // SAFETY: intermediate ranges contain only complete blocks. Pad once,
    // with the original length, before the final checkpoint.
    unsafe {
        if bytes == 0 {
            sha1::hirsel_core_sha1_blocks(state, data, 0);
            return 0;
        }
        u8::from(!run_work(context, table::SHA1, bytes, site, |part| {
            let len = part.end - part.start;
            let ptr = data.add(part.start as usize);
            sha1::hirsel_core_sha1_compress(state, ptr, len / 64);
            if part.end == bytes {
                let rest = (len % 64) as usize;
                let tail = std::slice::from_raw_parts(data.add(bytes as usize - rest), rest);
                sha1::finish(&mut *state.cast(), tail, bytes);
            }
        }))
    }
}

macro_rules! compress {
    ($name:ident, $row:ident, $kernel:path) => {
        /// # Safety
        /// The running task owns the flushed context and the kernel's private
        /// state, disjoint from the immutable span of complete 64-byte blocks.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(
            context: *mut Context,
            state: *mut u32,
            data: *const u8,
            blocks: u64,
            site: u64,
        ) -> u8 {
            // SAFETY: the quantum is a multiple of the compression block.
            unsafe {
                u8::from(!run_work(context, table::$row, blocks * 64, site, |part| {
                    $kernel(
                        state,
                        data.add(part.start as usize),
                        (part.end - part.start) / 64,
                    );
                }))
            }
        }
    };
}

compress!(
    hirsel_core_sha1_compress_work,
    SHA1,
    sha1::hirsel_core_sha1_compress
);
compress!(
    hirsel_core_sha256_blocks_work,
    SHA256,
    sha256::hirsel_core_sha256_blocks
);

/// # Safety
/// The running task owns the flushed context and private eight-word state
/// disjoint from the immutable span of complete 128-byte blocks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_sha512_blocks_work(
    context: *mut Context,
    state: *mut u64,
    data: *const u8,
    blocks: u64,
    site: u64,
) -> u8 {
    let mut partial = [0u8; 128];
    // SAFETY: a turn can land after any 32-byte quarter. Stage only bytes
    // already reached and compress a split block exactly once when complete.
    unsafe {
        u8::from(!run_work(
            context,
            table::SHA512,
            blocks * 128,
            site,
            |part| {
                let mut at = part.start as usize;
                let end = part.end as usize;
                let used = at % 128;
                if used != 0 {
                    let more = (128 - used).min(end - at);
                    partial
                        .as_mut_ptr()
                        .add(used)
                        .copy_from_nonoverlapping(data.add(at), more);
                    at += more;
                    if used + more < 128 {
                        return;
                    }
                    sha512::hirsel_core_sha512_blocks(state, partial.as_ptr(), 1);
                }
                let whole = (end - at) / 128;
                if whole != 0 {
                    sha512::hirsel_core_sha512_blocks(state, data.add(at), whole as u64);
                    at += whole * 128;
                }
                if at < end {
                    partial
                        .as_mut_ptr()
                        .copy_from_nonoverlapping(data.add(at), end - at);
                }
            },
        ))
    }
}

/// # Safety
/// The running task owns the flushed context and private accumulator.
/// Input and secret satisfy the stripe kernel's contract for the whole call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_xxh3_stripes_work(
    context: *mut Context,
    acc: *mut u64,
    data: *const u8,
    secret: *const u8,
    stripes: u64,
    site: u64,
) -> u8 {
    // SAFETY: the secret advances by eight bytes per completed stripe.
    unsafe {
        u8::from(!run_work(
            context,
            table::XXH3,
            stripes * 64,
            site,
            |part| {
                xxh3::hirsel_core_xxh3_stripes(
                    acc,
                    data.add(part.start as usize),
                    secret.add((part.start / 8) as usize),
                    (part.end - part.start) / 64,
                );
            },
        ))
    }
}

/// # Safety
/// The running task owns the flushed context and private accumulator.
/// Input and secret satisfy the block kernel's contract for the whole call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_xxh3_blocks_work(
    context: *mut Context,
    acc: *mut u64,
    data: *const u8,
    secret: *const u8,
    blocks: u64,
    site: u64,
) -> u8 {
    // SAFETY: each complete block uses the same secret and ends in a scramble.
    unsafe {
        u8::from(!run_work(
            context,
            table::XXH3,
            blocks * 1024,
            site,
            |part| {
                xxh3::hirsel_core_xxh3_blocks(
                    acc,
                    data.add(part.start as usize),
                    secret,
                    (part.end - part.start) / 1024,
                );
            },
        ))
    }
}
