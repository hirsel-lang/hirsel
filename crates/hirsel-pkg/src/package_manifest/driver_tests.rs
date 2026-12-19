//! DRV-2 manifest law: which Host exports a driver may serve for its
//! provider's protocol version and phases.
use super::{DriverProtocol, check_driver_served};
use hirsel_core_layout::driver_abi::ProviderProtocolDecl;

#[test]
fn a_driver_serves_its_providers_protocol_version_and_phases() {
    let protocol = DriverProtocol {
        provider: "runner".into(),
        version: 1,
        references: Default::default(),
    };
    let provider = ProviderProtocolDecl {
        version: 1,
        phases: vec!["install".into(), "replay".into(), "serve".into()],
        resources: vec![],
    };
    let served = |host: &[&str], provider: Option<&ProviderProtocolDecl>| {
        check_driver_served(&protocol, host.iter().copied(), provider)
    };
    assert_eq!(
        served(&["serve", "install", "replay"], Some(&provider)),
        Ok(())
    );
    let error = served(&["serve", "preview"], Some(&provider)).unwrap_err();
    assert!(error.starts_with("program.exports.preview:"), "{error}");
    let newer = ProviderProtocolDecl {
        version: 2,
        ..provider.clone()
    };
    let error = served(&["serve"], Some(&newer)).unwrap_err();
    assert!(error.starts_with("program.protocol.version:"), "{error}");
    let error = served(&["serve"], None).unwrap_err();
    assert!(error.contains("declares no provider protocol"), "{error}");
}
