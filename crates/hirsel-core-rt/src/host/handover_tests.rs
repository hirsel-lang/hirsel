use hirsel_core_ids::launch::{GrantKind, Metadata};
use hirsel_core_net::{
    GrantRule, LaunchBinding, LaunchParameter, LaunchPlan, MaskedGrant,
    handover_wire::{Frame::*, *},
};
use hirsel_rt_host::{
    entry::grants::*,
    host::handover::{Client, Error, abi::hirsel_core_host_handover_inspect},
    net::empty_buffer,
};
use std::os::{fd::AsFd, unix::net::UnixStream};

pub(super) fn refused(ctx: &mut hirsel_rt_kernel::Context, key: u64, listener: bool) {
    let mut out = empty_buffer();
    let mut bytes = [0u8; 47];
    out.data = bytes.as_mut_ptr();
    out.capacity = bytes.len();
    // SAFETY: the live loopback fixture owns the endpoint and both buffers.
    let result = unsafe {
        hirsel_core_host_handover_inspect(
            ctx,
            key,
            u8::from(listener),
            0,
            &empty_buffer(),
            &mut out,
            1,
        )
    };
    assert_eq!(result.value, Error::UnsupportedSocket as u64);
    assert_eq!(out.len, 0);
}

#[test]
fn handover_dedicated_grant_refuses_packed_entry() {
    let plan = LaunchPlan {
        parameters: vec![LaunchParameter {
            index: 0,
            name: "h".into(),
            binding: LaunchBinding::Masked {
                kind: MaskedGrant::Handover,
                granted: true,
            },
        }],
        net_rules: vec![],
        unix_roots: Default::default(),
        env_patterns: None,
        root_limit: 1 << 20,
        place_allowance: None,
        accepts_place_links: false,
        target: "test".into(),
    };
    let scope = ExecutionScope {
        workdir: std::fs::File::open(".").unwrap().into(),
        assets: None,
        args: vec![],
        launch: Metadata::source("test", 1, false),
        stdout: None,
        stderr: None,
        serving: None,
    };
    assert!(
        matches!(ExecutionGrants::open(&plan,scope),Err(ExecutionRefusal::Kind(k)) if k==GrantKind::Handover as u8)
    );
}

#[test]
fn handover_rejects_non_tcp_descriptors_before_prepared() {
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let (unix, _) = UnixStream::pair().unwrap();
    let (pipe, _) = std::io::pipe().unwrap();
    for fd in [udp.as_fd(), unix.as_fd(), pipe.as_fd()] {
        let (a, b) = UnixStream::pair().unwrap();
        let mut broker = Channel::new(a).unwrap();
        let mut child = Client::connect(b, true).unwrap();
        let check = || Ok(());
        broker
            .send(
                &DeliverBegin {
                    id: 7,
                    count: 1,
                    total_state_bytes: 0,
                },
                None,
                check,
            )
            .unwrap();
        broker
            .send(
                &DeliverItem {
                    id: 7,
                    seq: 0,
                    meta: HandoverSocketMeta {
                        origin: Origin::Accepted(8080),
                        options: Default::default(),
                        abandoned: false,
                    },
                    state: vec![],
                },
                Some(fd),
                check,
            )
            .unwrap();
        let rows = [GrantRule::parse("Listen 127.0.0.1/32 0-65535").unwrap()];
        assert!(matches!(
            child.claim(&rows, None, false, check),
            Err(Error::UnsupportedSocket)
        ));
        assert!(matches!(
            broker.receive(check).unwrap().0,
            ChildHello { .. }
        ));
        assert!(matches!(
            broker.receive(check).unwrap().0,
            ClaimStart { .. }
        ));
        assert!(matches!(
            broker.receive(check).unwrap().0,
            HandoverReject { id: 7, code: 4, .. }
        ));
    }
}

#[test]
fn listener_state_distinguishes_both_sides_of_a_connection() {
    use hirsel_rt_kernel::host::sys::listening;
    use std::os::fd::AsRawFd;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (accepted, _) = listener.accept().unwrap();
    let (journal, _peer) = UnixStream::pair().unwrap();
    assert!(listening(listener.as_raw_fd()).unwrap());
    for fd in [
        client.as_raw_fd(),
        accepted.as_raw_fd(),
        journal.as_raw_fd(),
    ] {
        assert!(!listening(fd).unwrap());
    }
    let (pipe, _) = std::io::pipe().unwrap();
    assert!(listening(pipe.as_raw_fd()).is_err());
}
