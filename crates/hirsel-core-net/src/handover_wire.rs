//! Private handover protocol. A descriptor accompanies the first length byte of
//! an item. Receivers never read ahead across a frame boundary.
use crate::tcp_options::{TcpOptions, TcpOptionsAbi, validate_tcp_options};
use std::io::{self, Read};
use std::net::{IpAddr, SocketAddr};

#[path = "host/handover.rs"]
mod channel;
pub use channel::{Channel, fd_headroom};

pub const HANDOVER_WIRE_V1: u16 = 1;
pub const TCP_OPTION_LAYOUT_V1: u16 = 1;
pub(crate) const MAX_HANDOVER_FRAME: usize = 128 * 1024;
pub const MAX_SOCKETS: u32 = 4096;
pub const MAX_SOCKET_STATE: u32 = 64 * 1024;
pub const MAX_TOTAL_STATE: u64 = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    Accepted(u16),
    Connected(SocketAddr),
    Listener(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HandoverSocketMeta {
    pub origin: Origin,
    pub options: TcpOptions,
    pub abandoned: bool,
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

trait Field: Sized {
    fn put(&self, out: &mut Vec<u8>);
    fn get(input: &mut &[u8]) -> io::Result<Self>;
}

macro_rules! numbers {
    ($($t:ty),*) => {$(
        impl Field for $t {
            fn put(&self, out: &mut Vec<u8>) { out.extend_from_slice(&self.to_le_bytes()); }
            fn get(input: &mut &[u8]) -> io::Result<Self> {
                let mut b = [0; size_of::<Self>()];
                input.read_exact(&mut b)?;
                Ok(Self::from_le_bytes(b))
            }
        }
    )*};
}
numbers!(u8, u16, u32, u64, u128);

// Variable-size fields are always last and occupy the remainder of the frame.
impl Field for Vec<u8> {
    fn put(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self);
    }
    fn get(input: &mut &[u8]) -> io::Result<Self> {
        Ok(std::mem::take(input).to_vec())
    }
}
impl Field for String {
    fn put(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self.as_bytes());
    }
    fn get(input: &mut &[u8]) -> io::Result<Self> {
        String::from_utf8(<Vec<u8> as Field>::get(input)?).map_err(|_| invalid())
    }
}

impl Field for HandoverSocketMeta {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(u8::from(matches!(self.origin, Origin::Listener(_))));
        match self.origin {
            Origin::Accepted(port) => {
                out.push(0);
                port.put(out);
            }
            Origin::Connected(addr) => {
                out.push(1);
                match addr.ip() {
                    IpAddr::V4(a) => {
                        out.push(4);
                        u32::from(a).put(out);
                    }
                    IpAddr::V6(a) => {
                        out.push(6);
                        u128::from(a).put(out);
                    }
                }
                addr.port().put(out);
            }
            Origin::Listener(port) => {
                out.push(2);
                port.put(out);
            }
        }
        // Never serialize the Clock capability in word five.
        for word in &TcpOptionsAbi::encode(&self.options, 0).words[..5] {
            word.put(out);
        }
        out.push(u8::from(self.abandoned));
    }
    fn get(input: &mut &[u8]) -> io::Result<Self> {
        let origin = match (u8::get(input)?, u8::get(input)?) {
            (0, 0) => Origin::Accepted(u16::get(input)?),
            (0, 1) => {
                let ip = match u8::get(input)? {
                    4 => IpAddr::V4(u32::get(input)?.into()),
                    6 => IpAddr::V6(u128::get(input)?.into()),
                    _ => return Err(invalid()),
                };
                Origin::Connected(SocketAddr::new(ip, u16::get(input)?))
            }
            (1, 2) => Origin::Listener(u16::get(input)?),
            _ => return Err(invalid()),
        };
        let mut abi = TcpOptionsAbi::default();
        for word in &mut abi.words[..5] {
            *word = u64::get(input)?;
        }
        let (options, _) = abi.decode().ok_or_else(invalid)?;
        if !validate_tcp_options(&options) || TcpOptionsAbi::encode(&options, 0) != abi {
            return Err(invalid());
        }
        let abandoned = match u8::get(input)? {
            0 => false,
            1 => true,
            _ => return Err(invalid()),
        };
        Ok(Self {
            origin,
            options,
            abandoned,
        })
    }
}

macro_rules! frames {
    ($($tag:literal => $name:ident { $($f:ident : $ty:ty),* }),* $(,)?) => {
        #[derive(Clone,Debug,Eq,PartialEq)]
        pub enum Frame {$($name {$($f:$ty),*}),*}
        impl Frame {
            pub fn encode(&self) -> io::Result<Vec<u8>> {
                let mut out = vec![0;4];
                HANDOVER_WIRE_V1.put(&mut out);
                match self {$(Self::$name {$($f),*} => {
                    out.push($tag);
                    $($f.put(&mut out);)*
                }),*}
                let len = out.len()-4;
                if len > MAX_HANDOVER_FRAME {return Err(invalid());}
                out[..4].copy_from_slice(&(len as u32).to_le_bytes());
                Ok(out)
            }
            pub fn decode(mut body: &[u8]) -> io::Result<Self> {
                if body.len() > MAX_HANDOVER_FRAME || u16::get(&mut body)? != HANDOVER_WIRE_V1 {return Err(invalid());}
                let frame = match u8::get(&mut body)? {
                    $($tag => Self::$name {$($f: <$ty as Field>::get(&mut body)?),*},)*
                    _ => return Err(invalid()),
                };
                if !body.is_empty() {return Err(invalid());}
                Ok(frame)
            }
        }
    }
}

frames! {
    1 => ChildHello {wire_version:u16, tcp_option_layout_version:u16, fd_headroom:u32},
    2 => HandoverRequest {id:u64, deadline_ms:u64, max_sockets:u32, max_socket_state_bytes:u32, max_total_state_bytes:u64},
    3 => OfferDecline {id:u64, reason:String},
    4 => OfferBegin {id:u64, count:u32, total_state_bytes:u64},
    5 => OfferGo {id:u64},
    6 => OfferItem {id:u64, seq:u32, meta:HandoverSocketMeta, state:Vec<u8>},
    7 => OfferEnd {id:u64},
    8 => HandoverCommit {id:u64},
    9 => HandoverFenced {id:u64},
    10 => HandoverAbort {id:u64, reason_tag:u8, detail:String},
    11 => ClaimStart {fd_headroom:u32},
    12 => DeliverEmpty {},
    13 => DeliverBegin {id:u64, count:u32, total_state_bytes:u64},
    14 => DeliverItem {id:u64, seq:u32, meta:HandoverSocketMeta, state:Vec<u8>},
    15 => DeliverEnd {id:u64},
    16 => HandoverPrepared {id:u64},
    17 => HandoverReject {id:u64, code:u8, detail:String},
    18 => HandoverActivate {id:u64},
}

impl Frame {
    fn carries_fd(&self) -> bool {
        matches!(self, Self::OfferItem { .. } | Self::DeliverItem { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        os::{fd::AsFd, unix::net::UnixStream},
    };
    #[test]
    fn handover_strict_envelope_and_descriptor_slot() {
        let hello = Frame::ChildHello {
            wire_version: 1,
            tcp_option_layout_version: 1,
            fd_headroom: 257,
        };
        assert_eq!(
            hello.encode().unwrap(),
            [11, 0, 0, 0, 1, 0, 1, 1, 0, 1, 0, 1, 1, 0, 0]
        );
        for bad in [
            &[2, 0, 12][..],
            &[1, 0, 0],
            &[1, 0, 19],
            &[1, 0, 12, 0],
            &[1, 0, 17],
        ] {
            assert!(Frame::decode(bad).is_err());
        }
        let (mut writer, reader) = UnixStream::pair().unwrap();
        let mut channel = Channel::new(reader).unwrap();
        let item = Frame::DeliverItem {
            id: 1,
            seq: 0,
            meta: HandoverSocketMeta {
                origin: Origin::Accepted(8080),
                options: TcpOptions::default(),
                abandoned: false,
            },
            state: vec![0; 64],
        };
        assert!(channel.send(&item, None, || Ok(())).is_err());
        assert!(
            channel
                .send(&hello, Some(writer.as_fd()), || Ok(()))
                .is_err()
        );
        let bytes = item.encode().unwrap();
        writer.write_all(&bytes[..3]).unwrap();
        assert!(channel.try_receive().unwrap().is_none());
        writer.write_all(&bytes[3..]).unwrap();
        assert_eq!(
            channel.try_receive().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert!(writer.write_all(&bytes).is_err());
    }
}
