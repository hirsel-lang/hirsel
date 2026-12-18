use super::*;
#[path = "../../hirsel-core-front/src/protected/qualification.rs"]
pub mod qualification;

use hirsel_core_net::protected::{
    InputGrant, Inventory, MAX_PROTECTED_OPERANDS, Payload, ProtectedDeny, kit, requested_uses,
};
use qualification::{AUTHORITY, EVAL, Evidence, RECEIPTS};
use std::io::Write;

const SEAL: u64 = 0;
const DISCLOSE: u64 = 1;
const REVEAL: u64 = 2;
const DRAW: u64 = 3;
const SEAL_PRIVATE: u64 = 4;
const COMBINE: u64 = 5;
const UPDATE: u64 = 6;

const UNTAPED: u64 = 0;

/// Size of one compiler-emitted entry row.
pub(super) const ENTRY_BYTES: usize = 160;

/// Observer slots: private loans, entropy draws, commits and frame erasures.
const LOAN: usize = 0;
const DRAWN: usize = 1;
const COMMIT: usize = 2;
const ERASED: usize = 3;

struct Entry {
    form: u64,
    count: u64,
    witness: u64,
    scratch: u64,
    result: u64,
    steps: u64,
    per: u64,
    block: u64,
    record: u64,
    contract: [u8; 32],
}

pub fn coreir_digest(
    module: &Module,
    kernel: FuncId,
    row: &[u8],
) -> Result<[u8; 32], &'static str> {
    if row.len() != ENTRY_BYTES || row[72..96] != [0; 24] {
        return Err("invalid Eval protected row");
    }
    let entry = Entry::read(row);
    let code = wf::private_kernel::implementation(module, kernel, entry.count as usize)?;
    let mut hash = hirsel_core_ids::sha256::Sha256Writer::default();
    for bytes in [b"hirsel.protected-eval.v1\0".as_slice(), row, &code.bytes] {
        hash.write_all(bytes).unwrap();
    }
    Ok(hash.finish())
}

impl Entry {
    fn read(row: &[u8]) -> Self {
        let word = |i: usize| u64::from_le_bytes(row[8 * i..8 * i + 8].try_into().unwrap());
        Self {
            form: word(0),
            count: word(1),
            witness: word(2),
            scratch: word(3),
            result: word(4),
            steps: word(5),
            per: word(6),
            block: word(7),
            record: word(8),
            contract: row[96..128].try_into().unwrap(),
        }
    }

    fn extra_steps(&self, a: u64, b: u64) -> Option<u64> {
        let base = self.steps.checked_sub(1)?;
        match (self.per, self.block) {
            (0, 0) => Some(base),
            (0, _) | (_, 0) => None,
            (per, block) => base.checked_add(per.checked_mul(a.checked_add(b)?.div_ceil(block))?),
        }
    }
}

/// The sealed child committed after a successful invocation.
struct Child {
    policy: SecretPolicy,
    retained: u64,
    working: u64,
    opaque: bool,
}

pub(super) struct Frame {
    views: u64,
    storage: Vec<u64>,
    child: Option<Child>,
    payer: Limit,
    temporary: u64,
}

fn outcome(value: u64, tag: u64, written: u64) -> Vec<u64> {
    vec![value, tag, 0, written]
}

impl Machine<'_> {
    fn exclusive(&self, keys: &[u64]) -> bool {
        let Some((&key, rest)) = keys.split_first() else {
            return false;
        };
        let Some(Some(slot)) = self.host.world.secrets.get(key as usize) else {
            return false;
        };
        !rest.contains(&key)
            && slot.holders == 1
            && slot.secret.import.is_none()
            && Arc::strong_count(&slot.secret.seal) == 1
            && Arc::strong_count(&slot.secret.bytes) == 1
            && Arc::weak_count(&slot.secret.bytes) == 0
    }

    fn view_storage(&mut self, len: u64) -> X<u64> {
        if len == 0 {
            return Ok(0);
        }
        let data = self.try_block(len, None, 0, None)?;
        self.mem[split(data).0].private = true;
        self.host
            .world
            .protected
            .as_mut()
            .unwrap()
            .storage
            .push(data);
        Ok(data)
    }

    fn put_header(&mut self, at: u64, data: u64, len: u64, capacity: u64) {
        self.store(at, 8, data);
        self.store(at + 8, 8, len);
        self.store(at + 16, 8, capacity);
    }

    fn bytes_or_empty(&self, carrier: u64) -> &[u8] {
        if carrier == 0 {
            &[]
        } else {
            self.carrier_bytes(carrier)
        }
    }

    pub(super) fn protected_invoke(
        &mut self,
        t: &mut Task,
        inputs: u8,
        random: bool,
        a: &[u64],
    ) -> X<Vec<u64>> {
        let Some(inventory) = kit() else {
            return Ok(outcome(0, 1, 0));
        };
        self.invoke_with_evidence(t, inputs, random, a, (AUTHORITY, RECEIPTS, inventory))
    }

    fn invoke_with_evidence(
        &mut self,
        t: &mut Task,
        inputs: u8,
        needs_random: bool,
        a: &[u64],
        (authority, receipts, inventory): (&str, &str, &Inventory),
    ) -> X<Vec<u64>> {
        self.deny_describe_capability();
        let denied = outcome(0, 1, 0);
        let count = usize::from(inputs);
        if count > MAX_PROTECTED_OPERANDS
            || a.len() != 13
            || self.host.world.protected.is_some()
            || receipts.is_empty()
        {
            return Ok(denied);
        }
        let Some(kernel) = a[1]
            .checked_sub(FN_BASE)
            .and_then(|n| u32::try_from(n).ok())
            .map(FuncId)
        else {
            return Ok(denied);
        };
        if a[0] >> 32 == 0 {
            return Ok(denied);
        }
        let (block, offset) = split(a[0]);
        let Some(row) = self.mem[block]
            .bytes
            .get(offset..)
            .and_then(|b| b.get(..ENTRY_BYTES))
        else {
            return Ok(denied);
        };
        let entry = Entry::read(row);
        let invalid = outcome(0, if entry.form == SEAL { 1 } else { 2 }, 0);
        if entry.count != u64::from(inputs)
            || needs_random != (entry.witness != 0)
            || !Evidence::parse(authority, receipts).is_ok_and(|e| {
                coreir_digest(self.m, kernel, row).is_ok_and(|digest| e.admits(row, EVAL, digest))
            })
        {
            return Ok(denied);
        }
        let keys = &a[2..2 + count];
        let [random, len, uses, private_source, out] = [a[6], a[9], a[10], a[11], a[12]];
        let private = entry.form == SEAL_PRIVATE;
        let draw = entry.form == DRAW;
        let result_len = if entry.result == 0 { len } else { entry.result };
        let sealed = matches!(entry.form, SEAL | SEAL_PRIVATE | COMBINE);
        let update = entry.form == UPDATE;
        if update && !self.exclusive(keys) {
            return Ok(denied);
        }
        if (private || draw) != (count == 0)
            || private != (private_source != 0)
            || a[7..9].iter().any(|&p| (p == 0) != (count == 0))
            || (entry.form != SEAL && len != 0)
            || (!needs_random && random != 0)
            || [entry.witness, entry.scratch, result_len]
                .iter()
                .any(|&n| n > isize::MAX as u64)
            || matches!(entry.form, SEAL | SEAL_PRIVATE) != (out == 0)
            || (entry.form == SEAL) != (uses != 0)
            || (entry.form == SEAL && len != result_len)
            || (private && self.load(private_source + 8, 8) != result_len)
        {
            return Ok(invalid);
        }
        if needs_random && self.cell(random).is_some() {
            return Ok(denied);
        }
        let requested = if entry.form == SEAL {
            let Ok(bits) = requested_uses(self.carrier_bytes(uses)) else {
                return Ok(invalid);
            };
            bits
        } else {
            0
        };
        let mut opaque = private;
        let mut grants = None;
        for (i, &key) in keys.iter().enumerate() {
            let Some(input) = self.secret(key) else {
                return Ok(denied);
            };
            opaque |= input.opaque;
            let grant = InputGrant {
                policy: &input.policy,
                payload: input.bytes.payload(),
                source_len: input.bytes.len(),
            };
            grants.get_or_insert([grant; MAX_PROTECTED_OPERANDS])[i] = grant;
        }
        let grants = grants.as_ref().map_or(&[][..], |g| &g[..count]);
        let validated = match inventory.validate_invoke(
            &entry.contract,
            grants,
            requested,
            result_len as usize,
            private,
        ) {
            Ok(validated) => validated,
            Err(ProtectedDeny::Denied) => return Ok(denied),
            Err(ProtectedDeny::Invalid) => return Ok(invalid),
        };
        if (
            validated.form,
            validated.witness,
            validated.result,
            validated.record,
            validated.policy.is_some(),
        ) != (
            entry.form,
            entry.witness,
            entry.result,
            entry.record,
            sealed,
        ) {
            return Ok(denied);
        }
        let child = validated.policy;
        let public_len = if draw {
            result_len
        } else {
            validated.public_len
        };
        let Some(private_len) = result_len.checked_sub(public_len) else {
            return Ok(invalid);
        };
        if out != 0 {
            if !matches!(entry.form, DISCLOSE | REVEAL | DRAW | COMBINE | UPDATE)
                || entry.result == 0
            {
                return Ok(invalid);
            }
            let filled = self.load(out + 8, 8);
            let Some(spare) = self.load(out + 16, 8).checked_sub(filled) else {
                return Ok(invalid);
            };
            if draw && (filled != 0 || spare != entry.result || entry.witness != entry.result) {
                return Ok(invalid);
            }
            if public_len > spare {
                return Ok(outcome(public_len, 4, spare));
            }
        }
        let public = [a[7], a[8]].map(|carrier| self.bytes_or_empty(carrier).len() as u64);
        let Some(steps) = entry.extra_steps(public[0], public[1]) else {
            return Ok(invalid);
        };
        let Some(workspace) = entry.scratch.checked_add(entry.witness) else {
            return Ok(invalid);
        };
        self.check_cancel(t)?;
        let payer = t.limits.last().unwrap().clone();
        let mut temporary = 0;
        let child = match child {
            Some(policy) => {
                if steps != 0 {
                    self.take_steps(t, steps)?;
                }
                let working = if entry.form == COMBINE {
                    let Some(total) = workspace.checked_add(result_len) else {
                        return Ok(invalid);
                    };
                    total
                } else if entry.record == UNTAPED {
                    workspace
                } else {
                    0
                };
                let Some(retained) = SecretGrant::logical_size(policy.pattern_bytes(), private_len)
                else {
                    return Ok(outcome(0, 1, 0));
                };
                let Some(charge) = retained.checked_add(working) else {
                    return Ok(invalid);
                };
                if let Err(available) = self.admit(&payer, charge) {
                    return Ok(outcome(
                        charge,
                        if private || entry.form == COMBINE {
                            4
                        } else {
                            2
                        },
                        available,
                    ));
                }
                Some(Child {
                    policy,
                    retained,
                    working,
                    opaque,
                })
            }
            None => {
                if steps != 0 {
                    self.take_steps(t, steps)?;
                }
                if !draw {
                    let Some(charge) = workspace.checked_add(result_len) else {
                        return Ok(invalid);
                    };
                    if let Err(available) = self.admit(&payer, charge) {
                        return Ok(outcome(charge, 4, available));
                    }
                    temporary = charge;
                }
                None
            }
        };
        let n = count.max(1);
        let mut frame = Frame {
            views: 0,
            storage: Vec::new(),
            child,
            payer,
            temporary,
        };
        let views = match self.try_block(24 * (n + 5) as u64, None, 0, None) {
            Ok(views) => views,
            Err(stop) => {
                let charge = frame
                    .child
                    .as_ref()
                    .map_or(temporary, |c| c.retained + c.working);
                self.refund(frame.payer, charge);
                return Err(stop);
            }
        };
        frame.views = views;
        self.host.world.protected = Some(frame);
        let result = (|| {
            let witness = self.view_storage(entry.witness)?;
            let scratch = self.view_storage(entry.scratch)?;
            let result = self.view_storage(result_len)?;
            let mut copies = [0; MAX_PROTECTED_OPERANDS];
            for (i, &key) in keys.iter().enumerate() {
                copies[i] = self.view_storage(self.secret(key).unwrap().bytes.len() as u64)?;
            }
            if witness != 0 {
                self.host.world.protected_observed[DRAWN] += 1;
                let (block, offset) = self.check_write(witness, entry.witness as usize);
                let dest = &mut self.mem[block].bytes[offset..offset + entry.witness as usize];
                if hirsel_core_net::hse1::fill_host_random(dest).is_err() {
                    return Err(Stop::Cause("Cancelled"));
                }
            }
            let mut headers = [0; MAX_PROTECTED_OPERANDS + 5];
            for (i, h) in headers[..n + 5].iter_mut().enumerate() {
                *h = views + 24 * i as u64;
            }
            for (i, &key) in keys.iter().enumerate() {
                self.host.world.protected_observed[LOAN] += 1;
                let bytes = self.secret(key).unwrap().bytes.clone();
                if !bytes.is_empty() {
                    self.put(copies[i], &bytes);
                }
                self.put_header(headers[i], copies[i], bytes.len() as u64, 0);
            }
            if private {
                self.host.world.protected_observed[LOAN] += 1;
                self.put_header(views, self.load(private_source, 8), result_len, 0);
            }
            self.put_header(headers[n], witness, entry.witness, 0);
            for (i, &p) in a[7..9].iter().enumerate() {
                if p != 0 {
                    self.put_header(headers[n + i + 1], self.load(p, 8), public[i], 0);
                }
            }
            self.put_header(headers[n + 3], scratch, entry.scratch, entry.scratch);
            self.put_header(headers[n + 4], result, result_len, result_len);
            self.call(t, kernel, &headers[..n + 5])?;
            self.check_cancel(t)?;
            Ok(result)
        })();
        let mut frame = self.host.world.protected.take().unwrap();
        let reply = match result {
            Err(stop) => Err(stop),
            Ok(_) if update && !self.exclusive(keys) => Ok(denied),
            Ok(result) => {
                let value = if let Some(child) = frame.child.take() {
                    let bytes = Zeroizing::new(self.get(result, private_len as usize).to_vec());
                    let key = self.store_typed(
                        child.policy,
                        bytes,
                        frame.payer.clone(),
                        child.retained,
                        child.opaque,
                        validated.payload,
                    );
                    frame.temporary = child.working;
                    key
                } else {
                    if update {
                        let slot = self.host.world.secrets[keys[0] as usize].as_mut().unwrap();
                        let bytes = Arc::get_mut(&mut slot.secret.bytes).expect("exclusive slot");
                        bytes.replace_contents(
                            &self.mem[split(result).0].bytes[..private_len as usize],
                        );
                    }
                    public_len
                };
                if public_len != 0 {
                    let filled = self.load(out + 8, 8);
                    self.copy_bytes(
                        result + private_len,
                        self.load(out, 8) + filled,
                        public_len as usize,
                    );
                    self.store(out + 8, 8, filled + public_len);
                }
                self.host.world.protected_observed[COMMIT] += 1;
                Ok(outcome(value, 0, 0))
            }
        };
        self.erase(&frame);
        reply
    }

    fn erase(&mut self, frame: &Frame) {
        for &block in &frame.storage {
            use zeroize::Zeroize;
            self.mem[split(block).0].bytes.as_mut_slice().zeroize();
            self.free(block);
        }
        self.mem[split(frame.views).0].bytes.fill(0);
        self.free(frame.views);
        if let Some(child) = &frame.child {
            self.refund(frame.payer.clone(), child.retained + child.working);
        }
        if frame.temporary != 0 {
            self.refund(frame.payer.clone(), frame.temporary);
        }
        self.host.world.protected_observed[ERASED] += 1;
    }

    /// Task teardown of an abandoned frame refunds and erases it.
    pub(super) fn protected_teardown(&mut self) {
        if let Some(frame) = self.host.world.protected.take() {
            self.erase(&frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_core_ids::hex;
    use qualification::{contract_id, sha256};

    const KERNEL: &str = r#"core v1
type t0 = own "core@1/core/List[u8]" { items: seq u8 }
sig g0 = (&view t0, &view t0, &view t0, &view t0, &view t0, &mut t0, &mut t0) -> ()
pointee p0 = place t0
inst n0 = samples@0/ops/root [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 deref byte v7 : u8
  addr a1 = v1 field 0 deref byte v7 : u8
  addr a2 = v6 field 0 deref byte v7 : u8
b0(v0: ptr p0, v1: ptr p0, v2: ptr p0, v3: ptr p0, v4: ptr p0, v5: ptr p0, v6: ptr p0):
  v7: u64 = const 0
  address a0
  address a1
  address a2
  v8: u8 = read a0
  v9: u8 = read a1
  v10: u8 = bitxor v8, v9
  v11: u8 = const 7
  v12: u8 = bitxor v10, v11
  store a2, v12
  return
}
"#;

    fn task_for(machine: &mut Machine<'_>) -> Task {
        machine.host.sched.tasks.push(scheduler::Rec {
            id: 0,
            state: scheduler::State::Running,
            cancel: false,
            polls: 0,
            cancellable: true,
            cancelled: false,
            start: None,
            refunds: Vec::new(),
            unit: 0,
            notices: Default::default(),
        });
        machine.root_task(0)
    }

    #[test]
    fn interpreted_closure_and_every_current_role_precede_access() {
        let module = hirsel_core_ir::text::parse(KERNEL).unwrap();
        let layouts = hirsel_core_layout::compute(&module.types).unwrap();
        let mut machine = Machine::new(&module, layouts, 65536, &WorldInput::default());
        machine.install_statics().unwrap();
        machine.install_descriptors(None).unwrap();
        let mut task = task_for(&mut machine);
        let semantics = format!(
            "{} 2 0 1 0 bit - 2 left mix operator-provisioned 1 right mix operator-provisioned 1",
            "11".repeat(32)
        );
        let id = contract_id(&semantics);
        let name = hex::encode(&id);
        let authority: &'static str = format!("{name} {semantics}\n").leak();
        let inventory = Inventory::parse(authority).unwrap();
        let mut row = [0; 160];
        row[0] = 2;
        row[8] = 2;
        row[32] = 1;
        row[40] = 1;
        row[96..128].copy_from_slice(&id);
        row[128..].fill(42);
        let digest = coreir_digest(&module, FuncId(0), &row).unwrap();
        let other = hirsel_core_ir::text::parse(&KERNEL.replace("const 7", "const 8")).unwrap();
        let stale = coreir_digest(&other, FuncId(0), &row).unwrap();
        assert_ne!(digest, stale);
        let receipt = |tuple: [&str; 4], d: [u8; 32]| {
            format!(
                "{name} {} {} {} {}\n",
                hex::encode(&row[128..]),
                tuple.join(" "),
                hex::encode(&d),
                hex::encode(&sha256(authority.as_bytes()))
            )
        };
        let mut args = [0; 13];
        args[0] = machine.block(160, None, 0, None);
        machine.put(args[0], &row);
        args[1] = FN_BASE;
        for (i, role) in ["left", "right"].iter().enumerate() {
            let rights = inventory
                .parse_rights(&format!("{name}:{role}:mix"))
                .unwrap();
            args[2 + i] = machine.store_sealed(
                SecretPolicy::Protected(rights),
                Zeroizing::new(vec![1 + i as u8]),
                machine.root().clone(),
                0,
                true,
            );
        }
        args[7] = machine.host_view(&[]);
        args[8] = args[7];
        args[12] = machine.block(24, None, 0, None);
        let data = machine.block(1, None, 0, None);
        machine.put(data, &[0x55]);
        machine.put_header(args[12], data, 0, 1);
        let target = hirsel_core_layout::Target::X86_64Linux;
        let native = receipt(["llvm", target.triple(), target.cpu(), "speed"], digest);
        let good = receipt(EVAL, digest);
        let old = receipt(EVAL, stale);
        let mut swapped = args;
        swapped.swap(2, 3);
        let mut missing = args;
        missing[3] = u64::MAX;
        for (input, evidence) in [
            (args, ""),
            (args, &native),
            (args, &old),
            (swapped, &good),
            (missing, &good),
        ] {
            let reply = machine
                .invoke_with_evidence(
                    &mut task,
                    2,
                    false,
                    &input,
                    (authority, evidence, &inventory),
                )
                .unwrap();
            assert_eq!(reply, [0, 1, 0, 0]);
            assert_eq!(machine.get(data, 1), [0x55]);
            assert_eq!(machine.load(args[12] + 8, 8), 0);
            assert_eq!(machine.host.world.protected_observed, [0; 4]);
        }
        let reply = machine
            .invoke_with_evidence(&mut task, 2, false, &args, (authority, &good, &inventory))
            .unwrap();
        assert_eq!(reply, [1, 0, 0, 0]);
        assert_eq!(machine.get(data, 1), [1 ^ 2 ^ 7]);
        assert_eq!(machine.host.world.protected_observed, [2, 0, 1, 1]);
    }

    #[test]
    fn exclusive_update_only_publishes_the_reviewed_suffix() {
        let ir = r#"core v1
type t0 = own "core@1/core/List[u8]" { items: seq u8 }
sig g0 = (&view t0, &view t0, &view t0, &view t0, &mut t0, &mut t0) -> ()
pointee p0 = place t0
inst n0 = samples@0/ops/replace [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 deref byte v6 : u8
  addr a1 = v0 field 0 deref byte v7 : u8
  addr a2 = v0 field 0 deref byte v8 : u8
  addr a3 = v2 field 0 deref byte v6 : u8
  addr a4 = v3 field 0 deref byte v6 : u8
  addr a5 = v5 field 0 deref byte v6 : u8
  addr a6 = v5 field 0 deref byte v7 : u8
  addr a7 = v5 field 0 deref byte v8 : u8
  addr a8 = v5 field 0 deref byte v9 : u8
b0(v0: ptr p0, v1: ptr p0, v2: ptr p0, v3: ptr p0, v4: ptr p0, v5: ptr p0):
  v6: u64 = const 0
  v7: u64 = const 1
  v8: u64 = const 2
  v9: u64 = const 3
  address a0
  address a1
  address a2
  address a3
  address a4
  address a5
  address a6
  address a7
  address a8
  v10: u8 = read a0
  v11: u8 = read a1
  v12: u8 = read a2
  v13: u8 = read a3
  v14: u8 = read a4
  v15: u8 = bitxor v10, v13
  v16: u8 = bitxor v11, v13
  v17: u8 = bitxor v12, v13
  store a5, v15
  store a6, v16
  store a7, v17
  store a8, v14
  return
}
"#;
        let module = hirsel_core_ir::text::parse(ir).unwrap();
        let layouts = hirsel_core_layout::compute(&module.types).unwrap();
        let mut machine = Machine::new(&module, layouts, 65536, &WorldInput::default());
        machine.install_statics().unwrap();
        machine.install_descriptors(None).unwrap();
        let mut task = task_for(&mut machine);
        let inventory = Inventory::parse(AUTHORITY).unwrap();
        let name = "031fe1b67b40bd20b5011f94cd7ecde4de25e80054791707c076a1493aebe32d";
        let mut row = [0; 160];
        row[0] = 6;
        row[8] = 1;
        row[32] = 4;
        row[40] = 1;
        row[96..128].copy_from_slice(&hex::decode_lower_32(name).unwrap());
        row[128..].fill(42);
        let digest = coreir_digest(&module, FuncId(0), &row).unwrap();
        let receipt = format!(
            "{name} {} {} {} {}\n",
            hex::encode(&row[128..]),
            EVAL.join(" "),
            hex::encode(&digest),
            hex::encode(&sha256(AUTHORITY.as_bytes()))
        );
        let policy = SecretPolicy::Protected(
            inventory
                .parse_rights(&format!("{name}:pair:replace"))
                .unwrap(),
        );
        assert!(!policy.grantable());
        let key = machine.store_sealed(
            policy,
            Zeroizing::new(vec![1, 2, 3]),
            machine.root().clone(),
            0,
            true,
        );
        let mut args = [0; 13];
        args[0] = machine.block(160, None, 0, None);
        machine.put(args[0], &row);
        args[1] = FN_BASE;
        args[2] = key;
        args[7] = machine.host_view(&[7]);
        args[8] = machine.host_view(&[81]);
        args[12] = machine.block(24, None, 0, None);
        let data = machine.block(2, None, 0, None);
        machine.put(data, &[70, 0x55]);
        machine.put_header(args[12], data, 1, 2);
        let invoke = |m: &mut Machine<'_>, t: &mut Task| {
            m.invoke_with_evidence(t, 1, false, &args, (AUTHORITY, &receipt, &inventory))
        };
        let unchanged = |m: &Machine<'_>| {
            assert_eq!(m.get(data, 2), [70, 0x55]);
            assert_eq!(m.load(args[12] + 8, 8), 1);
            assert_eq!(m.secret(key).unwrap().bytes.as_slice(), [1, 2, 3]);
            assert_eq!(m.host.world.protected_observed, [0; 4]);
        };
        assert_eq!(invoke(&mut machine, &mut task).unwrap(), [0, 1, 0, 0]);
        unchanged(&machine);
        let layout = hex::decode_lower_32(
            "0ae6373925475d81459d1a58ac533b9d3b490fff88358d9511d1e101bdbb41de",
        )
        .unwrap();
        machine.host.world.secrets[key as usize]
            .as_mut()
            .unwrap()
            .secret
            .bytes = Arc::new(SecretBytes::with_payload(
            Zeroizing::new(vec![1, 2, 3]),
            Payload::Pair {
                layout,
                first: 1,
                second: 2,
            },
        ));
        let alias = machine.secret_share(key);
        assert_eq!(invoke(&mut machine, &mut task).unwrap(), [0, 1, 0, 0]);
        unchanged(&machine);
        machine.secret_drop(alias);
        let backing = machine.secret(key).unwrap().bytes.clone();
        assert_eq!(invoke(&mut machine, &mut task).unwrap(), [0, 1, 0, 0]);
        unchanged(&machine);
        drop(backing);
        machine.host.sched.tasks[0].cancel = true;
        assert!(matches!(
            invoke(&mut machine, &mut task),
            Err(Stop::Cause("Cancelled"))
        ));
        unchanged(&machine);
        assert_eq!(invoke(&mut machine, &mut task).unwrap(), [1, 0, 0, 0]);
        assert_eq!(machine.get(data, 2), [70, 81]);
        assert_eq!(machine.load(args[12] + 8, 8), 2);
        assert_eq!(machine.secret(key).unwrap().bytes.as_slice(), [6, 5, 4]);
        assert_eq!(machine.host.world.protected_observed, [1, 0, 1, 1]);
        assert_eq!(machine.root().used(), 0);
    }
}
