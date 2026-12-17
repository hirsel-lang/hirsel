//! Exclusive byte scopes. A backing remembers its logical payer separately
//! from the physical size the provider must get back. Exit reparents live
//! charges and returns unused credit, even when the value escapes the scope.
use super::*;
use frame::release_zstd as z;

pub(super) const ENTER: &str = "release_zstd_limit_enter";
pub(super) const ALLOCATE: &str = "hirsel_release_zstd_alloc";
pub(super) const RELEASE: &str = "hirsel_release_zstd_free";

impl function::Function<'_, '_, '_> {
    pub(in crate::core) fn component_enter(&mut self, bytes: Value) -> Result<(Value, Value)> {
        let slot =
            self.b
                .create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 16, 3));
        let scope = self.b.ins().stack_addr(types::I64, slot, 0);
        let f = self.ctx();
        let r = self.calls.c_named(
            self.object,
            &mut self.b,
            ENTER,
            None,
            &[P, P, U],
            &[B, U],
            &[f, scope, bytes],
        )?;
        Ok((r[0], r[1]))
    }
}

impl Service<'_, '_, '_> {
    pub(super) fn icon(&mut self, n: u64) -> Value {
        self.b.ins().iconst(types::I64, n as i64)
    }

    pub(super) fn enter(&mut self) {
        let [f, scope, bytes] = self.args[..] else {
            unreachable!("the closed service signature was checked before emission")
        };
        let parent = self.word(f, z::CURRENT);
        let available = self.word(parent, 0);
        let (after, short) = self.b.ins().usub_overflow(available, bytes);
        let no = self.b.create_block();
        let yes = self.b.create_block();
        self.b.ins().brif(short, no, &[], yes, &[]);
        self.b.switch_to_block(no);
        let denied = self.b.ins().iconst(types::I8, 0);
        self.ret(&[denied, available]);
        self.b.switch_to_block(yes);
        self.put(after, parent, 0);
        self.put(bytes, scope, 0);
        self.put(parent, scope, z::PARENT);
        self.put(scope, f, z::CURRENT);
        let ok = self.b.ins().iconst(types::I8, 1);
        let zero = self.icon(0);
        self.ret(&[ok, zero]);
    }

    // Visit only slots owned by this session. Exit visits every slot.
    // Allocation and release stop at the first matching address (zero
    // for a free slot). A failed lookup must never reach the provider.
    fn slots(&mut self, f: Value, find: Option<Value>, end: ir::Block) -> Value {
        let token = self.word(f, z::TOKEN);
        let start = self.b.ins().iadd_imm_s(token, z::BACKINGS as i64);
        let limit = self.b.ins().iadd_imm_s(token, z::SESSION as i64);
        let head = self.b.create_block();
        let slot = self.b.append_block_param(head, types::I64);
        let body = self.b.create_block();
        self.b.ins().jump(head, &[start.into()]);
        self.b.switch_to_block(head);
        let more = self.b.ins().icmp(IntCC::UnsignedLessThan, slot, limit);
        self.b.ins().brif(more, body, &[], end, &[]);
        self.b.switch_to_block(body);
        let next = self.b.ins().iadd_imm_s(slot, z::STRIDE as i64);
        if let Some(key) = find {
            let at = self.word(slot, 0);
            let found = self.b.ins().icmp(IntCC::Equal, at, key);
            let hit = self.b.create_block();
            self.b.ins().brif(found, hit, &[], head, &[next.into()]);
            self.b.switch_to_block(hit);
        } else {
            let current = self.word(f, z::CURRENT);
            let parent = self.word(current, z::PARENT);
            let payer = self.word(slot, z::PAYER);
            let owned = self.b.ins().icmp(IntCC::Equal, payer, current);
            let target = self.b.ins().select(owned, parent, payer);
            self.put(target, slot, z::PAYER);
            self.b.ins().jump(head, &[next.into()]);
            self.b.switch_to_block(end);
        }
        slot
    }

    pub(super) fn exit(&mut self) {
        let f = self.args[0];
        let current = self.word(f, z::CURRENT);
        let parent = self.word(current, z::PARENT);
        let ok = self.b.create_block();
        let fault = self.b.create_block();
        self.b.ins().brif(parent, ok, &[], fault, &[]);
        self.b.switch_to_block(fault);
        self.status(f, z::FAULT);
        self.ret(&[]);
        self.b.switch_to_block(ok);
        let end = self.b.create_block();
        self.slots(f, None, end);
        let available = self.word(parent, 0);
        let refund = self.word(current, 0);
        let after = self.b.ins().iadd(available, refund);
        self.put(after, parent, 0);
        self.put(parent, f, z::CURRENT);
        self.ret(&[]);
    }

    pub(super) fn allocate(&mut self) -> Result<()> {
        let [f, growing, size, align, charge, overflow, _] = self.args[..] else {
            unreachable!("the closed service signature was checked before emission")
        };
        let zero = self.icon(0);
        let payer = self.word(f, z::CURRENT);
        let room = self.word(payer, 0);
        let (after, short) = self.b.ins().usub_overflow(room, charge);
        let short = self.b.ins().bor(short, overflow);
        let bad_align = self
            .b
            .ins()
            .icmp_imm_s(IntCC::UnsignedGreaterThan, align, 8);
        let refuse = self.b.create_block();
        let admit = self.b.create_block();
        let sized = self.b.create_block();
        let empty = self.b.create_block();
        let host = self.b.create_block();
        let fault = self.b.create_block();
        let success = self.b.create_block();
        let input = self.word(f, z::INPUT);
        let output = self.word(f, z::OUTPUT);
        let source = self.b.ins().icmp(IntCC::Equal, growing, input);
        let dest = self.b.ins().icmp(IntCC::Equal, growing, output);
        let borrowed = self.b.ins().bor(source, dest);
        let invalid = self.b.ins().bor(borrowed, bad_align);
        self.b.ins().brif(invalid, fault, &[], admit, &[]);
        self.b.switch_to_block(admit);
        self.b.ins().brif(short, refuse, &[], sized, &[]);
        self.b.switch_to_block(sized);
        self.b.ins().brif(size, host, &[], empty, &[]);
        self.b.switch_to_block(empty);
        let empty_ok = self.b.create_block();
        self.b.ins().brif(charge, fault, &[], empty_ok, &[]);
        self.b.switch_to_block(empty_ok);
        let sentinel = self.icon(frame::ALIGN);
        self.ret(&[sentinel, zero, zero]);
        self.b.switch_to_block(host);
        // Buffers can be allocated only by an admitted constructor.
        let opening = self.word(f, z::OPENING);
        let bound = self.word(payer, z::PARENT);
        let allowed = self.b.create_block();
        let scoped = self.b.create_block();
        self.b.ins().brif(opening, allowed, &[], fault, &[]);
        self.b.switch_to_block(allowed);
        self.b.ins().brif(bound, scoped, &[], fault, &[]);
        self.b.switch_to_block(scoped);
        let slot = self.slots(f, Some(zero), fault);
        let owner = self.word(f, frame::STATE);
        let align = self.icon(frame::ALIGN);
        let status = self
            .provider(ALLOCATE, &[P, U, U, P], &[K], &[owner, size, align, slot])?
            .unwrap();
        let failed = self.b.create_block();
        self.b.ins().brif(status, failed, &[], success, &[]);
        self.b.switch_to_block(failed);
        self.status(f, z::CAPACITY);
        self.ret(&[zero, charge, zero]);
        self.b.switch_to_block(success);
        let data = self.word(slot, 0);
        let present = self.b.create_block();
        self.b.ins().brif(data, present, &[], fault, &[]);
        self.b.switch_to_block(present);
        self.put(after, payer, 0);
        self.put(size, slot, z::PHYSICAL);
        self.put(charge, slot, z::CHARGE);
        self.put(payer, slot, z::PAYER);
        self.ret(&[data, zero, zero]);
        self.b.switch_to_block(fault);
        self.status(f, z::FAULT);
        self.ret(&[zero, charge, zero]);
        self.b.switch_to_block(refuse);
        self.ret(&[zero, charge, room]);
        Ok(())
    }

    pub(super) fn refund(&mut self, f: Value, ptr: Value, bytes: Value) -> Result<()> {
        let zero = self.icon(0);
        let done = self.b.create_block();
        let check = self.b.create_block();
        let find = self.b.create_block();
        let free = self.b.create_block();
        let fault = self.b.create_block();
        self.b.ins().brif(bytes, check, &[], done, &[]);
        self.b.switch_to_block(check);
        self.b.ins().brif(ptr, find, &[], fault, &[]);
        self.b.switch_to_block(find);
        let slot = self.slots(f, Some(ptr), fault);
        let size = self.word(slot, z::PHYSICAL);
        let exact = self.b.ins().icmp(IntCC::Equal, bytes, size);
        self.b.ins().brif(exact, free, &[], fault, &[]);
        self.b.switch_to_block(free);
        let payer = self.word(slot, z::PAYER);
        let charge = self.word(slot, z::CHARGE);
        let room = self.word(payer, 0);
        let after = self.b.ins().iadd(room, charge);
        self.put(after, payer, 0);
        self.put(zero, slot, 0);
        self.put(zero, slot, z::PAYER);
        let owner = self.word(f, frame::STATE);
        let align = self.icon(frame::ALIGN);
        self.provider(RELEASE, &[P, P, U, U], &[], &[owner, ptr, size, align])?;
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(fault);
        self.status(f, z::FAULT);
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(done);
        Ok(())
    }
}
