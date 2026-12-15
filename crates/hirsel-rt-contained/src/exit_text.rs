//! Exact unsigned decimal formatting for contained `guest_exit(c)` traps
//! (FFI-14): stack-allocated value copied into the prepaid cause cell's inline
//! storage so every `u32` code is preserved with zero heap allocation and zero
//! shared mutable state.

const EXIT_PREFIX: &[u8] = b"contained trap: exit ";
/// Maximum length: `"contained trap: exit "` (21) + `"4294967295"` (10) = 31.
pub(crate) const EXIT_TEXT_MAX: usize = EXIT_PREFIX.len() + 10;

const _: () = assert!(EXIT_TEXT_MAX <= hirsel_core_layout::show::ASSERT_DETAIL_BYTES);

#[derive(Clone, Copy)]
pub(crate) struct ExitText {
    bytes: [u8; EXIT_TEXT_MAX],
    len: usize,
}

impl ExitText {
    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

pub(crate) fn format_exit(code: u32) -> ExitText {
    let mut bytes = [0u8; EXIT_TEXT_MAX];
    bytes[..EXIT_PREFIX.len()].copy_from_slice(EXIT_PREFIX);
    let mut digits = [0u8; 10];
    let mut count = 0usize;
    let mut rest = code;
    loop {
        digits[count] = b'0' + (rest % 10) as u8;
        rest /= 10;
        count += 1;
        if rest == 0 {
            break;
        }
    }
    let mut at = EXIT_PREFIX.len();
    while count > 0 {
        count -= 1;
        bytes[at] = digits[count];
        at += 1;
    }
    ExitText { bytes, len: at }
}

#[cfg(test)]
mod tests {
    use super::format_exit;

    #[test]
    fn exit_text_formats_exact_unsigned_u32_decimal_across_boundaries() {
        for code in 0..=255u32 {
            assert_eq!(
                format_exit(code).as_bytes(),
                format!("contained trap: exit {code}").as_bytes()
            );
        }
        let boundaries: &[(u32, &[u8])] = &[
            (0, b"contained trap: exit 0"),
            (1, b"contained trap: exit 1"),
            (254, b"contained trap: exit 254"),
            (255, b"contained trap: exit 255"),
            (256, b"contained trap: exit 256"),
            (257, b"contained trap: exit 257"),
            (65535, b"contained trap: exit 65535"),
            (i32::MAX as u32, b"contained trap: exit 2147483647"),
            (i32::MIN as u32, b"contained trap: exit 2147483648"),
            ((-1i32) as u32, b"contained trap: exit 4294967295"),
            (u32::MAX, b"contained trap: exit 4294967295"),
        ];
        for &(code, expected) in boundaries {
            let formatted = format_exit(code);
            assert_eq!(formatted.as_bytes(), expected);
            assert!(!formatted.as_bytes().contains(&b'-'));
        }
    }
}
