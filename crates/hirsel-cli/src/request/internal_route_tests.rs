use super::{Action::*, compiler, is_compiler_worker, plan, route};

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| s.to_string()).collect()
}

#[test]
fn internal_route_lease_and_dispatch_agree() {
    let build = hirsel_core_ids::module_build::WORKER;
    let compile = hirsel_compiler::grant::module::WORKER;
    let publish = hirsel_compiler::PUBLICATION_WORKER;
    assert_eq!(plan(&args(&[build])), (true, Build));
    assert_eq!(plan(&args(&[build, "pkg"])), (true, Build));
    assert_eq!(plan(&args(&[compiler::WORKER])), (false, Dev));
    assert_eq!(plan(&args(&[compile])), (true, Compile));
    assert_eq!(plan(&args(&[publish])), (true, Publish));
    let app = hirsel_compiler::grant::app::WORKER_ARG;
    assert_eq!(plan(&args(&[app])), (true, CheckApp));
    let dependencies = hirsel_compiler::grant::dependencies::WORKER_ARG;
    assert_eq!(plan(&args(&[dependencies])), (true, PlanDependencies));
    for name in [compiler::WORKER, compile, publish, app, dependencies] {
        assert_eq!(plan(&args(&[name, "extra"])), (false, Pass));
    }
    for name in ["check", "build", "--build-app-image", "toolchain-docs"] {
        assert!(!is_compiler_worker(&args(&[name])));
    }
    assert_eq!(route(&[]), Pass);
}

#[test]
fn internal_route_separates_optional_paths() {
    let stage = "--stage-toolchain-package";
    let flag = "--closed-example";
    for (tail, expected) in [
        (vec![], Stage(None, None)),
        (vec!["lib"], Stage(Some(2), None)),
        (vec![flag, "e"], Stage(None, Some(3))),
        (vec![flag, "e", "lib"], Stage(Some(4), Some(3))),
        (vec!["lib", flag, "e"], Stage(Some(2), Some(4))),
    ] {
        let mut input = args(&[stage, "dir"]);
        input.extend(args(&tail));
        assert_eq!(route(&input), expected);
    }
    assert_eq!(
        route(&args(&[stage, "dir", flag])),
        Invalid(
            "usage: --stage-toolchain-package DIRECTORY [LIBRARIES] [--closed-example EXAMPLE]"
                .into()
        )
    );
}

#[test]
fn internal_route_platform_and_toolchain_operations() {
    let mut pack = args(&["platform-pack", "root", "inputs", "--target", "triple"]);
    assert_eq!(route(&pack), Pack(false));
    pack.extend(args(&["--reproduce", "seals"]));
    assert_eq!(route(&pack), Pack(true));
    pack.push("extra".into());
    assert_eq!(
        route(&pack),
        Invalid("platform-pack ROOT INPUTS --target TRIPLE [--reproduce SEALS]".into())
    );
    assert_eq!(route(&args(&["toolchain-images", "root"])), Images);
    assert_eq!(route(&args(&["toolchain-docs", "dir"])), Docs);
    let install = "toolchain-install-helper";
    assert_eq!(plan(&args(&[install, "a", "b"])), (false, InstallHelper));
    assert_eq!(route(&args(&[install, "a"])), Pass);
    assert_eq!(route(&args(&[install, "a", "b", "c"])), Pass);
    assert_eq!(route(&args(&["--compare-pack-stores", "a", "b"])), Compare);
    for (source, explicit) in [("installed", false), ("src", true)] {
        assert_eq!(
            route(&args(&[
                "prepare-libraries",
                "root",
                "t",
                source,
                "a",
                "b",
                "c"
            ])),
            Libraries(explicit)
        );
    }
}
