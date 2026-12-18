use super::{
    AssetFile, ClassCount, ClassLine, ClassRollout, DeploymentApproval, DeploymentDependency,
    DeploymentMember, DeploymentReceipt, DeploymentRollbackMember, EntryLine, FrontName,
    LifecycleEvent, NodeAssignment, NodeReservation, Workload,
};
use crate::launcher::session::{Reader, Wire, Writer, get_roots, malformed, put_roots};
use hirsel_config_schema::pkg_v1::{EdgeField, EdgePeer, EdgePolicy, EdgeRate, Exposure};
use std::io;

impl Wire for bool {
    fn put(&self, w: &mut Writer) {
        w.bool(*self);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        r.bool()
    }
}

impl Wire for u8 {
    fn put(&self, w: &mut Writer) {
        w.0.push(*self);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        r.u8()
    }
}

impl Wire for u32 {
    fn put(&self, w: &mut Writer) {
        w.u32(*self);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        r.u32()
    }
}

impl Wire for u64 {
    fn put(&self, w: &mut Writer) {
        w.u64(*self);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        r.u64()
    }
}

impl Wire for String {
    fn put(&self, w: &mut Writer) {
        w.bytes(self.as_bytes());
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        r.string()
    }
}

impl Wire for Vec<u8> {
    fn put(&self, w: &mut Writer) {
        w.bytes(self);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        r.bytes()
    }
}

impl Wire for Vec<String> {
    fn put(&self, w: &mut Writer) {
        w.strings(self);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        r.strings()
    }
}

impl Wire for Vec<EdgePolicy> {
    fn put(&self, w: &mut Writer) {
        type Encoder = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;
        static ENCODE: std::sync::LazyLock<Box<Encoder>> = std::sync::LazyLock::new(|| {
            Box::new(
                hirsel_core_eval::validate::prepare_program(
                    "hirsel.edge-policy.v1",
                    include_bytes!(concat!("../../edge-policy.", "ir")),
                    include_bytes!(concat!("../../edge-policy.", "digest")),
                )
                .expect("sealed edge policy encoder"),
            )
        });
        let input = hirsel_core_ids::encoding::encode_fixed(self).expect("edge policy fields");
        let bytes = ENCODE(input).expect("operator edge policy");
        w.0.extend_from_slice(&bytes);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        (0..r.u32()?)
            .map(|_| {
                Ok(EdgePolicy {
                    prefix: r.option(Reader::string)?,
                    exposure: Exposure::get(r)?,
                    methods: r.strings()?,
                    allow_query: r.bool()?,
                    trusted_peer: r.option(EdgePeer::get)?,
                    rate: r.option(EdgeRate::get)?,
                    concurrent_max: r.option(Reader::u64)?,
                    body_max: r.option(Reader::u64)?,
                    body_timeout_ms: r.option(Reader::u64)?,
                    headers: (0..r.u32()?)
                        .map(|_| {
                            Ok(EdgeField {
                                name: r.string()?,
                                value: r.string()?,
                            })
                        })
                        .collect::<io::Result<_>>()?,
                    strip_cookie: r.bool()?,
                })
            })
            .collect()
    }
}

macro_rules! list {
    ($element:ty) => {
        impl Wire for Vec<$element> {
            fn put(&self, w: &mut Writer) {
                w.len(self.len());
                for entry in self {
                    entry.put(w);
                }
            }

            fn get(r: &mut Reader<'_>) -> io::Result<Self> {
                (0..r.u32()?).map(|_| <$element>::get(r)).collect()
            }
        }
    };
}
list!(u64);
list!(super::Front);
list!(EntryLine);
list!(FrontName);
list!(Vec<u8>);
list!(NodeReservation);
list!(NodeAssignment);
list!(super::ReaderGeneration);
list!(super::ExecutionAdmission);
list!(ClassCount);
list!(ClassLine);
list!(super::CeilingBinding);
list!(ClassRollout);
list!(AssetFile);
list!(super::Owing);
list!((crate::launcher::session::AwakeWhy, u64));

macro_rules! bounded_list {
    ($element:ty, $limit:expr) => {
        impl Wire for Vec<$element> {
            fn put(&self, w: &mut Writer) {
                w.len(self.len());
                for entry in self {
                    entry.put(w);
                }
            }

            fn get(r: &mut Reader<'_>) -> io::Result<Self> {
                let len = r.u32()?;
                if len > $limit {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "oversized observation page",
                    ));
                }
                (0..len).map(|_| <$element>::get(r)).collect()
            }
        }
    };
}
bounded_list!(super::PlaceRight, 8);
bounded_list!(LifecycleEvent, 64);
bounded_list!(Workload, 64);
bounded_list!(DeploymentMember, 64);
bounded_list!(super::InstallPublication, 64 * 64);
bounded_list!(super::SiteReview, 64 * 64);
bounded_list!(
    hirsel_core_driver::app::distribution::PermissionOffer,
    64 * 64
);
bounded_list!(super::AppSelection, 64);
bounded_list!(super::AppConsentSet, 256);
bounded_list!(super::AppHostedOffer, 256);
bounded_list!(super::RouteParticipant, (super::MAX_FRAME / 57) as u32);
bounded_list!(super::RouteMark, (super::MAX_FRAME / 61) as u32);
bounded_list!(super::EdgeFeedName, 1);
bounded_list!(super::ReviewChild, 1024);
bounded_list!(super::ReviewSeat, 1024);
bounded_list!(super::ReviewOrigin, 1024);
bounded_list!(
    (super::FleetOrigin, Vec<u8>, u64),
    (super::MAX_FRAME / 109) as u32
);
bounded_list!(DeploymentReceipt, 64);
bounded_list!(DeploymentRollbackMember, 64);
bounded_list!(DeploymentApproval, 64);
bounded_list!(DeploymentDependency, 256);

impl Wire for Vec<[u8; 32]> {
    fn put(&self, w: &mut Writer) {
        put_roots(w, self);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        get_roots(r)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineBytes<const N: usize>(pub [u8; N]);

impl<const N: usize> Wire for InlineBytes<N> {
    fn put(&self, w: &mut Writer) {
        w.0.extend_from_slice(&self.0);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        let mut bytes = [0; N];
        for byte in &mut bytes {
            *byte = r.u8()?;
        }
        Ok(Self(bytes))
    }
}

impl Wire for [u8; 32] {
    fn put(&self, w: &mut Writer) {
        w.bytes(self);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        <[u8; 32]>::try_from(r.bytes()?).map_err(|_| malformed("a class template is 32 bytes"))
    }
}

impl<T: Wire> Wire for Option<T> {
    fn put(&self, w: &mut Writer) {
        w.option(self, |w, value| value.put(w));
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        r.option(T::get)
    }
}

impl<A: Wire, B: Wire> Wire for (A, B) {
    fn put(&self, w: &mut Writer) {
        self.0.put(w);
        self.1.put(w);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok((A::get(r)?, B::get(r)?))
    }
}

impl<A: Wire, B: Wire, C: Wire> Wire for (A, B, C) {
    fn put(&self, w: &mut Writer) {
        self.0.put(w);
        self.1.put(w);
        self.2.put(w);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok((A::get(r)?, B::get(r)?, C::get(r)?))
    }
}

impl<A: Wire, B: Wire, C: Wire, D: Wire, E: Wire> Wire for (A, B, C, D, E) {
    fn put(&self, w: &mut Writer) {
        self.0.put(w);
        self.1.put(w);
        self.2.put(w);
        self.3.put(w);
        self.4.put(w);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok((A::get(r)?, B::get(r)?, C::get(r)?, D::get(r)?, E::get(r)?))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreClaim {
    pub epoch: u64,
    pub holder: Vec<u8>,
}

impl Wire for StoreClaim {
    fn put(&self, w: &mut Writer) {
        self.epoch.put(w);
        self.holder.put(w);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            epoch: u64::get(r)?,
            holder: Vec::get(r)?,
        })
    }
}

impl<T: Wire> Wire for Box<T> {
    fn put(&self, w: &mut Writer) {
        self.as_ref().put(w);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        T::get(r).map(Box::new)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Forward, Front, FrontName};
    use crate::launcher::session::Wire;
    use hirsel_config_schema::pkg_v1::{EdgeField, EdgePeer, EdgePolicy, EdgeRate, Exposure};
    use std::io;

    fn put_u32(out: &mut Vec<u8>, value: u32) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn put_u64(out: &mut Vec<u8>, value: u64) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn put_str(out: &mut Vec<u8>, text: &str) {
        put_u32(out, text.len() as u32);
        out.extend_from_slice(text.as_bytes());
    }

    fn put_opt<T>(out: &mut Vec<u8>, value: &Option<T>, f: impl FnOnce(&mut Vec<u8>, &T)) {
        match value {
            None => put_u32(out, 0),
            Some(inner) => {
                put_u32(out, 1);
                f(out, inner);
            }
        }
    }

    fn oracle_field(field: &EdgeField) -> Vec<u8> {
        let mut out = Vec::new();
        put_str(&mut out, &field.name);
        put_str(&mut out, &field.value);
        out
    }

    fn oracle_peer(peer: &EdgePeer) -> Vec<u8> {
        let mut out = Vec::new();
        put_u32(&mut out, peer.cidrs.len() as u32);
        for cidr in &peer.cidrs {
            put_str(&mut out, cidr);
        }
        put_str(&mut out, &peer.header);
        out
    }

    fn oracle_rate(rate: &EdgeRate) -> Vec<u8> {
        let mut out = Vec::new();
        put_u64(&mut out, rate.requests);
        put_u64(&mut out, rate.window_ms);
        put_u64(&mut out, rate.burst);
        put_u64(&mut out, rate.clients_max);
        out
    }

    fn oracle_policy(policy: &EdgePolicy) -> Vec<u8> {
        let mut out = Vec::new();
        put_opt(&mut out, &policy.prefix, |w, s| put_str(w, s));
        put_u32(
            &mut out,
            match policy.exposure {
                Exposure::Public => 0,
                Exposure::Private => 1,
            },
        );
        put_u32(&mut out, policy.methods.len() as u32);
        for method in &policy.methods {
            put_str(&mut out, method);
        }
        out.push(u8::from(policy.allow_query));
        put_opt(&mut out, &policy.trusted_peer, |w, peer| {
            w.extend_from_slice(&oracle_peer(peer));
        });
        put_opt(&mut out, &policy.rate, |w, rate| {
            w.extend_from_slice(&oracle_rate(rate));
        });
        put_opt(&mut out, &policy.concurrent_max, |w, &n| put_u64(w, n));
        put_opt(&mut out, &policy.body_max, |w, &n| put_u64(w, n));
        put_opt(&mut out, &policy.body_timeout_ms, |w, &n| put_u64(w, n));
        put_u32(&mut out, policy.headers.len() as u32);
        for field in &policy.headers {
            out.extend_from_slice(&oracle_field(field));
        }
        out.push(u8::from(policy.strip_cookie));
        out
    }

    #[test]
    fn execution_reply_reads_nested_runner_fields_in_codec_order() {
        use super::super::ExecutionReply;
        let mut bytes = Vec::new();
        put_str(&mut bytes, "challenge");
        put_str(&mut bytes, "namespace");
        for n in [11, 12] {
            put_u64(&mut bytes, n);
        }
        for field in ["creation", "inside", "authority"] {
            put_str(&mut bytes, field);
        }
        put_u64(&mut bytes, 21);
        put_u64(&mut bytes, 22);
        put_str(&mut bytes, "jobs");
        put_u64(&mut bytes, 23);
        put_u64(&mut bytes, 24);
        bytes.push(1);
        put_u64(&mut bytes, 11);
        put_u64(&mut bytes, 12);
        put_u32(&mut bytes, 0);
        put_u64(&mut bytes, 31);
        put_u64(&mut bytes, 32);
        for field in ["binding", "release", "executable", "nonce"] {
            put_str(&mut bytes, field);
        }
        put_u32(&mut bytes, 1);
        put_u64(&mut bytes, 20);
        put_u64(&mut bytes, 30);
        put_str(&mut bytes, "prior");
        put_u32(&mut bytes, 0);
        put_u32(&mut bytes, 1);
        put_u64(&mut bytes, 21);
        put_u64(&mut bytes, 23);
        put_str(&mut bytes, "signature");

        let reply = ExecutionReply::decode(&bytes).unwrap();
        assert_eq!(reply.challenge, b"challenge");
        assert_eq!(reply.history.policy.all_inside, b"inside");
        assert_eq!(reply.history.current.term.domain, (21, 22));
        assert_eq!(reply.history.current.term.generation, 24);
        assert_eq!(reply.history.current.store_id, (11, 12));
        assert_eq!(reply.history.current.executable, b"executable");
        assert_eq!(reply.history.earlier[0].nonce, b"prior");
        assert_eq!(reply.history.vacant, Some((21, 23)));
        assert_eq!(reply.signature, b"signature");
        assert_eq!(reply.encode(), bytes);
        bytes.pop();
        assert!(ExecutionReply::decode(&bytes).is_err());
    }

    #[test]
    fn fleet_origin_wire_matches_review_digests() {
        use super::super::{
            CatalogStore, EdgeChallenge, EdgeFeedName, EdgeNameGroup, FleetOrigin,
            OriginPolicyParts, WirePath,
        };
        use crate::launcher::session::Group;
        use sha2::{Digest, Sha256};

        for (protocol, policy, size, expected) in [
            (
                WirePath::Http,
                None,
                239,
                "47b494786003b30645119e5172dbafcf99b86be9073a6304e26596b442d0a226",
            ),
            (
                WirePath::DirectWire,
                Some(OriginPolicyParts::Granted),
                243,
                "0ec5676759476bdd08f546836e1e6082aaa8b3645311e1771800dab2cea60d89",
            ),
        ] {
            let rule = EdgePolicy {
                prefix: None,
                exposure: Exposure::Public,
                methods: vec!["GET".into()],
                allow_query: false,
                trusted_peer: None,
                rate: None,
                concurrent_max: None,
                body_max: None,
                body_timeout_ms: None,
                headers: Vec::new(),
                strip_cookie: true,
            };
            let origin = FleetOrigin {
                front: (
                    CatalogStore { hi: 1, lo: 2 },
                    EdgeNameGroup {
                        group: "edge".into(),
                        incarnation: 3,
                        names: vec![EdgeFeedName {
                            name: "a.example".into(),
                            challenge: EdgeChallenge::TlsAlpn01,
                        }],
                    },
                ),
                hostname: "a.example".into(),
                protocol,
                birth: (
                    CatalogStore { hi: 4, lo: 5 },
                    Group {
                        name: "app".into(),
                        incarnation: 6,
                    },
                    None,
                ),
                release: (vec![0x11; 32], vec![0x22; 32]),
                caller: (vec![rule], true, policy, None, None),
            };
            let bytes = origin.encode();
            assert_eq!(bytes.len(), size);
            let framed = ("hirsel fleet origin".to_string(), bytes.clone()).encode();
            assert_eq!(
                hirsel_core_ids::hex::encode(&Sha256::digest(framed)),
                expected
            );
            assert_eq!(FleetOrigin::decode(&bytes).unwrap(), origin);
            assert!(FleetOrigin::decode(&bytes[..size - 1]).is_err());
        }
        assert!(Vec::<(FleetOrigin, Vec<u8>, u64)>::decode(&u32::MAX.to_le_bytes()).is_err());
    }

    #[test]
    fn edge_policy_wire_matches_canonical_codec() {
        let field_a = EdgeField {
            name: "x-a".into(),
            value: "12".into(),
        };
        let field_b = EdgeField {
            name: "cache-control".into(),
            value: "no-store".into(),
        };
        let peer = EdgePeer {
            cidrs: vec!["10.0.0.0/8".into(), "fc00::/7".into()],
            header: "x-forwarded-for".into(),
        };
        let peer_bytes = peer.encode();
        assert_eq!(peer_bytes, oracle_peer(&peer));
        assert_eq!(EdgePeer::decode(&peer_bytes).unwrap(), peer);

        let rate = EdgeRate {
            requests: 0x0102_0304_0506_0708,
            window_ms: 0x1112_1314_1516_1718,
            burst: 0x2122_2324_2526_2728,
            clients_max: 0x3132_3334_3536_3738,
        };
        let rate_bytes = rate.encode();
        assert_eq!(rate_bytes, oracle_rate(&rate));
        assert_eq!(EdgeRate::decode(&rate_bytes).unwrap(), rate);

        assert_eq!(Exposure::Public.encode(), [0, 0, 0, 0]);
        assert_eq!(Exposure::Private.encode(), [1, 0, 0, 0]);
        assert_eq!(Exposure::decode(&[0, 0, 0, 0]).unwrap(), Exposure::Public);
        assert_eq!(Exposure::decode(&[1, 0, 0, 0]).unwrap(), Exposure::Private);

        let full = EdgePolicy {
            prefix: Some("/api/v1".into()),
            exposure: Exposure::Private,
            methods: vec!["GET".into(), "POST".into()],
            allow_query: true,
            trusted_peer: Some(peer),
            rate: Some(rate),
            concurrent_max: Some(0x1020_3040_5060_7080),
            body_max: Some(0x1121_3141_5161_7181),
            body_timeout_ms: Some(0x1222_3242_5262_7282),
            headers: vec![field_a, field_b],
            strip_cookie: true,
        };
        let minimal = EdgePolicy {
            prefix: None,
            exposure: Exposure::Public,
            methods: Vec::new(),
            allow_query: false,
            trusted_peer: None,
            rate: None,
            concurrent_max: None,
            body_max: None,
            body_timeout_ms: None,
            headers: Vec::new(),
            strip_cookie: false,
        };
        let full_bytes = oracle_policy(&full);
        let minimal_bytes = vec![0u8; 38];
        let front = Front {
            names: vec![FrontName {
                name: "app.example".into(),
                challenge: None,
            }],
            forward: Forward::Http(vec![full.clone(), minimal.clone()]),
        };
        let mut expected_front = Vec::new();
        put_u32(&mut expected_front, 1);
        put_str(&mut expected_front, "app.example");
        put_u32(&mut expected_front, 0);
        put_u32(&mut expected_front, 0);
        put_u32(&mut expected_front, 2);
        expected_front.extend_from_slice(&full_bytes);
        expected_front.extend_from_slice(&minimal_bytes);
        assert_eq!(front.encode(), expected_front);
        assert_eq!(Front::decode(&expected_front).unwrap(), front);

        for bad_tag in [2u32, u32::MAX] {
            let err = Exposure::decode(&bad_tag.to_le_bytes()).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        }
        let decode_one = |policy: &[u8]| {
            let mut list = 1u32.to_le_bytes().to_vec();
            list.extend_from_slice(policy);
            Vec::<EdgePolicy>::decode(&list)
        };
        for offset in [0usize, 4, 13, 17, 21, 25, 29] {
            let mut bad = minimal_bytes.clone();
            bad[offset] = 2;
            assert_eq!(
                decode_one(&bad).unwrap_err().kind(),
                io::ErrorKind::InvalidData,
                "invalid discriminant/option tag at offset {offset}"
            );
        }
        for bool_offset in [12usize, 37] {
            let mut bad = minimal_bytes.clone();
            bad[bool_offset] = 2;
            assert_eq!(
                decode_one(&bad).unwrap_err().kind(),
                io::ErrorKind::InvalidData,
                "invalid bool at offset {bool_offset}"
            );
        }
        for cut in 0..full_bytes.len() {
            assert_eq!(
                decode_one(&full_bytes[..cut]).unwrap_err().kind(),
                io::ErrorKind::InvalidData,
                "truncated at {cut}"
            );
        }
        let mut trailing = full_bytes.clone();
        trailing.push(0);
        assert_eq!(
            decode_one(&trailing).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

impl Wire for hirsel_core_ids::launch::GrantKind {
    fn put(&self, w: &mut Writer) {
        w.u32(*self as u32);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        u8::try_from(r.u32()?)
            .ok()
            .and_then(Self::from_tag)
            .filter(|kind| *kind != Self::Cores)
            .ok_or_else(|| malformed("class ceiling grant kind"))
    }
}
