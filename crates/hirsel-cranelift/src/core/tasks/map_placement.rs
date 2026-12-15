use super::*;

#[derive(Clone, Copy)]
pub(in crate::core) struct HashStateCache {
    state: Value,
    words: [Value; 5],
    dirty: bool,
}

impl Function<'_, '_, '_> {
    pub(in crate::core) fn flush_hash_state(&mut self) {
        if let Some(cache) = self.hash_state.take()
            && cache.dirty
        {
            for (i, word) in cache.words.into_iter().enumerate() {
                let flags = self.hash_state_flags(i);
                self.b.ins().store(flags, word, cache.state, (i * 8) as i32);
            }
        }
    }

    pub(super) fn map_fast_salt(&mut self, index: i32) -> Value {
        let ctx = self.ctx();
        let at = memory_layout::CONTEXT_MAP_FAST_SALT as i32 + index * 8;
        self.b
            .ins()
            .load(types::I64, Self::invariant_ctx_flags(), ctx, at)
    }

    pub(super) fn map_fold(&mut self, a: Value, b: Value) -> Value {
        let lo = self.b.ins().imul(a, b);
        let hi = self.b.ins().umulhi(a, b);
        self.b.ins().bxor(lo, hi)
    }

    fn sip_round(&mut self, lanes: &mut [Value; 4]) {
        let [v0, v1, v2, v3] = lanes;
        *v0 = self.b.ins().iadd(*v0, *v1);
        *v1 = self.b.ins().rotl_imm_u(*v1, 13);
        *v1 = self.b.ins().bxor(*v1, *v0);
        *v0 = self.b.ins().rotl_imm_u(*v0, 32);
        *v2 = self.b.ins().iadd(*v2, *v3);
        *v3 = self.b.ins().rotl_imm_u(*v3, 16);
        *v3 = self.b.ins().bxor(*v3, *v2);
        *v0 = self.b.ins().iadd(*v0, *v3);
        *v3 = self.b.ins().rotl_imm_u(*v3, 21);
        *v3 = self.b.ins().bxor(*v3, *v0);
        *v2 = self.b.ins().iadd(*v2, *v1);
        *v1 = self.b.ins().rotl_imm_u(*v1, 17);
        *v1 = self.b.ins().bxor(*v1, *v2);
        *v2 = self.b.ins().rotl_imm_u(*v2, 32);
    }

    pub(super) fn map_hash_word(&mut self, word: Value, key_offset: usize) -> Value {
        let ctx = self.ctx();
        let key_flags = Self::invariant_ctx_flags();
        let mut lanes = [0, 8, 16, 24].map(|off| {
            self.b
                .ins()
                .load(types::I64, key_flags, ctx, (key_offset + off) as i32)
        });
        let tail = self.b.ins().iconst(types::I64, (8u64 << 56) as i64);
        for message in [word, tail] {
            lanes[3] = self.b.ins().bxor(lanes[3], message);
            self.sip_round(&mut lanes);
            lanes[0] = self.b.ins().bxor(lanes[0], message);
        }
        lanes[2] = self.b.ins().bxor_imm_u(lanes[2], 0xff);
        for _ in 0..3 {
            self.sip_round(&mut lanes);
        }
        let left = self.b.ins().bxor(lanes[0], lanes[1]);
        let right = self.b.ins().bxor(lanes[2], lanes[3]);
        self.b.ins().bxor(left, right)
    }

    pub(super) fn map_hash_start(&mut self, state: Value, key_offset: usize) {
        if let Some(cache) = self.hash_state
            && cache.state != state
        {
            self.flush_hash_state();
        }
        let ctx = self.ctx();
        let key_flags = Self::invariant_ctx_flags();
        let v0 = self
            .b
            .ins()
            .load(types::I64, key_flags, ctx, key_offset as i32);
        let v1 = self
            .b
            .ins()
            .load(types::I64, key_flags, ctx, (key_offset + 8) as i32);
        let v2 = self
            .b
            .ins()
            .load(types::I64, key_flags, ctx, (key_offset + 16) as i32);
        let v3 = self
            .b
            .ins()
            .load(types::I64, key_flags, ctx, (key_offset + 24) as i32);
        let zero = self.b.ins().iconst(types::I64, 0);
        self.hash_state = Some(HashStateCache {
            state,
            words: [v0, v1, v2, v3, zero],
            dirty: true,
        });
    }

    pub(super) fn map_hash_add_word(&mut self, state: Value, word: Value) {
        let mut words = if let Some(cache) = self.hash_state
            && cache.state == state
        {
            cache.words
        } else {
            self.flush_hash_state();
            let f = [0, 1, 2, 3, 4].map(|i| self.hash_state_flags(i));
            [0, 1, 2, 3, 4].map(|i| self.b.ins().load(types::I64, f[i], state, (i * 8) as i32))
        };
        let mut lanes = [words[0], words[1], words[2], words[3]];
        lanes[3] = self.b.ins().bxor(lanes[3], word);
        self.sip_round(&mut lanes);
        lanes[0] = self.b.ins().bxor(lanes[0], word);
        let len = self.b.ins().iadd_imm_s(words[4], 8);
        words = [lanes[0], lanes[1], lanes[2], lanes[3], len];
        self.hash_state = Some(HashStateCache {
            state,
            words,
            dirty: true,
        });
    }

    pub(super) fn map_hash_finish(&mut self, state: Value) -> Value {
        let words = if let Some(cache) = self.hash_state
            && cache.state == state
        {
            cache.words
        } else {
            self.flush_hash_state();
            let f = [0, 1, 2, 3, 4].map(|i| self.hash_state_flags(i));
            [0, 1, 2, 3, 4].map(|i| self.b.ins().load(types::I64, f[i], state, (i * 8) as i32))
        };
        let mut lanes = [words[0], words[1], words[2], words[3]];
        let final_word = self.b.ins().ishl_imm_u(words[4], 56);
        lanes[3] = self.b.ins().bxor(lanes[3], final_word);
        self.sip_round(&mut lanes);
        lanes[0] = self.b.ins().bxor(lanes[0], final_word);
        lanes[2] = self.b.ins().bxor_imm_u(lanes[2], 0xff);
        for _ in 0..3 {
            self.sip_round(&mut lanes);
        }
        let left = self.b.ins().bxor(lanes[0], lanes[1]);
        let right = self.b.ins().bxor(lanes[2], lanes[3]);
        self.b.ins().bxor(left, right)
    }

    pub(super) fn map_place_bytes(&mut self, bytes: Value, len: Value) -> Value {
        let s0 = self.map_fast_salt(0);
        let s1 = self.map_fast_salt(1);
        let head = self.b.create_block();
        let chunk = self.b.create_block();
        let tail = self.b.create_block();
        for _ in 0..3 {
            self.b.append_block_param(head, types::I64);
        }
        self.b
            .ins()
            .jump(head, &[bytes.into(), len.into(), s0.into()]);
        self.b.switch_to_block(head);
        let p = self.b.block_params(head)[0];
        let n = self.b.block_params(head)[1];
        let z = self.b.block_params(head)[2];
        let more = self
            .b
            .ins()
            .icmp_imm_u(ir::condcodes::IntCC::UnsignedGreaterThan, n, 16);
        self.b.ins().brif(more, chunk, &[], tail, &[]);
        self.b.switch_to_block(chunk);
        let flags = Self::program_mem_flags();
        let low = self.b.ins().load(types::I64, flags, p, 0);
        let high = self.b.ins().load(types::I64, flags, p, 8);
        let a = self.b.ins().bxor(z, low);
        let b = self.b.ins().bxor(s1, high);
        let next_z = self.map_fold(a, b);
        let next_p = self.b.ins().iadd_imm_s(p, 16);
        let next_n = self.b.ins().iadd_imm_s(n, -16);
        self.b
            .ins()
            .jump(head, &[next_p.into(), next_n.into(), next_z.into()]);
        self.b.switch_to_block(tail);

        let zero = self.b.ins().iconst(types::I64, 0);
        let eight = self.b.ins().iconst(types::I64, 8);
        let above_eight = self
            .b
            .ins()
            .icmp_imm_u(ir::condcodes::IntCC::UnsignedGreaterThan, n, 8);
        let low_len = self.b.ins().select(above_eight, eight, n);
        let high_len = self.b.ins().iadd_imm_s(n, -8);
        let high_len = self.b.ins().select(above_eight, high_len, zero);
        let w0 = self.map_place_tail(p, low_len);
        let high = self.b.ins().iadd_imm_s(p, 8);
        let w1 = self.map_place_tail(high, high_len);
        let a = self.b.ins().bxor(z, w0);
        let b = self.b.ins().bxor(s1, w1);
        let b = self.b.ins().iadd(b, len);
        let t = self.map_fold(a, b);
        let mix = self
            .b
            .ins()
            .iconst(types::I64, hirsel_core_layout::map_index::MIX as i64);
        self.map_fold(t, mix)
    }

    fn map_place_tail(&mut self, p: Value, n: Value) -> Value {
        let mut word = self.b.ins().iconst(types::I64, 0);
        let mut consumed = word;
        let flags = Self::program_mem_flags();
        for (bytes, ty) in [
            (8, types::I64),
            (4, types::I32),
            (2, types::I16),
            (1, types::I8),
        ] {
            let next = self.b.ins().iadd_imm_s(consumed, bytes);
            let enough =
                self.b
                    .ins()
                    .icmp(ir::condcodes::IntCC::UnsignedGreaterThanOrEqual, n, next);
            let load = self.b.create_block();
            let done = self.b.create_block();
            self.b.append_block_param(done, types::I64);
            self.b.append_block_param(done, types::I64);
            self.b
                .ins()
                .brif(enough, load, &[], done, &[consumed.into(), word.into()]);
            self.b.switch_to_block(load);
            let at = self.b.ins().iadd(p, consumed);
            let element = self.b.ins().load(ty, flags, at, 0);
            let element = if bytes == 8 {
                element
            } else {
                self.b.ins().uextend(types::I64, element)
            };
            let shift = self.b.ins().ishl_imm(consumed, 3);
            let part = self.b.ins().ishl(element, shift);
            let combined = self.b.ins().bor(word, part);
            self.b.ins().jump(done, &[next.into(), combined.into()]);
            self.b.switch_to_block(done);
            consumed = self.b.block_params(done)[0];
            word = self.b.block_params(done)[1];
        }
        word
    }
}
