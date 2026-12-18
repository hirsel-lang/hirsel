"""Build targets for the core script gates: M1, M2b and check cost."""

import json

from distribution_gates import buck_host_triple, release_product
from test_inputs import TEST_FILES_ENV


# Buck resolves these feature sets against the same Cargo units it links.
_NATIVE = ["contained", "testing", "memcheck", "charge-observation"]
NATIVE_RUNTIME_FIXTURES = {
    "hirsel-core-rt-native-fixture": _NATIVE,
    "hirsel-core-rt-record-native-fixture": [*_NATIVE, "record"],
}


def core_gates(out, call, Raw, reads, fixture_deps, test_sizes, special_requests):
    panic_source = "crates/hirsel-driver-tests/fixtures/panic_fixture.rs"
    for target, build_id, prof in (
        ("panic-fixture", "sha1", True),
        ("panic-ordinary", "sha1", False),
        ("panic-no-id", "none", True),
        ("panic-long-id", "0x" + "ab" * 65, True),
    ):
        platform = "//tools/buck2:runtime-x86_64" + ("-prof" if prof else "")
        out.append("\n" + call(
            "rust_binary", name=target + "-bin", crate_root=panic_source, srcs=[panic_source],
            edition="2024", rustc_flags=["-Cpanic=abort", "-Copt-level=2", "-Cdebuginfo=2",
                                        "-Cforce-unwind-tables=yes", "-Cforce-frame-pointers=yes",
                                        f"-Clink-arg=-Wl,--build-id={build_id}",
                                        "-Clink-arg=-Wl,--wrap=dl_iterate_phdr"] + (["--cfg=hirsel_prof"] if prof else []),
            exec_compatible_with=Raw("[default_budget()]"),
        ))
        out.append("\n" + call("configured_alias", name=target, actual=":" + target + "-bin",
                                platform=platform))

    out.append("\n" + call(
        "hirsel_binary", name="foreign-kit-key", bin_name="foreign-kit-key", crate="foreign_kit",
        crate_root="core/tools/foreign_kit.rs",
        srcs=["core/tools/foreign_kit.rs", "crates/hirsel-core-driver/src/tool_inputs/kit_identity.rs"],
        features=[], deps=["//:hirsel-core-ids", "//:hirsel-core-layout", "//:hirsel-native-link",
                           "//third-party:serde", "//third-party:serde_json"],
        manifest_dir=".", package_name="foreign-kit-key", version="0.0.0", edition="2024",
    ))
    out.append("\n" + call(
        "genrule", name="foreign-x86-closure", out="closure.sha256", remote=True,
        cmd='"$(exe :foreign-kit-key)" "$(location //tools/buck2/native-toolchain:kit)" '
            '"$(location :hirsel-core-rt-archives-linux[x86_64])" "$OUT"',
    ))

    lsp = "crates/hirsel-cli/src/lsp"
    out.append("\n" + call(
        "hirsel_test", name="hirsel-lsp-unittest", crate="lsp_unit",
        crate_root=f"{lsp}/unit_tests.rs",
        srcs=[f"{lsp}/{name}.rs" for name in ("unit_tests", "text", "file_uri", "semantic_tokens")],
        features=[], deps=["//:hirsel-core-eval", "//:hirsel-core-syntax",
                           "//third-party:bytes", "//third-party:serde", "//third-party:serde_json"],
        manifest_dir=".", package_name="hirsel-lsp-unit", version="0.0.0", edition="2024",
    ))
    out.append("\n" + call(
        "hirsel_binary", name="edit-latency", bin_name="edit-latency", crate="edit_latency",
        crate_root="core/tools/edit_latency.rs",
        srcs=["core/tools/edit_latency.rs", "core/tools/edit_latency/dev.rs",
              "core/tools/edit_latency/resources.rs",
              "core/tools/edit_latency/editor.rs", f"{lsp}/file_uri.rs", f"{lsp}/stdio_client.rs",
              "crates/hirsel-cli/src/testdata/dev_place.hirsel"],
        features=[], deps=["//:hirsel-guard", "//:hirsel-host-tools", "//:hirsel-mod",
                           "//third-party:serde_json", "//third-party:tempfile"],
        manifest_dir=".", package_name="edit-latency", version="0.0.0", edition="2024",
    ))

    # Each arm starts a fresh supervisor and compiler store.
    for arm in ("installed", "source"):
        out.append("\n" + call(
            "genrule", name="edit-latency-checked-" + arm, out=arm + ".jsonl", remote=True,
            srcs=Raw("""{p: p for p in glob([
                "core/core/**", "core/std/**", "core/programs/store/**", "core/programs/claim_rule/**", "core/programs/runner/**",
                "core/programs/jwtbind/**", "core/tools/edit_latency/checked_arm.sh",
            ])}"""),
            cmd='sh "$SRCDIR/core/tools/edit_latency/checked_arm.sh" '
                f'{arm} "$OUT" "$SRCDIR/core" '
                '"$(location :hirsel-toolchain-base)" "$(location :place-starter-packages)" '
                '"$(location :edit-latency)" "$(location :core-driver-runtime-pic)"',
        ))

    # The driver laws consume shipped package images, without the Place host
    # or deployment helpers. Reuse the prebuilt std products in the base.
    out.append("\n" + call("hirsel_toolchain_images", name="driver-image-install",
                            base=":hirsel-toolchain-base", toolchain_packages=":place-starter-packages"))

    out.append("\n" + call("configured_alias", name="hirsel-cli-fault-laws", actual="//:hirsel-cli-bin-hirsel",
                           platform="//tools/buck2:checked-fault-laws"))
    dev = ["supervisor", "local_bucket", "fleet_control", "fleet_janitor"]
    starter = [*dev, "store_desk"]
    for name, compiler, runtime, installs in (
        ("place-test", "//:hirsel-cli-bin-hirsel", "//:core-driver-runtime-pic",
         {"place-test-install": [*starter, "places_harness"], "board-served-install": [*dev, "places_harness", "platform_main"]}),
        ("place-fault", "//:hirsel-cli-fault-laws", "//:core-driver-fault-runtime-pic",
         {"place-fault-install": starter}),
    ):
        out.append("\n" + call("hirsel_place_test_install", name=name, hirsel=compiler, runtime=runtime,
                               packages=":place-starter-packages", pack_host="//:hirsel-cli-bin-hirsel-pack-host",
                               installs=installs))

    out.append("\n" + call(
        "genrule", name="prepared-install-fixture", out="install", remote=True,
        cmd='mkdir -p "$OUT" && tar -C "$OUT" -xf "$(location :hirsel-toolchain-base)" '
            './hirsel-core-toolchain.json ./core-packages/prepared',
    ))

    for backend in ("llvm", "cranelift"):
        name = "hirsel-starter-module-" + backend
        out.append("\n" + call(
            "hirsel_script_test", name=name, script="core/tools/starter_module.py",
            args=[backend, str(test_sizes[name]["memory_kb"])], needs_llvm=False,
            data=["tools/capped", "core/tools/timing_shield.py", "core/tools/bench_cpus.py"],
            files_env={"HIRSEL_TOOLCHAIN_BASE": "//:hirsel-toolchain-base",
                       "HIRSEL_PLACE_PACKAGES": "//:place-starter-packages"},
        ))

    # Native assembly for each root is independent. The law compares both installed images.
    # The starter and exe builds peak above the default request; each takes its
    # measured special request (action-sizes.json, both backends' runs).
    mixed = "crates/hirsel-pack/tests/pack_export_abi/mixed_place"
    for backend in ("cranelift", "llvm"):
        extra = ("serial1", "next") if backend == "cranelift" else ()
        for kind in ("place", "callers", "starter", "exe", "serial0", *extra):
            starter = kind in ("starter", "next")
            inputs = [f"{mixed}/build_image.py"]
            if not starter:
                inputs += [f"{mixed}/main.hirsel", f"{mixed}/hirsel.hcfg"]
            key = "mixed_place_starter" if starter else f"mixed_place_{kind}"
            sized = dict(exec_compatible_with=Raw(f"[special_budget({key!r})]")) if key in special_requests else {}
            out.append("\n" + call(
                "genrule", name=f"mixed-place-{backend}-{kind}", out=kind, remote=True,
                srcs=Raw(f"{{p: p for p in glob({inputs!r})}}"),
                cmd=f'python3 "$SRCDIR/{mixed}/build_image.py" {backend} {kind} "$OUT" '
                    '"$(location :hirsel-toolchain-base)" "$(location :place-starter-packages)"',
                **sized,
            ))

    # Cold Serve builds have independent stores. Split them in threes, leaving
    # every warm edit on one retained worker per library selection.
    for arm in ("installed", "source"):
        target = f"mixed-recipe-{arm}"
        inputs = [f"{mixed}/build_recipe.py", f"{mixed}/main.hirsel", f"{mixed}/hirsel.hcfg"]
        if arm == "source":
            inputs += ["core/core/**", "core/std/**"]
        for part in ("prepare", "0", "1", "2"):
            deps = ('"$(location :hirsel-toolchain-base)" "$(location :place-starter-packages)"'
                    if part == "prepare" else f'"$(location :{target}-prepare)"')
            out.append("\n" + call(
                "genrule", name=f"{target}-{part}", out=part, remote=True,
                srcs=Raw(f"{{p: p for p in glob({inputs!r})}}"),
                cmd=f'python3 "$SRCDIR/{mixed}/build_recipe.py" {arm} {part} "$OUT" "$SRCDIR/core" {deps}',
            ))

    archive_data = Raw('glob(["core/core/**", "core/std/**", "core/programs/store/**", "core/programs/claim_rule/**", "core/programs/runner/**", "crates/hirsel-core-rt/testdata/embed_place/**", "crates/hirsel-core-rt/testdata/embed_exec/**"]) + ["crates/hirsel-core-driver/Cargo.toml", "crates/hirsel-check-tests/Cargo.toml"]')
    out.append("\n" + call("hirsel_driver_archive_test", name="core-driver-archive-laws",
        selection=["--include-ignored", "--exact", "archive::embedded_archive_laws"],
        driver_companion="native::archive::tests::audit_only_exempts_optional_imports_from_the_runtime",
        x86_64_floor=True, data=archive_data, harness="hirsel-check-tests-test-link", cwd="crates/hirsel-check-tests"))
    out.append("\n" + call("hirsel_driver_archive_test", name="core-driver-embed-lifecycle-law",
        selection=["--include-ignored", "--exact", "archive::embedded_linux_runtime_lifecycle"],
        x86_64_floor=True, linux_embed=True, data=archive_data,
        harness="hirsel-check-tests-test-link", cwd="crates/hirsel-check-tests"))
    out.append("\n" + call("hirsel_driver_archive_test", name="core-driver-installed-exec-laws",
        installed_case="archive::embedded_exec_laws", selection=["--include-ignored"],
        data=archive_data, harness="hirsel-check-tests-test-link", cwd="crates/hirsel-check-tests"))
    fleet_members = release_product(reads)["helpers"]["fleet_sim"]["source_workspace"]
    fleet_paths = ["core/core/**/*.hirsel", "core/std/**/*.hirsel"]
    fleet_paths.extend(f"core/programs/{name}/**/{file}" for name in fleet_members
                       for file in ("*.hirsel", "hirsel.hcfg"))
    out.append("\n" + call("hirsel_driver_archive_test", name="core-driver-installed-fleet-laws",
        installed_case="archive::installed_fleet_sim_matches_source",
        selection=["--include-ignored"],
        data=Raw(f'glob({fleet_paths!r}, exclude = ["core/core/tests/**", "core/std/tests/**"]) + ["crates/hirsel-check-tests/Cargo.toml"]'),
        extra_env={"HIRSEL_FLEET_SOURCE_WORKSPACE": json.dumps(fleet_members)},
        harness="hirsel-check-tests-test-link", cwd="crates/hirsel-check-tests"))
    out.append("\n" + call("hirsel_driver_archive_test", name="core-driver-ios-archive-laws", ios=True,
        selection=["--include-ignored", "--exact", "archive::ios::ios_system_archives_carry_the_target_platform_and_floor"],
        driver_companion="foreign_archive::macho::tests::macho_foreign_archives_check_the_mach_o_rows_and_imports",
        data=archive_data, harness="hirsel-check-tests-test-link", cwd="crates/hirsel-check-tests"))
    out.append("\n" + call("hirsel_script_test", name="test-core-m1-runner", script="core/tools/test_m1.py",
                            data=Raw('glob(["core/programs/*/hirsel.hcfg"]) + ["core/tools/m1.py", "core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "core/tools/case_progress.py"]')))
    # host: the installed-prefix case runs a program that opens a Dir, which needs the host's openat2.
    out.append("\n" + call("hirsel_script_test", name="core-library-modes", script="core/tools/gate_library_modes.py", host=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-library-modes/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic",
                                       "HIRSEL_CORE_RT_ARCHIVES": "//:hirsel-core-rt-archives",
                                       "HIRSEL_TOOLCHAIN_BUNDLE": "//:hirsel-toolchain",
                                       "HIRSEL_LINK_KIT": "//tools/buck2/native-toolchain:kit",
                                       "HIRSEL_TOOLCHAIN_ARM": "//tools/buck2/native-toolchain:arm",
                                       "HIRSEL_TOOLCHAIN_QEMU": "//tools/buck2/native-toolchain:qemu"},
                            data=Raw('glob(["core/core/**", "core/std/**", "docs/spec/**"]) + ["core/tools/contract_exec.py", "core/tools/case_progress.py", "core/programs/realtime_cohort/hirsel.hcfg", "docs/FIRST-DAY.md", "docs/COOKBOOK.md"]')))
    # Every @test in core/std/tests, on the evaluator, Cranelift and LLVM in one run.
    out.append("\n" + call("hirsel_script_test", name="core-std-tests", script="core/tools/std_tests.py",
                            args=["buck-out/tmp/cargo-bin-exe/core-std-tests/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic"},
                            data=Raw('glob(["core/core/**", "core/std/**"]) + ["core/tools/contract_exec.py", "core/tools/case_progress.py"]')))
    out.append("\n" + call("hirsel_script_test", name="core-package-codec", script="tools/tests/package_codec.py",
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-package-codec/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic",
                                       "HIRSEL_PLACE_TEST_PACKAGES": "//:place-starter-packages",
                                       "HIRSEL_PACKAGE_CODEC_TOOL": "toolchains//:package-codec-law"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/vendor/**", '
                                     '"core/programs/runner/**", "core/programs/store/**", '
                                     '"core/programs/claim_rule/**"]) + '
                                     '["tools/tests/package_codec_packages.py", '
                                     '"crates/hirsel-config-schema/fixtures/class-policy.tsv", '
                                     '"crates/hirsel-config-schema/schemas/pkg_v1.hirsel", '
                                     '"crates/hirsel-config-schema/schemas/grants.hirsel", '
                                     '"core/programs/platform/operator.hirsel"]')))
    out.append("\n" + call("hirsel_script_test", name="core-command-laws", script="tools/tests/command_laws.py",
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-command-laws/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                            native_tools=True,
                            files_env={
                                "HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic",
                                "HIRSEL_CORE_RT_RECORD_ARCHIVE": "//:core-driver-record-runtime-pic",
                                "HIRSEL_COMMAND_LAWS_TOOL": "toolchains//:command-laws-law",
                                "HIRSEL_REQUEST_TEST_HARNESS": "//:hirsel-cli-unittest-harness",
                                "HIRSEL_PROF_IMAGE_HELPER": "//:toolchain-helpers[prof-image]",
                                "HIRSEL_PANIC_FIXTURE": "//:panic-fixture",
                                "HIRSEL_PANIC_ORDINARY": "//:panic-ordinary",
                                "HIRSEL_PANIC_NO_ID": "//:panic-no-id",
                                "HIRSEL_PANIC_LONG_ID": "//:panic-long-id",
                            },
                            data=Raw('glob(["core/core/**", "core/std/**", "core/vendor/**", '
                                     '"core/programs/runner/**", "core/programs/store/**", "core/programs/claim_rule/**"]) + '
                                     '["core/tools/http_assets.py", "core/tools/http_assets_js.py"]')))
    # The compiler workspace laws (source, source-laws, read-source, format, core-diag, registry-check).
    compiler_members = [
        "hirsel-source",
        "hirsel-source-laws",
        "hirsel-read-source",
        "hirsel-format",
        "hirsel-core-diag",
        "hirsel-registry-check",
    ]
    if buck_host_triple(reads) == "x86_64-unknown-linux-gnu":
        out.append("\n" + call("hirsel_script_test", name="compiler-source-laws", script="tools/tests/compiler_laws.py",
                                host=True, needs_llvm=False,
                                args=compiler_members,
                                files_env={"HIRSEL_CONFIG_EXPORTER": "//:config-exporter"},
                                extra_env={"HIRSEL_TEST_OWNS_NETNS": "1", "HIRSEL_TEST_DEV_CACHE": "1"},
                                data=Raw('glob(["core/core/**", "core/std/**", "core/front/cases/**", '
                                         '"compiler/**/*.hirsel", "compiler/**/*.hcfg", "compiler/*.lock", '
                                         '"docs/*.md", "docs/spec/**", "tools/self-hosting/*.py", '
                                         '"tools/self-hosting/*.hirsel", "tools/self-hosting/*.s", '
                                         '"tools/self-hosting/config-export/*.hirsel", "tools/compiler_cycle/*.py"]) + '
                                         '["tools/hirsel", "//tools/lib:deb_unpack.py", '
                                         '"crates/hirsel-distribution/src/tree/host-inventory-v1.hcfg"]')))
    else:
        out.append("\n" + call("hirsel_script_test", name="compiler-source-laws", script="tools/tests/compiler_laws.py",
                                args=["--compiler", "buck-out/tmp/cargo-bin-exe/compiler-source-laws/hirsel", *compiler_members],
                                bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                                files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic"},
                                data=Raw('glob(["core/core/**", "core/std/**", "compiler/**/*.hirsel", "compiler/**/*.hcfg", "compiler/*.lock"])')))
    # Two seeded executions of the Store crash law with observed transitions.
    out.append("\n" + call("hirsel_script_test", name="core-store-crash-sim", script="tools/tests/store_crash_sim_gate.py",
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-store-crash-sim/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-record-runtime-pic"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/programs/hirsel.hcfg", "core/programs/hirsel.lock", "core/programs/hirsel.test.lock", "core/programs/**/hirsel.hcfg", "core/programs/**/*.hirsel", "core/programs/ffi_laws/**", "core/programs/wasm_laws/**"])')))
    out.append("\n" + call("hirsel_script_test", name="core-fleet-handoff-seed-9272",
                            script="tools/tests/fleet_handoff.py", host=True,
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic",
                                       "HIRSEL_RUNNER_TEST_INSTALL": "//:runner-places-test-install"},
                            extra_env={"HIRSEL_MEMORY_LIMIT": "4G"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/vendor/**", "core/programs/**/hirsel.hcfg", "core/programs/**/*.hirsel", "core/programs/hirsel.lock", "core/programs/hirsel.test.lock"])')))
    out.append("\n" + call("hirsel_script_test", name="core-fleet-n3-prefix-sweep",
                            script="tools/tests/fleet_n3_sweep.py",
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-fleet-n3-prefix-sweep/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-record-runtime-pic"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/vendor/**", "core/programs/hirsel.hcfg", "core/programs/hirsel.lock", "core/programs/hirsel.test.lock", "core/programs/**/hirsel.hcfg", "core/programs/**/*.hirsel", "core/programs/ffi_laws/**", "core/programs/wasm_laws/**", "core/tools/*.py"]) + ["tools/sim-campaign", "tools/loopback_peer.py", "//tools/toolchain-dist:hcfg.py"]')))
    for engine in ("cranelift", "llvm"):
        name = "core-upgrade-origin-" + engine
        out.append("\n" + call("hirsel_script_test", name=name, script="core/tools/upgrade_origin_laws.py",
                                args=["buck-out/tmp/cargo-bin-exe/" + name + "/hirsel", engine],
                                bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                                files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic"},
                                data=Raw('glob(["core/core/**", "core/std/**"]) + ["core/tools/std_native.py", "core/tools/std_native_owners.json", "core/tools/std_contracts.py", "core/tools/contract_exec.py", "core/tools/case_progress.py", "tools/loopback_peer.py"]')))
        # host: the files program's cases open a Dir, which needs the host's openat2.
        out.append("\n" + call("hirsel_script_test", name="core-m1-" + engine, script="core/tools/m1.py", host=True,
                                args=["--backend", engine, "--compiler", "buck-out/tmp/cargo-bin-exe/core-m1-" + engine + "/hirsel"],
                                bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                                files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic"},
                                data=Raw('glob(["core/core/**", "core/std/**", "core/programs/m1/**", "core/corpus/m1/**", "crates/hirsel-core-rt/include/**"]) + ["core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "core/tools/case_progress.py"]')))
        # host: the host fixtures open a Dir, which needs the host's openat2.
        out.append("\n" + call("hirsel_script_test", name="core-front-native-" + engine, script="core/tools/front_native.py", host=True,
                                args=["--backend", engine, "--dev", "--compiler", "buck-out/tmp/cargo-bin-exe/core-front-native-" + engine + "/hirsel"],
                                bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                                files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic"},
                                data=Raw('glob(["core/core/**", "core/std/**", "core/front/runtime/**", "core/front/cases/*.hirsel", "core/front/cases/body/**", "core/front/fixtures/**"]) + ["core/tools/case_progress.py", "//tools/lib:__init__.py", "//tools/lib:hcfg.py"]')))
    # core-m2b-host runs the workloads with a spool directory on the invoking host.
    for name, host in (("core-m2b", False), ("core-m2b-host", True)):
        out.append("\n" + call("hirsel_script_test", name=name, script="core/tools/m2b.py",
                                **({"host": True} if host else {}),
                                args=["--compiler", "buck-out/tmp/cargo-bin-exe/" + name + "/hirsel",
                                      "--evaluator", "buck-out/tmp/cargo-bin-exe/" + name + "/hirsel-core-contract-eval"] + (["--host"] if host else []),
                                bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel",
                                          "hirsel-core-contract-eval": "//:hirsel-core-contract-eval-bin-hirsel-core-contract-eval"},
                                files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic"},
                                data=Raw('glob(["core/core/**", "core/std/**", "core/programs/m2b/**", "core/corpus/m2b/**", "crates/hirsel-core-rt/include/**"]) + ["core/front/cases/body/callable-generic-fit.hirsel", "core/front/cases/body/callable-static-mut.hirsel", "core/front/cases/body/type-recursion-finite.hirsel"] + ["core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "core/tools/case_progress.py"]')))
    out.append("\n" + call("hirsel_script_test", name="core-recursive-instances", script="core/tools/recursive_instances.py", host=True, production=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-recursive-instances/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                            extra_env={"HIRSEL_TEST_DELEGATED_CGROUP": "1"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic",
                                       "HIRSEL_CORE_RT_RECORD_ARCHIVE": "//:core-driver-record-runtime-pic",
                                       "HIRSEL_RUNNER_TEST_INSTALL": "//:runner-places-test-install"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/programs/hirsel.lock", "core/programs/hirsel.test.lock", "core/programs/store/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/runner/*.hirsel", "core/programs/runner/fixtures/**", "core/programs/platform/*.hirsel"]) + ["core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", "core/programs/runner/hirsel.hcfg", "core/programs/platform/hirsel.hcfg", "core/tools/store_tests.py", "core/tools/std_native.py", "core/tools/std_contracts.py", "core/tools/contract_exec.py", "tools/loopback_peer.py", "core/tools/timing_shield.py", "core/tools/bench_cpus.py", "tools/capped", "core/tools/case_progress.py"]')))
    out.append("\n" + call("hirsel_script_test", name="core-check-corpus", script="crates/hirsel-core-front/check-cost.py", host=True, production=True,
                            args=["--verify", "--compiler", "buck-out/tmp/cargo-bin-exe/core-check-corpus/hirsel", "--request-compiler", "buck-out/tmp/cargo-bin-exe/core-check-corpus/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/programs/m1/**"]) + ["core/tools/measure.py", "core/tools/m1.py", "core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "tools/capped", "core/tools/timing_shield.py", "core/tools/bench_cpus.py", "core/tools/case_progress.py"]')))
    out.append("\n" + call("hirsel_script_test", name="core-front-edit", script="crates/hirsel-core-front/front-cost.py", host=True, production=True, native_tools=True,
                            args=["--verify-edit", "--compiler", "buck-out/tmp/cargo-bin-exe/core-front-edit/hirsel", "--image-profiler", "buck-out/tmp/cargo-bin-exe/core-front-edit/hirsel-core-observed", "--buck-tool-inputs"],
                            bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                            front_observer_bin_exes={"hirsel-core-observed": "//:hirsel-cli-bin-hirsel"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVES": "//:hirsel-core-rt-archives"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/programs/m1/**", "core/langarena/**"]) + ["core/tools/request_cost.py", "core/tools/langarena.py", "core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "core/tools/m1.py", "core/tools/measure.py", "tools/capped", "core/tools/timing_shield.py", "core/tools/bench_cpus.py", "crates/hirsel-core-front/check-cost.py", "tools/native-toolchain/llvm-23.lock"] + ["core/tools/case_progress.py"]')))
    out.append("\n" + call("hirsel_script_test", name="core-check-cost-unit", script="crates/hirsel-core-front/test-check-cost.py", host=True,
                            data=["crates/hirsel-core-front/test-check-cost.py", "crates/hirsel-core-front/check-cost.py", "crates/hirsel-core-front/front-cost.py", "core/tools/request_cost.py", "core/tools/measure.py"]))
    out.append("\n" + call("hirsel_core_driver_native_test", name="core-driver-backend-native", case_filter="",
                           harness="hirsel-driver-tests-test-native", cwd="crates/hirsel-driver-tests",
                           files_env=TEST_FILES_ENV["hirsel-driver-tests-test-native"],
                           data=Raw('glob(["crates/hirsel-driver-tests/Cargo.toml", "core/core/**"])')))
    out.append("\n" + call("hirsel_core_driver_native_test", name="core-driver-record-native", case_filter="",
                           harness="hirsel-driver-tests-test-record", cwd="crates/hirsel-driver-tests",
                           files_env=TEST_FILES_ENV["hirsel-driver-tests-test-record"],
                           data=Raw('glob(["crates/hirsel-driver-tests/Cargo.toml", "core/core/**", "core/std/**", "crates/hirsel-core-rt/include/**"])')))
    out.append("\n" + call("hirsel_core_driver_native_test", name="core-driver-runner-native",
                           owner="hirsel-test-runner", case_filter="test_run::tests::",
                           files_env=TEST_FILES_ENV["hirsel-test-runner-unittest"],
                           data=Raw('glob(["crates/hirsel-test-runner/Cargo.toml", "core/core/**", "core/std/**", "core/front/cases/rules/FAIL-17-stack.hirsel"])')))
    out.append("\n" + call("hirsel_script_test", name="core-driver-comptime-native", script="core/tools/front_native.py",
                           args=["--backend", "cranelift,llvm", "--dev", "--only", "body/constant-computed-static",
                                 "--compiler", "buck-out/tmp/cargo-bin-exe/core-driver-comptime-native/hirsel"],
                           bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
                           files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic"},
                           data=Raw('glob(["core/core/**"]) + ["core/front/cases/body/constant-computed-static.hirsel", "core/tools/case_progress.py"]')))
    # The exact laws that need a delegated cgroup; CI's launcher-cgroup job runs this target.
    out.append("\n" + call("hirsel_core_driver_native_test", name="core-driver-cgroup", owner="hirsel-cli-launcher", data=[], delegated_cgroup=[
        "launcher::laws::cgroup_lifecycle",
        "launcher::laws::workload_exit_counters_survive_group_removal",
    ]))
    # The reviewed matched twins are a frozen external control: each libtest compiles the pinned bytes.
    pins = [row.split("\t") for row in reads.text(reads.root / "core/langarena/rust-matched/sources.tsv").splitlines()]
    for revision, path, sha256 in pins:
        out.append("\n" + call("http_file", name="langarena-matched-" + path, out=path, sha256=sha256,
                                urls=[f"https://raw.githubusercontent.com/hirsel-lang/hirsel/{revision}/core/langarena/rust-matched/{path}"]))
    out.append("\n" + call("filegroup", name="langarena-matched", visibility=["PUBLIC"],
                            srcs={path: ":langarena-matched-" + path for _, path, _ in pins}))
    for suite, sources in [
        ("json_tests", ["json.rs", "text_support.rs"]),
        ("compress_merge_tests", ["compress_merge.rs"]),
        ("support", []),
    ]:
        entry = suite + ".rs"
        out.append("\n" + call("hirsel_test", name="langarena-rust-" + suite.replace("_", "-"),
                                crate=suite, crate_root=entry, srcs=[":langarena-matched-" + path for path in [entry, *sources]],
                                features=[], deps=[], manifest_dir=".", package_name="langarena-rust",
                                version="0.0.0", edition="2024"))
    out.append("\n" + call("hirsel_library", name="core-embed-stop-fixture",
        crate="embed_stop_fixture", crate_root="crates/hirsel-core-rt/testdata/embed_stop_fixture.rs",
        srcs=["crates/hirsel-core-rt/testdata/embed_stop_fixture.rs"], features=[], deps=fixture_deps("hirsel-core-rt", [], "hirsel_rt_kernel", "libc"),
        manifest_dir="crates/hirsel-core-rt", package_name="hirsel-core-rt", version="0.1.0", edition="2024"))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-embed-stop-fixture-pic", library=":core-embed-stop-fixture"))
    out.append("\n" + call("hirsel_script_test", name="core-embed-stop-laws", script="tools/tests/core_embed_stop_laws.py",
        files_env={"HIRSEL_EMBED_STOP_FIXTURE": "//:core-embed-stop-fixture-pic"},
        data=Raw('glob(["crates/hirsel-core-rt/src/**/*.rs", "crates/hirsel-rt-kernel/src/**/*.rs", "crates/hirsel-rt-contained/src/**/*.rs", "crates/hirsel-rt-host/src/**/*.rs"]) + ["crates/hirsel-core-rt/testdata/embed_stop_wrap.c"]')))
    out.append("\n" + call("hirsel_library", name="core-embed-abi-fixture",
        crate="embed_abi_fixture", crate_root="crates/hirsel-core-rt/testdata/embed_abi_fixture.rs",
        srcs=["crates/hirsel-core-rt/testdata/embed_abi_fixture.rs"], features=[],
        # The gate runtime: the race harness drives the Apple gate's Pipe controls too.
        deps=fixture_deps("hirsel-core-rt-embed-gate", ["contained", "embed-gate"], "hirsel_core_ids", "hirsel_core_layout", "hirsel_rt_host", "hirsel_rt_kernel", "libc"),
        manifest_dir="crates/hirsel-core-rt", package_name="hirsel-core-rt", version="0.1.0", edition="2024"))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-embed-abi-fixture-pic", library=":core-embed-abi-fixture"))
    out.append("\n" + call("hirsel_script_test", name="core-embed-abi-laws", script="tools/tests/core_embed_abi_laws.py",
        files_env={"HIRSEL_EMBED_ABI_FIXTURE": "//:core-embed-abi-fixture-pic"},
        data=Raw('["crates/hirsel-core-ids/src/embed.rs", "crates/hirsel-core-rt/src/embed/abi.rs", "crates/hirsel-core-rt/testdata/embed_abi_asan.c", "crates/hirsel-core-rt/testdata/embed_abi_oom.c"]')))
    # host: ASan shadow memory reservation requires unbounded RLIMIT_AS.
    out.append("\n" + call("hirsel_script_test", name="core-embed-abi-asan", script="tools/tests/core_embed_abi_asan.py", host=True,
        files_env={"HIRSEL_EMBED_ABI_FIXTURE": "//:core-embed-abi-fixture-pic"},
        data=Raw('["crates/hirsel-core-ids/src/embed.rs", "crates/hirsel-core-rt/testdata/embed_abi_asan.c"]')))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-embed-runtime-pic", library=":hirsel-core-rt-contained"))
    # host: compiles and runs a real Hirsel runner place on disk with openat2, dir_bases, and durability crash tests.
    out.append("\n" + call("hirsel_script_test", name="core-embed-place-laws", script="tools/tests/core_embed_place_laws.py", host=True,
        args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-embed-place-laws/hirsel"],
        bin_exes={"hirsel": "//:hirsel-cli-bin-hirsel"},
        files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic",
                   "HIRSEL_EMBED_RT_ARCHIVE": "//:core-embed-runtime-pic"},
        data=Raw('glob(["core/core/**", "core/std/**", "core/programs/hirsel.lock", "core/programs/hirsel.test.lock", "core/programs/store/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/runner/*.hirsel", "core/programs/runner/fixtures/**", "core/programs/runner/observe/*.hirsel", "core/programs/runner/refusals/*.hirsel", "crates/hirsel-core-rt/include/**", "crates/hirsel-core-rt/testdata/embed_place/**"]) + ["core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", "core/programs/runner/hirsel.hcfg", "crates/hirsel-core-ids/src/embed.rs", "crates/hirsel-core-rt/testdata/embed_place_host.c", "crates/hirsel-core-rt/testdata/embed_inputs_law.h", "crates/hirsel-core-rt/testdata/pipe_peer.h"]')))


def native_host(call, Raw, library: str, features: list, fixture_deps) -> str:
    """Bundle the optional pack join against exactly the archived runtime's kernel."""
    return call("hirsel_library", name=library + "-native-host", crate="hirsel_native_host",
                crate_root="crates/hirsel-native-host/src/lib.rs",
                srcs=Raw('glob(["crates/hirsel-native-host/src/**"]) + '
                         '["crates/hirsel-pack/src/pools.rs", "crates/hirsel-pack/src/runtime.rs"]'),
                features=[],
                deps=fixture_deps(library, features, "hirsel_rt_kernel",
                                  extra=["//:hirsel-code", "//:hirsel-core-ids", "//:hirsel-mod", "//:hirsel-compiler"]),
                manifest_dir="crates/hirsel-native-host", package_name="hirsel-native-host",
                version="0.1.0", edition="2024")


def runtime_fixtures(out, call, Raw, fixture_deps, runtime_deps):
    for name, features in {
        **NATIVE_RUNTIME_FIXTURES,
        "hirsel-core-rt-contained": ["contained"],
        "hirsel-core-rt-record": ["contained", "record"],
        "hirsel-core-rt-sim-world": ["contained", "sim-world"],
        "hirsel-core-rt-sim-without-identity": ["contained", "sim-world", "sim-without-identity"],
    }.items():
        out.append("\n" + call("hirsel_library", name=name, crate="hirsel_core_rt", crate_root="crates/hirsel-core-rt/src/lib.rs",
            srcs=Raw('glob(["crates/hirsel-core-rt/src/**"])'), features=features, deps=runtime_deps(features),
            manifest_dir="crates/hirsel-core-rt", package_name="hirsel-core-rt", version="0.1.0", edition="2024"))
    out.append("\n" + call("hirsel_library", name="core-llvm-runtime-fixture",
        crate="core_llvm_runtime_fixture", crate_root="crates/hirsel-llvm/tests/core_runtime/lib.rs",
        srcs=["crates/hirsel-llvm/tests/core_runtime/lib.rs"], features=[], deps=fixture_deps("hirsel-core-rt-native-fixture", NATIVE_RUNTIME_FIXTURES["hirsel-core-rt-native-fixture"], "hirsel_rt_kernel"),
        manifest_dir="crates/hirsel-llvm", package_name="hirsel-llvm", version="0.1.0", edition="2024"))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-scripted-runtime-pic", library=":hirsel-core-rt-native-fixture"))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-scripted-record-runtime-pic", library=":hirsel-core-rt-record-native-fixture"))
    out.append("\n" + call("hirsel_core_runtime_archives", name="core-scripted-runtime-archives", library=":hirsel-core-rt-native-fixture", archive_name="libhirsel_core_rt.a", role="program", shipped=False))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-native-runtime-fixture-pic", library=":core-llvm-runtime-fixture"))
    out.append("\n" + native_host(call, Raw, "hirsel-core-rt", [], fixture_deps))
    out.append("\n" + native_host(call, Raw, "hirsel-core-rt-contained", ["contained"], fixture_deps))
    out.append("\n" + native_host(call, Raw, "hirsel-core-rt-native-fixture", _NATIVE, fixture_deps))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-driver-runtime-pic", library=":hirsel-core-rt-contained-native-host"))
    # The base archive: no contained Wasm runtime (core-rt without `contained`).
    out.append("\n" + call("hirsel_pic_staticlib", name="core-driver-base-runtime-pic", library=":hirsel-core-rt-native-host"))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-driver-fault-runtime-pic",
                           library=":hirsel-core-rt-contained-native-host", fault_laws=True))
    for name, runtime, fixture in (
        ("core-provider-m3-runtime", "hirsel-core-rt-native-fixture-native-host", "provider_m3.c"),
        ("core-rl8-runtime", "hirsel-core-rt-record-native-fixture", "recording_rl8.c"),
    ):
        out.append("\n" + call("hirsel_pic_staticlib", name=name, library=":" + runtime, fault_laws=True,
                               fixture="crates/hirsel-driver-tests/tests/native_laws/" + fixture))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-runner-hung-runtime",
                           library=":hirsel-core-rt-native-fixture-native-host", fault_laws=True,
                           fixture="core/tools/runner_count.c",
                           fixture_flags=["-DTRY_SENDS=0", "-DHUNG_STEPS=65538", "-DHUNG_TOLDS=3"]))
    for name, fixture, runtime in (
        ("std-host", "std_host.c", "hirsel-core-rt-native-fixture-native-host"),
        ("std-host-record", "std_host.c", "hirsel-core-rt-record-native-fixture"),
        ("std-schedule", "std_schedule.c", "hirsel-core-rt-native-fixture-native-host"),
    ):
        out.append("\n" + call("hirsel_core_runtime_archives", name=f"core-{name}-runtime", library=":" + runtime,
                               archive_name="libhirsel_core_rt.a", role="program", shipped=False, fault_laws=True,
                               fixture="core/tools/" + fixture))
    out.append("\n" + call("hirsel_core_runtime_archives", name="core-disk-fault-runtime-archives",
                           library=":hirsel-core-rt-standalone-native-host",
                           archive_name="libhirsel_core_rt.a", role="program", shipped=False, fault_laws=True))
    out.append("\n" + native_host(call, Raw, "hirsel-core-rt-record", ["contained", "record"], fixture_deps))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-driver-record-runtime-pic", library=":hirsel-core-rt-record-native-host"))
    out.append("\n" + native_host(call, Raw, "hirsel-core-rt-sim-world", ["contained", "sim-world"], fixture_deps))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-driver-sim-world-runtime-pic", library=":hirsel-core-rt-sim-world-native-host"))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-driver-sim-fault-runtime-pic",
                           library=":hirsel-core-rt-sim-world-native-host", fault_laws=True))
    out.append("\n" + native_host(call, Raw, "hirsel-core-rt-sim-without-identity", ["contained", "sim-world", "sim-without-identity"], fixture_deps))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-driver-sim-without-identity-runtime-pic",
                           library=":hirsel-core-rt-sim-without-identity-native-host", fault_laws=True))
    out.append("\n" + call("hirsel_pic_staticlib", name="core-driver-observed-runtime-pic", library=":hirsel-core-rt-standalone-observed-native-host"))
    out.append("\n" + call("hirsel_core_runtime_archives", name="core-cranelift-runtime-fixtures", library=":core-llvm-runtime-fixture", archive_name="libcore_cranelift_fixture.a", role="program", shipped=False))
