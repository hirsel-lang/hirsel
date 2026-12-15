use super::eval_host::{EvalHost, EvalHostCall, EvalHostResult};
use super::sealed::{Inputs, invoke, workspace};
use super::*;
use hirsel_core_ids::DefPath;
use hirsel_data::{
    ErrorKind, Limits, guest,
    image::{BlockImage, Image},
};

struct Journal<'a, 'm, H: Host<'m>> {
    machine: &'a mut Machine<'m, H>,
    payer: Limit,
    scratch: u64,
    spent: u64,
    image: Image,
    refusal: Option<Result<ErrorKind, Stop>>,
}

impl<'m, H: Host<'m>> EvalHost for Journal<'_, 'm, H> {
    fn handles(&self, def: &DefPath) -> bool {
        def.package_is("hirsel.ai/guest_eval", "1")
            && def.0.modules == ["evaluator"]
            && matches!(def.0.name.as_str(), "admit" | "mirror" | "emit")
    }
    fn call(&mut self, call: &EvalHostCall<'_>) -> Result<(EvalHostResult, u64), PureStop> {
        match (call.def.0.name.as_str(), call.args) {
            ("admit", &[requested]) => {
                match self.machine.guest_admission(&self.payer, requested, false) {
                    Ok(Ok(())) => self.scratch += requested,
                    result => {
                        self.refusal = Some(result.map(|failure| ErrorKind::Capacity {
                            requested,
                            available: failure.unwrap_err(),
                        }));
                        return Err(PureStop::Enclosing);
                    }
                }
            }
            ("mirror", &[spent]) if spent >= self.spent => self.spent = spent,
            ("emit", &[header, align, charge, graph, parent, offset]) => {
                let mut head = [0; 16];
                call.mem.read(header, &mut head);
                let data = u64::from_le_bytes(head[..8].try_into().unwrap());
                let n = usize::try_from(u64::from_le_bytes(head[8..].try_into().unwrap()))
                    .map_err(|_| PureStop::HostMemory)?;
                self.image
                    .blocks
                    .try_reserve(1)
                    .map_err(|_| PureStop::HostMemory)?;
                let mut bytes = Vec::new();
                bytes
                    .try_reserve_exact(n)
                    .map_err(|_| PureStop::HostMemory)?;
                bytes.resize(n, 0);
                if n > 0 {
                    call.mem.read(data, &mut bytes);
                }
                let parent = if parent == u64::MAX {
                    None
                } else {
                    Some((
                        usize::try_from(parent).map_err(|_| PureStop::Code)?,
                        usize::try_from(offset).map_err(|_| PureStop::Code)?,
                    ))
                };
                self.image.blocks.push(BlockImage {
                    bytes,
                    align,
                    charge,
                    graph: graph != 0,
                    parent,
                    address: 0,
                });
            }
            _ => return Err(PureStop::Code),
        }
        Ok((EvalHostResult::Unit, 0))
    }
}

fn checked(image: &Image, slot: (u64, u64)) -> Result<(), PureStop> {
    let Some(root) = image.blocks.first() else {
        return Err(PureStop::Code);
    };
    if root.parent.is_some() || (root.bytes.len() as u64, root.align) != slot {
        return Err(PureStop::Code);
    }
    let mut slots = Vec::new();
    slots
        .try_reserve_exact(image.blocks.len())
        .map_err(|_| PureStop::HostMemory)?;
    for (i, b) in image.blocks.iter().enumerate().skip(1) {
        let (p, off) = b.parent.ok_or(PureStop::Code)?;
        if !b.align.is_power_of_two()
            || p >= i
            || off
                .checked_add(8)
                .is_none_or(|n| n > image.blocks[p].bytes.len())
        {
            return Err(PureStop::Code);
        }
        slots.push((p, off));
    }
    slots.sort_unstable();
    if slots
        .windows(2)
        .any(|s| s[0].0 == s[1].0 && s[0].1 + 8 > s[1].1)
    {
        return Err(PureStop::Code);
    }
    Ok(())
}

impl<'m, H: Host<'m>> Machine<'m, H> {
    pub(super) fn data_decode(&mut self, t: &mut Task, a: &[u64]) -> X<Vec<u64>> {
        let limits = Limits::from(<[u64; 9]>::try_from(&a[2..11]).unwrap());
        let len = self.load(a[0] + 8, 8) as usize;
        if len < 64 {
            return Err(Stop::Run(PureStop::Code));
        }
        let at = self.load(a[0], 8);
        let envelope =
            guest::Envelope::open(self.get(at, len)).map_err(|_| Stop::Run(PureStop::Code))?;
        let (slot, plan, ops) = (envelope.slot, envelope.plan.len(), envelope.ops.len());
        let n = self.load(a[1] + 8, 8) as usize;
        self.take_steps(t, guest::steps(plan, n, limits))?;
        let (id, offset) = split(at);
        let (source, start) = if n == 0 {
            (id, 0)
        } else {
            split(self.load(a[1], 8))
        };
        let key = hirsel_core_layout::map_hash::PreparedKey::new(&self.maps.strong_key);
        let mut words = [0; 13];
        words[..9].copy_from_slice(&a[2..11]);
        words[9..].copy_from_slice(&key.words());
        let payer = t.limits.last().unwrap().clone();
        // Lend backing allocations, even when both headers describe views
        // into one allocation. No input-sized copy precedes admission.
        let mut inputs = Inputs {
            data: [
                std::mem::take(&mut self.mem[id].bytes),
                Vec::new(),
                Vec::new(),
            ],
            views: [
                (0, offset + 64, plan),
                (0, offset + 64 + plan, ops),
                (usize::from(source != id), start, n),
            ],
        };
        if source != id {
            inputs.data[1] = std::mem::take(&mut self.mem[source].bytes);
        }
        let mut journal = Journal {
            machine: self,
            payer: payer.clone(),
            scratch: 0,
            spent: 0,
            image: Image::default(),
            refusal: None,
        };
        let result = invoke(&mut inputs, &words, workspace(&limits), Some(&mut journal));
        let Journal {
            scratch,
            spent,
            mut image,
            refusal,
            ..
        } = journal;
        self.mem[id].bytes = std::mem::take(&mut inputs.data[0]);
        if source != id {
            self.mem[source].bytes = std::mem::take(&mut inputs.data[1]);
        }
        let settled = (|| {
            if spent != 0 {
                self.take_steps(t, spent)?;
            }
            if let Some(refusal) = refusal {
                return Ok(Err(refusal?));
            }
            match result {
                Ok((status, None)) if status == [0] => {}
                Ok((status, None)) if status == [1] => return Ok(Err(ErrorKind::HostMemory)),
                Err(PureStop::HostMemory) => return Ok(Err(ErrorKind::HostMemory)),
                _ => return Err(Stop::Run(PureStop::Code)),
            }
            checked(&image, slot).map_err(Stop::Run)?;
            for i in 1..image.blocks.len() {
                let b = &mut image.blocks[i];
                let requested = b.charge;
                if let Err(available) = self.guest_admission(&payer, requested, false)? {
                    return Ok(Err(ErrorKind::Capacity {
                        requested,
                        available,
                    }));
                }
                let ptr = self.block_with_bytes(
                    std::mem::take(&mut b.bytes),
                    Some(payer.clone()),
                    requested,
                    None,
                );
                let block = &mut self.mem[split(ptr).0];
                block.align = b.align;
                block.class = Some(Some(if b.graph {
                    Cleanup::Dynamic
                } else {
                    Cleanup::Terminal
                }));
                b.address = ptr;
                let (parent, off) = b.parent.unwrap();
                if parent == 0 {
                    image.blocks[0].bytes[off..off + 8].copy_from_slice(&ptr.to_le_bytes());
                } else {
                    self.store(image.blocks[parent].address + off as u64, 8, ptr);
                }
            }
            self.put(a[11], &image.blocks[0].bytes);
            Ok(Ok(()))
        })();
        if !matches!(settled, Ok(Ok(()))) {
            for b in image.blocks.iter().skip(1).take_while(|b| b.address != 0) {
                self.free(b.address);
            }
        }
        self.refund(payer, scratch);
        match settled? {
            Ok(()) => Ok(Vec::new()),
            Err(kind) => self.data_refusal(t, kind),
        }
    }

    fn data_refusal(&mut self, t: &mut Task, kind: ErrorKind) -> X<Vec<u64>> {
        match kind {
            ErrorKind::Capacity {
                requested,
                available,
            } => {
                let site = self.site(t);
                self.record(
                    t,
                    Cause {
                        kind: "Capacity",
                        message: [requested, available, 0],
                        site,
                        detail: Default::default(),
                    },
                );
                Err(Stop::Chained)
            }
            ErrorKind::HostMemory if H::PURE => Err(Stop::Run(PureStop::HostMemory)),
            ErrorKind::HostMemory => std::panic::resume_unwind(Box::new(RunStop("HostMemory"))),
            _ => unreachable!("document errors are guest values"),
        }
    }
}
