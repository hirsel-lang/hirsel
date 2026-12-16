use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Effect {
    Pure,
    Result,
    State,
    Program,
}

pub(super) struct PreludeFn {
    pub(super) path: &'static str,
    pub(super) lean: &'static str,
    pub(super) effect: Effect,
    pub(super) tx_args: &'static [usize],
    pub(super) mut_out: Option<usize>,
}

pub(super) const PRELUDE_FNS: &[PreludeFn] = &[
    PreludeFn {
        path: "core@1/option/is_some",
        lean: "Option.isSome",
        effect: Effect::Pure,
        tx_args: &[],
        mut_out: None,
    },
    PreludeFn {
        path: "core@1/option/is_none",
        lean: "Option.isNone",
        effect: Effect::Pure,
        tx_args: &[],
        mut_out: None,
    },
    PreludeFn {
        path: "store@1/store/info",
        lean: "Hirsel.store.info",
        effect: Effect::State,
        tx_args: &[0],
        mut_out: None,
    },
    PreludeFn {
        path: "store@1/store/fetch",
        lean: "Hirsel.store.fetch",
        effect: Effect::State,
        tx_args: &[0],
        mut_out: None,
    },
    PreludeFn {
        path: "store@1/store/put",
        lean: "Hirsel.store.put",
        effect: Effect::State,
        tx_args: &[0],
        mut_out: None,
    },
    PreludeFn {
        path: "store@1/store/delete",
        lean: "Hirsel.store.delete",
        effect: Effect::State,
        tx_args: &[0],
        mut_out: None,
    },
    PreludeFn {
        path: "std@1/codec/encode",
        lean: "Hirsel.std.codec.encode",
        effect: Effect::Pure,
        tx_args: &[],
        mut_out: Some(1),
    },
    PreludeFn {
        path: "std@1/list/remove",
        lean: "Hirsel.list.remove",
        effect: Effect::Pure,
        tx_args: &[],
        mut_out: Some(0),
    },
];

pub(super) const BUILTINS: &[(&str, &str)] = &[
    ("core@1/int/checked_add", "Hirsel.int.checked_add"),
    ("core@1/int/checked_sub", "Hirsel.int.checked_sub"),
    ("core@1/int/checked_mul", "Hirsel.int.checked_mul"),
    ("core@1/list/new", "[]"),
    ("core@1/list/len", "Hirsel.list.len"),
    ("core@1/list/slice", "Hirsel.list.slice"),
    ("core@1/arc/share", "id"),
    ("core@1/list/push", "Hirsel.list.push"),
    ("core@1/list/clear", "Hirsel.list.clear"),
    ("core@1/core/clone", "clone"),
];

pub(super) const PRELUDE_CTORS: &[(&str, &str, usize)] = &[
    ("Ok", "Except.ok", 1),
    ("Error", "Except.error", 1),
    ("Some", "some", 1),
    ("None", "none", 0),
    ("Limit", "Hirsel.store.Error.Limit", 1),
    ("Missing", "Hirsel.store.Error.Missing", 1),
    ("Exists", "Hirsel.store.Error.Exists", 1),
    ("Key", "Hirsel.store.Limit.Key", 0),
    ("Value", "Hirsel.store.Limit.Value", 0),
    ("Transaction", "Hirsel.store.Limit.Transaction", 0),
    ("Name", "Hirsel.store.Limit.Name", 0),
    ("Ids", "Hirsel.store.Limit.Ids", 0),
    ("Manifest", "Hirsel.store.Limit.Manifest", 0),
    ("Triggers", "Hirsel.store.Limit.Triggers", 0),
];

pub(super) const TRIGGERS: &str = "runner@1/triggers";

// The trigger store is projected at the codec boundary. Catalog references carry
// their values, so the public Id and its table key remain distinct and lossless.
pub(super) fn trigger_binding(caller: &str, name: &str) -> Option<&'static PreludeFn> {
    TRIGGER_FNS
        .iter()
        .find(|(callers, f)| callers.contains(&caller) && f.path == name)
        .map(|(_, f)| f)
}

const fn program(path: &'static str, lean: &'static str) -> PreludeFn {
    PreludeFn {
        path,
        lean,
        effect: Effect::Program,
        tx_args: &[0],
        mut_out: None,
    }
}

const TRIGGER_FNS: &[(&[&str], PreludeFn)] = &[
    (
        &["allocate_id"],
        program(
            "intern_origin_tx",
            "(fun (_ : Tables) hi lo branch => pure (Origin.mk hi lo branch))",
        ),
    ),
    (
        &["read_owned_with_key"],
        program(
            "find_origin_tx",
            "(fun (_ : Tables) hi lo branch => pure (some (Origin.mk hi lo branch)))",
        ),
    ),
    (
        &["write_at"],
        program(
            "intern_def_tx",
            "(fun (_ : Tables) (x : EntryDef) => pure x)",
        ),
    ),
    (
        &["start", "release"],
        program(
            "intern_rev_tx",
            "(fun (_ : Tables) (rev : Hirsel.Bytes) => pure rev)",
        ),
    ),
    (
        &["start"],
        program(
            "resolve_rev_tx",
            "(fun (_ : Tables) (rev : Hirsel.Bytes) => pure rev)",
        ),
    ),
    (
        &["finish_transact"],
        PreludeFn {
            path: "resolve_def_tx",
            lean: "(fun (_ : Tables) (x : EntryDef) => pure (Except.ok (some x) : Except Hirsel.store.Error _))",
            effect: Effect::State,
            tx_args: &[0],
            mut_out: None,
        },
    ),
    (
        &["read_owned_with_key"],
        PreludeFn {
            path: "decode_stored_subrow_bytes",
            lean: "(fun (r : StoredSubRow) => (Except.ok r : Except Unit StoredSubRow))",
            effect: Effect::Result,
            tx_args: &[],
            mut_out: None,
        },
    ),
    (
        &["write_at", "start", "hold", "release", "mark_cancel"],
        program(
            "put_subrow_tx",
            "(fun (t : Tables) => Hirsel.store.putRow t.rows)",
        ),
    ),
    (
        &["next_index_for_version"],
        program(
            "scan_max_index",
            "Hirsel.store.scanMaxIndex (fun (k : TriggerKey) => (k.origin, k.version, k.index))",
        ),
    ),
];

impl ModuleInfo<'_> {
    pub(super) fn projected_field(
        &self,
        t: &TypeInfo,
        field: &str,
        ty: NodeId,
    ) -> Option<&'static str> {
        if self.prefix != TRIGGERS || self.tables.is_none() {
            return None;
        }
        match (t.name.as_str(), field, t.src.text(ty)) {
            ("TriggerKey", "origin", "u32") => Some("Origin"),
            ("StoredSubRow", "def_id", "u32") => Some("EntryDef"),
            ("StoredSubRow", "revision", "RevStamp") => Some("Hirsel.Bytes"),
            ("Tables", "rows", "store.Table[TriggerKey, Bytes]") => Some("StoredSubRow"),
            _ => None,
        }
    }

    pub(super) fn field_ty(&self, t: &TypeInfo, field: &str, ty: NodeId) -> R<String> {
        let Some(projected) = self.projected_field(t, field, ty) else {
            return self.ty(t.src, ty, &t.generics);
        };
        if self.is_tables(t) {
            Ok(format!(
                "Hirsel.store.Table {}.Data TriggerKey {projected}",
                t.name
            ))
        } else {
            Ok(projected.into())
        }
    }
}
