use super::{
    Binding, DENIED, ENSURE_FROM, INSPECT, INTENT_IN_DOUBT, Slot, UPGRADE, hirsel_core_places_call,
    wire_check::{empty_buf, nop_diag, sync_provider, view},
};
use hirsel_core_ids::launch::{
    GrantKind,
    exchange::{self, Exchange, Message},
};
use hirsel_rt_kernel::{
    entry::Grant, process::Config, provider::IoError, tasks::SchedulerProvider,
};
use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
};

fn field(frame: &mut Vec<u8>, value: &[u8]) {
    frame.extend((value.len() as u64).to_le_bytes());
    frame.extend(value);
}

fn receive(peer: &mut UnixStream) -> io::Result<Vec<u8>> {
    let mut size = [0; 8];
    peer.read_exact(&mut size)?;
    let mut frame = vec![0; u64::from_le_bytes(size) as usize];
    peer.read_exact(&mut frame)?;
    Ok(frame)
}

pub(super) fn check_intents() -> io::Result<()> {
    let mut prefix = vec![41];
    prefix.extend([b'c'; 41]);
    let mut key = prefix.clone();
    key.extend([1, b'x']);
    let mut dst = prefix.clone();
    dst.extend([1, b'y']);
    let mut other = key.clone();
    other[2] = b'd';
    let mut upgrade = vec![UPGRADE];
    field(&mut upgrade, &key);
    field(&mut upgrade, b"source");
    upgrade.extend(3u64.to_le_bytes());
    field(&mut upgrade, &[9; 16]);
    field(&mut upgrade, &[0; 9]);
    let fork = |destination: &[u8], source: &[u8]| {
        let mut frame = vec![ENSURE_FROM];
        field(&mut frame, destination);
        field(&mut frame, b"");
        field(&mut frame, source);
        field(&mut frame, b"source");
        frame.push(0);
        field(&mut frame, &[8; 16]);
        frame
    };
    let (client, mut peer) = UnixStream::pair()?;
    let mut binding = Binding::start(
        client,
        vec![
            (3, Slot::Called(Some(prefix.clone().into()))),
            (4, Slot::Manager),
        ],
        false,
        exchange::SourceWindow::DEFAULT,
        None,
    )
    .map_err(io::Error::other)?;
    binding.places[1].templates.push(vec![7; 32]);
    let provider = sync_provider();
    let grants: Vec<_> = binding
        .places
        .iter()
        .map(|d| Grant {
            kind: GrantKind::Places as u8,
            provider: &raw const provider,
            handle: d.handle(),
            terminal: false,
        })
        .collect();
    let config = Config {
        root_limit: 1 << 20,
        args: std::ptr::null(),
        args_len: 0,
        grants: std::ptr::null(),
        grants_len: 0,
        provider: &raw const provider,
        state: std::ptr::null_mut(),
        diagnostic: nop_diag,
        describe: None,
        scheduler: SchedulerProvider::default(),
        stop_fd: -1,
        capabilities: grants.as_ptr(),
        capabilities_len: grants.len(),
        close_grants: None,
        launch: std::ptr::null(),
        describe_output: None,
    };
    let mut context = hirsel_rt_kernel::context::new(1 << 20);
    context.run = &raw const config;
    let mut call = |cap, request: &[u8]| {
        let mut out = empty_buf();
        let input = view(request);
        let result = unsafe {
            hirsel_core_places_call(&raw mut context, cap, &raw const input, &raw mut out, 0)
        };
        assert_eq!(result.status, 0);
        assert_eq!(result.error, IoError::OK);
        assert_eq!(out.len, 0);
        result.value
    };
    let valid = fork(&dst, &key);
    let mut expected = Vec::new();
    expected.extend((prefix.len() as u32).to_le_bytes());
    expected.extend(prefix);
    expected.extend(0u32.to_le_bytes());
    expected.extend(2u32.to_le_bytes());
    expected.extend((valid.len() as u32).to_le_bytes());
    expected.extend(&valid);
    let mut manager = upgrade.clone();
    manager.extend(4u64.to_le_bytes());
    manager.extend(0u64.to_le_bytes());
    manager.extend(1u64.to_le_bytes());
    field(&mut manager, &[7; 32]);
    manager.push(0);
    let server = std::thread::spawn(move || -> io::Result<()> {
        let frame = receive(&mut peer)?;
        let Some(Exchange {
            id,
            message:
                Message::Issue {
                    slot: 3,
                    target: exchange::Target::Hub,
                    argument,
                    ..
                },
        }) = Exchange::decode(&frame)
        else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        assert_eq!(argument, expected);
        let reply = Exchange {
            id,
            message: Message::Answer(&[24]),
        }
        .encode()
        .ok_or(io::ErrorKind::InvalidData)?;
        peer.write_all(&reply)?;
        assert_eq!(receive(&mut peer)?, manager);
        Ok(())
    });
    let mut inspect = vec![INSPECT];
    field(&mut inspect, &other);
    assert_eq!(call(1, &inspect), DENIED);
    assert_eq!(call(1, &fork(&dst, &other)), DENIED);
    assert_eq!(call(1, &fork(&other, &key)), DENIED);
    assert_eq!(call(1, &valid[..valid.len() - 1]), DENIED);
    assert_eq!(call(2, &upgrade[..upgrade.len() - 1]), DENIED);
    assert_eq!(call(1, &valid), u64::from(INTENT_IN_DOUBT));
    assert_eq!(call(2, &upgrade), u64::from(INTENT_IN_DOUBT));
    assert_eq!(call(2, &upgrade), u64::from(super::UNAVAILABLE));
    server
        .join()
        .map_err(|_| io::Error::other("unexpected management frame"))?
}
