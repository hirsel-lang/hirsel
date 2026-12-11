//! A Packed image's grant-free Describe runs its admitted Serve entry with
//! Describe launch metadata. The packed machine code contains only the
//! registration and factory, so this launch evaluates the retained CoreIR.
use super::*;
use crate::AssemblyRecord;
use crate::code_admission::{AdmittedModule, ReleaseLease, RuntimeRelease};
use crate::test_eval::Evaluated;
use hirsel_core_eval::{EntryObservations, Nans, Outcome};
use hirsel_core_ids::encoding::{read_compact_prefix, write_compact};
use hirsel_core_ids::launch::Metadata;
use hirsel_core_layout::{Layout, Tag, case_of};
use std::io::{self, Write};

impl VerifiedRelease {
    /// Run the admitted Serve entry's Describe branch. The caller supplies the
    /// identity of the Packed image it checked against this release.
    pub fn describe_packed(mut self, launch: &Metadata) -> Result<Evaluated, NativeStop> {
        let (export_index, entry) = self
            .recipe()
            .exports
            .iter()
            .enumerate()
            .find(|(_, export)| export.is_serve())
            .expect("verified Serve");
        let entry = entry.identity.clone();
        let (body, annex) = self.serve_body();
        let decl = EntryDecl {
            unit: false,
            exit: true,
            parameters: annex
                .1
                .clone()
                .ok_or_else(|| NativeStop::Entry("Serve lacks startup parameters".into()))?,
            error: None,
        };
        let result = result_layout(&entry, &decl, &body.module)?;
        let limit = self.recipe().launch.root_limit;
        let export = self.project(export_index, true, AdmittedModule::retain_packed_bytes);
        drop(self);
        let revisions = export
            .addresses
            .iter()
            .map(|(identity, address)| (identity.digest(), hirsel_core_ir::code_revision(*address)))
            .collect();
        let mut join = hirsel_core_materialize::Join::new(&entry);
        for (identity, unit) in export.units {
            join.add(&identity, Cow::Owned(unit.module.into_module()), FuncId(0))
                .map_err(NativeStop::Entry)?;
        }
        let (module, function) = join.finish().map_err(NativeStop::Entry)?;
        evaluate_description(module, function, result, limit, &revisions, launch)
    }
}

/// The private input from the admitting worker to the bounded inspector.
/// The member bodies are already admitted. The inspector binds their checked
/// constants and uses the same interpreter as a standalone Describe.
#[derive(serde::Serialize, serde::Deserialize)]
struct DescribeInput {
    root: ContentHash,
    digest: ContentHash,
    target: String,
    n_place: u64,
    revision: ContentHash,
    limit: u64,
    entry: Identity,
    decl: EntryDecl,
    revisions: hirsel_core_eval::Revisions,
    members: usize,
}

type Constants = Vec<(hirsel_core_ids::DefPath, Arc<hirsel_core_ir::StaticValue>)>;

impl RuntimeRelease {
    /// Stream the admitted Serve closure in pack order without loading or
    /// executing any part of the assembly. The caller owns the assembly's file.
    pub fn write_packed_describe(
        &self,
        lease: &ReleaseLease<'_>,
        record: &AssemblyRecord,
        module: &std::fs::File,
        mut out: impl Write,
        mut checkpoint: impl FnMut() -> io::Result<()>,
    ) -> Result<(), NativeStop> {
        checkpoint()?;
        let (head, digest) = hirsel_mod::named(module)
            .map_err(|why| NativeStop::Entry(format!("module: {why:?}")))?;
        if !record.packed
            || record.recipe != self.root()
            || lease.root() != self.root()
            || record.recipe_len != self.recipe_bytes().len() as u64
            || head.coreir != self.root()
            || digest != record.digest
        {
            return Err(NativeStop::Entry(
                "the packed assembly does not match the admitted release".into(),
            ));
        }
        let place = self
            .closure
            .place
            .as_ref()
            .ok_or_else(|| NativeStop::Entry("the release is no Place".into()))?;
        let entry = self
            .recipe()
            .serve()
            .expect("admitted Serve")
            .identity
            .clone();
        let export = &self.closure.export;
        let header =
            DescribeInput {
                root: self.root(),
                digest,
                target: self.recipe().launch.target.clone(),
                n_place: self.recipe().launch.n_place,
                revision: place.recipe.factory.revision,
                limit: self.recipe().launch.root_limit,
                decl: EntryDecl {
                    unit: false,
                    exit: true,
                    parameters: export.units[&entry].annex.1.clone().ok_or_else(|| {
                        NativeStop::Entry("Serve lacks startup parameters".into())
                    })?,
                    error: None,
                },
                entry,
                revisions: export
                    .addresses
                    .iter()
                    .map(|(id, at)| (id.digest(), hirsel_core_ir::code_revision(*at)))
                    .collect(),
                members: export.units.len(),
            };
        write_compact(&mut out, &header)?;
        let source = lease.body_source(&self.recipe().packs);
        let mut members: Vec<_> = export.units.iter().collect();
        members.sort_by_key(|(_, unit)| unit.code.pack);
        for (identity, unit) in members {
            checkpoint()?;
            let body = source.read_body(&unit.code)?;
            write_compact(&mut out, &(identity, &unit.values, body.len()))?;
            out.write_all(&body)?;
        }
        checkpoint()?;
        out.flush()?;
        Ok(())
    }
}

/// Run only the launcher's private, admitted inspection input. No grant table
/// or executable is accepted by this entry point.
pub fn evaluate_packed_describe(
    bytes: &[u8],
    root: ContentHash,
    digest: ContentHash,
) -> Result<Evaluated, NativeStop> {
    let (header, mut bytes): (DescribeInput, _) = read_compact_prefix(bytes)?;
    if header.root != root || header.digest != digest {
        return Err(NativeStop::Entry(
            "the Describe input names a different packed assembly".into(),
        ));
    }
    let mut members = BTreeMap::new();
    for _ in 0..header.members {
        let ((identity, values, len), rest): ((Identity, Constants, usize), _) =
            read_compact_prefix(bytes)?;
        let (body, rest) = rest
            .split_at_checked(len)
            .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))?;
        if members.insert(identity, (body, values)).is_some() {
            return Err(NativeStop::Entry("duplicate Describe member".into()));
        }
        bytes = rest;
    }
    if !bytes.is_empty() {
        return Err(NativeStop::Entry("trailing Describe input".into()));
    }
    let mut join = hirsel_core_materialize::Join::new(&header.entry);
    let mut result = None;
    for (identity, (body, values)) in members {
        let mut module = normal::assembly_module(body);
        hirsel_code_admission::bind_module_constants(&mut module, &values);
        if identity == header.entry {
            result = Some(result_layout(&identity, &header.decl, &module)?);
        }
        join.add(&identity, Cow::Owned(module), FuncId(0))
            .map_err(NativeStop::Entry)?;
    }
    let (module, function) = join.finish().map_err(NativeStop::Entry)?;
    let launch = Metadata::embedded(Some(digest.0), &header.target, header.n_place, true)
        .with_launch_identity(Some(header.revision.0), true);
    evaluate_description(
        module,
        function,
        result.ok_or_else(|| NativeStop::Entry("the Describe entry is absent".into()))?,
        header.limit,
        &header.revisions,
        &launch,
    )
}

struct ResultLayout {
    size: usize,
    tag: Tag,
    exit: usize,
    grants: usize,
}

fn result_layout(
    entry: &Identity,
    decl: &EntryDecl,
    module: &Module,
) -> Result<ResultLayout, NativeStop> {
    let (abi, _) = crate::native::bound_entry_abi(decl, &entry.definition, module, FuncId(0))
        .map_err(NativeStop::Entry)?;
    let Layout::Fixed(layout) = abi.recipe.layout else {
        return Err(NativeStop::Entry("Serve result has no fixed layout".into()));
    };
    let (Some(tag), Some(exit)) = (layout.tag, abi.exit_offset) else {
        return Err(NativeStop::Entry(
            "Serve must return Result[(), Exit]".into(),
        ));
    };
    Ok(ResultLayout {
        size: layout.size as usize,
        tag,
        exit: exit as usize,
        grants: decl.parameters.len(),
    })
}

fn evaluate_description(
    module: Module,
    function: FuncId,
    layout: ResultLayout,
    limit: u64,
    revisions: &hirsel_core_eval::Revisions,
    launch: &Metadata,
) -> Result<Evaluated, NativeStop> {
    let ResultLayout {
        size,
        tag,
        exit,
        grants,
    } = layout;
    let mut result = vec![0; size];
    let grants = vec![0; grants];
    let (report, _) = hirsel_core_eval::run_entry_with_grants(
        Cow::Owned(module),
        function,
        &grants,
        limit,
        Nans::Canonical,
        Some(&mut result),
        u64::MAX,
        revisions,
        EntryObservations {
            events: false,
            cleanup_trace: false,
        },
        &[],
        Some(launch),
        None,
        None,
        None,
    );
    let mut stderr = report.stderr;
    let status = match report.outcome {
        Outcome::Returned(_) => {
            let mut word = [0; 8];
            let width = tag.width as usize;
            let at = tag.offset as usize;
            word[..width].copy_from_slice(&result[at..at + width]);
            if case_of(&tag, u64::from_le_bytes(word)) == 0 {
                0
            } else {
                match result[exit] {
                    status @ 1..=100 => i32::from(status),
                    _ => 1,
                }
            }
        }
        Outcome::Failed(_) => {
            for head in report.heads {
                stderr.extend_from_slice(head.as_bytes());
                stderr.push(b'\n');
            }
            101
        }
        Outcome::Stopped(_) => 102,
    };
    Ok(Evaluated {
        status,
        stdout: report.stdout,
        stderr,
        timed_out: false,
        wall_time: std::time::Duration::ZERO,
        outcome_record: None,
    })
}
