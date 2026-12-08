use super::*;

impl Emitter {
    /// The function row and signature of the program's definition `f`.
    pub(super) fn row(
        &mut self,
        p: &Program,
        t: &mut impl TyRead,
        f: usize,
    ) -> Result<(FuncId, SigId), &'static str> {
        if let Some(&function) = self.rows.get(&f) {
            return Ok((function, self.source_signature(function)));
        }
        let (sig, abi) = self.signature_inst(p, t, f, &[])?;
        let key = InstanceKey {
            definition: p.fns[f].path.clone(),
            arguments: vec![],
            dictionaries: vec![],
        };
        let func = self.add_function_abi(key, sig, abi);
        let row = (func, self.source_signature(func));
        self.rows.insert(f, func);
        Ok(row)
    }
    /// A closed generic call row. Source checking is definition-local; a row names
    /// the concrete signature and instance the materializer must supply later.
    pub(super) fn instance(
        &mut self,
        p: &Program,
        t: &mut impl TyRead,
        f: usize,
        arguments: &[TyId],
    ) -> Result<(FuncId, SigId), &'static str> {
        if arguments.is_empty() {
            return self.row(p, t, f);
        }
        let fd = &p.fns[f];
        // A region argument names no layout, so it is erased: every region
        // instantiation shares one instance, its argument `()`, and the signature keeps
        // the callee's own generic root (MEM-6).
        let erased;
        let rooted;
        let (arguments, signed) = if fd.generics.iter().any(|g| g.region) {
            erased = arguments
                .iter()
                .zip(&fd.generics)
                .map(|(&arg, g)| if g.region { crate::types::UNIT } else { arg })
                .collect::<Vec<_>>();
            rooted = arguments
                .iter()
                .zip(&fd.generics)
                .enumerate()
                .map(|(i, (&arg, g))| {
                    if g.region {
                        t.mk(generic_arg(fd, i))
                    } else {
                        arg
                    }
                })
                .collect::<Vec<_>>();
            (&erased[..], &rooted[..])
        } else {
            (arguments, arguments)
        };
        // An anchor bounds lifetime without changing a layout. Instance identities
        // name the published row, exactly as the materializer looks it up.
        let rows: Vec<_> = arguments
            .iter()
            .map(|&ty| {
                self.type_row(p, t, ty)
                    .ok_or("values of this type are not built")
            })
            .collect::<Result<_, &'static str>>()?;
        let mut dictionaries = vec![];
        for ((generic, &row), &ty) in fd.generics.iter().zip(&rows).zip(arguments) {
            if generic.bounds & crate::decls::CODEC != 0 {
                // `of` through the instance reaches the argument's maker by its row.
                self.ensure_codec(p, t, ty);
            }
            if fd.uses_key_of && !generic.region {
                self.ensure_ordered_codec(p, t, ty);
            }
            for bit in 0..u16::BITS {
                if generic.bounds & (1 << bit) != 0 {
                    let ty = &self.module.types[row.index()].name;
                    dictionaries.push(format!("{}[{ty}]", crate::decls::bound_names(1 << bit)));
                }
            }
            if fd.uses_key_of && !generic.region {
                let ty = &self.module.types[row.index()].name;
                dictionaries.push(format!("key_codec[{ty}]"));
            }
        }
        let codec = hub_codec_body(&fd.path);
        let definition = codec.as_ref().unwrap_or(&fd.path);
        if let Some(function) = self.find_func_parts(definition, &rows, &dictionaries) {
            return Ok((function, self.source_signature(function)));
        }
        let key = InstanceKey {
            definition: definition.clone(),
            arguments: rows,
            dictionaries,
        };
        let (signature, abi) = self.signature_inst(p, t, f, signed)?;
        let function = self.add_function_abi(key, signature, abi);
        if arguments.iter().any(|&ty| has_param(t, ty)) {
            let mut dictionaries = vec![];
            for (generic, &ty) in fd.generics.iter().zip(arguments) {
                for bit in 0..u16::BITS {
                    if generic.bounds & (1 << bit) != 0 {
                        dictionaries.push(NameRecipe::dictionary(
                            &crate::decls::bound_names(1 << bit),
                            &NameRecipe::of(p, t, ty),
                        ));
                    }
                }
                if fd.uses_key_of && !generic.region {
                    dictionaries.push(NameRecipe::dictionary(
                        "key_codec",
                        &NameRecipe::of(p, t, ty),
                    ));
                }
            }
            self.generic_calls.insert(
                function,
                GenericCall {
                    dictionaries,
                    operation: None,
                },
            );
        }
        Ok((function, self.source_signature(function)))
    }
}

// core's private declarations carry the signatures into a core-only image. The
// materializer resolves these call records to std's canonical value codecs.
pub(super) fn hub_codec_body(path: &DefPath) -> Option<DefPath> {
    let name = match path.0.name.as_str() {
        "encode_argument" if path.is_core("places.encode_argument") => "encode_hub_argument",
        "decode_answer" if path.is_core("places.decode_answer") => "decode_hub_answer",
        _ => return None,
    };
    DefPath::from_full(&format!("std@1/codec/{name}"))
}
