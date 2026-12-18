use super::parity::parity_laws;

pub(super) fn carriers() {
    let literal = r#"core v1
type t0 = scoped "Bytes" { data: seq u16 }
static d0 = align 2 hex 01020304
sig g0 = () -> ()
inst n0 = app@1/main/load [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
b0:
  live s0
  address a0
  carrier a0 static d0 len 2
  dead s0
  return
}
"#;
    let descriptor = literal
        .replace("seq u16", "seq u8")
        .replace(
            "address a0",
            "v0: ptr(descriptor g0) = descriptor f0, d0\n  address a0",
        )
        .replace("static d0 len 2", "descriptor_identity v0");
    let empty = literal.replace("static d0 len 2", "map_strong_empty");
    let block = literal
        .replace(
            "address a0",
            "v0: ptr(storage seq u8) = const 0x0\n  v1: u64 = const 0\n  address a0",
        )
        .replace("static d0 len 2", "block v0, v1, v1");
    let source = |from: &str, to: &str, op: &str| {
        format!(
            r#"core v1
type t0 = own "Input" {{ data: {from} }}
type t1 = scoped "Dest" {{ data: {to} }}
type t2 = own "Row" {{ n: u64, flag: bool }}
sig g0 = (&view t0) -> ()
inst n0 = app@1/main/select [] []
fn f0 = n0 g0 {{
  slot s0 = t1
  addr a0 = v0 : t0
  addr a1 = s0 : t1
b0(v0: ptr(place t0)):
  live s0
  address a0
  address a1
  v1: u64 = const 0
  carrier a1 {op}
  dead s0
  return
}}
"#
        )
    };
    let slice = |ty| source(ty, "view seq u8", "slice a0, v1, v1");
    let column = |field| {
        source(
            "columns t2",
            "view seq u64",
            &format!("column a0 field {field}"),
        )
    };
    let bad_length = "f0: b0: a0: carrier static length exceeds static d0";
    parity_laws(&[
        (&literal.replace("len 2", "len 3"), bad_length),
        (literal, ""),
        (
            &literal.replace("len 2", &format!("len {}", u64::MAX)),
            bad_length,
        ),
        (
            &literal.replace("seq u16", "map u64 u64"),
            "f0: b0: a0: carrier static requires a seq target",
        ),
        (
            &literal.replace("seq u16", "u64"),
            "f0: b0: a0: carrier target is not a carrier place",
        ),
        (
            &literal.replace("seq u16", "mut seq u16"),
            "f0: b0: a0: a region buffer requires a region block or an empty install",
        ),
        (
            &block,
            "f0: b0: v0: carrier block pointee does not match target a0",
        ),
        (
            &block.replace("v1: u64", "v1: u32"),
            "f0: b0: v1 is not Scalar(U64)",
        ),
        (
            &empty,
            "f0: b0: a0: carrier map_strong_empty requires a map target",
        ),
        (&empty.replace("seq u16", "map u64 u64"), ""),
        (&descriptor, ""),
        (
            &descriptor.replace("descriptor_identity", "descriptor_revision"),
            "",
        ),
        (
            &descriptor.replace("seq u8", "seq u16"),
            "f0: b0: a0: carrier descriptor requires seq u8",
        ),
        (
            &descriptor.replace(
                "ptr(descriptor g0) = descriptor f0, d0",
                "ptr(place u64) = const 0x0",
            ),
            "f0: b0: v0: carrier descriptor requires a descriptor pointer",
        ),
        (&slice("seq u8"), ""),
        (&slice("array 4 u8"), ""),
        (
            &slice("seq u16"),
            "f0: b0: a0: carrier slice source does not match target element type",
        ),
        (
            &slice("array 4 u16"),
            "f0: b0: a0: carrier slice source does not match target element type",
        ),
        (&column(0), ""),
        (
            &column(1),
            "f0: b0: a0: carrier column field 1 type does not match target",
        ),
        (&column(2), "f0: b0: a0: column field 2 out of range"),
        (
            &source("seq u64", "view seq u64", "column a0 field 0"),
            "f0: b0: a0: carrier column source is not a columns place",
        ),
        (&source("map u64 u64", "view seq u8", "map_groups a0"), ""),
        (
            &source("seq u8", "view seq u8", "map_groups a0"),
            "f0: b0: a0: carrier map_groups source is not a map place",
        ),
        (
            &source("map u64 u64", "view seq u16", "map_groups a0"),
            "f0: b0: a1: carrier map_groups requires seq u8",
        ),
        (
            &source("locator text", "view seq u8", "locator_window a0"),
            "",
        ),
        (
            &source("seq u8", "view seq u8", "locator_window a0"),
            "f0: b0: a0: locator_window requires a compact locator",
        ),
        (
            &source("locator text", "seq u8", "locator_window a0"),
            "f0: b0: a1: locator_window destination must be a read-only byte view",
        ),
        (&source("frozen_bytes", "view seq u8", "frozen_view a0"), ""),
        (
            &source("seq u8", "view seq u8", "frozen_view a0"),
            "f0: b0: a0: carrier frozen_view source is not a frozen_bytes place",
        ),
        (
            &source("frozen_bytes", "view seq u16", "frozen_view a0"),
            "f0: b0: a1: carrier frozen_view requires seq u8",
        ),
    ]);
}

pub(super) fn runtime_words() {
    let bad = r#"core v1
sig g0 = () -> ()
inst n0 = app@1/main/arity [] []
fn f0 = n0 g0 {
b0:
  call rt.ARG g0 ()
  return
}
"#;
    let state = r#"core v1
type t0 = scoped "State" { words: array 4 u64 }
pointee p0 = place t0
sig g0 = (borrow mut p0) -> ()
inst n0 = app@1/main/state [] []
fn f0 = n0 g0 {
b0(v0: ptr p0):
  call rt.map_hash_start g0 (v0)
  return
}
"#;
    let read = r#"core v1
pointee p0 = storage seq u8
sig g0 = (borrow view p0, u64) -> (u64)
inst n0 = app@1/main/data [] []
fn f0 = n0 g0 {
b0(v0: ptr p0, v1: u64):
  v2: u64 = call rt.map_hash_bytes g0 (v0, v1)
  return v2
}
"#;
    let carrier = r#"core v1
type t0 = scoped "Bytes" { data: view seq u8 }
pointee p0 = place t0
sig g0 = (borrow view p0) -> (bool)
inst n0 = app@1/main/output [] []
fn f0 = n0 g0 {
b0(v0: ptr p0):
  v1: bool = call rt.describe_emit g0 (v0)
  return v1
}
"#;
    let bind = r#"core v1
pointee p0 = descriptor g1
pointee p1 = pack g1
sig g0 = (borrow view p0) -> (own p1)
sig g1 = () -> ()
sig g2 = (u64) -> ()
inst n0 = app@1/main/pack [] []
fn f0 = n0 g0 {
b0(v0: ptr p0):
  v1: ptr p1 = call rt.code_bind g0 (v0)
  return v1
}
"#;
    let guest = r#"core v1
pointee p0 = place u64
sig g0 = (borrow mut p0, u32, u64) -> ()
inst n0 = app@1/main/store [] []
fn f0 = n0 g0 {
b0(v0: ptr p0, v1: u32, v2: u64):
  call rt.store_u64 g0 (v0, v1, v2)
  return
}
"#;
    let hash = "f0: b0: MapHashStart through another signature";
    let input = "f0: b0: MapHashBytes through another signature";
    let output = "f0: b0: DescribeEmit through another signature";
    let code = "f0: b0: CodeBind through another signature";
    let store = "f0: b0: GuestMemory(StoreU64) through another signature";
    parity_laws(&[
        (&state.replace("array 4", "array 3"), hash),
        (state, ""),
        (&state.replace("borrow mut", "borrow view"), hash),
        (&state.replace("array 4 u64", "seq u64"), hash),
        (&state.replace("array 4 u64", "array 32 u8"), ""),
        (read, ""),
        (&read.replace("storage seq u8", "place u64"), ""),
        (&read.replace("storage seq u8", "storage seq u16"), input),
        (&read.replace("borrow view", "borrow mut"), input),
        (carrier, ""),
        (&carrier.replace("view seq u8", "frozen_bytes"), ""),
        (&carrier.replace("view seq u8", "view seq u16"), output),
        (&carrier.replace("borrow view", "borrow mut"), output),
        (bind, ""),
        (&bind.replace("pack g1", "pack g2"), code),
        (&bind.replace("descriptor g1", "fn g1"), code),
        (guest, ""),
        (&guest.replace("borrow mut", "borrow view"), store),
        (&guest.replace("place u64", "place u32"), store),
        (
            &guest.replace("store_u64", "store_u32"),
            "f0: b0: GuestMemory(StoreU32) through another signature",
        ),
    ]);
    let cases: Vec<_> = [
        ("compare_bytes", "CompareBytes"),
        ("map_hash_bytes", "MapHashBytes"),
        ("map_strong_bytes", "MapStrongBytes"),
        ("map_place_bytes", "MapPlaceBytes"),
        ("map_hash_start", "MapHashStart"),
        ("map_strong_start", "MapStrongStart"),
        ("map_hash_add_word", "MapHashAddWord"),
        ("map_hash_add_bytes", "MapHashAddBytes"),
        ("map_hash_finish", "MapHashFinish"),
        ("sha1_blocks", "Sha1Blocks"),
        ("sha1_compress", "Sha1Compress"),
        ("sha256_blocks", "Sha256Blocks"),
        ("sha512_blocks", "Sha512Blocks"),
        ("xxh3_short", "Xxh3Short"),
        ("xxh3_stripes", "Xxh3Stripes"),
        ("xxh3_blocks", "Xxh3Blocks"),
        ("crc32", "Crc32"),
        ("crc32c", "Crc32c"),
        ("crc64nvme", "Crc64Nvme"),
        ("try_aes_round", "TryAesRound"),
        ("try_clmul", "TryClmul"),
        ("mldsa65_verify", "Mldsa65Verify"),
        ("argon2id", "Argon2id"),
        ("telemetry_emit", "TelemetryEmit"),
        ("telemetry_close", "TelemetryClose"),
        ("telemetry_drain", "TelemetryDrain"),
        ("args_get", "ArgsGet"),
        ("describe_emit", "DescribeEmit"),
        ("class_install_reply", "ClassInstallReply"),
        ("static_string", "StaticString"),
        ("static_frozen", "StaticFrozen"),
        ("code_bind", "CodeBind"),
        ("code_load", "CodeLoad"),
        ("code_share", "CodeShare"),
        ("code_slot_new", "CodeSlotNew"),
        ("code_activate", "CodeActivate"),
        ("code_dispatch_begin", "CodeDispatchBegin"),
        ("code_identity", "CodeIdentity"),
        ("code_revision", "CodeRevision"),
        ("guest_size", "GuestMemory(Size)"),
        ("guest_read", "GuestMemory(Read)"),
        ("guest_read_into", "GuestMemory(ReadInto)"),
        ("guest_write", "GuestMemory(Write)"),
        ("load_u32", "GuestMemory(LoadU32)"),
        ("load_u64", "GuestMemory(LoadU64)"),
        ("store_u32", "GuestMemory(StoreU32)"),
        ("store_u64", "GuestMemory(StoreU64)"),
        ("reserve_enter", "IsolateEnter { reserve: true }"),
        ("reserve_leave", "IsolateLeave { reserve: true }"),
        ("reserve_catch", "IsolateCatch { reserve: true }"),
        ("isolate_enter", "IsolateEnter { reserve: false }"),
        ("isolate_catch", "IsolateCatch { reserve: false }"),
    ]
    .into_iter()
    .map(|(op, name)| {
        (
            bad.replace("ARG", op),
            format!("f0: b0: {name} through another signature"),
        )
    })
    .collect();
    let inputs: Vec<_> = cases
        .iter()
        .map(|(s, e)| (s.as_str(), e.as_str()))
        .collect();
    parity_laws(&inputs);
}

pub(super) fn runtime_rows() {
    let bad = r#"core v1
type t0 = scoped "Item" { n: u64 }
sig g0 = () -> ()
inst n0 = app@1/main/test [] []
fn f0 = n0 g0 {
b0:
  call rt.ARG g0 ()
  return
}
"#;
    let receive = r#"core v1
type t0 = own "Item" { n: u64 }
sig g0 = (borrow view(token receiver)) -> ()
sig g1 = (borrow view(token receiver), &mut t0) -> (bool)
inst n0 = app@1/main/receive [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
b0(v0: ptr(token receiver)):
  live s0
  address a0
  v1: bool = call rt.receive[t0] g1 (v0, &a0)
  dead s0
  return
}
"#;
    let glue = r#"core v1
type t0 = scoped "Frame" { slots: array 4 u64 }
sig g0 = (&view t0) -> ()
inst n0 = app@1/main/glue [] []
fn f0 = n0 g0 {
  addr a0 = v0 : t0
b0(v0: ptr(place t0)):
  address a0
  call rt.glue_push[t0] g0 (&a0)
  return
}
"#;
    let capacity = r#"core v1
type t0 = own "Str" { data: seq u8 }
sig g0 = (u64) -> (u64)
inst n0 = app@1/main/capacity [] []
fn f0 = n0 g0 {
b0(v0: u64):
  v1: u64 = call rt.byte_capacity[t0] g0 (v0)
  return v1
}
"#;
    let too_large = "f0: b0: t0: glue worklist frame must be a scoped row of at most 32 bytes";
    let recv = "f0: b0: Receive { item: TypeId(0) } through another signature";
    let mut cases = vec![
        (glue.replace("array 4", "array 5"), too_large.to_string()),
        (glue.to_string(), String::new()),
        (glue.replace("scoped", "own"), too_large.to_string()),
        (
            glue.replace("&view", "&mut"),
            "f0: b0: GluePush { frame: TypeId(0) } through another signature".to_string(),
        ),
        (receive.to_string(), String::new()),
        (
            receive.replace("token receiver", "token sender"),
            recv.to_string(),
        ),
        (receive.replace("&mut", "&view"), recv.to_string()),
        (
            receive.replace("rt.receive", "rt.try_receive"),
            "f0: b0: TryReceive { item: TypeId(0) } through another signature".to_string(),
        ),
        (capacity.to_string(), String::new()),
    ];
    for (name, variant) in [
        ("channel_new", "ChannelNew"),
        ("send", "Send"),
        ("try_send", "TrySend"),
        ("receive", "Receive"),
        ("try_receive", "TryReceive"),
        ("receive_rec", "ReceiveRec"),
        ("receive_until", "ReceiveUntil"),
        ("conn_new", "ConnNew"),
        ("conn_send", "ConnSend"),
        ("conn_try_send", "ConnTrySend"),
        ("conn_receive", "ConnReceive"),
        ("conn_try_receive", "ConnTryReceive"),
        ("conn_receive_until", "ConnReceiveUntil"),
        ("posted_new", "PostedNew"),
        ("posted_publish", "PostedPublish"),
        ("posted_read", "PostedRead"),
        ("posted_read_if_newer", "PostedReadIfNewer"),
        ("shared_new", "SharedNew"),
        ("shared_share", "SharedShare"),
        ("shared_release", "SharedRelease"),
        ("latest_new", "LatestNew"),
        ("latest_read", "LatestRead"),
        ("latest_publish", "LatestPublish"),
        ("held_new", "HeldNew"),
        ("held_take", "HeldTake"),
        ("resource_origin", "ResourceOrigin"),
    ] {
        cases.push((
            bad.replace("ARG", &format!("{name}[t0]")),
            format!("f0: b0: {variant} {{ item: TypeId(0) }} through another signature"),
        ));
    }
    for (name, variant) in [
        ("glue_pop[t0]", "GluePop { frame: TypeId(0) }"),
        ("join[t0]", "Join { r: TypeId(0) }"),
        ("try_join[t0]", "TryJoin { r: TypeId(0) }"),
        ("join_rec[t0]", "Returnable(Join { r: TypeId(0) })"),
        (
            "conn_send_rec[t0]",
            "Returnable(ConnSend { item: TypeId(0) })",
        ),
        (
            "conn_receive_rec[t0]",
            "Returnable(ConnReceive { item: TypeId(0) })",
        ),
        ("frame_record[t0]", "FrameRecord(TypeId(0))"),
        ("byte_capacity[t0]", "ByteCapacity { carrier: TypeId(0) }"),
        ("launch_target[t0]", "LaunchTarget { view: TypeId(0) }"),
        ("serving_fields[t0]", "ServingFields { view: TypeId(0) }"),
        (
            "class_install_fields[t0]",
            "ClassInstallFields { view: TypeId(0) }",
        ),
        ("prepare_fields[t0]", "PrepareFields { view: TypeId(0) }"),
        (
            "staged_bindings[t0]",
            "StagedBindings { output: TypeId(0) }",
        ),
        (
            "installed_bindings[t0]",
            "InstalledBindings { output: TypeId(0) }",
        ),
        ("adopt_bindings[t0]", "AdoptBindings { output: TypeId(0) }"),
        (
            "runner_compute[t0,t0]",
            "RunnerCompute { output: TypeId(0), input: TypeId(0) }",
        ),
        (
            "runner_granted[t0,t0]",
            "RunnerGranted { output: TypeId(0), input: TypeId(0) }",
        ),
        (
            "runner_query[t0,t0,t0]",
            "RunnerQuery { output: TypeId(0), declarations: TypeId(0), input: TypeId(0) }",
        ),
        (
            "runner_transact_local[t0,t0,t0,t0]",
            "RunnerTransactLocal { output: TypeId(0), draft: TypeId(0), indexes: TypeId(0), input: TypeId(0) }",
        ),
        (
            "data_decode[t0,t0,t0]",
            "DataDecode { witness: TypeId(0), bytes: TypeId(0), output: TypeId(0) }",
        ),
        ("cause_value", "CauseValue"),
    ] {
        cases.push((
            bad.replace("ARG", name),
            format!("f0: b0: {variant} through another signature"),
        ));
    }
    let inputs: Vec<_> = cases
        .iter()
        .map(|(s, e)| (s.as_str(), e.as_str()))
        .collect();
    parity_laws(&inputs);
}

pub(super) fn competing_rows() {
    // All three type rows are reachable. The middle row is both a
    // duplicate and the predecessor named by the third row.
    let rows = r#"core v1
type t0 = own "Cell" { a: u8 }
type t1 = own "Cell" { b: u16 }
type t2 = own "Cell" { c: u32 }
sig g0 = () -> ()
inst n0 = app@1/main/check [] []
fn f0 = n0 g0 {
  slot s0 = t0
  slot s1 = t1
  slot s2 = t2
b0:
  live s0
  live s1
  live s2
  dead s2
  dead s1
  dead s0
  return
}
"#;
    let ordinary = r#"core v1
static d0 = align 1 hex 01
pointee p0 = static d0
sig g0 = (borrow view p0) -> ()
inst n0 = app@1/main/check [] []
fn f0 = n0 g0 {
b0(v0: ptr p0):
  return
}
"#;
    let runtime = r#"core v1
static d0 = align 1 hex 01
sig g0 = () -> ()
sig g1 = (borrow view(static d0), u64) -> (own(storage seq u8), u64)
inst n0 = app@1/main/check [] []
fn f0 = n0 g0 {
b0:
  v0: ptr(static d0) = static d0
  v1: u64 = const 1
  v2: ptr(storage seq u8), v3: u64 = call rt.static_string g1 (v0, v1)
  return
}
"#;
    let mixed = runtime
        .replace("fn f0", "inst n1 = app@1/main/other [] []\nfn f0")
        .replace(
            "  return",
            "  v4: ptr(storage seq u8), v5: u64 = call f1 g1 (v0, v1)\n  return",
        )
        + "fn f1 = n1 g1 extern\n";
    let static_error = "g0: static pointee p0 is not allowed in a signature";
    let conflict = ordinary
        .replace("sig g0", "pointee p1 = writer indexed text\nsig g0")
        .replace("view p0)", "view p0, own p1)");
    let duplicates = "duplicate closed type rows: t0/t1 Cell; t1/t2 Cell";
    parity_laws(&[
        (rows, duplicates),
        (&rows.replace("Cell", "Cell$0"), ""),
        (
            &rows.replace("Cell\" { b", "Other\" { b"),
            "duplicate closed type rows: t0/t2 Cell",
        ),
        (&rows.replace("() -> ()", "(u64) -> ()"), duplicates),
        (ordinary, static_error),
        (
            &ordinary.replace("borrow view p0", "&mut ptr p0"),
            static_error,
        ),
        (&ordinary.replace("borrow view p0", "own p0"), static_error),
        (
            &ordinary.replace("(borrow view p0) -> ()", "() -> (borrow p0)"),
            static_error,
        ),
        (
            &ordinary.replace("(borrow view p0) -> ()", "() -> (own p0)"),
            static_error,
        ),
        (&conflict, static_error),
        (
            &conflict.replace("view p0, own p1", "view p1, own p0"),
            "g0: writer parameter 0 requires exactly one region witness",
        ),
        (runtime, ""),
        (
            &mixed,
            "g1: static pointee p0 is not allowed in a signature",
        ),
    ]);
}
