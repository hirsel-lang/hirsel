//! Applying one act to the stale, holding and node bits.

use super::*;

impl Own<'_> {
    /// Apply `act` to the stale, holding and node bits, checking it first when `check`.
    pub(in crate::wf) fn stale_act(
        &self,
        now: &mut [u8],
        act: &Act,
        check: bool,
    ) -> Result<(), Refusal> {
        let s = &self.stale;
        let at = s.at;
        let set = |now: &mut [u8], bits: &[u32], to: u8| {
            for &b in bits {
                now[at + b as usize] = to;
            }
        };
        let clear = |now: &[u8], bits: &[u32]| bits.iter().all(|&b| now[at + b as usize] == 0);
        let walked = |now: &[u8], a: AddressId, x: &At<u32>| {
            refuse(clear(now, &x.walk), Kind::UseDroppedThrough, || {
                format!(
                    "a{}: reaches through a borrow a place that may be dropped",
                    a.0
                )
            })
        };
        let unique = |now: &[u8], nodes: Option<&[u32]>, what: &dyn Fn() -> String| {
            let one = nodes.is_none_or(|n| n.iter().any(|&b| now[at + b as usize] == 0));
            refuse(one, Kind::SharedPayloadWrite, || {
                format!(
                    "{}: a counted payload whose node may have another holder",
                    what()
                )
            })
        };
        match *act {
            Act::Use(a) => {
                if check && let Some(x) = s.addrs.get(&a.index()) {
                    let fresh = x.hold.iter().all(|&(h, a)| {
                        now[at + h as usize] == 0 || (a != NONE && now[at + a as usize] == 0)
                    });
                    refuse(fresh, Kind::StaleBorrow, || {
                        format!("a{}: reads a word that may hold a stale borrow", a.0)
                    })?;
                    walked(now, a, x)?;
                }
            }
            Act::Drop(a) => {
                if let Some(x) = s.addrs.get(&a.index()) {
                    if check {
                        walked(now, a, x)?;
                        unique(now, x.payload.as_deref(), &|| format!("a{}", a.0))?;
                    }
                    set(now, &x.full, 1);
                }
            }
            Act::Write(a) | Act::Retag(a, _) | Act::ResultWrite(a) | Act::Invalidate(a) => {
                if let Some(x) = s.addrs.get(&a.index()) {
                    if check {
                        refuse(!x.shared, Kind::WriteThroughShared, || {
                            format!("a{}: writes through a borrow of a view parameter", a.0)
                        })?;
                        unique(now, x.payload.as_deref(), &|| format!("a{}", a.0))?;
                    }
                    set(now, &x.clear, 0);
                    set(now, &x.deep, 1);
                    set(now, &x.arm, 1);
                    let kept = match *act {
                        Act::Retag(_, case) => Some(case),
                        _ => None,
                    };
                    for &(c, b) in &x.cased {
                        if kept != Some(c) {
                            now[at + b as usize] = 1;
                        }
                    }
                }
            }
            Act::Consume(v) => set(now, s.consumes.get(&v.index()).map_or(&[], |x| x), 1),
            Act::Dead(slot) => set(now, s.deads.get(&slot).map_or(&[], |x| x), 1),
            Act::Begin(slot) => set(now, s.begins.get(&slot).map_or(&[], |x| x), 0),
            Act::Live(v) => {
                if check && s.tracks(v) {
                    refuse(
                        now[at + s.bit[v.index()] as usize] == 0,
                        Kind::StaleBorrow,
                        || format!("v{}: a borrow used where its place may have died", v.0),
                    )?;
                }
            }
            Act::Define(v) => {
                if s.tracks(v) {
                    now[at + s.bit[v.index()] as usize] = 0;
                }
                for &(t, w) in s.defs.get(&v.index()).into_iter().flatten() {
                    now[at + t as usize] = now[at + w as usize];
                }
                if let Some(&n) = s.node.get(v.index()).filter(|&&n| n != NONE) {
                    now[at + n as usize] = u8::from(!s.fresh[v.index()]);
                }
            }
            Act::Escape(arg) => set(now, s.escapes.get(&arg).map_or(&[], |x| x), 1),
            Act::MutArg(v) => {
                if check {
                    unique(now, s.muts.get(&v.index()).map(|x| &x[..]), &|| {
                        format!("v{}", v.0)
                    })?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
