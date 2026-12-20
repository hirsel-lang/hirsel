"""Build targets for the core script gates: M1, M2b and check cost."""


from distribution_gates import buck_host_triple
from starlark_emit import Raw


def core_gates(out, call, Raw, reads, test_sizes, special_requests):
    panic_source = "tools/tests/fixtures/panic_fixture.rs"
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
                                        "-Clink-arg=-Wl,--wrap=dl_iterate_phdr"] + (["--cfg=runtime_prof"] if prof else []),
            exec_compatible_with=Raw("[default_budget()]"),
        ))
        out.append("\n" + call("configured_alias", name=target, actual=":" + target + "-bin",
                                platform=platform))

    latency = "core/tools/edit_latency"
    native = '"$(location toolchains//:hirsel-native)/hirsel-native"'
    out.append("\n" + call(
        "genrule", name="edit-latency", out="edit-latency", executable=True, remote=True,
        srcs=Raw('{p: p for p in glob(["core/tools/edit_latency/*.hirsel", '
                 '"core/tools/edit_latency/hirsel.hcfg", "core/tools/edit_latency/hirsel.lock"])}'),
        cmd=f'set -eu; cp -RL "$SRCDIR/{latency}" package; '
            f'{native} build package --frozen -o edit-latency; cp edit-latency "$OUT"',
    ))
    out.append("\n" + call(
        "genrule", name="edit-latency-checked", out="observations.jsonl", remote=True,
        srcs={"checked_arm.sh": f"{latency}/checked_arm.sh"},
        cmd=f'bash "$SRCDIR/checked_arm.sh" "$(location :edit-latency)" {native} > "$OUT"',
    ))

    # The driver laws consume shipped package images, without the Place host
    # or deployment helpers. Reuse the prebuilt std products in the base.
    out.append("\n" + call("hirsel_toolchain_images", name="driver-image-install",
                            base=":hirsel-toolchain-base", toolchain_packages=":place-starter-packages"))

    dev = ["supervisor", "local_bucket", "fleet_control", "fleet_janitor"]
    starter = [*dev, "store_desk"]
    for name, compiler, runtime, installs in (
        ("place-test", "//:hirsel-native", "//:desktop-runtime-archives[x86_64]",
         {"place-test-install": [*starter, "places_harness", "store_tool"], "board-served-install": [*dev, "places_harness", "platform_main"]}),
    ):
        out.append("\n" + call("hirsel_place_test_install", name=name, hirsel=compiler, runtime=runtime,
                               packages=":place-starter-packages", pack_host="//:hirsel-pack-host",
                               installs=installs))

    out.append("\n" + call(
        "genrule", name="prepared-install-fixture", out="install", remote=True,
        cmd='mkdir -p "$OUT" && tar -C "$OUT" -xf "$(location :hirsel-toolchain-base)" '
            './hirsel-core-toolchain.json ./core-packages/prepared',
    ))

    for backend in ("direct",):
        name = "hirsel-starter-module-" + backend
        out.append("\n" + call(
            "hirsel_script_test", name=name, script="core/tools/starter_module.py",
            args=[backend, str(test_sizes[name]["memory_kb"])], needs_llvm=False,
            data=["tools/capped", "core/tools/timing_shield.py", "core/tools/bench_cpus.py"],
            files_env={"HIRSEL_TOOLCHAIN_BASE": "//:hirsel-toolchain-base",
                       "HIRSEL_PLACE_PACKAGES": "//:place-starter-packages"},
        ))

    out.append("\n" + call("hirsel_script_test", name="test-core-m1-runner", script="core/tools/test_m1.py",
                            data=Raw('glob(["core/programs/*/hirsel.hcfg"]) + ["core/tools/m1.py", "core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "core/tools/case_progress.py"]')))
    # host: the installed-prefix case runs a program that opens a Dir, which needs the host's openat2.
    out.append("\n" + call("hirsel_script_test", name="core-library-modes", script="core/tools/gate_library_modes.py", host=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-library-modes/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:desktop-runtime-archives[x86_64]",
                                       "HIRSEL_CORE_RT_ARCHIVES": "//:desktop-runtime-archives",
                                       "HIRSEL_TOOLCHAIN_BUNDLE": "//:hirsel-toolchain",
                                       "HIRSEL_LINK_KIT": "//tools/buck2/native-toolchain:kit",
                                       "HIRSEL_TOOLCHAIN_ARM": "//tools/buck2/native-toolchain:arm",
                                       "HIRSEL_TOOLCHAIN_QEMU": "//tools/buck2/native-toolchain:qemu"},
                            data=Raw('glob(["core/core/**", "core/std/**", "docs/spec/**"]) + ["core/tools/contract_exec.py", "core/tools/case_progress.py", "core/programs/realtime_cohort/hirsel.hcfg", "docs/FIRST-DAY.md", "docs/COOKBOOK.md"]')))
    # Every @test in core/std/tests, on Direct in one run.
    out.append("\n" + call("hirsel_script_test", name="core-std-tests", script="core/tools/std_tests.py",
                            args=["buck-out/tmp/cargo-bin-exe/core-std-tests/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:desktop-runtime-archives[x86_64]"},
                            data=Raw('glob(["core/core/**", "core/std/**"]) + ["core/tools/contract_exec.py", "core/tools/case_progress.py"]')))
    out.append("\n" + call("hirsel_script_test", name="core-package-codec", script="tools/tests/package_codec.py",
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-package-codec/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:desktop-runtime-archives[x86_64]",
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
                            bin_exes={"hirsel": "//:hirsel-native"},
                            native_tools=True,
                            files_env={
                                "HIRSEL_CORE_RT_ARCHIVE": "//:desktop-runtime-archives[x86_64]",
                                "HIRSEL_CORE_RT_RECORD_ARCHIVE": "//:desktop-recording-runtime-archives[x86_64]",
                                "HIRSEL_COMMAND_LAWS_TOOL": "toolchains//:command-laws-law",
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
                                         '["//tools/lib:deb_unpack.py", '
                                         '"crates/hirsel-config-schema/rules/pkg_v1.Lock.witness", '
                                         '"tools/sdk-dist/host-inventory-v1.hcfg"]')))
    else:
        out.append("\n" + call("hirsel_script_test", name="compiler-source-laws", script="tools/tests/compiler_laws.py",
                                args=["--compiler", "buck-out/tmp/cargo-bin-exe/compiler-source-laws/hirsel", *compiler_members],
                                bin_exes={"hirsel": "//:hirsel-native"},
                                files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:desktop-runtime-archives[x86_64]"},
                                data=Raw('glob(["core/core/**", "core/std/**", "compiler/**/*.hirsel", "compiler/**/*.hcfg", "compiler/*.lock"])')))
    # Two seeded executions of the Store crash law with observed transitions now run directly via
    # tools/ci/hirsel_test.py (`store-crash-sim` in store-runner-nightly) and linux-ci.yml (`crash-sim`).
    out.append("\n" + call("hirsel_script_test", name="core-fleet-handoff-seed-9272",
                            script="tools/tests/fleet_handoff.py", host=True,
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:desktop-runtime-archives[x86_64]",
                                       "HIRSEL_RUNNER_TEST_INSTALL": "//:runner-places-test-install"},
                            extra_env={"HIRSEL_MEMORY_LIMIT": "4G"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/vendor/**", "core/programs/**/hirsel.hcfg", "core/programs/**/*.hirsel", "core/programs/hirsel.lock", "core/programs/hirsel.test.lock"])')))
    out.append("\n" + call("hirsel_script_test", name="core-fleet-n3-prefix-sweep",
                            script="tools/tests/fleet_n3_sweep.py",
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-fleet-n3-prefix-sweep/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:desktop-recording-runtime-archives[x86_64]"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/vendor/**", "core/programs/hirsel.hcfg", "core/programs/hirsel.lock", "core/programs/hirsel.test.lock", "core/programs/**/hirsel.hcfg", "core/programs/**/*.hirsel", "core/programs/ffi_laws/**", "core/programs/wasm_laws/**", "core/tools/*.py"]) + ["tools/sim-campaign", "tools/loopback_peer.py", "//tools/toolchain-dist:hcfg.py"]')))
    for engine in ("direct",):
        name = "core-upgrade-origin-" + engine
        out.append("\n" + call("hirsel_script_test", name=name, script="core/tools/std_native.py",
                                args=["--compiler", "buck-out/tmp/cargo-bin-exe/" + name + "/hirsel",
                                      "--backend", engine, "--timeout", "300",
                                      "--filter", "websocket_upgrade:socket_origin_admission",
                                      "--filter", "http_connection_request:default_websocket_refusal_names_upgrades_max"],
                                bin_exes={"hirsel": "//:hirsel-native"},
                                data=Raw('glob(["core/core/**", "core/std/**"]) + ["core/tools/std_native_owners.json", "core/tools/std_contracts.py", "core/tools/contract_exec.py", "core/tools/case_progress.py", "tools/loopback_peer.py"]')))
        # host: the files program's cases open a Dir, which needs the host's openat2.
        out.append("\n" + call("hirsel_script_test", name="core-m1-" + engine, script="core/tools/m1.py", host=True,
                                args=["--backend", engine, "--compiler", "buck-out/tmp/cargo-bin-exe/core-m1-" + engine + "/hirsel"],
                                bin_exes={"hirsel": "//:hirsel-native"},
                                data=Raw('glob(["core/core/**", "core/std/**", "core/programs/m1/**", "core/corpus/m1/**", "runtime/include/**"]) + ["core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "core/tools/case_progress.py"]')))
        # host: the host fixtures open a Dir, which needs the host's openat2.
        out.append("\n" + call("hirsel_script_test", name="core-front-native-" + engine, script="core/tools/front_native.py", host=True,
                                args=["--backend", engine, "--dev", "--compiler", "buck-out/tmp/cargo-bin-exe/core-front-native-" + engine + "/hirsel"],
                                bin_exes={"hirsel": "//:hirsel-native"},
                                data=Raw('glob(["core/core/**", "core/std/**", "core/front/runtime/**", "core/front/cases/*.hirsel", "core/front/cases/body/**", "core/front/fixtures/**"]) + ["core/tools/case_progress.py", "//tools/lib:__init__.py", "//tools/lib:hcfg.py"]')))
    # core-m2b-host runs the workloads with a spool directory on the invoking host.
    for name, host in (("core-m2b", False), ("core-m2b-host", True)):
        out.append("\n" + call("hirsel_script_test", name=name, script="core/tools/m2b.py",
                                **({"host": True} if host else {}),
                                args=["--compiler", "buck-out/tmp/cargo-bin-exe/" + name + "/hirsel"] + (["--host"] if host else []),
                                bin_exes={"hirsel": "//:hirsel-native"},
                                files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:desktop-runtime-archives[x86_64]"},
                                data=Raw('glob(["core/core/**", "core/std/**", "core/programs/m2b/**", "core/corpus/m2b/**", "runtime/include/**"]) + ["core/front/cases/body/callable-generic-fit.hirsel", "core/front/cases/body/callable-static-mut.hirsel", "core/front/cases/body/type-recursion-finite.hirsel"] + ["core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "core/tools/case_progress.py"]')))
    out.append("\n" + call("hirsel_script_test", name="core-recursive-instances", script="core/tools/recursive_instances.py", host=True, production=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-recursive-instances/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            extra_env={"HIRSEL_TEST_DELEGATED_CGROUP": "1"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:desktop-runtime-archives[x86_64]",
                                       "HIRSEL_CORE_RT_RECORD_ARCHIVE": "//:desktop-recording-runtime-archives[x86_64]",
                                       "HIRSEL_RUNNER_TEST_INSTALL": "//:runner-places-test-install"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/programs/hirsel.lock", "core/programs/hirsel.test.lock", "core/programs/store/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/runner/*.hirsel", "core/programs/runner/fixtures/**", "core/programs/platform/*.hirsel"]) + ["core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", "core/programs/runner/hirsel.hcfg", "core/programs/platform/hirsel.hcfg", "core/tools/store_tests.py", "core/tools/std_native.py", "core/tools/std_contracts.py", "core/tools/contract_exec.py", "tools/loopback_peer.py", "core/tools/timing_shield.py", "core/tools/bench_cpus.py", "tools/capped", "core/tools/case_progress.py"]')))
    out.append("\n" + call("hirsel_script_test", name="core-driver-comptime-direct", script="core/tools/front_native.py",
                           args=["--backend", "direct", "--dev", "--only", "body/constant-computed-static",
                                 "--compiler", "buck-out/tmp/cargo-bin-exe/core-driver-comptime-direct/hirsel"],
                           bin_exes={"hirsel": "//:hirsel-native"},
                           data=Raw('glob(["core/core/**"]) + ["core/front/cases/body/constant-computed-static.hirsel", "core/tools/case_progress.py"]')))
    # The exact laws that need a delegated cgroup; CI's launcher-cgroup job runs this target.
    out.append("\n" + call("hirsel_launcher_native_test", name="core-driver-cgroup", delegated_cgroup=[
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
