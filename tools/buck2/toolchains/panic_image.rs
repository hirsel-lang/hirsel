#[cfg(any(runtime_prof, not(any(target_arch = "x86_64", target_arch = "aarch64"))))]
use crate::backtrace_rs;
use crate::backtrace_rs::PrintFmt;
use crate::sync::atomic::{AtomicU8, AtomicUsize, Ordering::*};
use crate::{fmt, ptr::with_exposed_provenance, slice};

#[cfg(any(runtime_prof, not(any(target_arch = "x86_64", target_arch = "aarch64"))))]
unsafe fn trace_frames(mut on_frame: impl FnMut(*mut crate::ffi::c_void) -> bool) {
    // SAFETY: the caller holds std's backtrace lock.
    unsafe {
        backtrace_rs::trace_unsynchronized(|frame| on_frame(frame.ip()));
    }
}

#[cfg(all(not(runtime_prof), any(target_arch = "x86_64", target_arch = "aarch64")))]
#[optimize(size)]
#[inline(never)]
unsafe fn trace_frames(mut on_frame: impl FnMut(*mut crate::ffi::c_void) -> bool) {
    const MAX_FRAMES: usize = 256;
    const MAX_STEP: usize = 16 * 1024 * 1024;
    let mut fp: usize;
    // SAFETY: reading the current frame pointer register has no side effects.
    unsafe {
        #[cfg(target_arch = "x86_64")]
        crate::arch::asm!("mov {}, rbp", out(reg) fp, options(nomem, nostack, preserves_flags));
        #[cfg(target_arch = "aarch64")]
        crate::arch::asm!("mov {}, x29", out(reg) fp, options(nomem, nostack, preserves_flags));
    }
    for _ in 0..MAX_FRAMES {
        if fp == 0 || fp & (size_of::<usize>() - 1) != 0 {
            break;
        }
        // SAFETY: the ordinary Linux runtime compiles with -Cforce-frame-pointers=yes,
        // so each aligned frame record holds (saved_fp, return_pc).
        let record = with_exposed_provenance::<usize>(fp);
        let (next, pc) = unsafe { (record.read(), record.add(1).read()) };
        if pc == 0 || !on_frame(crate::ptr::with_exposed_provenance_mut(pc)) {
            break;
        }
        if next <= fp || next - fp > MAX_STEP {
            break;
        }
        fp = next;
    }
}

#[optimize(size)]
pub(super) unsafe fn write(out: &mut fmt::Formatter<'_>, format: PrintFmt) -> fmt::Result {
    out.write_str("stack backtrace:\n")?;
    write_image(out)?;
    let short = format == PrintFmt::Short;
    let mut index = 0;
    let mut result = Ok(());
    // SAFETY: the caller holds std's backtrace lock.
    unsafe {
        trace_frames(|pc| {
            if short && index > super::MAX_NB_FRAMES {
                return false;
            }
            result = writeln!(out, "{index:4}: {pc:18?}");
            index += 1;
            result.is_ok()
        });
    }
    result?;
    if short {
        out.write_str(
            "note: Some details are omitted, \
             run with `RUST_BACKTRACE=full` for a verbose backtrace.\n",
        )?;
    }
    Ok(())
}

static BIAS: AtomicUsize = AtomicUsize::new(0);
static LEN: AtomicUsize = AtomicUsize::new(0);
static ID: [AtomicU8; 64] = [const { AtomicU8::new(0) }; 64];

#[optimize(size)]
fn write_image(out: &mut fmt::Formatter<'_>) -> fmt::Result {
    let len = LEN.load(Acquire);
    out.write_str("executable")?;
    if len != 0 {
        out.write_str(" build-id: ")?;
        for byte in ID.iter().take(len) {
            write!(out, "{:02x}", byte.load(Relaxed))?;
        }
    }
    writeln!(out, " load bias: {:#x}", BIAS.load(Acquire))
}

#[used]
#[unsafe(link_section = ".init_array.00099")]
static INIT: extern "C" fn() = init;

#[cfg(runtime_prof)]
extern "C" fn init() {
    unsafe extern "C" fn first(
        info: *mut libc::dl_phdr_info,
        _: usize,
        _: *mut libc::c_void,
    ) -> libc::c_int {
        // SAFETY: the loader lends the main executable's headers on its first call.
        unsafe {
            let i = &*info;
            capture(
                i.dlpi_addr as usize,
                slice::from_raw_parts(i.dlpi_phdr, i.dlpi_phnum as usize),
            );
        }
        1
    }
    // SAFETY: first ignores the context and stops iteration immediately.
    unsafe { libc::dl_iterate_phdr(Some(first), crate::ptr::null_mut()) };
}

#[cfg(not(runtime_prof))]
#[optimize(size)]
extern "C" fn init() {
    // SAFETY: Linux passes the main executable's mapped header table and count.
    unsafe {
        let addr = libc::getauxval(libc::AT_PHDR) as usize;
        let n = libc::getauxval(libc::AT_PHNUM) as usize;
        if addr != 0 && n != 0 {
            let headers: &[libc::Elf64_Phdr] = slice::from_raw_parts(with_exposed_provenance(addr), n);
            if let Some(h) = headers
                .iter()
                .find(|h| h.p_type == libc::PT_PHDR && h.p_vaddr <= addr as u64)
            {
                capture(addr - h.p_vaddr as usize, headers);
            }
        }
    }
}

#[optimize(size)]
unsafe fn capture(bias: usize, headers: &[libc::Elf64_Phdr]) {
    BIAS.store(bias, Release);
    for note in headers.iter().filter(|h| h.p_type == libc::PT_NOTE) {
        let start = note.p_vaddr;
        let Some(end) = start.checked_add(note.p_filesz) else {
            continue;
        };
        if !headers.iter().any(|h| {
            h.p_type == libc::PT_LOAD
                && h.p_flags & libc::PF_R != 0
                && h.p_vaddr <= start
                && end - h.p_vaddr <= h.p_filesz
        }) || bias.checked_add(end as usize).is_none()
        {
            continue;
        }
        // SAFETY: the note is inside a readable file-backed executable mapping.
        let ptr = with_exposed_provenance(bias + start as usize);
        let bytes = unsafe { slice::from_raw_parts(ptr, note.p_filesz as usize) };
        if let Some(id) = build_id(bytes) {
            if id.len() <= ID.len() {
                for (slot, &byte) in ID.iter().zip(id) {
                    slot.store(byte, Relaxed);
                }
                LEN.store(id.len(), Release);
            }
            break;
        }
    }
}

fn build_id(mut notes: &[u8]) -> Option<&[u8]> {
    while let Some((header, payload)) = notes.split_first_chunk::<12>() {
        let word = |i: usize| u32::from_ne_bytes(header[i..i + 4].try_into().unwrap()) as usize;
        let (names, bytes) = (word(0), word(4));
        let description = payload.get(names.next_multiple_of(4)..)?;
        if word(8) == 3 && payload.get(..names) == Some(b"GNU\0") {
            return description.get(..bytes);
        }
        notes = description.get(bytes.next_multiple_of(4)..)?;
    }
    None
}
