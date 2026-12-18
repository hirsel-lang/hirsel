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
