mod corpus;

use corpus::{CONCURRENT_EDITS, OpRec, SEQ_OPS, Trace, UTF16_QUERIES, char_str};
use std::{
    env,
    fs::{self, File, OpenOptions},
    hint::black_box,
    io::{Read, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};
use yrs::{
    Doc, OffsetKind, Options, ReadTxn, StateVector, Text, Transact, Update,
    types::{GetString, TextRef},
    updates::decoder::Decode,
};

const MATERIALIZE_REPS: usize = 256;
const SNAPSHOT_SAVE_REPS: usize = 128;
const SNAPSHOT_LOAD_REPS: usize = 32;

fn control(dir: Option<&Path>, cmd: &[u8]) {
    if let Some(dir) = dir {
        OpenOptions::new()
            .write(true)
            .open(dir.join("perf.ctl"))
            .unwrap()
            .write_all(cmd)
            .unwrap();
        let mut ack = [0u8; 5];
        File::open(dir.join("perf.ack"))
            .unwrap()
            .read_exact(&mut ack)
            .unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn sha256(data: &[u8]) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()[..64].to_string()
}

fn doc_digest(text: &str) -> String {
    let mut buf = Vec::with_capacity(12 + text.len());
    buf.extend_from_slice(&(text.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(text.chars().count() as u32).to_le_bytes());
    buf.extend_from_slice(&(text.encode_utf16().count() as u32).to_le_bytes());
    buf.extend_from_slice(text.as_bytes());
    sha256(&buf)
}

fn new_doc(id: u64) -> (Doc, TextRef) {
    let doc = Doc::with_client_id(id);
    let text = doc.get_or_insert_text("text");
    (doc, text)
}

fn new_doc_utf16(id: u64) -> (Doc, TextRef) {
    let mut opts = Options::with_client_id(yrs::block::ClientID::new(id));
    opts.offset_kind = OffsetKind::Utf16;
    let doc = Doc::with_options(opts);
    let text = doc.get_or_insert_text("text");
    (doc, text)
}

fn run_sequential(ops: &[OpRec], fifo: Option<&Path>) -> (Doc, TextRef, u128) {
    let (doc, text) = new_doc(1);
    control(fifo, b"enable\n");
    let start = Instant::now();
    for op in ops {
        let mut txn = doc.transact_mut();
        if op.kind == 0 {
            text.insert(&mut txn, op.pos_bytes, char_str(op.char_id));
        } else {
            text.remove_range(&mut txn, op.pos_bytes, op.width_bytes as u32);
        }
    }
    let ns = start.elapsed().as_nanos();
    control(fifo, b"disable\n");
    (doc, text, ns)
}

fn prepare_concurrent(ops: &[OpRec], check_utf16: bool) -> (Doc, TextRef, Vec<Update>, u64) {
    let (server, server_text) = new_doc(100);
    let seed_update = {
        let mut txn = server.transact_mut();
        server_text.insert(&mut txn, 0, "A|B|C|D|");
        txn.encode_state_as_update_v1(&StateVector::default())
    };
    let mut docs = Vec::with_capacity(4);
    let mut texts = Vec::with_capacity(4);
    let mut docs16 = Vec::with_capacity(4);
    let mut texts16 = Vec::with_capacity(4);
    for a in 0..4u64 {
        let (d, t) = new_doc(a + 1);
        {
            let mut txn = d.transact_mut();
            txn.apply_update(Update::decode_v1(&seed_update).unwrap())
                .unwrap();
        }
        docs.push(d);
        texts.push(t);
        if check_utf16 {
            let (d16, t16) = new_doc_utf16(a + 1);
            {
                let mut txn = d16.transact_mut();
                txn.apply_update(Update::decode_v1(&seed_update).unwrap())
                    .unwrap();
            }
            docs16.push(d16);
            texts16.push(t16);
        }
    }
    let mut updates = Vec::with_capacity(CONCURRENT_EDITS);
    let mut utf16_acc = 0xcbf2_9ce4_8422_2325u64;
    let mut query_count = 0usize;
    for op in ops {
        let who = op.author as usize;
        if op.kind == 2 {
            if check_utf16 {
                let s = texts[who].get_string(&docs[who].transact());
                let actual_utf16 = s[..op.pos_bytes as usize].encode_utf16().count() as u32;
                assert_eq!(actual_utf16, op.pos_utf16);
                let actual_scalars = s[..op.pos_bytes as usize].chars().count() as u32;
                assert_eq!(actual_scalars, op.pos_scalar);
                let total16 = texts16[who].len(&docs16[who].transact());
                assert_eq!(total16 as usize, s.encode_utf16().count());
            }
            utf16_acc = utf16_acc.wrapping_mul(0x100_0000_01b3)
                ^ ((op.pos_scalar as u64) << 32 | op.pos_utf16 as u64);
            query_count += 1;
        } else {
            let raw = {
                let mut txn = docs[who].transact_mut();
                if op.kind == 0 {
                    texts[who].insert(&mut txn, op.pos_bytes, char_str(op.char_id));
                } else {
                    texts[who].remove_range(&mut txn, op.pos_bytes, op.width_bytes as u32);
                }
                txn.encode_update_v1()
            };
            if check_utf16 {
                let mut txn = docs16[who].transact_mut();
                txn.apply_update(Update::decode_v1(&raw).unwrap()).unwrap();
            }
            updates.push(Update::decode_v1(&raw).unwrap());
        }
    }
    assert_eq!(updates.len(), CONCURRENT_EDITS);
    assert_eq!(query_count, UTF16_QUERIES);
    (server, server_text, updates, utf16_acc)
}

fn check_negative_cases(saved: &[u8], doc: &Doc, text: &TextRef) -> u64 {
    let mut mask = 0u64;
    let mut bit = 0u32;

    // 16 truncated snapshots (cut at 16 distinct lengths from 0 up to len-1)
    let n = saved.len();
    let cuts = [
        0,
        1,
        2,
        3,
        5,
        8,
        13,
        21,
        n / 16,
        n / 8,
        n / 4,
        n / 2,
        (n * 3) / 4,
        n - 17,
        n - 5,
        n - 1,
    ];
    for cut in cuts {
        if Update::decode_v1(&saved[..cut]).is_err() {
            mask |= 1u64 << bit;
        }
        bit += 1;
    }

    // 16 malformed/corrupted snapshots (unterminated varints / bogus block headers)
    for i in 0..16usize {
        let mut bad = vec![0x80u8 | (i as u8); 12 + i];
        if i >= 8 {
            bad.extend_from_slice(&saved[..saved.len().min(32)]);
            for b in bad.iter_mut().take(12) {
                *b = 0xff;
            }
        }
        if Update::decode_v1(&bad).is_err() {
            mask |= 1u64 << bit;
        }
        bit += 1;
    }

    // 16 out-of-bounds-start deletes + 16 out-of-bounds-overflow deletes
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let doc_bytes = text.len(&doc.transact());
    for i in 0..16u32 {
        let oob = doc_bytes + 1 + i * 7;
        let res = catch_unwind(AssertUnwindSafe(|| {
            let mut txn = doc.transact_mut();
            text.remove_range(&mut txn, oob, 1);
        }));
        if res.is_err() {
            mask |= 1u64 << bit;
        }
        bit += 1;
    }
    for i in 0..16u32 {
        let (d, t) = new_doc(500 + i as u64);
        {
            let mut txn = d.transact_mut();
            t.insert(&mut txn, 0, "hello");
        }
        let count = 2 + i * 3;
        let res = catch_unwind(AssertUnwindSafe(|| {
            let mut txn = d.transact_mut();
            t.remove_range(&mut txn, 4, count);
        }));
        if res.is_err() {
            mask |= 1u64 << bit;
        }
        bit += 1;
    }
    std::panic::set_hook(prev_hook);
    assert_eq!(bit, 64);
    assert_eq!(mask, u64::MAX, "negative mask={mask:#018x}");
    mask
}

fn verify(dir: &Path, trace: &Trace) {
    let (seq_doc, seq_text, _) = run_sequential(&trace.seq, None);
    let seq_str = seq_text.get_string(&seq_doc.transact());
    assert_eq!(seq_str.as_bytes(), trace.seq_expected.as_slice());
    assert_eq!(seq_str.chars().count() as u32, trace.seq_scalars);
    assert_eq!(seq_str.encode_utf16().count() as u32, trace.seq_utf16);

    let (server, server_text, updates, utf16_acc) = prepare_concurrent(&trace.conc, true);
    {
        let mut txn = server.transact_mut();
        for u in updates {
            txn.apply_update(u).unwrap();
        }
    }
    let conc_str = server_text.get_string(&server.transact());
    assert_eq!(conc_str.as_bytes(), trace.conc_expected.as_slice());
    assert_eq!(conc_str.chars().count() as u32, trace.conc_scalars);
    assert_eq!(conc_str.encode_utf16().count() as u32, trace.conc_utf16);

    // Snapshot round trips for both sequential and concurrent documents
    let seq_saved = seq_doc
        .transact()
        .encode_state_as_update_v1(&StateVector::default());
    let (seq_rt, seq_rt_text) = new_doc(201);
    {
        let mut txn = seq_rt.transact_mut();
        txn.apply_update(Update::decode_v1(&seq_saved).unwrap())
            .unwrap();
    }
    let seq_rt_str = seq_rt_text.get_string(&seq_rt.transact());
    assert_eq!(seq_rt_str, seq_str);

    let conc_saved = server
        .transact()
        .encode_state_as_update_v1(&StateVector::default());
    let (conc_rt, conc_rt_text) = new_doc(202);
    {
        let mut txn = conc_rt.transact_mut();
        txn.apply_update(Update::decode_v1(&conc_saved).unwrap())
            .unwrap();
    }
    let conc_rt_str = conc_rt_text.get_string(&conc_rt.transact());
    assert_eq!(conc_rt_str, conc_str);

    let neg_mask = check_negative_cases(&seq_saved, &seq_rt, &seq_rt_text);

    // Write canonical oracle output (must match hirsel.bin byte-for-byte)
    let mut out = Vec::with_capacity(seq_str.len() + conc_str.len() + 64);
    out.extend_from_slice(&(seq_str.len() as u32).to_le_bytes());
    out.extend_from_slice(&trace.seq_scalars.to_le_bytes());
    out.extend_from_slice(&trace.seq_utf16.to_le_bytes());
    out.extend_from_slice(seq_rt_str.as_bytes());
    out.extend_from_slice(&(conc_str.len() as u32).to_le_bytes());
    out.extend_from_slice(&trace.conc_scalars.to_le_bytes());
    out.extend_from_slice(&trace.conc_utf16.to_le_bytes());
    out.extend_from_slice(conc_rt_str.as_bytes());
    out.extend_from_slice(&utf16_acc.to_le_bytes());
    out.extend_from_slice(&neg_mask.to_le_bytes());

    fs::write(dir.join("peer.bin"), &out).unwrap();
    let digest = sha256(&out);
    println!(
        r#"{{"op":"verify","units":{},"digest":"{digest}","seq_bytes":{},"seq_utf16":{},"conc_bytes":{},"conc_utf16":{},"neg_mask":{neg_mask}}}"#,
        SEQ_OPS + CONCURRENT_EDITS,
        seq_str.len(),
        trace.seq_utf16,
        conc_str.len(),
        trace.conc_utf16
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let dir = Path::new(&args[1]);
    let op = args[2].as_str();
    let fifo = args.get(3).map(Path::new);
    if op == "generate" {
        corpus::generate(dir);
        return;
    }
    let trace = corpus::load(dir);
    match op {
        "verify" => verify(dir, &trace),
        "sequential" => {
            let (doc, text, ns) = run_sequential(&trace.seq, fifo);
            let s = text.get_string(&doc.transact());
            assert_eq!(s.as_bytes(), trace.seq_expected.as_slice());
            let digest = doc_digest(&s);
            println!(
                r#"{{"op":"sequential","units":{SEQ_OPS},"digest":"{digest}","kernel_ns":{ns}}}"#
            );
        }
        "remote-apply" => {
            let (server, server_text, updates, _) = prepare_concurrent(&trace.conc, false);
            control(fifo, b"enable\n");
            let start = Instant::now();
            {
                let mut txn = server.transact_mut();
                for u in updates {
                    txn.apply_update(u).unwrap();
                }
            }
            let ns = start.elapsed().as_nanos();
            control(fifo, b"disable\n");
            let s = server_text.get_string(&server.transact());
            assert_eq!(s.as_bytes(), trace.conc_expected.as_slice());
            let digest = doc_digest(&s);
            println!(
                r#"{{"op":"remote-apply","units":{CONCURRENT_EDITS},"digest":"{digest}","kernel_ns":{ns}}}"#
            );
        }
        "materialize" => {
            let (doc, text, _) = run_sequential(&trace.seq, None);
            let mut last = String::new();
            let mut acc = 0usize;
            control(fifo, b"enable\n");
            let start = Instant::now();
            {
                let txn = doc.transact();
                for _ in 0..MATERIALIZE_REPS {
                    let s = text.get_string(&txn);
                    acc = acc.wrapping_add(s.len());
                    last = black_box(s);
                }
            }
            let ns = start.elapsed().as_nanos();
            control(fifo, b"disable\n");
            black_box(acc);
            assert_eq!(last.as_bytes(), trace.seq_expected.as_slice());
            let digest = doc_digest(&last);
            println!(
                r#"{{"op":"materialize","units":{MATERIALIZE_REPS},"digest":"{digest}","kernel_ns":{ns}}}"#
            );
        }
        "snapshot-save" => {
            let (doc, _, _) = run_sequential(&trace.seq, None);
            let mut last = Vec::new();
            let mut acc = 0usize;
            control(fifo, b"enable\n");
            let start = Instant::now();
            {
                let txn = doc.transact();
                let sv = StateVector::default();
                for _ in 0..SNAPSHOT_SAVE_REPS {
                    let saved = txn.encode_state_as_update_v1(&sv);
                    acc = acc.wrapping_add(saved.len());
                    last = black_box(saved);
                }
            }
            let ns = start.elapsed().as_nanos();
            control(fifo, b"disable\n");
            black_box(acc);
            let (rt, rt_text) = new_doc(301);
            {
                let mut txn = rt.transact_mut();
                txn.apply_update(Update::decode_v1(&last).unwrap()).unwrap();
            }
            let s = rt_text.get_string(&rt.transact());
            assert_eq!(s.as_bytes(), trace.seq_expected.as_slice());
            let digest = doc_digest(&s);
            println!(
                r#"{{"op":"snapshot-save","units":{SNAPSHOT_SAVE_REPS},"digest":"{digest}","kernel_ns":{ns}}}"#
            );
        }
        "snapshot-load" => {
            let (doc, _, _) = run_sequential(&trace.seq, None);
            let saved = doc
                .transact()
                .encode_state_as_update_v1(&StateVector::default());
            let mut last_doc = None;
            let mut acc = 0u32;
            control(fifo, b"enable\n");
            let start = Instant::now();
            for i in 0..SNAPSHOT_LOAD_REPS {
                let (d, t) = new_doc(400 + i as u64);
                {
                    let mut txn = d.transact_mut();
                    txn.apply_update(Update::decode_v1(&saved).unwrap())
                        .unwrap();
                }
                acc = acc.wrapping_add(t.len(&d.transact()));
                last_doc = Some((d, t));
            }
            let ns = start.elapsed().as_nanos();
            control(fifo, b"disable\n");
            black_box(acc);
            let (d, t) = last_doc.unwrap();
            let s = t.get_string(&d.transact());
            assert_eq!(s.as_bytes(), trace.seq_expected.as_slice());
            let digest = doc_digest(&s);
            println!(
                r#"{{"op":"snapshot-load","units":{SNAPSHOT_LOAD_REPS},"digest":"{digest}","kernel_ns":{ns}}}"#
            );
        }
        other => panic!("unknown op {other}"),
    }
}
