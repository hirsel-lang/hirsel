use hirsel_rt_host::{host_file::Files, net::*};
use hirsel_rt_kernel::{context, provider::IoError};
use std::fs::File;

#[test]
fn p3_s0_tcp_options_ceiling_and_option_unsupported_stubs() {
    use hirsel_core_net::tcp_options::{OPTION_UNSUPPORTED, TcpInfoAbi, TcpOptions, TcpOptionsAbi};
    let rule = hirsel_core_net::GrantRule::parse("Connect 127.0.0.0/8 1-65535").unwrap();
    let mut os = hirsel_rt_host::os::OsProvider::new(
        File::create("/dev/null").unwrap().into(),
        File::create("/dev/null").unwrap().into(),
    );
    let provider = os.provider();
    let rules = Rules {
        data: &rule,
        len: 1,
        ceiling: None,
    };
    let mut files = Files::default();
    let net_grant = files
        .registry
        .grant(provider, (&rules as *const Rules) as u64);
    let mut context = context::new(4096);
    context.host_files = files.handle().into();
    unsafe {
        // Non-default TcpOptions on OS provider returns Other(OPTION_UNSUPPORTED) in S0.
        let mut tuned = TcpOptions::defaults();
        tuned.notsent_lowat = 16384;
        let abi = TcpOptionsAbi::encode(&tuned, 0);
        let out = hirsel_core_host_connect_with(
            &mut context,
            net_grant,
            0,
            0,
            0x7f000001,
            80,
            &abi,
            0,
            0,
            0,
            1,
        );
        assert_eq!(
            out.error,
            IoError {
                tag: 8,
                code: OPTION_UNSUPPORTED
            }
        );

        // CAP-7 narrowing with strict SocketCeiling refuses tuned TcpOptions with Denied before issue.
        let b = hirsel_core_net_narrow_begin(&mut context, net_grant, 1).value;
        assert_eq!(
            hirsel_core_net_narrow(&mut context, b, 0, 0, 0, 0x7f000001, 32, 0, 1, 65535, 1).error,
            IoError::OK
        );
        assert_eq!(
            hirsel_core_net_narrow_ceiling(&mut context, b, 0, 0, 0, 0, 1).error,
            IoError::OK
        );
        let strict = hirsel_core_net_narrow_end(&mut context, b, 1);
        assert_eq!(strict.error, IoError::OK);

        // Re-narrowing without SocketCeiling retains parent ceiling.
        let b2 = hirsel_core_net_narrow_begin(&mut context, strict.value, 1).value;
        assert_eq!(
            hirsel_core_net_narrow(&mut context, b2, 0, 0, 0, 0x7f000001, 32, 0, 1, 65535, 1).error,
            IoError::OK
        );
        let strict_child = hirsel_core_net_narrow_end(&mut context, b2, 1);
        assert_eq!(strict_child.error, IoError::OK);

        let denied = hirsel_core_host_connect_with(
            &mut context,
            strict_child.value,
            0,
            0,
            0x7f000001,
            80,
            &abi,
            0,
            0,
            0,
            1,
        );
        assert_eq!(denied.error, IoError { tag: 1, code: 0 });

        // Unserved net.info stub returns Other(OPTION_UNSUPPORTED).
        let mut info_abi = TcpInfoAbi::default();
        let info = hirsel_core_net_info(&mut context, 999, &mut info_abi, 1);
        assert_eq!(
            info.error,
            IoError {
                tag: 8,
                code: OPTION_UNSUPPORTED
            }
        );
        files.close_all(&mut context);
    }
}
