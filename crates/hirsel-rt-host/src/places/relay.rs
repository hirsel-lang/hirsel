//! The launcher stream of a hosted Hub with classes (`split_hub_places`). The app's link
//! talks to the Runner's broker, which relays frames as bytes, and std carries no
//! descriptors. So rt-host holds the launcher stream itself and gives the Runner one end
//! of a pair. Runner → launcher bytes pass unread. Launcher → Runner frames are read with
//! `recvmsg`: a Tier 1 `80` answer's carrier is parked in the relay table for the app's
//! link to claim, before the answer's bytes go on; every other descriptor is closed.
use super::{carrier, link::Rights};
use hirsel_core_ids::launch::exchange::{self, Exchange, Message};
use std::{
    io::{Read, Write},
    net::Shutdown,
    os::{fd::OwnedFd, unix::net::UnixStream},
};

/// Bytes one read moves through the relay.
const CHUNK: usize = 1 << 16;

/// Start the relay for `pair` over the launcher stream; the Runner's end comes back,
/// nonblocking.
pub(super) fn start(upstream: OwnedFd, pair: u64) -> std::io::Result<OwnedFd> {
    let upstream = UnixStream::from(upstream);
    upstream.set_nonblocking(false)?;
    let (runner, ours) = crate::host::inherited::hub_places_pair()?;
    runner.set_nonblocking(true)?;
    let (up_in, up_out) = (ours.try_clone()?, upstream.try_clone()?);
    std::thread::Builder::new()
        .name("hirsel-places-up".into())
        .spawn(move || {
            copy(&up_in, &up_out);
            hang_up(&up_in, &up_out);
        })?;
    let down = Rights {
        stream: upstream,
        fds: Vec::new(),
    };
    std::thread::Builder::new()
        .name("hirsel-places-down".into())
        .spawn(move || {
            let mut down = down;
            let mut to = &ours;
            while relay_one(&mut down, &mut to, pair).is_some() {}
            hang_up(&ours, &down.stream);
        })?;
    Ok(runner.into())
}

fn hang_up(a: &UnixStream, b: &UnixStream) {
    let _ = a.shutdown(Shutdown::Both);
    let _ = b.shutdown(Shutdown::Both);
}

fn copy(mut from: &UnixStream, mut to: &UnixStream) {
    let mut buf = vec![0; CHUNK];
    loop {
        match from.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => {
                if to.write_all(&buf[..n]).is_err() {
                    return;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// Forward one launcher frame. A Tier 1 answer with one descriptor parks it for its
/// flight first; any other descriptor is closed. None ends the relay.
fn relay_one(from: &mut Rights, to: &mut &UnixStream, pair: u64) -> Option<()> {
    let mut word = [0; 8];
    from.read_exact(&mut word)?;
    let len = u64::from_le_bytes(word);
    if len == 0 {
        from.fds.clear();
        return to.write_all(&word).ok();
    }
    let mut op = [0];
    from.read_exact(&mut op)?;
    let answer = op[0] == exchange::ANSWER
        && exchange::max_body(exchange::ANSWER).is_some_and(|max| len <= max as u64);
    if answer {
        let mut body = vec![0; len as usize];
        body[0] = op[0];
        from.read_exact(&mut body[1..])?;
        let mut fds = std::mem::take(&mut from.fds);
        if let (Some(Exchange { id, message }), 1) = (Exchange::decode(&body), fds.len())
            && let Message::Answer([0, 2, registration @ ..]) = message
            && let Ok(registration) = <[u8; 8]>::try_from(registration)
            && let Some(fd) = fds.pop()
        {
            drop(carrier::relay_park(
                pair,
                id.get(),
                u64::from_le_bytes(registration),
                fd,
            ));
        }
        drop(fds);
        return carrier::write_frame_parts(to, &word, &body).ok();
    }
    let first = len.min(CHUNK as u64) as usize;
    let mut buf = vec![0; first];
    buf[0] = op[0];
    from.read_exact(&mut buf[1..])?;
    carrier::write_frame_parts(to, &word, &buf).ok()?;
    let mut left = len - first as u64;
    while left > 0 {
        let n = left.min(CHUNK as u64) as usize;
        from.read_exact(&mut buf[..n])?;
        to.write_all(&buf[..n]).ok()?;
        left -= n as u64;
    }
    from.fds.clear();
    Some(())
}
