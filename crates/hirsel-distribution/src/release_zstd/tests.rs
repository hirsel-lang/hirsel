use super::*;

const ONE: &[u8] = b"\x28\xb5\x2f\xfd\x24\x01\x09\0\0x\x23\x11\x04\x83";

struct Tiny<'a>(&'a [u8], bool);

impl Read for Tiny<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.0.is_empty() && self.1 {
            return Err(io::Error::from_raw_os_error(libc::EIO));
        }
        let n = out.len().min(1);
        self.0.read(&mut out[..n])
    }
}

fn decoder(data: &[u8], wire: u64, plain: u64) -> io::Result<ReleaseDecoder<&[u8]>> {
    ReleaseDecoder::new(
        data,
        data.len() as u64,
        ArchiveLimits {
            compressed: wire,
            expanded: plain,
            ..ArchiveLimits::default()
        },
    )
}

#[test]
fn signed_length_and_eof_are_independent() {
    let limits = ArchiveLimits {
        compressed: 14,
        expanded: 1,
        ..ArchiveLimits::default()
    };
    let mut input = Tiny(ONE, false);
    let mut reader = ReleaseDecoder::new(&mut input, 14, limits).unwrap();
    let mut byte = [0];
    reader.read_exact(&mut byte).unwrap();
    assert_eq!(&byte, b"x");
    reader.finish().unwrap();

    let mut input = Tiny(ONE, true);
    let mut reader = ReleaseDecoder::new(&mut input, 14, limits).unwrap();
    reader.read_exact(&mut byte).unwrap();
    assert_eq!(
        reader.read(&mut byte).unwrap_err().raw_os_error(),
        Some(libc::EIO)
    );
    assert!(reader.read(&mut byte).is_err());
    assert!(reader.finish().is_err());

    let trailing = [ONE, b"x"].concat();
    let mut reader = ReleaseDecoder::new(trailing.as_slice(), 14, limits).unwrap();
    reader.read_exact(&mut byte).unwrap();
    assert!(reader.finish().is_err());
    assert!(decoder(ONE, 14, 1).unwrap().finish().is_err());
    for wrong in [13, 15] {
        assert!(decode_release(ONE, io::sink(), wrong).is_err());
    }
}

#[test]
fn refuse_out_of_profile_headers_and_late_errors() {
    let mut bad = vec![
        vec![],
        ONE[..3].to_vec(),
        ONE[..13].to_vec(),
        [ONE, b"!"].concat(),
        [ONE, ONE].concat(),
        [b"\x50\x2a\x4d\x18\0\0\0\0".as_slice(), ONE].concat(),
    ];
    for header in [
        &b"\x24\x00"[..],
        b"\x04\x00",
        b"\x20\x01",
        b"\x2c\x01",
        b"\x25\0\x01",
        b"\x25\x01\x01",
        b"\x84\x89\x01\0\0\0",
        b"\xc4\x88\x01\0\0\0\x02\0\0\0",
        b"\xa4\x01\0\0\x08",
    ] {
        bad.push([&ONE[..4], header, &ONE[6..]].concat());
    }
    let mut checksum = ONE.to_vec();
    checksum[13] ^= 1;
    bad.push(checksum);
    for bytes in bad {
        assert!(
            decode_release(bytes.as_slice(), io::sink(), bytes.len() as u64).is_err(),
            "{bytes:x?}"
        );
    }
}

fn raw_frame(extra: u8) -> Vec<u8> {
    let mut frame = b"\x28\xb5\x2f\xfd\x84\x88".to_vec();
    frame.extend((131072u32 + u32::from(extra)).to_le_bytes());
    frame.extend(b"\0\0\x10");
    frame.extend(std::iter::repeat_n(b'a', CHUNK));
    frame.extend([extra * 8 + 1, 0, 0]);
    frame.extend(std::iter::repeat_n(b'!', usize::from(extra)));
    // Independent libzstd checksums for the two plaintexts.
    frame.extend(if extra == 1 {
        [0x83, 0xc3, 0x3f, 0x54]
    } else {
        [0xbd, 0x39, 0xda, 0xea]
    });
    frame
}

#[test]
fn cumulative_bounds_and_failure_after_a_full_output_block() {
    for extra in [1, 2] {
        let wire = 131092 + u64::from(extra);
        let plain = 131072 + u64::from(extra);
        let mut frame = raw_frame(extra);
        assert!(decoder(&frame, wire - 1, plain).is_err());
        assert!(decoder(&frame, wire, plain - 1).is_err());
        let mut reader = decoder(&frame, wire, plain).unwrap();
        let mut out = Vec::new();
        reader.read_to_end(&mut out).unwrap();
        reader.finish().unwrap();
        assert_eq!(&out[..CHUNK], vec![b'a'; CHUNK]);
        assert_eq!(&out[CHUNK..], vec![b'!'; usize::from(extra)]);
        *frame.last_mut().unwrap() ^= 1;
        let mut reader = decoder(&frame, wire, plain).unwrap();
        reader.read_exact(&mut out).unwrap();
        assert!(reader.read(&mut [0]).is_err());
        assert!(reader.finish().is_err());
    }
}

#[test]
fn pledge_and_sink_failures_invalidate_encoding() {
    for size in [0, 1, 3, PLAIN + 1] {
        assert!(encode_release(&b"xy"[..], io::sink(), size).is_err());
    }
    struct Sink(bool, Vec<u8>);
    impl Write for Sink {
        fn write(&mut self, input: &[u8]) -> io::Result<usize> {
            if !self.0 && self.1.len() == 3 {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            self.1.push(input[0]);
            Ok(1)
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::StorageFull.into())
        }
    }
    for (flush, kind) in [
        (false, io::ErrorKind::BrokenPipe),
        (true, io::ErrorKind::StorageFull),
    ] {
        let mut sink = Sink(flush, vec![]);
        assert_eq!(
            encode_release(&b"x"[..], &mut sink, 1).unwrap_err().kind(),
            kind
        );
        if flush {
            assert_eq!(sink.1, ONE);
        }
    }
}

#[test]
fn drain_rle_beyond_the_history_window() {
    // 1025 full RLE blocks. libzstd verifies this 4114-byte frame and checksum.
    let mut frame = b"\x28\xb5\x2f\xfd\x84\x88".to_vec();
    frame.extend((1025u32 * CHUNK as u32).to_le_bytes());
    for i in 0..1025 {
        frame.extend([2 + u8::from(i == 1024), 0, 16, 1 + (i % 251) as u8]);
    }
    frame.extend([0xa2, 0x2d, 0x19, 0xbe]);
    let mut reader = decoder(&frame, 4114, 1025 * CHUNK as u64).unwrap();
    let mut block = vec![0; CHUNK];
    for i in 0..1025 {
        reader.read_exact(&mut block).unwrap();
        assert!(block.iter().all(|&b| b == 1 + (i % 251) as u8));
    }
    reader.finish().unwrap();
}
