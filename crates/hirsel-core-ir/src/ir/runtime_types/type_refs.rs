use super::{RtOp, TypeId, Wait};

impl RtOp {
    pub(crate) fn check_types<E>(
        self,
        mut check: impl FnMut(TypeId) -> Result<(), E>,
    ) -> Result<(), E> {
        match self {
            RtOp::DataDecode {
                witness,
                bytes,
                output,
            } => {
                check(witness)?;
                check(bytes)?;
                check(output)?;
            }
            RtOp::WriterPush { input: output }
            | RtOp::WriterLast { output }
            | RtOp::WriterCompleted { output }
            | RtOp::StagedBindings { output }
            | RtOp::InstalledBindings { output }
            | RtOp::AdoptBindings { output } => check(output)?,
            RtOp::WriterAppend { callback: row }
            | RtOp::WriterCloseSequence { row }
            | RtOp::WriterEmitPlain { input: row }
            | RtOp::WriterCase { row, .. }
            | RtOp::WriterFieldScalar { row, .. }
            | RtOp::WriterFinishRecord { row, .. }
            | RtOp::CloneLocator { row } => check(row)?,
            RtOp::BuildStream {
                callback: input,
                output,
            }
            | RtOp::FinishBuilder { input, output, .. }
            | RtOp::SealBuilder { input, output }
            | RtOp::FreezeSpan { input, output }
            | RtOp::LocatorElement { input, output }
            | RtOp::LocatorStep { input, output }
            | RtOp::SeqIndexElement { input, output }
            | RtOp::LocatorField { input, output, .. }
            | RtOp::WriterField {
                row: output,
                callback: input,
                ..
            }
            | RtOp::WriterFieldValue {
                row: output, input, ..
            }
            | RtOp::SequenceOffsets { input, output }
            | RtOp::WriterPlain { input, output, .. }
            | RtOp::TextCopyIn { output, input }
            | RtOp::RunnerCompute { output, input }
            | RtOp::RunnerGranted { output, input } => {
                check(output)?;
                check(input)?;
            }
            RtOp::RunnerQuery {
                output,
                declarations,
                input,
            } => {
                check(output)?;
                check(declarations)?;
                check(input)?;
            }
            RtOp::RunnerTransactLocal {
                output,
                draft,
                indexes,
                input,
            }
            | RtOp::RunnerTransactServe {
                output,
                draft,
                indexes,
                input,
            }
            | RtOp::RunnerTransactResume {
                output,
                draft,
                indexes,
                input,
            }
            | RtOp::RunnerTransactTrigger {
                output,
                draft,
                indexes,
                input,
            }
            | RtOp::RunnerTransactAttempt {
                output,
                draft,
                indexes,
                input,
            }
            | RtOp::RunnerFencedAttempt {
                output,
                draft,
                indexes,
                input,
            } => {
                check(output)?;
                check(draft)?;
                check(indexes)?;
                check(input)?;
            }
            RtOp::Returnable(Wait::Host(_)) => {}
            RtOp::Returnable(Wait::Join { r }) => check(r)?,
            RtOp::Returnable(Wait::ConnSend { item } | Wait::ConnReceive { item }) => check(item)?,
            RtOp::Spawn { x, r }
            | RtOp::SpawnUnit { x, r }
            | RtOp::SpawnUnitOn { x, r }
            | RtOp::Transfer { x, r } => {
                check(x)?;
                check(r)?;
            }
            RtOp::Join { r } | RtOp::TryJoin { r } => check(r)?,
            RtOp::ConnNew { item }
            | RtOp::ConnSend { item }
            | RtOp::ConnTrySend { item }
            | RtOp::ConnReceive { item }
            | RtOp::ConnTryReceive { item }
            | RtOp::ConnReceiveUntil { item }
            | RtOp::HeldNew { item }
            | RtOp::HeldTake { item }
            | RtOp::ResourceOrigin { item }
            | RtOp::ChannelNew { item }
            | RtOp::Send { item }
            | RtOp::TrySend { item }
            | RtOp::Receive { item }
            | RtOp::ReceiveRec { item }
            | RtOp::ReceiveUntil { item }
            | RtOp::TryReceive { item }
            | RtOp::LatestNew { item }
            | RtOp::LatestPublish { item }
            | RtOp::LatestRead { item }
            | RtOp::PostedNew { item }
            | RtOp::PostedPublish { item }
            | RtOp::PostedRead { item }
            | RtOp::PostedReadIfNewer { item }
            | RtOp::SharedNew { item }
            | RtOp::SharedShare { item }
            | RtOp::SharedRelease { item } => check(item)?,
            RtOp::GluePush { frame } | RtOp::GluePop { frame } => check(frame)?,
            RtOp::FrameRecord(row) => check(row)?,
            RtOp::ByteCapacity { carrier } => check(carrier)?,
            RtOp::LaunchTarget { view }
            | RtOp::ServingFields { view }
            | RtOp::PrepareFields { view }
            | RtOp::ClassInstallFields { view } => check(view)?,
            RtOp::Cancel
            | RtOp::Widen
            | RtOp::GiveBack
            | RtOp::CheckCancel
            | RtOp::ChannelDepth
            | RtOp::ChannelSender
            | RtOp::ConnClient
            | RtOp::LatestHandle
            | RtOp::PostedReader
            | RtOp::DestId
            | RtOp::CompareBytes
            | RtOp::MapHashBytes
            | RtOp::MapHashWord
            | RtOp::MapHashStart
            | RtOp::MapHashAddWord
            | RtOp::MapHashAddBytes
            | RtOp::MapHashFinish
            | RtOp::MapPlaceWord
            | RtOp::MapPlaceBytes
            | RtOp::MapStrongWord
            | RtOp::MapStrongBytes
            | RtOp::MapStrongStart
            | RtOp::Xxh3Short
            | RtOp::Xxh3Stripes
            | RtOp::Xxh3Blocks
            | RtOp::Sha1Blocks
            | RtOp::Sha1Compress
            | RtOp::ZeroBytes
            | RtOp::GlueMark
            | RtOp::GlueCut
            | RtOp::Sha256Blocks
            | RtOp::Sha512Blocks
            | RtOp::Crc32
            | RtOp::Crc32c
            | RtOp::Crc64Nvme
            | RtOp::CtBarrier
            | RtOp::TryAesRound
            | RtOp::TryClmul
            | RtOp::TelemetryEmit
            | RtOp::TelemetryOpen
            | RtOp::TelemetryClose
            | RtOp::TelemetryAdd
            | RtOp::TelemetryDrain
            | RtOp::TelemetryCell
            | RtOp::ProfMark
            | RtOp::ProfLink
            | RtOp::ProfUnitState
            | RtOp::ProfCount
            | RtOp::Mldsa65Verify
            | RtOp::Argon2id
            | RtOp::FailCauses
            | RtOp::CauseNext
            | RtOp::CauseValue
            | RtOp::ArgsLen
            | RtOp::ArgsGet
            | RtOp::ByteGrant { .. }
            | RtOp::LaunchWord
            | RtOp::IngressRight
            | RtOp::SeatRight
            | RtOp::ReleaseBindings
            | RtOp::FrontSession
            | RtOp::PrepareSession
            | RtOp::LifecycleSession
            | RtOp::StartupScratch
            | RtOp::SecretShare
            | RtOp::ProtectedInvoke { .. }
            | RtOp::CoresAvailable
            | RtOp::CoresSplit
            | RtOp::ClassInstallReply
            | RtOp::DescribeEmit
            | RtOp::Flow(_)
            | RtOp::Host(_)
            | RtOp::IsolateEnter { .. }
            | RtOp::IsolateLeave { .. }
            | RtOp::IsolateCatch { .. }
            | RtOp::ReserveNew
            | RtOp::ReserveRefill
            | RtOp::GuestMemory(_)
            | RtOp::InstanceDrop
            | RtOp::ReserveDrop
            | RtOp::StepRoom
            | RtOp::StepPaid
            | RtOp::StepEnter
            | RtOp::WriterEmitLeaf(_)
            | RtOp::WriterCloseText
            | RtOp::WriterScalar
            | RtOp::StepRemaining
            | RtOp::StepEnterClamped
            | RtOp::StepLeave
            | RtOp::StepCatch
            | RtOp::WorkSteps
            | RtOp::Closed(_)
            | RtOp::CodeBind
            | RtOp::CodeLoad
            | RtOp::CodeShare
            | RtOp::CodeSlotNew
            | RtOp::CodeActivate
            | RtOp::CodeDispatchBegin
            | RtOp::CodeDispatchEnd
            | RtOp::CodeIdentity
            | RtOp::CodeRevision
            | RtOp::StaticString
            | RtOp::StaticFrozen
            | RtOp::ShareStaticFrozen
            | RtOp::DropStaticStrings
            | RtOp::ReleaseStaticBytes => {}
        }
        Ok(())
    }
}
