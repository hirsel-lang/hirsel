//! Crossing-value serialization and lock-free `Shared` handle walking.
use super::super::*;
use super::{HANDLE, NO_IDENTITY};
use hirsel_core_layout::cross::{
    CAPABILITY, CLIENT, ELEMENT, FUNCTION, MEDIA, OTHER, PADDING, POSTED_PUBLISHER, POSTED_READER,
    SECRET, SEQ, SHARED, SOCKET, elements, held_guards, inside, live, width_mask,
};
use hirsel_rt_kernel::unit::cross::Cross;
use hirsel_rt_kernel::unit::packing::{append, copy_elements, copy_flat};

/// The capability and `Secret` words of a value by row kind, in the order it
/// holds them, nested ones (including inside `Shared` payloads) included:
/// what `item_grants::resolve` reads before any cell is locked.
/// # Safety
/// As for `value`.
pub(in crate::tape) unsafe fn capability_words(
    base: *const u8,
    x: &Cross,
    content: Option<*const u8>,
) -> Vec<(u64, u64)> {
    let mut words = Vec::new();
    let mut collect = |kind, word| {
        if matches!(kind, CAPABILITY | SECRET) {
            words.push((kind, word));
        } else if kind == SHARED {
            // SAFETY: a live holder pins its Shared node and nested handles.
            let _ = unsafe {
                walk_shared_nested_handles(word, &mut |nested_kind, nested_word| {
                    if matches!(nested_kind, CAPABILITY | SECRET) {
                        words.push((nested_kind, nested_word));
                    }
                    Ok(())
                })
            };
        }
        Ok(Vec::new())
    };
    // SAFETY: forwarded. A value that cannot be written is cut where it is
    // written, so its error here is not this walk's.
    let _ = unsafe { value(base, x, content, &mut collect) };
    words
}

/// Walk every nested handle (`SHARED`, `CAPABILITY`, `SECRET`, etc.) inside a
/// live `Shared` node's payload in canonical pre-order DFS matching `value`
/// and `packed_body`. Lock-free: reads the node's interned owners table
/// directly from its `Header`.
/// # Safety
/// `node` is a live `Shared` holder pointer whose payload at `node + 8` is
/// initialized per its `Header.owners`.
pub(in crate::tape) unsafe fn walk_shared_nested_handles(
    node: u64,
    visit: &mut dyn FnMut(u64, u64) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    // SAFETY: by the caller's contract.
    let owners = unsafe { hirsel_rt_kernel::shared::node_owners(node as *const u8) };
    if owners.is_empty() {
        return Ok(());
    }
    let base = (node + 8) as *const u8;
    let read_u64 = |ptr: *const u8, at: u64| -> u64 {
        // SAFETY: an owner row names initialized words of the live payload.
        unsafe { ptr.add(at as usize).cast::<u64>().read_unaligned() }
    };
    let read_tag = |ptr: *const u8, at: u64, width: u64| -> u64 {
        let mut word = [0u8; 8];
        // SAFETY: a guard names the initialized tag word of a variant.
        unsafe {
            std::ptr::copy_nonoverlapping(ptr.add(at as usize), word.as_mut_ptr(), width as usize);
        }
        u64::from_le_bytes(word)
    };
    let rows = live(owners, &|at, width| read_tag(base, at, width));
    let mut active = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let inner = elements(&rows[i + 1..]);
        if rows[i][1] != PADDING {
            active.push((rows[i], inner));
        }
        i += 1 + inner.len();
    }
    active.sort_by_key(|o| o.0[0]);
    for &([at, kind, element, _], inner) in &active {
        match kind {
            SEQ => {
                let len = read_u64(base, at + 8);
                if len == 0 || inner.is_empty() {
                    continue;
                }
                let from = read_u64(base, at) as *const u8;
                let stripped: Vec<_> = inner
                    .iter()
                    .map(|&[offset, k, low, count]| [offset, k & !ELEMENT, low, count])
                    .collect();
                for e in 0..len as usize {
                    // SAFETY: live sequence buffer holds `len` elements of `element` bytes.
                    let elem_base = unsafe { from.add(e * element as usize) };
                    let mut words = live(&stripped, &|off, width| read_tag(elem_base, off, width));
                    words.sort_by_key(|o| o[0]);
                    for [offset, k, ..] in words {
                        if k == PADDING || k == FUNCTION {
                            continue;
                        }
                        let w = read_u64(elem_base, offset);
                        visit(k, w)?;
                        if k == SHARED {
                            // SAFETY: live nested Shared holder.
                            unsafe { walk_shared_nested_handles(w, visit)? };
                        }
                    }
                }
            }
            FUNCTION => {}
            SHARED => {
                let inner_node = read_u64(base, at);
                visit(SHARED, inner_node)?;
                // SAFETY: live nested Shared holder.
                unsafe { walk_shared_nested_handles(inner_node, visit)? };
            }
            _ => {
                let w = read_u64(base, at);
                visit(kind, w)?;
            }
        }
    }
    Ok(())
}

/// A value that crosses units: its plain bytes with padding and owner words zeroed,
/// then a part per owner in ascending offset order, each sequence's part
/// followed by the parts of its elements' owner words, element by element. A
/// packed value (an item in a connection) passes `content`, its sequences'
/// elements one after another in owner-row order; otherwise each sequence
/// word points at them.
#[expect(clippy::unwrap_used, reason = "a held word is 8 bytes")]
pub(in crate::tape) unsafe fn value(
    base: *const u8,
    x: &Cross,
    content: Option<*const u8>,
    handle: &mut dyn FnMut(u64, u64) -> Result<Vec<u8>, &'static str>,
) -> Result<Vec<u8>, &'static str> {
    if x.owners()
        .iter()
        .any(|o| o[1] == hirsel_core_layout::cross::RESOURCE)
    {
        return Err(HANDLE);
    }
    let mut plain = Vec::new();
    let bytes = x.len as usize;
    // SAFETY: the span contains the live fields described by the rows. The
    // copy initializes any padding before exposing it as bytes.
    unsafe {
        append(&mut plain, bytes, |to| {
            copy_flat(base, to, x.at, bytes, x.owners())
        });
    }
    let read = |at: u64| {
        // SAFETY: an owner row names initialized words of the value.
        unsafe { base.add(at as usize).cast::<u64>().read_unaligned() }
    };
    let tag = |at: u64, width: u64| {
        let mut word = [0u8; 8];
        // SAFETY: a guard names the initialized tag word of a variant in the value.
        unsafe {
            std::ptr::copy_nonoverlapping(base.add(at as usize), word.as_mut_ptr(), width as usize)
        };
        u64::from_le_bytes(word)
    };
    // Each owner row with the element rows that follow it, a variant's rows
    // only for its case.
    let rows = live(x.owners(), &tag);
    let mut owners = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let inner = elements(&rows[i + 1..]);
        if rows[i][1] != PADDING {
            owners.push((rows[i], inner));
        }
        i += 1 + inner.len();
    }
    let mut packed = BTreeMap::new();
    if let Some(content) = content {
        let mut at = 0usize;
        for &([offset, kind, element, _], _) in &owners {
            if kind == SEQ {
                // SAFETY: the packed content holds each sequence's elements in row order.
                packed.insert(offset, unsafe { content.add(at) });
                at += (read(offset + 8) * element) as usize;
            }
        }
    }
    owners.sort_by_key(|o| o.0[0]);
    let mut parts = Vec::new();
    let mut count = 0u64;
    for &([at, kind, element, _], inner) in &owners {
        let words = if kind == SEQ { 3 } else { 1 };
        let start = (at - x.at) as usize;
        plain[start..start + 8 * words].fill(0);
        count += 1;
        match kind {
            SEQ => {
                let len = read(at + 8);
                let bytes = (len * element) as usize;
                parts.push(0);
                put_varint(&mut parts, bytes as u64);
                if bytes == 0 {
                    continue;
                }
                let from = packed.get(&at).copied().unwrap_or(read(at) as *const u8);
                let start = parts.len();
                // SAFETY: the carrier or packed content names these live
                // elements. The copy initializes their padding.
                unsafe {
                    append(&mut parts, bytes, |to| {
                        copy_elements(from, to, bytes, element as usize, inner)
                    });
                }
                if inner.is_empty() {
                    continue;
                }
                // Each element's owner words zeroed, then their parts.
                let elements = &mut parts[start..];
                let inner: Vec<_> = inner
                    .iter()
                    .map(|&[offset, kind, low, count]| [offset, kind & !ELEMENT, low, count])
                    .collect();
                let mut tail = Vec::new();
                for e in 0..len as usize {
                    let base = e * element as usize;
                    let mut words = live(&inner, &|at, width| {
                        let at = base + at as usize;
                        let mut word = [0u8; 8];
                        word[..width as usize].copy_from_slice(&elements[at..at + width as usize]);
                        u64::from_le_bytes(word)
                    });
                    words.sort_by_key(|o| o[0]);
                    for [offset, kind, ..] in words {
                        if kind == PADDING {
                            continue;
                        }
                        let at = base + offset as usize;
                        let held = &mut elements[at..at + 8];
                        let word = u64::from_le_bytes((&*held).try_into().unwrap());
                        held.fill(0);
                        word_part(kind, word, &mut tail, handle)?;
                        count += 1;
                    }
                }
                parts.extend_from_slice(&tail);
            }
            _ => word_part(kind, read(at), &mut parts, handle)?,
        }
    }
    // A variant laid out in an owner word's niche (a `Shared` holder's null)
    // keeps its case: a word whose zero would name another case is written
    // as the first value past the niche (recording.md, "Values").
    for guard in held_guards(x.owners(), &tag) {
        let width = ((guard[1] >> 8) & 0xff) as usize;
        let Some(start) = guard[0].checked_sub(x.at).map(|s| s as usize) else {
            continue;
        };
        if guard[1] & OTHER == 0 || start + width > plain.len() {
            continue;
        }
        let mut word = [0u8; 8];
        word[..width].copy_from_slice(&plain[start..start + width]);
        if inside(&guard, u64::from_le_bytes(word)) {
            let past = guard[2].wrapping_add(guard[3]) & width_mask(&guard);
            plain[start..start + width].copy_from_slice(&past.to_le_bytes()[..width]);
        }
    }
    let mut out = Vec::with_capacity(plain.len() + parts.len() + 20);
    put_varint(&mut out, plain.len() as u64);
    out.extend_from_slice(&plain);
    put_varint(&mut out, count);
    out.extend_from_slice(&parts);
    Ok(out)
}

/// The part of one owner word: a handle's snapshot or a function's identity.
fn word_part(
    kind: u64,
    word: u64,
    parts: &mut Vec<u8>,
    handle: &mut dyn FnMut(u64, u64) -> Result<Vec<u8>, &'static str>,
) -> Result<(), &'static str> {
    match kind {
        CAPABILITY | CLIENT | MEDIA | POSTED_PUBLISHER | POSTED_READER | SECRET | SHARED
        | SOCKET => {
            parts.push(1);
            parts.extend(handle(kind, word)?);
        }
        FUNCTION => {
            let identity = run::identities::identity_of(word).ok_or(NO_IDENTITY)?;
            parts.push(2);
            put_varint(parts, identity.len() as u64);
            parts.extend_from_slice(identity);
        }
        _ => return Err(HANDLE),
    }
    Ok(())
}

#[test]
fn resource_crossings_refuse_before_handle_resolution() {
    use crate::tape::units::replay::{Unpacked, packed};
    use hirsel_core_layout::cross::RESOURCE;
    let rows = [[0, CLIENT, 0, 0], [8, RESOURCE, 336, 0]];
    let desc = Cross {
        bytes: 16,
        owners: rows.as_ptr(),
        count: 2,
        at: 0,
        len: 16,
    };
    let flat = [0x53; 16];
    // SAFETY: the two words are initialized and handle resolution must never run.
    let recorded = unsafe {
        value(flat.as_ptr(), &desc, None, &mut |_, _| {
            panic!("resolved a handle")
        })
    };
    assert_eq!(recorded, Err(HANDLE));
    let mut incoming = vec![16];
    incoming.extend([0; 16]);
    incoming.extend([2, 1, 1]);
    let restored = packed(&incoming, vec![0; 16], (0, 16), &rows, &mut |_, _| {
        panic!("installed a handle")
    });
    assert!(matches!(
        restored,
        Err(Unpacked::Unsupported("a resource crossing"))
    ));
}

#[test]
fn resource_connection_refuses_before_issue() {
    use crate::tape::tests::{REVISION, Store, ending, expect, header};
    use hirsel_rt_kernel::{
        Context, causes, context,
        recording::group::Group,
        run_stop::{EndReason, Execution, ExecutionScope},
        units_lang::hirsel_core_conn_new,
    };
    unsafe extern "C" fn body(c: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: the test passes a pinned recording group as the root argument.
        tasks::attach_tape(unsafe { input.cast::<Group>().read_unaligned() });
        let rows = [[0, hirsel_core_layout::cross::RESOURCE, 336, 0]];
        let desc = Cross {
            bytes: 8,
            owners: rows.as_ptr(),
            count: 1,
            at: 0,
            len: 8,
        };
        // SAFETY: the descriptor lives through the call.
        unsafe { hirsel_core_conn_new(c, 1, 0, &desc, 8, 0) };
        1
    }
    let mut store = Box::<Store>::default();
    for mode in [Mode::Record, Mode::Replay] {
        let execution = Execution::contained();
        // SAFETY: the execution and tape store outlive the root.
        let _scope = unsafe { ExecutionScope::enter(&execution) };
        let (tape, _) = unsafe {
            Tape::open(
                REVISION,
                store.dir(),
                b"t",
                mode,
                &header(REVISION),
                &expect(),
            )
        }
        .unwrap();
        let mut group = tape.group();
        let mut ctx = context::new(1 << 20);
        causes::task_start(&mut ctx).unwrap();
        // SAFETY: the root copies the group and writes no result.
        let stopped = unsafe {
            tasks::run_root_contained(
                &mut ctx,
                body,
                (&raw mut group).cast(),
                ptr::null_mut(),
                size_of::<Group>(),
                0,
                Default::default(),
            )
        };
        assert!(
            matches!(stopped, Err(EndReason::RunStop(stop)) if stop.name() == "RecordingUnsupported"),
            "{stopped:?}"
        );
        let expected = if mode == Mode::Replay {
            Err(Fault::Corrupt)
        } else {
            Ok(())
        };
        assert_eq!(tape.end(&ending()), expected);
    }
}
