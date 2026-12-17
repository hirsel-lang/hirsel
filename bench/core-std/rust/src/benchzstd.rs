use crate::{FOLD_INIT, Gate, Outcome, fold, lines, read};
use zstd_safe::zstd_sys::ZSTD_EndDirective::{ZSTD_e_continue, ZSTD_e_end};
use zstd_safe::{CCtx, CParameter, DCtx, DParameter, InBuffer, OutBuffer};

struct Job {
    level: i32,
    window: u32,
    checksum: bool,
    fresh: bool,
    chunk: usize,
    size: usize,
    encode: bool,
}

enum Context {
    Compress(CCtx<'static>),
    Decompress(DCtx<'static>),
}

impl Job {
    fn context(&self) -> Context {
        if self.encode {
            let mut c = CCtx::create();
            for param in [
                CParameter::CompressionLevel(self.level),
                CParameter::WindowLog(self.window),
                CParameter::ChecksumFlag(self.checksum),
                CParameter::ContentSizeFlag(true),
            ] {
                c.set_parameter(param).unwrap();
            }
            Context::Compress(c)
        } else {
            let mut d = DCtx::create();
            d.set_parameter(DParameter::WindowLogMax(self.window))
                .unwrap();
            Context::Decompress(d)
        }
    }

    fn frame(&self, ctx: &mut Context, src: &[u8], dst: &mut Vec<u8>) {
        dst.clear();
        match ctx {
            Context::Compress(c) if self.chunk == 0 => {
                c.compress2(dst, src).unwrap();
            }
            Context::Decompress(d) if self.chunk == 0 => {
                d.decompress(dst, src).unwrap();
            }
            Context::Compress(c) => {
                c.set_pledged_src_size(Some(self.size as u64)).unwrap();
                let mut out = OutBuffer::around(dst);
                for part in src.chunks(self.chunk) {
                    let mut input = InBuffer { src: part, pos: 0 };
                    c.compress_stream2(&mut out, &mut input, ZSTD_e_continue)
                        .unwrap();
                    assert_eq!(input.pos, part.len());
                }
                let mut empty = InBuffer { src: &[], pos: 0 };
                assert_eq!(
                    c.compress_stream2(&mut out, &mut empty, ZSTD_e_end)
                        .unwrap(),
                    0
                );
            }
            Context::Decompress(d) => {
                d.reset(zstd_safe::ResetDirective::SessionOnly).unwrap();
                let mut out = OutBuffer::around(dst);
                let mut remaining = src.len();
                for part in src.chunks(self.chunk) {
                    let mut input = InBuffer { src: part, pos: 0 };
                    let hint = d.decompress_stream(&mut out, &mut input).unwrap();
                    assert_eq!(input.pos, part.len());
                    remaining -= input.pos;
                    assert_eq!(hint == 0, remaining == 0);
                }
            }
        }
        assert!(self.encode || dst.len() == self.size);
    }
}

fn run(encode: bool, iters: u64, gate: &mut Gate) -> Outcome {
    let fields = lines("zstd.profile");
    assert_eq!(fields.len(), 7);
    let job = Job {
        level: fields[0].parse().unwrap(),
        window: fields[1].parse().unwrap(),
        checksum: fields[2] == "1",
        fresh: fields[3] == "1",
        chunk: fields[4].parse().unwrap(),
        size: fields[5].parse().unwrap(),
        encode,
    };
    assert_eq!(fields[6], "0");
    assert_eq!(zstd_safe::version_number(), 10507);
    let src = read("zstd.input");
    let capacity = if encode {
        assert_eq!(src.len(), job.size);
        zstd_safe::compress_bound(job.size)
    } else {
        assert_eq!(
            zstd_safe::get_frame_content_size(&src).unwrap(),
            Some(job.size as u64)
        );
        assert_eq!(
            zstd_safe::find_frame_compressed_size(&src).unwrap(),
            src.len()
        );
        assert_eq!(src[4] & 7, u8::from(job.checksum) << 2);
        let window = if src[4] & 32 != 0 {
            job.size
        } else {
            (8 + usize::from(src[5] & 7)) << (7 + (src[5] >> 3))
        };
        assert!(window <= 1 << job.window);
        job.size
    };
    let mut dst = Vec::with_capacity(capacity);
    let mut cached = (!job.fresh).then(|| job.context());
    if let Some(ctx) = &mut cached {
        job.frame(ctx, &src, &mut dst);
        dst.clear();
    }
    dst.resize(capacity, 0xe5);
    let mut h = FOLD_INIT;
    let start = gate.start();
    for i in 0..iters {
        match &mut cached {
            Some(ctx) => job.frame(ctx, &src, &mut dst),
            None => job.frame(&mut job.context(), &src, &mut dst),
        }
        let n = dst.len() as u64;
        fold(&mut h, n);
        fold(&mut h, dst[((i * 4099) % n) as usize] as u64);
    }
    gate.stop(start);
    Outcome {
        bytes: iters * job.size as u64,
        checksum: h,
        extra: dst.len() as u64,
        dump: dst,
    }
}

pub fn encode(iters: u64, gate: &mut Gate) -> Outcome {
    run(true, iters, gate)
}

pub fn decode(iters: u64, gate: &mut Gate) -> Outcome {
    run(false, iters, gate)
}
