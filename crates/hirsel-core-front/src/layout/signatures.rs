use super::*;
use hirsel_core_ir::{Held, Kept, KeptFrom};

impl<T: TyRead> Shapes<'_, T> {
    pub(crate) fn indirect_signature_parts(
        &mut self,
        params: &[(Mode, TyId)],
        result: TyId,
    ) -> Option<SigId> {
        let mut ir_params = Vec::with_capacity(params.len() + 1);
        let mut abi = crate::body::scalar_abi::SignatureAbi {
            params: Vec::with_capacity(params.len() + 1),
            result: true,
            indirect: true,
        };
        let env_pt = self.intern_pointee(Pointee::Token(TokenKind::Env));
        ir_params.push(Param::Borrow {
            pt: env_pt,
            loan: Loan::View,
        });
        abi.params.push(false);
        let mut anchors = Vec::new();
        let mut sources = Vec::new();
        let mut explicit = Vec::new();
        for (i, &(mode, pty)) in params.iter().enumerate() {
            let c = self.shape_carried(pty)?;
            let writer = matches!(c, Carried::Value(Ty::Ptr(pt)) if matches!(self.pointees[pt.index()], Pointee::Writer(_)));
            let p = if mode == Mode::Mut && !writer {
                let place = match c {
                    Carried::Value(t) => PlaceTy::Value(t),
                    Carried::Nothing | Carried::Address => {
                        PlaceTy::Declared(TypeId(self.shape(pty)?.0))
                    }
                };
                Param::Address {
                    place,
                    loan: Loan::Mut,
                }
            } else {
                match c {
                    Carried::Nothing => continue,
                    Carried::Value(t @ Ty::Vector(_)) => Param::Address {
                        place: PlaceTy::Value(t),
                        loan: crate::body::loan(mode),
                    },
                    Carried::Value(t) => crate::body::carried_param(mode, t, self.pointees),
                    Carried::Address => Param::Address {
                        place: PlaceTy::Declared(TypeId(self.shape(pty)?.0)),
                        loan: crate::body::loan(mode),
                    },
                }
            };
            abi.params.push(
                mode != Mode::Mut
                    && matches!(
                        p,
                        Param::Address {
                            place: PlaceTy::Declared(_),
                            ..
                        }
                    ),
            );
            if callable_param_root(self.types, result, i as u32, 0) {
                let physical = ir_params.len() as u32;
                let from = match p {
                    Param::Borrow {
                        pt,
                        loan: Loan::View,
                    }
                    | Param::Address {
                        place: PlaceTy::Value(Ty::Ptr(pt)),
                        loan: Loan::Mut,
                    } if self.pointees[pt.index()] == Pointee::Token(TokenKind::Region) => {
                        Some(KeptFrom::Region(physical))
                    }
                    Param::Address { .. } => Some(KeptFrom::Place(physical)),
                    _ => None,
                };
                if let Some(from) = from {
                    let paths = if matches!(from, hirsel_core_ir::KeptFrom::Region(_)) {
                        crate::types::region_result_fields(self.types, result, i as u32)
                    } else {
                        vec![Vec::new()]
                    };
                    for fields in paths {
                        anchors.push(Kept {
                            into: Held::Result,
                            from,
                            fields,
                        });
                    }
                }
            }
            let physical = ir_params.len() as u32;
            if matches!(self.types.kind(pty), TyKind::Adt(d, _) if self.decls[d.index()].role == Some(Role::Region))
            {
                let root = self.types.mk(TyKind::Region(Root::CallableParameter {
                    depth: 0,
                    index: i as u32,
                }));
                explicit.push((root, physical));
            } else if matches!(
                p,
                Param::Address { .. } | Param::Own(_) | Param::Borrow { .. }
            ) {
                sources.push((
                    pty,
                    physical,
                    matches!(
                        p,
                        Param::Address {
                            loan: Loan::Mut,
                            ..
                        }
                    ),
                ));
            }
            ir_params.push(p);
        }
        let (results, dest) = match self.shape_carried(result)? {
            Carried::Nothing => (vec![], None),
            Carried::Value(Ty::Vector(_)) => {
                abi.result = false;
                (vec![], Some(TypeId(self.shape(result)?.0)))
            }
            Carried::Value(t) => (vec![Result_::carried(t)], None),
            Carried::Address => (vec![], Some(TypeId(self.shape(result)?.0))),
        };
        if dest.is_none() {
            anchors.clear();
        }
        for root in
            crate::body::region_abi::external_inputs(self.decls, self.types, params.iter().copied())
        {
            let from = KeptFrom::Region(ir_params.len() as u32);
            explicit.push((root, ir_params.len() as u32));
            if dest.is_some() {
                for fields in crate::body::region_abi::fields(self.types, result, root) {
                    anchors.push(Kept {
                        into: Held::Result,
                        from,
                        fields,
                    });
                }
            }
            let pt = self.intern_pointee(Pointee::Token(TokenKind::Region));
            ir_params.push(Param::Borrow {
                pt,
                loan: Loan::View,
            });
            abi.params.push(false);
        }
        for (root, physical) in explicit {
            crate::body::region_abi::bind_inputs(
                self.types,
                &sources,
                root,
                physical,
                &mut anchors,
            );
        }
        anchors.sort_unstable();
        let signature = Signature {
            params: ir_params,
            results,
            dest,
            anchors,
            never: result == NEVER,
        };
        Some(
            self.source_signatures
                .intern(self.signatures, signature, abi),
        )
    }
    pub(super) fn build_pack_sig(&mut self, mut arg: TyId) -> Option<SigRef> {
        while let TyKind::Anchored(x, _) = *self.types.kind(arg) {
            arg = x;
        }
        match self.types.kind(arg).clone() {
            TyKind::Fn(parameters, result, _, Callable::Plain) => {
                let mut params = Vec::new();
                for (mode, pty) in parameters {
                    let c = self.shape_carried(pty)?;
                    match (mode, c) {
                        (Mode::Mut, Carried::Address) => {
                            let row = TypeId(self.shape(pty)?.0);
                            params.push(Param::Address {
                                place: crate::body::scalar_abi::mut_place(self.shapes, row),
                                loan: Loan::Mut,
                            });
                        }
                        (Mode::Mut, Carried::Value(t)) => {
                            params.push(Param::Address {
                                place: PlaceTy::Value(t),
                                loan: Loan::Mut,
                            });
                        }
                        (Mode::Mut, Carried::Nothing) => {
                            let row = TypeId(self.shape(pty)?.0);
                            params.push(Param::Address {
                                place: PlaceTy::Declared(row),
                                loan: Loan::Mut,
                            });
                        }
                        (_, Carried::Nothing) => {}
                        (_, Carried::Value(t)) => {
                            params.push(crate::body::carried_param(mode, t, self.pointees))
                        }
                        (_, Carried::Address) => {
                            let row = TypeId(self.shape(pty)?.0);
                            match self.shapes[row.index()].carried {
                                Carried::Value(value) => params.push(crate::body::carried_param(
                                    mode,
                                    value,
                                    self.pointees,
                                )),
                                Carried::Nothing => {}
                                Carried::Address => params.push(Param::Address {
                                    place: PlaceTy::Declared(row),
                                    loan: crate::body::loan(mode),
                                }),
                            }
                        }
                    }
                }
                let dest = if matches!(self.shape_carried(result)?, Carried::Nothing) {
                    None
                } else {
                    Some(TypeId(self.shape(result)?.0))
                };
                let mut adapter = Signature::new(params, vec![], dest);
                adapter.never = result == NEVER;
                let abi = crate::body::scalar_abi::SignatureAbi {
                    params: adapter
                        .params
                        .iter()
                        .map(|param| {
                            matches!(
                                param,
                                Param::Address {
                                    loan: Loan::Take | Loan::View,
                                    ..
                                }
                            )
                        })
                        .collect(),
                    result: false,
                    indirect: false,
                };
                let id = self.source_signatures.intern(self.signatures, adapter, abi);
                Some(SigRef(id.0))
            }
            TyKind::Param(_) if self.module => {
                let param_row = TypeId(self.shape(arg)?.0);
                let sig = Signature::new(vec![], vec![], Some(param_row));
                let id = self.source_signatures.intern(
                    self.signatures,
                    sig,
                    crate::body::scalar_abi::SignatureAbi::default(),
                );
                if let Some(map) = self.code_param_sigs.as_deref_mut() {
                    map.insert(id, ParamSigKind::Pack(param_row));
                }
                Some(SigRef(id.0))
            }
            _ if !self.module => {
                let id = self.source_signatures.intern(
                    self.signatures,
                    Signature::new(vec![], vec![], None),
                    crate::body::scalar_abi::SignatureAbi::default(),
                );
                Some(SigRef(id.0))
            }
            _ => None,
        }
    }
}
