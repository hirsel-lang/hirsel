use std::sync::Arc;

use gimli::{
    BaseAddresses, CfaRule, CieOrFde, DebugFrame, EhFrame, EndianArcSlice, FrameDescriptionEntry,
    LittleEndian, Register, RegisterRule, UnwindContext, UnwindSection,
};

use crate::compact::CompactUnwind;

type Reader = EndianArcSlice<LittleEndian>;

#[derive(Default)]
pub(crate) struct UnwindInfo {
    eh: Vec<Indexed<EhFrame<Reader>>>,
    debug: Option<Indexed<DebugFrame<Reader>>>,
    compact: Option<CompactUnwind>,
    malformed: bool,
}

struct Indexed<S> {
    section: S,
    bases: BaseAddresses,
    fdes: Vec<FrameDescriptionEntry<Reader>>,
}

impl<S: UnwindSection<Reader>> Indexed<S> {
    fn new(section: S, bases: BaseAddresses) -> gimli::Result<Self> {
        let mut entries = section.entries(&bases);
        let mut fdes = Vec::new();
        while let Some(entry) = entries.next()? {
            if let CieOrFde::Fde(partial) = entry {
                let fde = partial.parse(S::cie_from_offset)?;
                if fde.len() != 0 {
                    fdes.push(fde);
                }
            }
        }
        fdes.sort_by_key(FrameDescriptionEntry::initial_address);
        Ok(Self {
            section,
            bases,
            fdes,
        })
    }

    fn step(
        &self,
        pc: u64,
        context: &mut UnwindContext<usize>,
        snapshot: Option<(&Registers, &Stack<'_>)>,
        popped_fp: bool,
    ) -> Option<Step> {
        let count = self
            .fdes
            .partition_point(|entry| entry.initial_address() <= pc);
        let entry = self.fdes[..count]
            .iter()
            .rev()
            .find(|fde| fde.contains(pc))?;
        let row = match entry.unwind_info_for_address(&self.section, &self.bases, context, pc) {
            Ok(row) => row,
            Err(_) => return Some(Step::EvalError),
        };
        let ra_register = entry.cie().return_address_register();
        // The walk recovers only the return address and frame pointer, so an
        // expression rule elsewhere cannot change it. AArch64's RA_SIGN_STATE
        // must say the return address is unsigned (`DW_OP_lit0`, as Cranelift
        // states in every FDE).
        if row.registers().any(|(register, rule)| match rule {
            RegisterRule::Expression(_) | RegisterRule::ValExpression(_)
                if *register == ra_register || *register == FP =>
            {
                true
            }
            RegisterRule::ValExpression(expression) if RA_SIGN_STATE == Some(*register) => {
                !expression
                    .get(&self.section)
                    .is_ok_and(|e| *e.0 == [gimli::constants::DW_OP_lit0.0])
            }
            RegisterRule::Expression(_) if RA_SIGN_STATE == Some(*register) => true,
            _ => false,
        }) {
            return Some(Step::EvalError);
        }
        let ra_rule = row.register(ra_register).unwrap_or(DEFAULT_RA);
        let bp_rule = row.register(FP).unwrap_or(RegisterRule::SameValue);
        let CfaRule::RegisterAndOffset { register, offset } = *row.cfa() else {
            return Some(Step::EvalError);
        };
        let Some((registers, stack)) = snapshot else {
            // With no more copied words, only a physical FP record can supply
            // both saved registers. An explicit CFI root consumes no words.
            return Some(if matches!(ra_rule, RegisterRule::Undefined) {
                Step::Root
            } else if register == FP
                && matches!(ra_rule, RegisterRule::Offset(n) if offset.checked_add(n) == Some(8))
                && matches!(bp_rule, RegisterRule::Offset(n) if offset.checked_add(n) == Some(0))
            {
                Step::FrameRecord
            } else {
                Step::Truncated
            });
        };
        let Some(cfa) = registers
            .get(register)
            .and_then(|value| value.checked_add_signed(offset))
        else {
            return Some(Step::EvalError);
        };
        if matches!(ra_rule, RegisterRule::Undefined) {
            return Some(Step::Root);
        }
        let bp_rule = if popped_fp
            && row.start_address() == pc
            && register == SP
            && offset == 8
            && ra_register == RA
            && matches!(ra_rule, RegisterRule::Offset(-8))
            && matches!(bp_rule, RegisterRule::Offset(-16))
            && pc.checked_sub(1).is_some_and(|pop| {
                entry
                    .unwind_info_for_address(&self.section, &self.bases, context, pop)
                    .is_ok_and(|previous| {
                        matches!(
                            previous.cfa(),
                            CfaRule::RegisterAndOffset {
                                register: FP | SP,
                                offset: 16,
                            }
                        ) && matches!(previous.register(FP), Some(RegisterRule::Offset(-16)))
                    })
            }) {
            // LLVM moved the CFA past the saved RBP slot without changing
            // its rule. At this sampled PC the pop has restored the register.
            RegisterRule::SameValue
        } else {
            bp_rule
        };
        let caller_pc = match evaluate(ra_register, ra_rule, registers, stack, cfa) {
            Ok(Some(pc)) if pc != 0 => pc,
            Ok(_) => return Some(Step::EvalError),
            Err(error) => return Some(error),
        };
        let fp = match evaluate(FP, bp_rule, registers, stack, cfa) {
            Ok(fp) => fp,
            Err(error) => return Some(error),
        };
        if cfa < registers.sp || (cfa == registers.sp && caller_pc == registers.pc) {
            return Some(Step::EvalError);
        }
        Some(Step::Caller(Registers {
            pc: caller_pc,
            sp: cfa,
            fp,
            link: Some(caller_pc),
            probe: None,
        }))
    }
}

impl UnwindInfo {
    pub(crate) fn new<'a>(
        eh: impl IntoIterator<Item = (u64, &'a [u8])>,
        debug: Option<&[u8]>,
        compact: Option<CompactUnwind>,
        text: u64,
        got: u64,
    ) -> Self {
        let bases = BaseAddresses::default().set_text(text).set_got(got);
        let reader = |bytes: &[u8]| EndianArcSlice::new(Arc::from(bytes), LittleEndian);
        let mut malformed = false;
        let mut frames = Vec::new();
        for (address, bytes) in eh {
            match Indexed::new(
                EhFrame::from(reader(bytes)),
                bases.clone().set_eh_frame(address),
            ) {
                Ok(index) => frames.push(index),
                Err(_) => malformed = true,
            }
        }
        let debug = debug.map(|bytes| Indexed::new(DebugFrame::from(reader(bytes)), bases));
        Self {
            eh: frames,
            malformed: malformed || debug.as_ref().is_some_and(Result::is_err),
            debug: debug.and_then(Result::ok),
            compact,
        }
    }

    pub(crate) fn step(
        &self,
        pc: u64,
        context: &mut UnwindContext<usize>,
        registers: &Registers,
        stack: &Stack<'_>,
        popped_fp: bool,
    ) -> Step {
        let step = self
            .dwarf_step(pc, context, Some((registers, stack)), popped_fp)
            .or_else(|| {
                self.compact
                    .as_ref()
                    .and_then(|compact| compact.step(pc, registers, stack))
            });
        match step {
            Some(step) => step,
            None if self.malformed => Step::EvalError,
            None => {
                frame_pointer(registers, stack).map_or(Step::MissingCfi, Step::FramePointerFallback)
            }
        }
    }

    pub(crate) fn frame_record_step(&self, pc: u64, context: &mut UnwindContext<usize>) -> Step {
        self.dwarf_step(pc, context, None, false)
            .unwrap_or(Step::Truncated)
    }

    fn dwarf_step(
        &self,
        pc: u64,
        context: &mut UnwindContext<usize>,
        snapshot: Option<(&Registers, &Stack<'_>)>,
        popped_fp: bool,
    ) -> Option<Step> {
        self.eh
            .iter()
            .find_map(|eh| eh.step(pc, context, snapshot, popped_fp))
            .or_else(|| {
                self.debug
                    .as_ref()
                    .and_then(|debug| debug.step(pc, context, snapshot, popped_fp))
            })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Registers {
    pub(crate) pc: u64,
    pub(crate) sp: u64,
    pub(crate) fp: Option<u64>,
    pub(crate) link: Option<u64>,
    /// The caller-saved stack-probe register from the sampled frame.
    pub(crate) probe: Option<u64>,
}

#[cfg(target_arch = "x86_64")]
const FP: Register = gimli::X86_64::RBP;
#[cfg(target_arch = "x86_64")]
const SP: Register = gimli::X86_64::RSP;
#[cfg(target_arch = "x86_64")]
const RA: Register = gimli::X86_64::RA;
#[cfg(target_arch = "x86_64")]
const PROBE: Register = gimli::X86_64::R11;
#[cfg(target_arch = "x86_64")]
const DEFAULT_RA: RegisterRule<usize> = RegisterRule::Undefined;
#[cfg(target_arch = "x86_64")]
const RA_SIGN_STATE: Option<Register> = None;

#[cfg(target_arch = "aarch64")]
const FP: Register = gimli::AArch64::X29;
#[cfg(target_arch = "aarch64")]
const SP: Register = gimli::AArch64::SP;
#[cfg(target_arch = "aarch64")]
const RA: Register = gimli::AArch64::X30;
#[cfg(target_arch = "aarch64")]
const PROBE: Register = gimli::AArch64::X9;
#[cfg(target_arch = "aarch64")]
const DEFAULT_RA: RegisterRule<usize> = RegisterRule::SameValue;
#[cfg(target_arch = "aarch64")]
const RA_SIGN_STATE: Option<Register> = Some(gimli::AArch64::RA_SIGN_STATE);

impl Registers {
    pub(crate) fn new(pc: u64, sp: u64, fp: u64, link: u64) -> Self {
        Self {
            pc,
            sp,
            fp: Some(fp),
            link: Some(link),
            probe: None,
        }
    }

    fn get(&self, register: Register) -> Option<u64> {
        match register {
            SP => Some(self.sp),
            FP => self.fp,
            RA => self.link,
            PROBE => self.probe,
            _ => None,
        }
    }
}

pub(crate) struct Stack<'a> {
    pub(crate) base: u64,
    pub(crate) bytes: &'a [u8],
}

impl Stack<'_> {
    pub(crate) fn word(&self, addr: u64) -> Option<u64> {
        let offset = usize::try_from(addr.checked_sub(self.base)?).ok()?;
        let (word, _) = self.bytes.get(offset..)?.split_first_chunk::<8>()?;
        Some(u64::from_le_bytes(*word))
    }

    /// Keep the kernel and DWARF walks at the same physical frame. A callee
    /// that used FP as a general register can restore it from an unrelated slot.
    pub(crate) fn after_frame_record<'a>(
        &self,
        regs: &Registers,
        caller: &Registers,
        ips: &'a [u64],
    ) -> &'a [u64] {
        let (Some(fp), Some(previous), Some((&ip, rest))) = (regs.fp, caller.fp, ips.split_first())
        else {
            return &[];
        };
        if fp >= regs.sp
            && self.word(fp) == Some(previous)
            && ip == caller.pc
            && fp.checked_add(8).and_then(|ra| self.word(ra)) == Some(ip)
        {
            rest
        } else {
            &[]
        }
    }
}

pub(crate) enum Step {
    FrameRecord,
    Caller(Registers),
    Root,
    Truncated,
    MissingCfi,
    FramePointerFallback(Registers),
    EvalError,
}

fn evaluate(
    target: Register,
    rule: RegisterRule<usize>,
    registers: &Registers,
    stack: &Stack<'_>,
    cfa: u64,
) -> Result<Option<u64>, Step> {
    let value = match rule {
        RegisterRule::Undefined => return Ok(None),
        RegisterRule::SameValue => return Ok(registers.get(target)),
        RegisterRule::Register(source) => registers.get(source),
        RegisterRule::ValOffset(offset) => cfa.checked_add_signed(offset),
        RegisterRule::Offset(offset) => {
            let address = cfa.checked_add_signed(offset).ok_or(Step::EvalError)?;
            return stack.word(address).map(Some).ok_or(Step::Truncated);
        }
        _ => return Err(Step::EvalError),
    };
    value.map(Some).ok_or(Step::EvalError)
}

fn frame_pointer(registers: &Registers, stack: &Stack<'_>) -> Option<Registers> {
    let fp = registers.fp?;
    if fp < registers.sp || fp == 0 || !fp.is_multiple_of(8) {
        return None;
    }
    let previous = stack.word(fp)?;
    let pc = stack.word(fp.checked_add(8)?)?;
    if (previous != 0 && previous <= fp) || pc == 0 {
        return None;
    }
    Some(Registers {
        pc,
        sp: fp.checked_add(16)?,
        fp: Some(previous),
        link: Some(pc),
        probe: None,
    })
}
