use super::{Line, R};
use crate::{RtOp, TypeId};

pub(super) fn type_args(l: &mut Line, op: &str, n: usize) -> R<Vec<TypeId>> {
    let types = l.seq("[", "]", |l| Ok(TypeId(l.id('t')?)))?;
    if types.len() == n {
        Ok(types)
    } else {
        Err(format!("`{op}` takes {n} types"))
    }
}

pub(super) fn parse_indexed_writer(name: &str, l: &mut Line, op: &str) -> R<Option<RtOp>> {
    Ok(Some(match name {
        "locator_field" => {
            let ts = type_args(l, op, 2)?;
            RtOp::LocatorField {
                input: ts[0],
                output: ts[1],
                case: l.num()?,
                field: l.num()?,
            }
        }
        "writer_case" => RtOp::WriterCase {
            row: type_args(l, op, 1)?[0],
            case: l.num()?,
        },
        "writer_field" => {
            let ts = type_args(l, op, 2)?;
            RtOp::WriterField {
                row: ts[0],
                callback: ts[1],
                case: l.num()?,
                field: l.num()?,
            }
        }
        "writer_field_value" => {
            let ts = type_args(l, op, 2)?;
            RtOp::WriterFieldValue {
                row: ts[0],
                input: ts[1],
                case: l.num()?,
                field: l.num()?,
            }
        }
        "writer_finish_record" => RtOp::WriterFinishRecord {
            row: type_args(l, op, 1)?[0],
            case: l.num()?,
        },
        name if let Some(scalar) = name
            .strip_prefix("writer_field_")
            .and_then(crate::Scalar::from_name) =>
        {
            RtOp::WriterFieldScalar {
                row: type_args(l, op, 1)?[0],
                case: l.num()?,
                field: l.num()?,
                scalar,
            }
        }
        _ => return Ok(None),
    }))
}

pub(super) fn parse_pack(
    name: &str,
    tys: &mut impl FnMut(usize) -> Result<Vec<TypeId>, String>,
) -> Result<Option<RtOp>, String> {
    Ok(Some(match name {
        "prepare_session" => RtOp::PrepareSession,
        "staged_bindings" => RtOp::StagedBindings { output: tys(1)?[0] },
        "installed_bindings" => RtOp::InstalledBindings { output: tys(1)?[0] },
        "adopt_bindings" => RtOp::AdoptBindings { output: tys(1)?[0] },
        "runner_compute" => {
            let rows = tys(2)?;
            RtOp::RunnerCompute {
                output: rows[0],
                input: rows[1],
            }
        }
        "runner_granted" => {
            let rows = tys(2)?;
            RtOp::RunnerGranted {
                output: rows[0],
                input: rows[1],
            }
        }
        "runner_transact_local" => {
            let rows = tys(4)?;
            RtOp::RunnerTransactLocal {
                output: rows[0],
                draft: rows[1],
                indexes: rows[2],
                input: rows[3],
            }
        }
        "runner_transact_serve" => {
            let rows = tys(4)?;
            RtOp::RunnerTransactServe {
                output: rows[0],
                draft: rows[1],
                indexes: rows[2],
                input: rows[3],
            }
        }
        "runner_transact_resume" => {
            let rows = tys(4)?;
            RtOp::RunnerTransactResume {
                output: rows[0],
                draft: rows[1],
                indexes: rows[2],
                input: rows[3],
            }
        }
        "runner_transact_trigger" => {
            let rows = tys(4)?;
            RtOp::RunnerTransactTrigger {
                output: rows[0],
                draft: rows[1],
                indexes: rows[2],
                input: rows[3],
            }
        }
        "runner_transact_attempt" => {
            let rows = tys(4)?;
            RtOp::RunnerTransactAttempt {
                output: rows[0],
                draft: rows[1],
                indexes: rows[2],
                input: rows[3],
            }
        }
        "runner_query" => {
            let rows = tys(3)?;
            RtOp::RunnerQuery {
                output: rows[0],
                declarations: rows[1],
                input: rows[2],
            }
        }
        "runner_fenced_attempt" => {
            let rows = tys(4)?;
            RtOp::RunnerFencedAttempt {
                output: rows[0],
                draft: rows[1],
                indexes: rows[2],
                input: rows[3],
            }
        }
        "front_session" => RtOp::FrontSession,
        "ingress_right" => RtOp::IngressRight,
        "seat_right" => RtOp::SeatRight,
        "lifecycle_session" => RtOp::LifecycleSession,
        "startup_scratch" => RtOp::StartupScratch,
        "release_bindings" => RtOp::ReleaseBindings,
        "class_install_reply" => RtOp::ClassInstallReply,
        "prepare_fields" => RtOp::PrepareFields { view: tys(1)?[0] },
        "class_install_fields" => RtOp::ClassInstallFields { view: tys(1)?[0] },
        "serving_fields" => RtOp::ServingFields { view: tys(1)?[0] },
        "code_bind" => RtOp::CodeBind,
        "code_load" => RtOp::CodeLoad,
        "code_share" => RtOp::CodeShare,
        "code_slot_new" => RtOp::CodeSlotNew,
        "code_activate" => RtOp::CodeActivate,
        "code_dispatch_begin" => RtOp::CodeDispatchBegin,
        "code_dispatch_end" => RtOp::CodeDispatchEnd,
        "code_identity" => RtOp::CodeIdentity,
        "code_revision" => RtOp::CodeRevision,
        "posted_new" => RtOp::PostedNew { item: tys(1)?[0] },
        "posted_reader" => RtOp::PostedReader,
        "posted_publish" => RtOp::PostedPublish { item: tys(1)?[0] },
        "posted_read" => RtOp::PostedRead { item: tys(1)?[0] },
        "posted_read_if_newer" => RtOp::PostedReadIfNewer { item: tys(1)?[0] },
        "writer_push" => RtOp::WriterPush { input: tys(1)?[0] },
        "writer_close_sequence" => RtOp::WriterCloseSequence { row: tys(1)?[0] },
        "writer_plain_last" | "writer_plain_completed" => {
            let rows = tys(2)?;
            RtOp::WriterPlain {
                input: rows[0],
                output: rows[1],
                last: name == "writer_plain_last",
            }
        }
        "writer_close_text" => RtOp::WriterCloseText,
        name if let Some(s) = name
            .strip_prefix("writer_emit_")
            .and_then(crate::Scalar::from_name) =>
        {
            RtOp::WriterEmitLeaf(s)
        }
        "writer_append" => RtOp::WriterAppend {
            callback: tys(1)?[0],
        },
        "writer_scalar" => RtOp::WriterScalar,
        "writer_completed" => RtOp::WriterCompleted { output: tys(1)?[0] },
        "writer_last" => RtOp::WriterLast { output: tys(1)?[0] },
        name @ ("finish_builder" | "finish_trim_builder") => {
            let rows = tys(2)?;
            RtOp::FinishBuilder {
                input: rows[0],
                output: rows[1],
                trim: name == "finish_trim_builder",
            }
        }
        "build_stream" => {
            let rows = tys(2)?;
            RtOp::BuildStream {
                callback: rows[0],
                output: rows[1],
            }
        }
        "locator_element" => {
            let rows = tys(2)?;
            RtOp::LocatorElement {
                input: rows[0],
                output: rows[1],
            }
        }
        "sequence_offsets" => {
            let rows = tys(2)?;
            RtOp::SequenceOffsets {
                input: rows[0],
                output: rows[1],
            }
        }
        "clone_locator" => RtOp::CloneLocator { row: tys(1)?[0] },
        "text_copy_in" => {
            let rows = tys(2)?;
            RtOp::TextCopyIn {
                input: rows[0],
                output: rows[1],
            }
        }
        "seal_builder" => {
            let rows = tys(2)?;
            RtOp::SealBuilder {
                input: rows[0],
                output: rows[1],
            }
        }
        "freeze_span" => {
            let rows = tys(2)?;
            RtOp::FreezeSpan {
                input: rows[0],
                output: rows[1],
            }
        }
        "locator_step" => {
            let rows = tys(2)?;
            RtOp::LocatorStep {
                input: rows[0],
                output: rows[1],
            }
        }
        "seq_index_element" => {
            let rows = tys(2)?;
            RtOp::SeqIndexElement {
                input: rows[0],
                output: rows[1],
            }
        }
        "writer_emit_plain" => RtOp::WriterEmitPlain { input: tys(1)?[0] },
        "data_decode" => {
            let rows = tys(3)?;
            RtOp::DataDecode {
                witness: rows[0],
                bytes: rows[1],
                output: rows[2],
            }
        }
        "held_new" => RtOp::HeldNew { item: tys(1)?[0] },
        "held_take" => RtOp::HeldTake { item: tys(1)?[0] },
        "resource_origin" => RtOp::ResourceOrigin { item: tys(1)?[0] },
        "static_string" => RtOp::StaticString,
        "static_frozen" => RtOp::StaticFrozen,
        "root_grant" => RtOp::ByteGrant { current: false },
        "current_grant" => RtOp::ByteGrant { current: true },
        "byte_capacity" => RtOp::ByteCapacity {
            carrier: tys(1)?[0],
        },
        "share_static_frozen" => RtOp::ShareStaticFrozen,
        "drop_static_strings" => RtOp::DropStaticStrings,
        "release_static_bytes" => RtOp::ReleaseStaticBytes,
        _ => return Ok(None),
    }))
}

pub(super) fn task(name: &str) -> Option<RtOp> {
    Some(match name {
        "cancel" => RtOp::Cancel,
        "widen" => RtOp::Widen,
        "give_back" => RtOp::GiveBack,
        "channel_depth" => RtOp::ChannelDepth,
        "channel_sender" => RtOp::ChannelSender,
        "check_cancel" => RtOp::CheckCancel,
        "cores_available" => RtOp::CoresAvailable,
        "cores_split" => RtOp::CoresSplit,
        _ => return None,
    })
}

pub(super) fn isolate(name: &str) -> Option<RtOp> {
    Some(match name {
        "isolate_enter" => RtOp::IsolateEnter { reserve: false },
        "isolate_leave" => RtOp::IsolateLeave { reserve: false },
        "isolate_catch" => RtOp::IsolateCatch { reserve: false },
        "reserve_enter" => RtOp::IsolateEnter { reserve: true },
        "reserve_leave" => RtOp::IsolateLeave { reserve: true },
        "reserve_catch" => RtOp::IsolateCatch { reserve: true },
        "reserve_new" => RtOp::ReserveNew,
        "reserve_refill" => RtOp::ReserveRefill,
        name if let Some(op) = crate::GuestOp::ALL.into_iter().find(|op| op.name() == name) => {
            RtOp::GuestMemory(op)
        }
        "instance_drop" => RtOp::InstanceDrop,
        "reserve_drop" => RtOp::ReserveDrop,
        _ => return None,
    })
}

pub(super) fn step(name: &str) -> Option<RtOp> {
    Some(match name {
        "step_enter" => RtOp::StepEnter,
        "step_remaining" => RtOp::StepRemaining,
        "step_enter_clamped" => RtOp::StepEnterClamped,
        "step_leave" => RtOp::StepLeave,
        "step_catch" => RtOp::StepCatch,
        "step_paid" => RtOp::StepPaid,
        "step_room" => RtOp::StepRoom,
        "work_steps" => RtOp::WorkSteps,
        _ => return None,
    })
}

pub(super) fn telemetry(name: &str) -> Option<RtOp> {
    Some(match name {
        "telemetry_emit" => RtOp::TelemetryEmit,
        "telemetry_open" => RtOp::TelemetryOpen,
        "telemetry_close" => RtOp::TelemetryClose,
        "telemetry_add" => RtOp::TelemetryAdd,
        "telemetry_drain" => RtOp::TelemetryDrain,
        "telemetry_cell" => RtOp::TelemetryCell,
        "prof_mark" => RtOp::ProfMark,
        "prof_link" => RtOp::ProfLink,
        "prof_unit_state" => RtOp::ProfUnitState,
        "prof_count" => RtOp::ProfCount,
        _ => return None,
    })
}

pub(super) fn stop(name: &str) -> Option<RtOp> {
    (name == "fail_causes").then_some(RtOp::FailCauses)
}

pub(super) fn crypto(name: &str) -> Option<RtOp> {
    Some(match name {
        "ct_barrier" => RtOp::CtBarrier,
        "try_aes_round" => RtOp::TryAesRound,
        "try_clmul" => RtOp::TryClmul,
        "sha1_blocks" => RtOp::Sha1Blocks,
        "sha1_compress" => RtOp::Sha1Compress,
        "sha256_blocks" => RtOp::Sha256Blocks,
        "sha512_blocks" => RtOp::Sha512Blocks,
        "crc32" => RtOp::Crc32,
        "crc32c" => RtOp::Crc32c,
        "crc64nvme" => RtOp::Crc64Nvme,
        "xxh3_blocks" => RtOp::Xxh3Blocks,
        _ => {
            let suffix = name.strip_prefix("protected_invoke_")?;
            let inputs = suffix
                .strip_suffix("_random")
                .unwrap_or(suffix)
                .parse::<u8>()
                .ok()?;
            if inputs > 4 {
                return None;
            }
            RtOp::ProtectedInvoke {
                inputs,
                random: suffix.ends_with("_random"),
            }
        }
    })
}

pub(super) fn verify(name: &str) -> Option<RtOp> {
    (name == "mldsa65_verify").then_some(RtOp::Mldsa65Verify)
}
