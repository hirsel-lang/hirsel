use super::parity::parity_laws;
use hirsel_core_ir::HostOp;

pub(super) fn host_calls() {
    let clock = r#"core v1
sig g0 = () -> ()
sig g1 = (u64) -> (u64)
inst n0 = app@1/main/time [] []
fn f0 = n0 g0 {
b0:
  v0: u64 = const 1
  v1: u64 = call rt.host_wall_ms g1 (v0)
  return
}
"#;
    let read = r#"core v1
type t0 = own "Buffer" { data: seq u8 }
sig g0 = (borrow view(place t0)) -> ()
sig g1 = (u64, borrow view(place t0)) -> (u64, u8, u32, u64)
inst n0 = app@1/main/read [] []
fn f0 = n0 g0 {
b0(v0: ptr(place t0)):
  v1: u64 = const 0
  v2: u64, v3: u8, v4: u32, v5: u64 = call rt.host_read g1 (v1, v0)
  return
}
"#;
    let tcp = read
        .replace("host_read", "net_tcp_options")
        .replace("borrow view", "borrow mut")
        .replace("seq u8", "array 48 u8");
    let plain = read
        .replace("host_read", "host_shared_hints")
        .replace("seq u8", "seq u64");
    let receipt = read
        .replace("host_read", "host_read_rec")
        .replace("g0 = (", "g0 = (borrow mut(place u64), ")
        .replace("g1 = (", "g1 = (borrow mut(place u64), ")
        .replace("b0(v0:", "b0(v6: ptr(place u64), v0:")
        .replace("g1 (v1", "g1 (v6, v1");
    let wrong = "f0: b0: Host(Read) through another signature";
    let size = "f0: b0: Host(TcpOptions) through another signature";
    parity_laws(&[
        (&read.replace("seq u8", "seq u16"), wrong),
        (read, ""),
        (&read.replace("borrow view", "borrow mut"), wrong),
        (&read.replace("u32", "u64"), wrong),
        (clock, ""),
        (
            &clock.replace("u64", "u32"),
            "f0: b0: Host(WallMs) through another signature",
        ),
        (&tcp, ""),
        (&tcp.replace("48", "47"), size),
        (&tcp.replace("borrow mut", "borrow view"), size),
        (&plain, ""),
        (
            &plain.replace("seq u64", "seq seq u8"),
            "f0: b0: Host(SharedHints) through another signature",
        ),
        (&receipt, ""),
        (
            &receipt.replace("borrow mut", "borrow view"),
            "f0: b0: Returnable(Host(Read)) through another signature",
        ),
    ]);

    // No host operation accepts () -> (). Exercise each wire tag,
    // including the wide ones, without executing any of these calls.
    for group in HostOp::ALL.chunks(64) {
        let cases: Vec<_> = group.iter().map(|op| {
            let name = op.name();
            (format!("core v1\nsig g0 = () -> ()\ninst n0 = app@1/main/call [] []\nfn f0 = n0 g0 {{\nb0:\n  call rt.{name} g0 ()\n  return\n}}\n"),
             format!("f0: b0: Host({op:?}) through another signature"))
        }).collect();
        let inputs: Vec<_> = cases
            .iter()
            .map(|(s, e)| (s.as_str(), e.as_str()))
            .collect();
        parity_laws(&inputs);
    }
}

pub(super) fn spawn_and_flow() {
    // The function pointer parameter is itself part of the call contract.
    let spawn = r#"core v1
type t0 = own "Work" { n: u64 }
sig g0 = (&take t0, borrow view(fn g1)) -> ()
sig g1 = (borrow view(token env), &take t0) -> () dest t0
sig g2 = (u64, &take t0, borrow view(fn g1), u64) -> (own(token task), u64)
inst n0 = app@1/main/start [] []
fn f0 = n0 g0 {
  addr a0 = v0 : t0
b0(v0: ptr(place t0), v1: ptr(fn g1)):
  address a0
  v2: u64 = const 16
  v3: ptr(token task), v4: u64 = call rt.spawn[t0,t0] g2 (v2, &a0, v1, v2)
  return
}
"#;
    let unit = spawn
        .replace("spawn[", "spawn_unit[")
        .replace("task), u64)", "task), u64, u64)")
        .replace("v4: u64 = call", "v4: u64, v5: u64 = call");
    let on = unit
        .replace("spawn_unit[", "spawn_unit_on[")
        .replace("g1)) -> ()", "g1), borrow view(token cores)) -> ()")
        .replace("g1), u64) ->", "g1), u64, borrow view(token cores)) ->")
        .replace("ptr(fn g1)):", "ptr(fn g1), v6: ptr(token cores)):")
        .replace("v1, v2)", "v1, v2, v6)");
    let transfer = spawn
        .replace("borrow view(token env), ", "")
        .replace(
            "(u64, &take t0, borrow view(fn g1), u64) -> (own(token task), u64)",
            "(&take t0, borrow view(fn g1), u8) -> (bool)",
        )
        .replace("v2: u64", "v2: u8")
        .replace(
            "v3: ptr(token task), v4: u64 = call rt.spawn",
            "v3: bool = call rt.transfer",
        )
        .replace("g2 (v2, &a0", "g2 (&a0");
    let carried = spawn
        .replace("\"Work\" {", "\"Work\" value u64 {")
        .replace("&take t0) -> () dest t0", "u64) -> (u64)");
    let nothing = spawn
        .replace("\"Work\" { n: u64 }", "\"Work\" nothing { }")
        .replace("env), &take t0) -> () dest t0", "env)) -> ()");
    let flow = r#"core v1
type t0 = scoped "Record" { n: u32, active: bool }
sig g0 = (borrow view(token flow), borrow view(place t0), borrow mut(place t0)) -> ()
inst n0 = app@1/main/flow [] []
fn f0 = n0 g0 {
b0(v0: ptr(token flow), v1: ptr(place t0), v2: ptr(place t0)):
  call rt.flow_new g0 (v0, v1, v2)
  return
}
"#;
    let wrong = "f0: b0: Spawn { x: TypeId(0), r: TypeId(0) } through another signature";
    let record = "f0: b0: Flow(New) through another signature";
    parity_laws(&[
        (&spawn.replace("token env", "token task"), wrong),
        (spawn, ""),
        (
            &spawn.replace("borrow view(token env)", "borrow mut(token env)"),
            wrong,
        ),
        (
            &spawn.replace(", &take t0) -> () dest", ", &view t0) -> () dest"),
            wrong,
        ),
        (&spawn.replace(" dest t0", ""), wrong),
        (&carried, ""),
        (&carried.replace("u64) -> (u64)", "u64) -> (u32)"), wrong),
        (&nothing, ""),
        (&nothing.replace("env)) -> ()", "env), u64) -> ()"), wrong),
        (&unit, ""),
        (
            &unit.replace("token env", "token task"),
            "f0: b0: SpawnUnit { x: TypeId(0), r: TypeId(0) } through another signature",
        ),
        (&on, ""),
        (
            &on.replace("token cores", "token sender"),
            "f0: b0: SpawnUnitOn { x: TypeId(0), r: TypeId(0) } through another signature",
        ),
        (&transfer, ""),
        (
            &transfer.replace("g1 = (", "g1 = (borrow view(token env), "),
            "f0: b0: Transfer { x: TypeId(0), r: TypeId(0) } through another signature",
        ),
        (flow, ""),
        (&flow.replace("scoped", "own"), record),
        (&flow.replace("active: bool", "active: array 1 u8"), record),
        (&flow.replace("active: bool", "active: flow"), ""),
        (&flow.replace("active: bool", "active: sender"), record),
        (&flow.replace("borrow mut", "borrow view"), record),
        (&flow.replace("token flow", "token task"), record),
    ]);
}
