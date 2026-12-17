use super::*;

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

    pub fn unpack_module(&self, index: usize) -> DecodeResult<Module> {
        let entry = &self.bodies[index];
        let type_indices = &self.type_indices[entry.type_indices.clone()];
        let type_hooks = &self.type_hooks[entry.type_hooks.clone()];
        let sig_indices = &self.sig_indices[entry.sig_indices.clone()];
        let pointee_indices = &self.pointee_indices[entry.pointee_indices.clone()];
        let inst_indices = &self.inst_indices[entry.inst_indices.clone()];
        let statics_bytes = &self.raw[entry.statics_bytes.clone()];
        let functions_bytes = &self.raw[entry.functions_bytes.clone()];
        let listed =
            crate::decode::DecodeBudget::listed(statics_bytes.len() + functions_bytes.len());
        let budget = listed.debit();
        let pool_to_local = Self::build_pool_map(
            self.types.len(),
            type_indices,
            Some("duplicate packed type pool index in body"),
            &budget,
        )?;
        let sig_pool_to_local =
            Self::build_pool_map(self.signatures.len(), sig_indices, None, &budget)?;
        let pt_pool_to_local =
            Self::build_pool_map(self.pointees.len(), pointee_indices, None, &budget)?;
        struct UnpackRemap<'a> {
            types: &'a PoolMap,
            sigs: &'a PoolMap,
            pts: &'a PoolMap,
            missing: bool,
        }
        impl RefMap for UnpackRemap<'_> {
            fn ty(&mut self, r: TypeRef) -> TypeRef {
                match self.types.get(r.0) {
                    Some(local) => TypeRef(local),
                    None => {
                        self.missing = true;
                        r
                    }
                }
            }
            fn sig(&mut self, s: SigRef) -> SigRef {
                match self.sigs.get(s.0) {
                    Some(local) => SigRef(local),
                    None => {
                        self.missing = true;
                        s
                    }
                }
            }
            fn pointee(&mut self, p: PtRef) -> PtRef {
                match self.pts.get(p.0) {
                    Some(local) => PtRef(local),
                    None => {
                        self.missing = true;
                        p
                    }
                }
            }
        }
        let mut types = Vec::with_capacity(type_indices.len());
        let mut hook_cursor = 0usize;
        for (local, &pool_idx) in type_indices.iter().enumerate() {
            let mut shape = self.types[pool_idx as usize].clone();
            let mut remap = UnpackRemap {
                types: &pool_to_local,
                sigs: &sig_pool_to_local,
                pts: &pt_pool_to_local,
                missing: false,
            };
            shape.map_refs(&mut remap);
            if remap.missing {
                return Err(wire::invalid("packed type references unmapped pool entry"));
            }
            if let Some(&(hook_local, hooks)) = type_hooks.get(hook_cursor)
                && hook_local as usize == local
            {
                hook_cursor += 1;
                shape.finalizer = hooks[0];
                shape.clone = hooks[1];
                shape.codec = hooks[2];
                shape.key_codec = hooks[3];
            }
            types.push(std::sync::Arc::new(shape));
        }
        let mut signatures = Vec::with_capacity(sig_indices.len());
        for &pool_idx in sig_indices {
            let mut sig = self.signatures[pool_idx as usize].clone();
            if !remap_signature_checked(
                &mut sig,
                |pool| pool_to_local.get(pool),
                |pool| pt_pool_to_local.get(pool),
            ) {
                return Err(wire::invalid(
                    "packed signature references unmapped pool entry",
                ));
            }
            signatures.push(sig);
        }
        let mut pointees = Vec::with_capacity(pointee_indices.len());
        for &pool_idx in pointee_indices {
            let mut pt = self.pointees[pool_idx as usize].clone();
            let mut remap = UnpackRemap {
                types: &pool_to_local,
                sigs: &sig_pool_to_local,
                pts: &pt_pool_to_local,
                missing: false,
            };
            pt.map_refs(&mut remap);
            if remap.missing {
                return Err(wire::invalid(
                    "packed pointee references unmapped pool entry",
                ));
            }
            pointees.push(pt);
        }
        let mut statics_in = Read::raw(statics_bytes, &budget);
        let static_count = statics_in.count()?;
        let statics = statics_in.read_vec(static_count, Read::static_data)?;
        let mut instances = Vec::with_capacity(inst_indices.len());
        for &pool_idx in inst_indices {
            let (base_key, _) = &self.instances[pool_idx as usize];
            let mut key = base_key.clone();
            for arg in &mut key.arguments {
                let Some(local) = pool_to_local.get(arg.0) else {
                    return Err(wire::invalid(
                        "packed instance references unmapped pool type",
                    ));
                };
                arg.0 = local;
            }
            instances.push(key);
        }
        let mut funcs_in = Read::raw(functions_bytes, &budget);
        let func_count = funcs_in.count()?;
        let functions = funcs_in.read_vec(func_count, row_pool::read_function)?;
        let module = Module {
            types,
            signatures,
            pointees,
            statics,
            instances,
            functions,
            ..Module::default()
        };
        statics_in.check_globals(&module)?;
        statics_in.end()?;
        funcs_in.check_globals(&module)?;
        funcs_in.end()?;
        Ok(module)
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

fn remap_signature_checked(
    sig: &mut Signature,
    mut map_ty: impl FnMut(u32) -> Option<u32>,
    mut map_pt: impl FnMut(u32) -> Option<u32>,
) -> bool {
    for param in &mut sig.params {
        if let Some(pt) = param.pointee_mut() {
            let Some(local) = map_pt(pt.0) else {
                return false;
            };
            pt.0 = local;
        }
        if let Some(t) = param.row_mut() {
            let Some(local) = map_ty(t.0) else {
                return false;
            };
            t.0 = local;
        }
    }
    for res in &mut sig.results {
        if let Some(pt) = res.pt_mut() {
            let Some(local) = map_pt(pt.0) else {
                return false;
            };
            pt.0 = local;
        }
    }
    if let Some(dest) = &mut sig.dest {
        let Some(local) = map_ty(dest.0) else {
            return false;
        };
        dest.0 = local;
    }
    true
}
