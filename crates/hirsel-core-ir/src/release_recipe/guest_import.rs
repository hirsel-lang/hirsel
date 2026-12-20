use crate::{Callee, Module, RtOp};

pub fn forbidden_call(module: &Module) -> Option<String> {
    for function in &module.functions {
        let Some(body) = &function.body else {
            continue;
        };
        for call in &body.calls {
            match call.callee {
                Callee::Direct(_) | Callee::Closure(_) => {}
                Callee::Indirect(_) | Callee::PackExport(_) => {
                    return Some("a call through a code pointer".into());
                }
                Callee::Runtime(op) => {
                    if let Some(reason) = rejection(op) {
                        return Some(reason);
                    }
                }
            }
        }
    }
    None
}

fn rejection(op: RtOp) -> Option<String> {
    use crate::Wait;
    use RtOp::*;
    let name = match op {
        GuestMemory(_)
        | CompareBytes
        | MapHashBytes
        | MapHashWord
        | MapHashStart
        | MapHashAddWord
        | MapHashAddBytes
        | MapHashFinish
        | MapPlaceWord
        | MapPlaceBytes
        | MapStrongWord
        | MapStrongBytes
        | MapStrongStart
        | Sha1Blocks
        | Sha1Compress
        | Sha256Blocks
        | Sha512Blocks
        | Xxh3Short
        | Xxh3Stripes
        | Xxh3Blocks
        | Crc32
        | Crc32c
        | Crc64Nvme
        | CtBarrier
        | TryAesRound
        | TryClmul
        | ZeroBytes
        | WorkSteps
        | StepRoom
        | StepPaid
        | ByteGrant { .. }
        | ByteCapacity { .. }
        | StaticString
        | StaticFrozen
        | ShareStaticFrozen
        | DropStaticStrings
        | ReleaseStaticBytes
        | GlueMark
        | GluePush { .. }
        | GluePop { .. }
        | GlueCut
        | DataDecode { .. }
        | DestId
        | WriterLast { .. }
        | WriterCompleted { .. }
        | WriterPush { .. }
        | WriterPlain { .. }
        | WriterScalar
        | WriterCloseText
        | WriterEmitLeaf(..)
        | WriterAppend { .. }
        | WriterCloseSequence { .. }
        | WriterEmitPlain { .. }
        | WriterCase { .. }
        | WriterField { .. }
        | WriterFieldScalar { .. }
        | WriterFieldValue { .. }
        | WriterFinishRecord { .. }
        | BuildStream { .. }
        | FinishBuilder { .. }
        | LocatorElement { .. }
        | LocatorField { .. }
        | LocatorStep { .. }
        | SequenceOffsets { .. }
        | CloneLocator { .. }
        | TextCopyIn { .. }
        | SealBuilder { .. }
        | FreezeSpan { .. }
        | SeqIndexElement { .. } => return None,
        Spawn { .. } => "spawn",
        Join { .. } => "join",
        TryJoin { .. } => "try_join",
        Cancel => "cancel",
        Widen => "widen",
        GiveBack => "give_back",
        CheckCancel => "check_cancel",
        HeldNew { .. } => "held_new",
        HeldTake { .. } => "held_take",
        ResourceOrigin { .. } => "resource_origin",
        ChannelNew { .. } => "channel_new",
        ChannelDepth => "channel_depth",
        ChannelSender => "channel_sender",
        Send { .. } => "send",
        TrySend { .. } => "try_send",
        Receive { .. } => "receive",
        ReceiveRec { .. } => "receive_rec",
        ReceiveUntil { .. } => "receive_until",
        TryReceive { .. } => "try_receive",
        LatestNew { .. } => "latest_new",
        LatestHandle => "latest_handle",
        ConnNew { .. } => "conn_new",
        ConnClient => "conn_client",
        ConnSend { .. } => "conn_send",
        ConnTrySend { .. } => "conn_try_send",
        ConnReceive { .. } => "conn_receive",
        ConnTryReceive { .. } => "conn_try_receive",
        ConnReceiveUntil { .. } => "conn_receive_until",
        SpawnUnit { .. } => "spawn_unit",
        SpawnUnitOn { .. } => "spawn_unit_on",
        CoresAvailable => "cores_available",
        CoresSplit => "cores_split",
        LatestPublish { .. } => "latest_publish",
        LatestRead { .. } => "latest_read",
        PostedNew { .. } => "posted_new",
        PostedReader => "posted_reader",
        PostedPublish { .. } => "posted_publish",
        PostedRead { .. } => "posted_read",
        PostedReadIfNewer { .. } => "posted_read_if_newer",
        SharedNew { .. } => "shared_new",
        SharedShare { .. } => "shared_share",
        SharedRelease { .. } => "shared_release",
        TelemetryEmit => "telemetry_emit",
        TelemetryOpen => "telemetry_open",
        TelemetryClose => "telemetry_close",
        TelemetryAdd => "telemetry_add",
        TelemetryDrain => "telemetry_drain",
        TelemetryCell => "telemetry_cell",
        ProfMark => "prof_mark",
        ProfLink => "prof_link",
        ProfUnitState => "prof_unit_state",
        ProfCount => "prof_count",
        Mldsa65Verify => "mldsa65_verify",
        Argon2id => "argon2id",
        FailCauses => "fail_causes",
        CauseNext => "cause_next",
        CauseValue => "cause_value",
        ArgsLen => "args_len",
        ArgsGet => "args_get",
        LaunchWord => "launch_word",
        PrepareSession => "prepare_session",
        StagedBindings { .. } => "staged_bindings",
        InstalledBindings { .. } => "installed_bindings",
        AdoptBindings { .. } => "adopt_bindings",
        ReleaseBindings => "release_bindings",
        RunnerCompute { .. } => "runner_compute",
        RunnerGranted { .. } => "runner_granted",
        RunnerTransactLocal { .. } => "runner_transact_local",
        RunnerTransactServe { .. } => "runner_transact_serve",
        RunnerTransactResume { .. } => "runner_transact_resume",
        RunnerTransactTrigger { .. } => "runner_transact_trigger",
        RunnerTransactAttempt { .. } => "runner_transact_attempt",
        RunnerQuery { .. } => "runner_query",
        RunnerFencedAttempt { .. } => "runner_fenced_attempt",
        FrontSession => "front_session",
        IngressRight => "ingress_right",
        SeatRight => "seat_right",
        LifecycleSession => "lifecycle_session",
        StartupScratch => "startup_scratch",
        SecretShare => "secret_share",
        ProtectedInvoke { inputs, random } => {
            return Some(format!(
                "the engine operation rt.protected_invoke_{inputs}{}",
                if random { "_random" } else { "" }
            ));
        }
        ClassInstallReply => "class_install_reply",
        PrepareFields { .. } => "prepare_fields",
        ClassInstallFields { .. } => "class_install_fields",
        DescribeEmit => "describe_emit",
        ServingFields { .. } => "serving_fields",
        Flow(op) => op.name(),
        Closed(index) => {
            let name = crate::CLOSED
                .get(usize::from(index))
                .copied()
                .unwrap_or("?");
            return Some(format!("the core function {name}"));
        }
        LaunchTarget { .. } => "launch_target",
        Host(op) => op.name(),
        FrameRecord(_) => "frame_record",
        Transfer { .. } => "transfer",
        Returnable(Wait::Host(op)) => {
            return Some(format!("the engine operation rt.{}_rec", op.name()));
        }
        Returnable(Wait::Join { .. }) => "join_rec",
        Returnable(Wait::ConnSend { .. }) => "conn_send_rec",
        Returnable(Wait::ConnReceive { .. }) => "conn_receive_rec",
        IsolateEnter { reserve: false } => "isolate_enter",
        IsolateLeave { reserve: false } => "isolate_leave",
        IsolateCatch { reserve: false } => "isolate_catch",
        IsolateEnter { reserve: true } => "reserve_enter",
        IsolateLeave { reserve: true } => "reserve_leave",
        IsolateCatch { reserve: true } => "reserve_catch",
        ReserveNew => "reserve_new",
        ReserveRefill => "reserve_refill",
        InstanceDrop => "instance_drop",
        ReserveDrop => "reserve_drop",
        StepEnter => "step_enter",
        StepRemaining => "step_remaining",
        StepEnterClamped => "step_enter_clamped",
        StepLeave => "step_leave",
        StepCatch => "step_catch",
        CodeBind => "code_bind",
        CodeLoad => "code_load",
        CodeShare => "code_share",
        CodeSlotNew => "code_slot_new",
        CodeActivate => "code_activate",
        CodeDispatchBegin => "code_dispatch_begin",
        CodeDispatchEnd => "code_dispatch_end",
        CodeIdentity => "code_identity",
        CodeRevision => "code_revision",
    };
    Some(format!("the engine operation rt.{name}"))
}
