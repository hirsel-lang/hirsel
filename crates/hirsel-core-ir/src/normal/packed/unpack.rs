use super::*;
use std::collections::HashMap;

enum PoolMap {
    Dense(Vec<u32>),
    Sparse(HashMap<u32, u32>),
}

impl PoolMap {
    #[inline]
    fn get(&self, pool: u32) -> Option<u32> {
        match self {
            Self::Dense(table) => table.get(pool as usize).copied().filter(|&v| v != u32::MAX),
            Self::Sparse(map) => map.get(&pool).copied(),
        }
    }
}

impl PackedClosure {
    fn build_pool_map(
        pool_len: usize,
        indices: &[u32],
        dup_err: Option<&'static str>,
        scratch: &Debit<'_>,
    ) -> DecodeResult<PoolMap> {
        if pool_len == 0 {
            return Ok(PoolMap::Dense(Vec::new()));
        }
        if pool_len <= 65_536 {
            let table_bytes = pool_len.saturating_mul(std::mem::size_of::<u32>());
            scratch.charge_bytes(table_bytes)?;
            let mut table = vec![u32::MAX; pool_len];
            for (local, &pool) in indices.iter().enumerate() {
                let slot = &mut table[pool as usize];
                if *slot != u32::MAX {
                    if let Some(err) = dup_err {
                        return Err(wire::invalid(err));
                    }
                    continue;
                }
                *slot = local as u32;
            }
            Ok(PoolMap::Dense(table))
        } else {
            let map_bytes = indices
                .len()
                .saturating_mul(std::mem::size_of::<(u32, u32)>())
                .saturating_mul(4);
            scratch.charge_bytes(map_bytes)?;
            let mut map = HashMap::with_capacity(indices.len());
            for (local, &pool) in indices.iter().enumerate() {
                if map.contains_key(&pool) {
                    if let Some(err) = dup_err {
                        return Err(wire::invalid(err));
                    }
                    continue;
                }
                map.insert(pool, local as u32);
            }
            Ok(PoolMap::Sparse(map))
        }
    }

    pub fn unpack_body(
        &self,
        index: usize,
        expected_len: u64,
        scratch: &Debit<'_>,
    ) -> DecodeResult<Option<Vec<u8>>> {
        let entry = &self.bodies[index];
        let type_indices = &self.type_indices[entry.type_indices.clone()];
        let type_hooks = &self.type_hooks[entry.type_hooks.clone()];
        let sig_indices = &self.sig_indices[entry.sig_indices.clone()];
        let pointee_indices = &self.pointee_indices[entry.pointee_indices.clone()];
        let inst_indices = &self.inst_indices[entry.inst_indices.clone()];
        let statics_bytes = &self.raw[entry.statics_bytes.clone()];
        let functions_bytes = &self.raw[entry.functions_bytes.clone()];
        let expected_len = usize::try_from(expected_len)
            .map_err(|_| DecodeError::Limit(scratch.bytes_overflow()))?;
        let output = scratch.scratch();
        let empty = Module::default();
        let mut order = ModuleOrder::new(&empty);
        let mut out = Write::raw_writer(&mut order);
        output.reserve(&mut out.bytes, expected_len)?;
        out.raw_limit = Some(expected_len);
        let map_scratch = scratch.scratch();
        let pool_to_local = Self::build_pool_map(
            self.types.len(),
            type_indices,
            Some("duplicate packed type pool index in body"),
            &map_scratch,
        )?;
        let sig_pool_to_local =
            Self::build_pool_map(self.signatures.len(), sig_indices, None, &map_scratch)?;
        let pt_pool_to_local =
            Self::build_pool_map(self.pointees.len(), pointee_indices, None, &map_scratch)?;
        let local = |pool| pool_to_local.get(pool);
        let local_sig = |pool| sig_pool_to_local.get(pool);
        let local_pt = |pool| pt_pool_to_local.get(pool);
        out.type_map = Some(&local);
        out.sig_map = Some(&local_sig);
        out.pt_map = Some(&local_pt);
        out.raw(BODY_MAGIC);
        out.count(type_indices.len());
        let mut hook_cursor = 0usize;
        for (local, &pool_idx) in type_indices.iter().enumerate() {
            if out.raw_overflow {
                return Ok(None);
            }
            scratch.check()?;
            let hooks = if let Some(&(hook_local, hooks)) = type_hooks.get(hook_cursor)
                && hook_local as usize == local
            {
                hook_cursor += 1;
                hooks
            } else {
                [None; 4]
            };
            wire::shape::write_raw_shape(&self.types[pool_idx as usize], hooks, &mut out);
            if out.unmapped {
                return Err(wire::invalid("packed type references unmapped pool entry"));
            }
        }
        out.count(sig_indices.len());
        for &pool_idx in sig_indices {
            if out.raw_overflow {
                return Ok(None);
            }
            scratch.check()?;
            self.signatures[pool_idx as usize].write(&mut out);
            if out.unmapped {
                return Err(wire::invalid(
                    "packed signature references unmapped pool entry",
                ));
            }
        }
        out.count(pointee_indices.len());
        for &pool_idx in pointee_indices {
            if out.raw_overflow {
                return Ok(None);
            }
            scratch.check()?;
            self.pointees[pool_idx as usize].write(&mut out);
            if out.unmapped {
                return Err(wire::invalid(
                    "packed pointee references unmapped pool entry",
                ));
            }
        }
        out.raw(statics_bytes);
        out.count(inst_indices.len());
        for &pool_idx in inst_indices {
            if out.raw_overflow {
                return Ok(None);
            }
            scratch.check()?;
            let (base_key, closures) = &self.instances[pool_idx as usize];
            wire::shape::write_raw_instance(base_key, closures, &mut out);
            if out.unmapped {
                return Err(wire::invalid(
                    "packed instance references unmapped pool type",
                ));
            }
        }
        out.raw(functions_bytes);
        if out.raw_overflow || out.bytes.len() != expected_len {
            return Ok(None);
        }
        scratch.absorb(output);
        Ok(Some(out.bytes))
    }
}
