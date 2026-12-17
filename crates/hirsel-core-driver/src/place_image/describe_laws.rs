use super::*;

struct Members {
    units: HashMap<ContentHash, (Identity, Module)>,
    indexed: usize,
}

impl MemberView for Members {
    fn indexed(&self) -> usize {
        self.indexed
    }
    fn packs(&self) -> usize {
        0
    }
    fn load(&mut self, symbol: &ContentHash) -> Result<Option<(Identity, Module)>, NativeStop> {
        Ok(self.units.remove(symbol))
    }
}

fn release(helper: u8, extra: bool, omit: Option<&str>) -> (Identity, Members) {
    let (extra_inst, extra_call, extra_fn) = if extra {
        (
            "inst n5 = app@1/main/extra [] []\n",
            "  call f5 g2 ()\n",
            "fn f5 = n5 g2 {\nb0:\n  return\n}\n",
        )
    } else {
        ("", "", "")
    };
    let text = format!(
        r#"core v1
type t0 = own "core@1/core/Exit" {{ status: u8 }}
type t1 = own "Result" | Ok {{ }} | Error {{ error: t0 }}
sig g0 = () -> () dest t1
sig g1 = () -> (u8)
sig g2 = () -> ()
inst n0 = app@1/main/main [] []
inst n1 = app@1/main/describe [] []
inst n2 = app@1/main/helper [] []
inst n3 = app@1/main/serve [] []
inst n4 = app@1/main/indirect [] []
{extra_inst}fn f0 = n0 g0 {{
  addr a0 = v0 : t1
  addr a1 = a0 case 1 0 : t0
  addr a2 = a1 field 0 : u8
b0(v0: ptr(place t1)):
  step
  v1: u8 = call f1 g1 ()
  v2: u8 = const 0
  v3: bool = eq v1, v2
  branch v3, b1, b2
b1:
  address a0
  set_case a0, 0
  return
b2:
  call f3 g2 ()
  address a0
  set_case a0, 1
  address a1
  address a2
  store a2, v1
  return
}}
fn f1 = n1 g1 {{
b0:
  v0: ptr(fn g2) = fnref f4
  call v0 g2 ()
  v1: u8 = call f2 g1 ()
  return v1
}}
fn f2 = n2 g1 {{
b0:
  v0: u8 = const {helper}
  return v0
}}
fn f3 = n3 g2 {{
b0:
{extra_call}  return
}}
fn f4 = n4 g2 {{
b0:
  return
}}
{extra_fn}"#
    );
    let module = hirsel_core_ir::text::parse(&text).unwrap();
    let positions = hirsel_core_ir::source::SourceMap::default();
    let mut units = HashMap::new();
    for (i, function) in module.functions.iter().enumerate() {
        let identity = module.identity(function.instance);
        if omit.is_some_and(|name| identity.definition.0.name == name) {
            continue;
        }
        let mut alone = module.clone();
        for (j, other) in alone.functions.iter_mut().enumerate() {
            if j != i {
                other.body = None;
            }
        }
        let (encoded, _) =
            normal::encode_with_annex(&alone, FuncId(i as u32), &positions.positions());
        units.insert(
            identity.digest(),
            (identity, normal::assembly_module(&encoded.bytes)),
        );
    }
    let indexed = units.len();
    let entry = module.identity(module.functions[0].instance);
    (entry, Members { units, indexed })
}

fn describe(
    helper: u8,
    extra: bool,
    omit: Option<&str>,
) -> Result<(i32, DescribeWork), NativeStop> {
    let (entry, mut members) = release(helper, extra, omit);
    let decl = EntryDecl {
        unit: false,
        exit: true,
        parameters: Vec::new(),
        error: None,
    };
    let launch = Metadata::embedded(None, crate::host::HOST_TARGET.triple(), 4096, true);
    let (evaluated, work) = Operation {
        entry: &entry,
        decl: &decl,
        limit: 1 << 20,
        revisions: &Default::default(),
        launch: &launch,
    }
    .evaluate(&mut members, &[])?;
    Ok((evaluated.status, work))
}

#[test]
fn describe_incremental_snapshots_match_a_fresh_join_after_each_miss() {
    let (entry, members) = release(9, true, None);
    let mut join = Join::new(&entry);
    let mut units = Vec::new();
    for name in ["main", "describe", "helper", "indirect", "serve", "extra"] {
        let (identity, module) = members
            .units
            .values()
            .find(|(id, _)| id.definition.0.name == name)
            .unwrap();
        units.push(hirsel_core_materialize::Unit {
            identity,
            module,
            function: FuncId(0),
        });
        join.add(identity, Cow::Owned(module.clone()), FuncId(0))
            .unwrap();
        assert_eq!(
            join.snapshot().unwrap(),
            hirsel_core_materialize::join(&units, &entry).unwrap()
        );
    }
}

#[test]
fn describe_joins_only_the_bodies_the_operation_reaches() {
    let (status, base) = describe(0, false, None).unwrap();
    assert_eq!(status, 0);
    assert_eq!(
        base,
        DescribeWork {
            indexed: 5,
            packs: 0,
            joined: 4,
            evaluations: 3
        }
    );
    let (status, grown) = describe(0, true, None).unwrap();
    assert_eq!(status, 0);
    assert_eq!(grown.joined, base.joined);
    assert_eq!(grown.evaluations, base.evaluations);
    assert_eq!(grown.indexed, base.indexed + 1);

    let (status, served) = describe(9, true, None).unwrap();
    assert_eq!(status, 9);
    assert_eq!(served.joined, base.joined + 2);
}

#[test]
fn describe_refuses_a_body_outside_the_admitted_view() {
    let refused = describe(0, false, Some("indirect")).unwrap_err();
    assert!(
        refused.to_string().contains("outside the admitted release"),
        "{refused}"
    );
    let refused = describe(0, false, Some("main")).unwrap_err();
    assert!(refused.to_string().contains("entry is absent"), "{refused}");
}
