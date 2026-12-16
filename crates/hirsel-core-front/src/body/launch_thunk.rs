//! The DRV-4 launch thunk of a hosted primary and its producer.
use super::*;

/// Whether each source parameter of `fd` occupies a word of `sig`.
fn carried_words(c: &mut Cx<'_, '_, '_>, fd: &FnDecl, sig: &Signature) -> Option<Vec<bool>> {
    if sig.params.len() == fd.params.len() {
        return Some(vec![true; fd.params.len()]);
    }
    let words = fd
        .params
        .iter()
        .map(|param| Some(param.mode == Mode::Mut || !matches!(c.rep(param.ty).ok()?, Rep::None)))
        .collect::<Option<Vec<_>>>()?;
    (words.iter().filter(|w| **w).count() == sig.params.len()).then_some(words)
}

fn abi_params(abi: &scalar_abi::SignatureAbi, len: usize) -> Vec<bool> {
    (0..len)
        .map(|i| abi.params.get(i).copied().unwrap_or(false))
        .collect()
}

impl Emitter {
    /// Emit the launch thunk `(D..., P...) -> Result[(), E]` of the hosted
    /// `primary`, whose final `take` parameter is the success value of
    /// `producer`, as a module root with its PROG-9 descriptor. The thunk calls
    /// the producer, returns its error, and moves its success value into the
    /// primary. Returns the root's metadata and its identity bytes.
    pub fn emit_launch_thunk(
        &mut self,
        p: &Program,
        primary: usize,
        producer: usize,
    ) -> Option<(super::PackExportMeta, Vec<u8>)> {
        let (primary_fd, producer_fd) = (&p.fns[primary], &p.fns[producer]);
        if !primary_fd.generics.is_empty() || !producer_fd.generics.is_empty() {
            return None;
        }
        let waits = primary_fd.waits || producer_fd.waits;
        let (moved, driver) = primary_fd.params.split_last()?;
        if moved.mode != Mode::Take {
            return None;
        }
        let parameters: Vec<(Mode, TyId)> = (driver.iter().chain(&producer_fd.params))
            .map(|param| (param.mode, param.ty))
            .collect();
        let mut marks = match p.types.kind(primary_fd.callable) {
            TyKind::Fn(_, _, marks, Callable::Plain) => *marks,
            _ => return None,
        };
        marks.waits = waits;
        let thunk_kind = || {
            TyKind::Fn(
                parameters.clone(),
                primary_fd.result,
                marks,
                Callable::Plain,
            )
        };

        let mut c = Cx::new(p, primary, self);
        c.generated = true;
        c.entry = false;
        let n = c.header;
        let (primary_raw, primary_sig) = c.instance_row(primary, &[], n).ok()?;
        let (_, producer_sig) = c.instance_row(producer, &[], n).ok()?;
        let primary_signature = c.e.module.signatures[primary_sig.index()].clone();
        let producer_signature = c.e.module.signatures[producer_sig.index()].clone();
        let primary_words = carried_words(&mut c, primary_fd, &primary_signature)?;
        let producer_words = carried_words(&mut c, producer_fd, &producer_signature)?;
        let driver_words = primary_words[..driver.len()].iter().filter(|w| **w).count();
        let conventions = &c.e.source_signatures.conventions;
        let default = scalar_abi::SignatureAbi::default();
        let primary_abi = conventions.get(primary_sig.index()).unwrap_or(&default);
        let producer_abi = conventions.get(producer_sig.index()).unwrap_or(&default);
        let mut abi_flags = abi_params(primary_abi, primary_signature.params.len());
        abi_flags.truncate(driver_words);
        abi_flags.extend(abi_params(producer_abi, producer_signature.params.len()));
        let abi = scalar_abi::SignatureAbi {
            params: abi_flags,
            result: primary_abi.result,
            indirect: false,
        };
        let mut sig = primary_signature.clone();
        sig.params.truncate(driver_words);
        sig.params.extend(producer_signature.params.iter().copied());
        sig.anchors.clear();
        sig.never = false;

        let mut key = c.e.module.instances
            [c.e.module.functions[primary_raw.index()].instance.index()]
        .clone();
        key.definition.item_mut().name.push_str("$launch");
        if c.e.find_func(&key).is_some() {
            return None;
        }
        let path = key.definition.clone();
        let row = c.e.add_function_abi(key.clone(), sig.clone(), abi);
        c.func = Some(row);
        c.emitted = Some(c.e.module.functions[row.index()].signature);
        let callable = c.t.mk(thunk_kind());
        let mut generated = primary_fd.clone();
        generated.path = path;
        generated.params = driver.iter().chain(&producer_fd.params).cloned().collect();
        generated.callable = callable;
        generated.waits = waits;
        generated.anchors.clear();
        generated.region_anchors.clear();
        generated.outlives.clear();
        generated.body = None;
        c.fd = std::borrow::Cow::Owned(generated.clone());

        let mut tys = Vec::with_capacity(usize::from(sig.dest.is_some()) + sig.params.len());
        if let Some(id) = sig.dest {
            tys.push(c.e.decl_ptr(id));
        }
        for param in &sig.params {
            tys.push(param.word(|place| c.e.place_ptr(place)));
        }
        let first = c.new_block(&tys);
        c.start(first);
        let incoming = c.block_params(first);
        let mut words = incoming.iter();
        if let Some(id) = sig.dest {
            c.dest = Some((*words.next()?, id));
        }
        // The producer has no access to the primary's execution inputs.
        let (driver_args, producer_args) = words.as_slice().split_at_checked(driver_words)?;
        let arguments = |carried: &[bool], args: &[ValueId]| {
            let mut args = args.iter().copied();
            carried
                .iter()
                .map(|&word| {
                    if word {
                        args.next().map(Some)
                    } else {
                        Some(None)
                    }
                })
                .collect::<Option<Vec<_>>>()
        };
        let driver_values = arguments(&primary_words[..driver.len()], driver_args)?;
        let producer_values = arguments(&producer_words, producer_args)?;
        // A `take` driver input is owned until the primary takes it, so the
        // producer's error path drops it.
        for (param, value) in driver.iter().zip(&driver_values) {
            if param.mode == Mode::Take {
                c.temp(param.ty, *value);
            }
        }
        let produced_ty = producer_fd.result;
        let produced = c.emit_call(producer, &[], &producer_values, produced_ty, n);
        let value = c.propagate_value(produced_ty, produced, n)?;
        let mut primary_values = driver_values;
        let moved_value = match primary_signature.params.get(driver_words) {
            Some(Param::Address {
                place: place @ PlaceTy::Value(t),
                ..
            }) if primary_words[driver.len()] => {
                let slot = c.new_slot(*place, n);
                let at = c.address(AddressBase::Address(slot), &[], PlaceTy::Value(*t), n);
                c.inst(Inst::Store { address: at, value }, n);
                Some(c.pointer(slot, n))
            }
            _ => Some(value),
        };
        primary_values.push(moved_value);
        let result = c.emit_call(primary, &[], &primary_values, primary_fd.result, n);
        c.consume(result, n);
        c.ret(result, n);
        let thunk = c.finish().function?;
        debug_assert_eq!(thunk, row);

        let mut t = Local::new(&p.types);
        let ty = t.mk(thunk_kind());
        generated.callable = ty;
        let (adapter_sig, signature, waits) = self.pack_signature(p, &mut t, ty).ok()?;
        let spelling = crate::identity::closed_type_text(&p.decls, &t, ty);
        let identity = crate::identity::instance_identity(&p.decls, &t, &generated, &key, &[])
            .and_then(|recipe| recipe.render(&[]))?;
        let identity_static = self.static_bytes(&identity);
        let adapter = self.build_pack_export_adapter(
            p,
            &mut t,
            thunk,
            primary,
            &[],
            ty,
            adapter_sig,
            Some(identity_static),
        )?;
        let adapter_symbol = self.module.link_symbols()[adapter.index()].clone();
        let descriptor_symbol = Some(self.module.descriptor_symbol(adapter, &adapter_symbol));
        Some((
            super::PackExportMeta {
                adapter,
                root: thunk,
                adapter_symbol,
                entry_identity: self.module.code_identity(thunk),
                descriptor_symbol,
                signature,
                spelling,
                waits,
            },
            identity,
        ))
    }
}
