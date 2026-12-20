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
        let input = hirsel_core_ids::encoding::encode_fixed(self).expect("edge policy fields");
        let bytes = crate::plan("edge-policy", input).expect("operator edge policy");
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
    hirsel_code_admission::app::distribution::PermissionOffer,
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
