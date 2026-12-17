use super::*;

/// Non-generic closed control functions above this instruction count (or
/// marked `cold`) keep one shared installed body instead of cloning per
/// caller callback record.
const CLOSED_CONTROL_INST_LIMIT: usize = 256;

fn closed_control(m: &Module, f: FuncId, function: &Function, body: &Body) -> bool {
    origins::repeats(m, f, body) || function.cold || body.insts.len() > CLOSED_CONTROL_INST_LIMIT
}

enum Carry {
    Forwarded(Target, Vec<u32>),
    Local,
}

impl Work<'_, '_> {
    pub(super) fn demands(&self, t: Target) -> Result<Rc<Vec<Demand>>, NativeStop> {
        let m = &self.modules[t.unit];
        let code = self.callable(t.unit, t.function).code;
        if let Some(d) = self.demands.borrow().get(&code) {
            return Ok(d.clone());
        }
        let function = &m.functions[t.function.index()];
        if self.computing.borrow().contains(&code) {
            // A recursive forward carries nothing the outer body does not.
            return Ok(Rc::new(Vec::new()));
        }
        let mut keys = Vec::new();
        let mut carries = Vec::new();
        let mut closed = false;
        if let Some(body) = self.body(t)?.as_deref()
            && (!body.callable_parameters.is_empty() || takes_code(m, t.function))
        {
            closed = closed_control(m, t.function, function, body);
            let signature = &m.signatures[function.signature.index()];
            let recipes = self.recipes(t.unit);
            let entry = body.blocks[0].params.get(&body.pools.values).unwrap();
            for v in &body.callable_parameters {
                keys.push(Demand {
                    param: entry.iter().position(|x| x == v).unwrap() as u32,
                    offset: 0,
                    callable: true,
                    carries: false,
                });
            }
            for (v, param, place) in origins::frozen_parameters(signature, body) {
                if body.callable_parameters.contains(&v) {
                    continue;
                }
                for offset in place
                    .map(|t| origins::code_words(&m.types, &recipes, TypeRef(t.0)))
                    .unwrap_or_default()
                {
                    keys.push(Demand {
                        param,
                        offset,
                        callable: false,
                        carries: true,
                    });
                }
            }
            if !keys.is_empty() {
                let mut o = origins::Origins::new(m, &recipes, signature, body);
                let called: Vec<_> = body
                    .calls
                    .iter()
                    .filter_map(|c| match c.callee {
                        Callee::Indirect(v) => o.value(v),
                        Callee::Closure(a) => o.word(hirsel_core_ir::Arg::Address(a), 0),
                        _ => None,
                    })
                    .collect();
                keys.retain(|d| {
                    let used = if d.callable {
                        o.uses(d.param)
                    } else {
                        o.uses_word(d.param, d.offset)
                    };
                    used || called.contains(&origins::Origin::Parameter(d.param, d.offset))
                });
                carries.extend(
                    keys.iter()
                        .enumerate()
                        .filter(|(_, demand)| demand.callable)
                        .map(|(i, demand)| {
                            (
                                i,
                                self.carry_routes(t, body, &recipes, &mut o, demand.param),
                            )
                        }),
                );
            }
        }
        if closed {
            for demand in &mut keys {
                demand.carries = false;
            }
        } else if !carries.is_empty() {
            self.computing.borrow_mut().insert(code);
            for (i, routes) in carries {
                for route in routes {
                    let carries = match route {
                        Carry::Local => true,
                        Carry::Forwarded(target, forwarded) => self
                            .demands(target)?
                            .iter()
                            .any(|d| d.callable && d.carries && forwarded.contains(&d.param)),
                    };
                    if carries {
                        keys[i].carries = true;
                        break;
                    }
                }
            }
            self.computing.borrow_mut().remove(&code);
        }
        let keys = Rc::new(keys);
        self.demands.borrow_mut().insert(code, keys.clone());
        Ok(keys)
    }
    fn carry_routes(
        &self,
        t: Target,
        body: &Body,
        recipes: &[RecipeRow],
        o: &mut origins::Origins,
        p: u32,
    ) -> Vec<Carry> {
        let m = &self.modules[t.unit];
        if carries_locally(m, body, recipes, o, p) {
            return vec![Carry::Local];
        }
        let this = origins::Origin::Parameter(p, 0);
        let mut routes = Vec::new();
        for call in &body.calls {
            let Callee::Direct(f) = call.callee else {
                continue;
            };
            let Some(to) = self.callable(t.unit, f).original else {
                continue;
            };
            let args = call.args.get(&body.pools.args).unwrap();
            let forwarded: Vec<u32> = (0..args.len() as u32)
                .filter(|&i| o.word(args[i as usize], 0) == Some(this))
                .collect();
            if !forwarded.is_empty() {
                routes.push(Carry::Forwarded(to, forwarded));
            }
        }
        routes
    }
}

/// Whether `p`, a callable parameter, is called with a viewed record whose code
/// word the body knows.
fn carries_locally(
    m: &Module,
    body: &Body,
    recipes: &[RecipeRow],
    o: &mut origins::Origins,
    p: u32,
) -> bool {
    let this = origins::Origin::Parameter(p, 0);
    body.calls.iter().any(|call| {
        let (through, skip) = match call.callee {
            Callee::Indirect(v) => (o.value(v), 0),
            Callee::Closure(a) => (o.word(hirsel_core_ir::Arg::Address(a), 0), 1),
            _ => return false,
        };
        if through != Some(this) {
            return false;
        }
        let args = call.args.get(&body.pools.args).unwrap();
        let signature = &m.signatures[call.signature.index()];
        let dest = usize::from(signature.dest.is_some());
        args.iter().enumerate().any(|(i, &arg)| {
            let place = i
                .checked_sub(dest)
                .and_then(|k| signature.params.get(k + skip));
            let Some(Param::Address {
                place: PlaceTy::Declared(ty),
                loan: Loan::View,
            }) = place
            else {
                return false;
            };
            origins::code_words(&m.types, recipes, TypeRef(ty.0))
                .into_iter()
                .any(|k| o.word(arg, k).is_some())
        })
    })
}

/// Whether a caller that knows code it passes `f` could have a private body of
/// `f` built: `f` does not repeat, and reads a code word of a viewed record or
/// calls a callable parameter with one. A callable it only forwards or calls
/// with plain values binds nothing here.
pub fn binds_code(m: &Module, f: FuncId) -> bool {
    let function = &m.functions[f.index()];
    let Some(body) = function.body.as_ref() else {
        return false;
    };
    if !takes_code(m, f) || closed_control(m, f, function, body) {
        return false;
    }
    let mut recipes = Vec::new();
    if hirsel_core_layout::extend(&m.types, &mut recipes).is_err() {
        recipes.clear();
    }
    let signature = &m.signatures[function.signature.index()];
    let mut o = origins::Origins::new(m, &recipes, signature, body);
    let called: Vec<_> = body
        .calls
        .iter()
        .filter_map(|c| match c.callee {
            Callee::Indirect(v) => o.value(v),
            Callee::Closure(a) => o.word(hirsel_core_ir::Arg::Address(a), 0),
            _ => None,
        })
        .collect();
    let records = origins::frozen_parameters(signature, body)
        .into_iter()
        .filter(|(v, _, _)| !body.callable_parameters.contains(v))
        .any(|(_, param, place)| {
            place
                .map(|t| origins::code_words(&m.types, &recipes, TypeRef(t.0)))
                .unwrap_or_default()
                .into_iter()
                .any(|offset| {
                    o.uses_word(param, offset)
                        || called.contains(&origins::Origin::Parameter(param, offset))
                })
        });
    if records {
        return true;
    }
    let entry = body.blocks[0].params.get(&body.pools.values).unwrap();
    body.callable_parameters.iter().any(|v| {
        let p = entry.iter().position(|x| x == v).unwrap() as u32;
        carries_locally(m, body, &recipes, &mut o, p)
    })
}
