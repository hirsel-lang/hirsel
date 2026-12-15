//! Checked field bounds (LANG-22): a package header names an inclusive interval on
//! an unsigned field of one of its own records. Checking resolves the record, the
//! field ordinal and each endpoint once, before constant evaluation; constructors
//! then look a bounded field up by its declared ordinal and test only an operand
//! whose value is already known. Updates and unknown run-time values are the
//! declaring library's to validate; no range reaches the optimizer.

use crate::*;
use hirsel_core_ids::PackageId;
use hirsel_core_layout::Scalar;
pub use hirsel_core_layout::driver_abi::{BoundEndpoint, FieldBoundDecl};
use hirsel_core_resolve::{CausalRole, Cause};

/// A bound resolved against the program: the record, the field's declared ordinal
/// and the inclusive interval its endpoints evaluate to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldBound {
    pub package: PackageId,
    pub record: DeclId,
    pub field: u32,
    pub min: u64,
    pub max: u64,
    /// The header row as declared, for extraction into package facts.
    pub declared: FieldBoundDecl,
    /// The constants the endpoints read, in endpoint order: a change to any of them
    /// changes the interval.
    pub dependencies: Vec<DefPath>,
}

impl FieldBound {
    /// `lo..=hi`, as diagnostics show the interval.
    pub fn interval(&self) -> String {
        format!("{}..={}", self.min, self.max)
    }
}

/// The resolved bounds of a program, keyed by record for the constructor check.
#[derive(Default)]
pub(crate) struct FieldBounds {
    rows: Vec<FieldBound>,
    by_record: HashMap<DeclId, Vec<u32>>,
}

impl FieldBounds {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(crate) fn of(&self, record: DeclId) -> impl Iterator<Item = &FieldBound> {
        self.by_record
            .get(&record)
            .into_iter()
            .flatten()
            .map(|&i| &self.rows[i as usize])
    }
}

fn unsigned_max(s: Scalar) -> Option<u64> {
    Some(match s {
        Scalar::U8 => u8::MAX.into(),
        Scalar::U16 => u16::MAX.into(),
        Scalar::U32 => u32::MAX.into(),
        Scalar::U64 => u64::MAX,
        _ => return None,
    })
}

fn package_name(p: &PackageId) -> String {
    format!("{}@{}", p.name, p.version)
}

fn spelled(decl: &FieldBoundDecl) -> String {
    let (module, record, field) = decl.field_key();
    format!("{module}.{record}.{field}")
}

impl Program<'_> {
    /// The resolved bounds, in header key order within each package.
    pub fn field_bounds(&self) -> &[FieldBound] {
        &self.field_bounds.rows
    }

    /// The canonical header rows of `package`'s resolved bounds: what package
    /// extraction writes, in key order.
    pub fn bound_declarations(&self, package: &PackageId) -> Vec<FieldBoundDecl> {
        let mut rows: Vec<FieldBoundDecl> = self
            .field_bounds
            .rows
            .iter()
            .filter(|b| &b.package == package)
            .map(|b| b.declared.clone())
            .collect();
        rows.sort_by(|a, b| a.field_key().cmp(&b.field_key()));
        rows
    }

    /// The site of `package` itself, for a header row that names nothing in it.
    fn package_site(&self, package: &PackageId) -> Option<Site> {
        let module = self.index.module_at(package, &[])?;
        Some(Site {
            module,
            source: None,
            item: u32::MAX,
            span: Span { start: 0, end: 0 },
        })
    }

    /// Resolve every package's bounds (LANG-22), as the index carries each
    /// package's header rows. A refused row binds nothing, so no constructor is
    /// checked against a half-resolved interval.
    pub(crate) fn resolve_field_bounds(&mut self) {
        let index = self.index;
        let mut rows = Vec::new();
        for (key, declared) in &index.field_bounds {
            let declared_package = &index.packages[key.0 as usize];
            let package = PackageId {
                name: index.symbols.text(declared_package.name).into(),
                version: index.symbols.text(declared_package.version).into(),
            };
            let mut keys: Vec<(&str, &str, &str)> = Vec::new();
            for decl in declared {
                if keys.contains(&decl.field_key()) {
                    if let Some(site) = self.package_site(&package) {
                        self.refusals.push(refusal(
                            "LANG-22",
                            site,
                            format!("field {} has two bounds", spelled(decl)),
                        ));
                    }
                    continue;
                }
                keys.push(decl.field_key());
                match self.resolve_field_bound(&package, decl) {
                    Ok(bound) => rows.push(bound),
                    Err(r) => self.refusals.push(*r),
                }
            }
        }
        let mut by_record: HashMap<DeclId, Vec<u32>> = HashMap::new();
        for (i, row) in rows.iter().enumerate() {
            by_record.entry(row.record).or_default().push(i as u32);
        }
        self.field_bounds = FieldBounds { rows, by_record };
    }

    fn resolve_field_bound(
        &mut self,
        package: &PackageId,
        decl: &FieldBoundDecl,
    ) -> Result<FieldBound, Box<Refusal>> {
        let FieldBoundDecl::Unsigned {
            module,
            record,
            field,
            min,
            max,
        } = decl;
        let name = spelled(decl);
        let at_package = |p: &Self, message: String| {
            let site = p.package_site(package).unwrap_or(Site {
                module: ModuleId(u32::MAX),
                source: None,
                item: u32::MAX,
                span: Span { start: 0, end: 0 },
            });
            Box::new(refusal("LANG-22", site, message))
        };
        let path: Vec<String> = module.split('.').map(str::to_owned).collect();
        let Some(module_id) = self.index.module_at(package, &path) else {
            return Err(at_package(
                self,
                format!(
                    "bound on {name}: package {} has no module `{module}`",
                    package_name(package)
                ),
            ));
        };
        let found = self
            .index
            .symbols
            .find(record)
            .and_then(|s| self.index.definition(module_id, s))
            .and_then(|id| self.by_definition[id.0 as usize]);
        let Some(Def::Type(d)) = found else {
            return Err(at_package(
                self,
                format!("bound on {name}: `{module}` declares no record `{record}`"),
            ));
        };
        let td = &self.decls[d.index()];
        if td.path.0.package != *package || td.path.0.modules != path || td.path.0.name != *record {
            return Err(Box::new(refusal(
                "LANG-22",
                td.site,
                format!(
                    "bound on {name}: the record is declared by {}, and a package bounds only its own records",
                    package_name(&td.path.0.package)
                ),
            )));
        }
        let DeclBody::Record(fields) = &td.body else {
            return Err(Box::new(refusal(
                "LANG-22",
                td.site,
                format!("bound on {name}: `{record}` is not a record"),
            )));
        };
        let Some(ordinal) = fields.iter().position(|f| f.name == *field) else {
            return Err(Box::new(refusal(
                "LANG-22",
                td.site,
                format!("bound on {name}: `{record}` has no field `{field}`"),
            )));
        };
        let f = &fields[ordinal];
        let (field_ty, field_site) = (f.ty, f.site);
        let Some(limit) = (match self.types.kind(field_ty) {
            TyKind::Scalar(s) => unsigned_max(*s),
            _ => None,
        }) else {
            return Err(Box::new(refusal(
                "LANG-22",
                field_site,
                format!("bound on {name}: a bounded field has an unsigned integer type"),
            )));
        };
        let mut dependencies = Vec::new();
        let mut endpoint = |p: &mut Self, end: &BoundEndpoint, which: &str| match end {
            BoundEndpoint::Literal(v) if *v <= limit => Ok(*v),
            BoundEndpoint::Literal(v) => Err(Box::new(refusal(
                "LANG-22",
                field_site,
                format!("bound on {name}: {which} {v} does not fit the field's type"),
            ))),
            BoundEndpoint::Constant { module, name: c } => p
                .bound_constant(package, field_ty, field_site, &name, which, module, c)
                .map(|(v, path)| {
                    dependencies.push(path);
                    v
                }),
        };
        let low = endpoint(self, min, "minimum")?;
        let high = endpoint(self, max, "maximum")?;
        if low > high {
            return Err(Box::new(refusal(
                "LANG-22",
                field_site,
                format!("bound on {name} is reversed: {low}..={high}"),
            )));
        }
        Ok(FieldBound {
            package: package.clone(),
            record: d,
            field: ordinal as u32,
            min: low,
            max: high,
            declared: decl.clone(),
            dependencies,
        })
    }

    /// The value of a constant endpoint: a same-package constant of exactly the
    /// field's type whose value is known before checking (LANG-20).
    #[allow(clippy::too_many_arguments)]
    fn bound_constant(
        &mut self,
        package: &PackageId,
        field_ty: TyId,
        field_site: Site,
        bound: &str,
        which: &str,
        module: &str,
        name: &str,
    ) -> Result<(u64, DefPath), Box<Refusal>> {
        let fail = |message: String| Box::new(refusal("LANG-22", field_site, message));
        let path: Vec<String> = module.split('.').map(str::to_owned).collect();
        let def = self
            .index
            .module_at(package, &path)
            .zip(self.index.symbols.find(name))
            .and_then(|(m, s)| self.index.definition(m, s))
            .filter(|id| self.constant_ids[id.0 as usize].is_some());
        let Some(def) = def else {
            return Err(fail(format!(
                "bound on {bound}: {which} `{module}.{name}` is not a constant of package {}",
                package_name(package)
            )));
        };
        let def_path = self.index.definition_path(def);
        if def_path.0.package != *package {
            return Err(fail(format!(
                "bound on {bound}: {which} `{module}.{name}` is declared by {}, and an endpoint is a constant of the bounding package",
                package_name(&def_path.0.package)
            )));
        }
        let value = match self.length_constant(def) {
            Ok(value) => value,
            Err(why) => {
                let why = why
                    .message()
                    .unwrap_or("its own evaluation is refused, or it depends on itself");
                return Err(fail(format!(
                    "bound on {bound}: {which} `{module}.{name}` is not known before checking: {why}"
                )));
            }
        };
        let ConstData::Bits(bits) = value.data else {
            return Err(fail(format!(
                "bound on {bound}: {which} `{module}.{name}` is not an integer"
            )));
        };
        if value.ty != field_ty {
            let (have, want) = (self.show_ty(value.ty), self.show_ty(field_ty));
            return Err(Box::new(
                refusal(
                    "LANG-22",
                    field_site,
                    format!(
                        "bound on {bound}: {which} `{module}.{name}` has type {have}, and the field has type {want}"
                    ),
                )
                .with_comparison(have, want),
            ));
        }
        Ok((bits, def_path))
    }

    fn show_ty(&self, ty: TyId) -> String {
        crate::decls::canonical(&self.decls, &self.types, ty)
    }

    /// The refusal of a known `value` for field `field` of `record`, if the field is
    /// bounded and the value is outside its interval (LANG-22): at the value, with
    /// the declaring field as its cause.
    pub(crate) fn bound_refusal(
        &self,
        record: DeclId,
        field: usize,
        value: u64,
        at: Site,
    ) -> Option<Refusal> {
        let bound = self
            .field_bounds
            .of(record)
            .find(|b| b.field as usize == field)?;
        if (bound.min..=bound.max).contains(&value) {
            return None;
        }
        let decl = &self.decls[record.index()];
        let DeclBody::Record(fields) = &decl.body else {
            return None;
        };
        let f = &fields[field];
        let mut r = refusal(
            "LANG-22",
            at,
            format!(
                "{}.{} is {value}, allowed range is {} (bound declared by package {} on {})",
                decl.path.0.name,
                f.name,
                bound.interval(),
                package_name(&bound.package),
                spelled(&bound.declared),
            ),
        )
        .with_comparison(value.to_string(), bound.interval());
        r.causal.push(Cause {
            site: f.site,
            role: CausalRole::DeclaredHere,
        });
        Some(r)
    }
}
