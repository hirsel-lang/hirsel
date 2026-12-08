use super::{Answer, Completion, Instant, NonZeroU64, Outside, UnixStream, exchange, link};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

/// Answers reach their own callers in any order, and a cancelled call keeps its window
/// place until the peer answers it.
#[expect(
    clippy::unwrap_used,
    reason = "a unit check stops at the first broken exchange"
)]
pub fn check_numbered_exchanges() -> std::io::Result<()> {
    use exchange::{Exchange, Message, SourceWindow};
    use std::time::Duration;
    let (client, mut peer) = UnixStream::pair()?;
    let link = link::Link::start(client, SourceWindow::from_installed(2).unwrap())?;
    let far = Instant::now() + Duration::from_secs(60);
    let call = |arg: &[u8]| {
        let completion = Arc::new(Completion(Mutex::new((Some(Outside::begin()), None))));
        let issue = link::Issue {
            slot: 3,
            timeout_ms: 2500,
            target: exchange::Target::Hub,
            argument: arg,
            end: far,
        };
        let waiter = link::Waiter {
            completion: completion.clone(),
            token: 0,
        };
        (completion, link.issue(issue, waiter))
    };
    let frame = |peer: &mut UnixStream| -> std::io::Result<(u8, u64, Vec<u8>)> {
        let mut word = [0; 8];
        peer.read_exact(&mut word)?;
        let mut body = vec![0; u64::from_le_bytes(word) as usize];
        peer.read_exact(&mut body)?;
        let Some(decoded) = Exchange::decode(&body) else {
            return Err(std::io::ErrorKind::InvalidData.into());
        };
        let argument = match decoded.message {
            Message::Issue { argument, .. } => argument.to_vec(),
            _ => Vec::new(),
        };
        Ok((body[0], decoded.id.get(), argument))
    };
    let answer = |peer: &mut UnixStream, id: u64, reply: &[u8]| {
        let id = NonZeroU64::new(id).unwrap();
        let frame = Exchange {
            id,
            message: Message::Answer(reply),
        };
        peer.write_all(&frame.encode().unwrap())
    };
    let wait = |completion: &Completion| -> Option<Answer> {
        for _ in 0..500 {
            if let Some(answer) = completion.0.lock().unwrap().1.take() {
                return Some(answer);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    };
    let (first, one) = call(b"a");
    let (second, two) = call(b"b");
    assert_eq!(
        call(b"c").1,
        Err(10),
        "a call past the window was not refused"
    );
    assert_eq!((one.unwrap().get(), two.unwrap().get()), (1, 2));
    assert_eq!(frame(&mut peer)?, (exchange::HUB, 1, b"a".to_vec()));
    assert_eq!(frame(&mut peer)?, (exchange::HUB, 2, b"b".to_vec()));
    answer(&mut peer, 2, b"\x00B")?;
    answer(&mut peer, 1, b"\x00A")?;
    assert_eq!(wait(&second), Some((0, b"B".to_vec())));
    assert_eq!(wait(&first), Some((0, b"A".to_vec())));

    let (abandoned, three) = call(b"d");
    let three = three.unwrap();
    assert_eq!(frame(&mut peer)?, (exchange::HUB, 3, b"d".to_vec()));
    link.cancel(three);
    assert_eq!(frame(&mut peer)?, (exchange::CANCEL, 3, Vec::new()));
    let (fourth, four) = call(b"e");
    assert_eq!(four.unwrap().get(), 4);
    assert_eq!(
        call(b"f").1,
        Err(10),
        "a cancelled call left the window before its answer"
    );
    assert_eq!(frame(&mut peer)?, (exchange::HUB, 4, b"e".to_vec()));
    answer(&mut peer, 3, b"\x00late")?;
    answer(&mut peer, 4, b"\x05")?;
    assert_eq!(wait(&fourth), Some((5, Vec::new())));
    assert_eq!(
        abandoned.0.lock().unwrap().1,
        None,
        "a cancelled caller heard its answer"
    );
    let (_, five) = call(b"g");
    assert_eq!(five.unwrap().get(), 5, "an answer freed no window place");
    Ok(())
}
