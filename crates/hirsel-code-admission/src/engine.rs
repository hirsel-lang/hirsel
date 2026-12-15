use super::*;
use hirsel_core_ir::{Module, RtOp, Wait, normal};

#[derive(Clone, Copy)]
pub enum Requirement {
    Tag(EngineTag),
    CurrentByteGrant,
    StartupGetter,
    InstalledBinding,
    NoReturnableSymbol,
}

pub fn visit(
    module: &Module,
    mut require: impl FnMut(Requirement) -> Result<(), AdmissionError>,
) -> Result<(), AdmissionError> {
    for body in module.functions.iter().filter_map(|f| f.body.as_ref()) {
        for inst in &body.insts {
            require(Requirement::Tag(EngineTag::Instruction(
                normal::instruction_tag(inst),
            )))?;
        }
        for term in &body.terminators {
            require(Requirement::Tag(EngineTag::Terminator(
                normal::terminator_tag(term),
            )))?;
        }
        for call in &body.calls {
            let hirsel_core_ir::Callee::Runtime(operation) = &call.callee else {
                continue;
            };
            require(Requirement::Tag(EngineTag::Runtime(normal::runtime_tag(
                operation,
            ))))?;
            match operation {
                RtOp::ByteGrant { current: true } => require(Requirement::CurrentByteGrant)?,
                RtOp::FrontSession
                | RtOp::IngressRight
                | RtOp::SeatRight
                | RtOp::PrepareSession
                | RtOp::LifecycleSession
                | RtOp::StartupScratch
                | RtOp::PrepareFields { .. }
                | RtOp::ClassInstallFields { .. }
                | RtOp::ClassInstallReply
                | RtOp::ServingFields { .. }
                | RtOp::StagedBindings { .. }
                | RtOp::InstalledBindings { .. } => require(Requirement::StartupGetter)?,
                RtOp::AdoptBindings { .. } | RtOp::ReleaseBindings => {
                    require(Requirement::InstalledBinding)?
                }
                op if op.binding_operation().is_some() => require(Requirement::InstalledBinding)?,
                RtOp::Returnable(Wait::Host(host)) if host.returnable_symbol().is_none() => {
                    require(Requirement::NoReturnableSymbol)?
                }
                RtOp::Host(host) | RtOp::Returnable(Wait::Host(host)) => {
                    require(Requirement::Tag(EngineTag::Host(normal::host_tag(host))))?
                }
                RtOp::Flow(flow) => {
                    require(Requirement::Tag(EngineTag::Flow(normal::flow_tag(flow))))?
                }
                _ => {}
            }
        }
    }
    Ok(())
}

// Five tag families, Host with 512 tags and the others with 256, then the authority and
// returnability requirements. Pad the directory row to preserve alignment of the following
// u32 group table.
pub const ROW: usize = 196;

impl Requirement {
    pub fn code(self) -> u16 {
        use EngineTag::*;
        match self {
            Self::Tag(Instruction(n)) => u16::from(n),
            Self::Tag(Runtime(n)) => 256 + u16::from(n),
            Self::Tag(Host(n)) => 512 + n,
            Self::Tag(Flow(n)) => 1024 + u16::from(n),
            Self::Tag(Terminator(n)) => 1280 + u16::from(n),
            Self::CurrentByteGrant => 1536,
            Self::StartupGetter => 1537,
            Self::NoReturnableSymbol => 1538,
            Self::InstalledBinding => 1539,
        }
    }
    pub(super) fn from_code(code: u16) -> Result<Self, AdmissionError> {
        use EngineTag::*;
        let n = code as u8;
        Ok(match code {
            0..256 => Self::Tag(Instruction(n)),
            256..512 => Self::Tag(Runtime(n)),
            512..1024 => Self::Tag(Host(code - 512)),
            1024..1280 => Self::Tag(Flow(n)),
            1280..1536 => Self::Tag(Terminator(n)),
            1536 => Self::CurrentByteGrant,
            1537 => Self::StartupGetter,
            1538 => Self::NoReturnableSymbol,
            1539 => Self::InstalledBinding,
            _ => return Err(AdmissionError::Binding("prepared engine requirement")),
        })
    }

    pub fn insert(self, row: &mut [u8; ROW]) {
        let n = usize::from(self.code());
        row[n / 8] |= 1 << (n % 8);
    }

    pub(super) fn check(
        self,
        member: &Identity,
        recipe: &Recipe,
        supports_tag: &mut impl FnMut(EngineTag) -> bool,
    ) -> Result<(), AdmissionError> {
        match self {
            Self::Tag(tag) if !supports_tag(tag) => {
                Err(AdmissionError::Unsupported("engine operation tag"))
            }
            Self::CurrentByteGrant | Self::StartupGetter | Self::InstalledBinding => {
                let path = &member.definition.0;
                if path.modules == ["runner"]
                    && path
                        .package
                        .is_toolchain_runner(recipe.toolchain.binary_search(&path.package).is_ok())
                {
                    Ok(())
                } else if matches!(self, Self::CurrentByteGrant) {
                    Err(AdmissionError::Binding(
                        "current byte grant requires the toolchain Runner",
                    ))
                } else if matches!(self, Self::InstalledBinding) {
                    Err(AdmissionError::Binding(
                        "installed binding call requires the toolchain Runner",
                    ))
                } else {
                    Err(AdmissionError::Binding(
                        "startup getter requires the toolchain Runner",
                    ))
                }
            }
            Self::NoReturnableSymbol => {
                Err(AdmissionError::Unsupported("returnable host operation"))
            }
            Self::Tag(_) => Ok(()),
        }
    }
}

pub(super) fn insert_tag(row: &mut [u8; ROW], req: Requirement) -> bool {
    let n = usize::from(req.code());
    let mask = 1 << (n % 8);
    let was = row[n / 8] & mask != 0;
    row[n / 8] |= mask;
    !was
}

pub(super) fn visit_installed(
    row: &[u8],
    mut require: impl FnMut(Requirement) -> Result<(), AdmissionError>,
) -> Result<(), AdmissionError> {
    for (byte, &bits) in row.iter().enumerate() {
        let mut set = bits;
        while set != 0 {
            let n = byte as u16 * 8 + set.trailing_zeros() as u16;
            require(Requirement::from_code(n)?)?;
            set &= set - 1;
        }
    }
    Ok(())
}
