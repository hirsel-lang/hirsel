use super::*;
use hirsel_core_ir::{HostOp, TypeId};
use hirsel_core_layout::{BuildTarget, Target};

#[test]
fn compute_packet_operations_need_the_wasm_grant_boundary() {
    let packet_operation = |op, target, granted| {
        OperationPlan::for_target(target, granted)
            .check_runtime(RtOp::Host(op))
            .is_ok()
    };
    for op in [
        HostOp::ScheduleImportTraffic,
        HostOp::ScheduleSealer,
        HostOp::ScheduleOpener,
        HostOp::ScheduleRetire,
        HostOp::PacketSealInto,
        HostOp::PacketOpenInto,
    ] {
        assert!(packet_operation(op, BuildTarget::Wasm32, true));
        assert!(!packet_operation(op, BuildTarget::Wasm32, false));
        assert!(!packet_operation(
            op,
            BuildTarget::Native(Target::X86_64Linux),
            true
        ));
    }
    for op in [
        HostOp::ScheduleImportSframe,
        HostOp::ScheduleSframeSealer,
        HostOp::SecretDeriveHmac,
        HostOp::Random,
    ] {
        assert!(!packet_operation(op, BuildTarget::Wasm32, true));
    }
}

#[test]
fn compute_refuses_staged_compiler_socket_operations() {
    for op in [
        HostOp::CompilerLibraryPipe,
        HostOp::CompilerCheckLibraryInput,
    ] {
        assert_eq!(
            WASM.check_runtime(RtOp::Host(op)).err().unwrap(),
            format!("unavailable runtime operation {:?}", RtOp::Host(op))
        );
    }
}

#[test]
fn compute_refuses_non_pure_host_task_and_data_operations() {
    let item = TypeId(0);
    for op in [
        RtOp::DataDecode {
            witness: item,
            bytes: item,
            output: item,
        },
        RtOp::Host(HostOp::ScheduleSframeSealer),
        RtOp::Host(HostOp::ScheduleOpener),
        RtOp::Host(HostOp::SecretDeriveHmac),
        RtOp::Host(HostOp::SecretDeriveArgon2id),
        RtOp::Host(HostOp::ScheduleImportSframe),
        RtOp::Host(HostOp::Random),
        RtOp::Host(HostOp::SecretJwsHmacVerify),
        RtOp::ChannelNew { item },
        RtOp::TrySend { item },
        RtOp::LatestNew { item },
        RtOp::SharedNew { item },
        RtOp::SharedShare { item },
        RtOp::SharedRelease { item },
    ] {
        assert_eq!(
            WASM.check_runtime(op).err().unwrap(),
            format!("unavailable runtime operation {op:?}")
        );
    }
}

#[test]
fn every_runtime_tag_has_an_explicit_compute_decision() {
    for tag in 0..=u8::MAX {
        for plan in [&*WASM, &*PACKET, &*NATIVE] {
            assert_eq!(
                plan.runtime[usize::from(tag)] != b'?',
                normal::EngineTag::Runtime(tag).is_defined(),
                "runtime tag {tag}"
            );
        }
    }
    for &op in HostOp::ALL {
        let allowed = matches!(
            op,
            HostOp::ScheduleImportTraffic
                | HostOp::ScheduleSealer
                | HostOp::ScheduleOpener
                | HostOp::ScheduleRetire
                | HostOp::PacketSealInto
                | HostOp::PacketOpenInto
        );
        assert_eq!(
            PACKET.check_runtime(RtOp::Host(op)).is_ok(),
            allowed,
            "{op:?}"
        );
        assert!(WASM.check_runtime(RtOp::Host(op)).is_err());
        assert!(NATIVE.check_runtime(RtOp::Host(op)).is_err());
    }
}

#[test]
fn failure_proof_excludes_prepared_reserves_and_native_accelerators() {
    for op in [
        RtOp::Crc32,
        RtOp::Crc32c,
        RtOp::Crc64Nvme,
        RtOp::TryAesRound,
        RtOp::TryClmul,
    ] {
        assert_eq!(NATIVE.check_runtime(op), Ok(()));
        assert!(WASM.check_runtime(op).is_err());
        assert!(may_return_failure(op));
    }
    for op in [
        RtOp::IsolateEnter { reserve: true },
        RtOp::IsolateLeave { reserve: true },
        RtOp::IsolateCatch { reserve: true },
    ] {
        assert!(NATIVE.check_runtime(op).is_err());
        assert!(WASM.check_runtime(op).is_err());
        assert!(may_return_failure(op));
    }
    assert!(may_return_failure(RtOp::IsolateCatch { reserve: false }));
    assert!(!may_return_failure(RtOp::IsolateEnter { reserve: false }));
    assert!(!may_return_failure(RtOp::MapHashWord));
    for (index, name) in hirsel_core_ir::CLOSED.iter().enumerate() {
        let op = RtOp::Closed(index.try_into().unwrap());
        let fixed = matches!(*name, "code.revision" | "unique.new");
        assert_eq!(WASM.check_runtime(op).is_ok(), fixed, "{name}");
        assert_eq!(may_return_failure(op), !fixed, "{name}");
    }
    assert_eq!(
        WASM.check_runtime(RtOp::Closed(255)).unwrap_err(),
        "unavailable runtime operation unknown closed operation"
    );
}

#[test]
fn private_storage_requires_wasm_and_file_storage_is_never_available() {
    use hirsel_core_ir::{AllocKind, AllocSize, ValueId};
    let allocation = |place| Inst::Alloc {
        result: ValueId(0),
        available: ValueId(1),
        region_entry: None,
        kind: AllocKind::Region,
        place,
        charge: ValueId(2),
        overflow: None,
        size: AllocSize::Bytes(ValueId(3)),
        align: 1,
    };
    let body = Body::default();
    let private = allocation(AllocPlace::PrivateBytes);
    assert_eq!(WASM.instruction(&private, &body), Ok(()));
    assert_eq!(
        NATIVE.instruction(&private, &body).unwrap_err(),
        "private storage requires native mechanical erasure"
    );
    for plan in [&*WASM, &*PACKET, &*NATIVE] {
        assert_eq!(
            plan.instruction(&allocation(AllocPlace::Current), &body),
            Ok(())
        );
        for place in [AllocPlace::FileBuffer, AllocPlace::FilePartner(ValueId(1))] {
            assert_eq!(
                plan.instruction(&allocation(place), &body).unwrap_err(),
                "host file buffer allocation"
            );
        }
    }
}
