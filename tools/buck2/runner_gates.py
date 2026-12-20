"""Build targets for the Runner contract and wire checks."""

from starlark_emit import Raw, call


# A build of a core/programs member resolves the whole workspace: every member's
# manifest and listed sources, and the lock.
WORKSPACE = '"core/programs/hirsel.hcfg", "core/programs/hirsel.lock", "core/programs/hirsel.test.lock", "core/programs/**/hirsel.hcfg", "core/programs/**/*.hirsel"'

RUNNER_BASE_DATA = (
    'glob(["core/core/**", "core/std/**", "core/programs/hirsel.lock", "core/programs/hirsel.test.lock", '
    '"core/programs/store/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/runner/*.hirsel", '
    '"core/programs/runner/fixtures/**", "core/programs/runner/observe/*.hirsel", "core/programs/runner/refusals/*.hirsel", '
    '"core/programs/runner/tests/*.hirsel", "core/programs/platform/*.hirsel", "core/programs/store-crash/*.hirsel", '
    '"core/programs/fleet_topology/*.hirsel", "core/programs/fleet_topology/hirsel.hcfg", '
    '"core/programs/jwtbind/*.hirsel", "crates/hirsel-core-rt/include/**"]) + ["core/tools/runner_host_laws.py", "core/tools/store_r6.py", '
    '"core/tools/frame_vectors.py", "core/tools/runner_host.py", "core/tools/operator_fixture.py", "core/tools/runner_rest.py", '
    '"core/programs/hirsel.hcfg", "core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", "core/programs/runner/hirsel.hcfg", '
    '"core/programs/platform/hirsel.hcfg", "core/programs/store-crash/hirsel.hcfg", "core/programs/jwtbind/hirsel.hcfg", '
    '"core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", '
    '"core/tools/store_tests.py", "core/tools/runner_count.c", "core/tools/store_crash_tests.py", "core/tools/fault_fixture.py", '
    '"core/tools/runner_crash.c", "core/tools/store_crash.h", "core/tools/fault_fixture.h", "core/tools/case_progress.py"]'
)
RUNNER_R0_DATA = RUNNER_BASE_DATA + ' + ["core/programs/runner/frame-vectors.json"]'
RUNNER_PLACES_ENV = {
    "HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic",
    "HIRSEL_RUNNER_TEST_INSTALL": "//:runner-places-test-install",
}

# Split specs: (name, part, backends, host, need_compiler, need_eval, files_env, extra_args)
RUNNER_R0_SPLITS = (
    *(
        (f"core-runner-r0-l12-{sub}-{eng}", f"r0-l12-{sub}", (eng,), False, True, False,
         {}, ())
        for sub in ("shared", "fresh")
        for eng in ("direct",)
    ),
    *(
        (f"core-runner-r0-p19-{sub}-direct", f"r0-p19-{sub}", ("direct",), False, True, False,
         {}, ())
        for sub in ("shared", "fresh")
    ),
    *(
        (f"core-runner-r0-rss-{eng}", "r0-rss", (eng,), False, True, False,
         {}, ())
        for eng in ("direct",)
    ),
    *(
        (f"core-runner-r0-l20-{sub}-{eng}", f"r0-l20-{sub}", (eng,), False, True, False,
         {}, ())
        for sub in ("cover", "tail")
        for eng in ("direct",)
    ),
)

RUNNER_HUNG_ENV = {
    "HIRSEL_RUNNER_HUNG_RUNTIME": "//:core-runner-hung-runtime",
    "HIRSEL_FAULT_TEST_COMPILER": "//:hirsel-fault-laws",
    "HIRSEL_FAULT_LINK_KIT": "//tools/buck2/native-toolchain:kit",
    "HIRSEL_FAULT_PLACES_HARNESS": "//:toolchain-helpers[places_harness]",
}

RUNNER_R1_SPLITS = (
    ("core-runner-r1-calls-persistent", "r1-calls-persistent", ("direct",), True, True, False,
     RUNNER_PLACES_ENV, ()),
    *(
        (f"core-runner-r1-calls-{slug}-direct", "r1-calls-counts", ("direct",), False, False, False,
         {**RUNNER_PLACES_ENV, **(RUNNER_HUNG_ENV if slug == "deadline-hung" else {})},
         ("--case", law))
        for slug, law in (("runs-once", "calls_runs_once"), ("deadline-hung", "calls_deadline_hung"))
    ),
    *(
        (f"core-runner-r1-calls-{slug}-direct", "r1-calls-placement", ("direct",), True, False, False,
         RUNNER_PLACES_ENV,
         ("--case", law))
        for slug, law in (("lag", "lag_window"),)
    ),
    *(
        (f"core-runner-r1-idle-stop-{eng}", "idle-stop-core", (eng,), True, False, False,
         RUNNER_PLACES_ENV, ())
        for eng in ("direct",)
    ),
    *(
        (f"core-runner-r1-wake-report-{eng}", "wake-report", (eng,), True, True, False,
         {}, ())
        for eng in ("direct",)
    ),
    *(
        (f"core-runner-r1-{part}-{eng}", part, (eng,), True, True, False,
         {"HIRSEL_STORE_CRASH_RUNTIME": "//:core-store-crash-runtime"}, ())
        for part in ("deadline", "activation")
        for eng in ("cranelift",)
    ),
    *(
        (f"core-runner-r1-{part}-{eng}", part, (eng,), True, True, False,
         {}, ())
        for part in ("rc1-secret", "rc1-jwt")
        for eng in ("direct",)
    ),
)


# Runner Front laws run directly through tools/ci/hirsel_test.py (off Buck).


def _emit_runner_splits(out, splits, data_expr):
    for name, part, backends, host, need_compiler, _need_eval, files_env, extra_args in splits:
        args = []
        bin_exes = {}
        if need_compiler:
            args += ["--compiler", f"buck-out/tmp/cargo-bin-exe/{name}/hirsel"]
            bin_exes["hirsel"] = "//:hirsel-fault-laws" if "HIRSEL_STORE_CRASH_RUNTIME" in files_env else "//:hirsel-native"
        args += ["--part", part]
        for backend in backends:
            args += ["--backend", backend]
        args += list(extra_args)
        kwargs = {"host": True} if host else {}
        if files_env:
            kwargs["files_env"] = files_env
        out.append("\n" + call("hirsel_script_test", name=name, script="core/tools/runner_tests.py",
                               args=args, bin_exes=bin_exes, data=Raw(data_expr), **kwargs))


def runner_gates(out):
    # The runner and store archives and every toolchain package they bind (ToolchainPackageInfo
    # closure), so a new binding reaches the audit's installed toolchain without a hand list.
    out.append("\n" + call("hirsel_toolchain_packages", name="runner-backing-packages",
                            packages=["//:toolchain-package-runner", "//:toolchain-package-store"]))
    out.append("\n" + call("hirsel_script_test", name="core-runner-backing-authority",
                            script="core/tools/runner_backing_authority.py",
                            files_env={"HIRSEL_BACKING_COMPILER": "//:hirsel-native",
                                       "HIRSEL_BACKING_PACKAGES": "//:runner-backing-packages"},
                            data=["core/programs/runner/tests/backing_authority.hirsel",
                                  "bench/place-density/hirsel.hcfg", "bench/place-density/main.hirsel"]))
    out.append("\n" + call("hirsel_script_test", name="core-sdk-recovery", script="core/tools/sdk_recovery.py",
                            host=True, native_tools=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-sdk-recovery/hirsel",
                                  "--node", "buck-out/tmp/cargo-bin-exe/core-sdk-recovery/node"],
                            bin_exes={"hirsel": "//:hirsel-native",
                                      "node": "//tools/buck2:sdk-node[bin/node]"},
                            data=Raw('glob(["core/vendor/**", "core/programs/store/**/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/runner/**/*.hirsel", "core/programs/runner/tests/client*.mjs", "tools/sdk-bindings/client/*.ts", "tools/sdk-bindings/client/*.js", "tools/sdk-bindings/client/protocol/**"]) + ["tools/sdk-bindings/client/package.json", "core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", "core/programs/runner/hirsel.hcfg"]')))
    out.append("\n" + call("hirsel_script_test", name="core-room-client-parity", script="core/tools/sdk_room.py",
                            host=True, native_tools=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-room-client-parity/hirsel",
                                  "--node", "buck-out/tmp/cargo-bin-exe/core-room-client-parity/node"],
                            bin_exes={"hirsel": "//:hirsel-native",
                                      "node": "//tools/buck2:sdk-node[bin/node]"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic",
                                       "HIRSEL_SDK_TYPESCRIPT": "//tools/buck2:sdk-typescript"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/programs/store/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/runner/**/*.hirsel"]) + ["core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", "core/programs/runner/hirsel.hcfg", "core/programs/runner/tests/client_room.mjs", "core/programs/runner/tests/client_room.ts", "core/tools/store_tests.py", "core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "core/tools/case_progress.py", "tools/loopback_peer.py", "tools/sdk-bindings/client/package.json"]')))
    out.append("\n" + call("hirsel_script_test", name="core-client-kernel-corpus", script="core/tools/client_kernel.py",
                            host=True, native_tools=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-client-kernel-corpus/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/sdk_client/*.hirsel"]) + ["core/sdk_client/hirsel.hcfg", "core/programs/runner/tests/client_kernel.hirsel", "core/programs/runner/tests/client-corpus.json"]')))
    sdk_compiler = Raw('read_root_config("hirsel", "sdk_compiler", "hirsel")')
    reader_driver = 'export HIRSEL="$PWD/$(location toolchains//:hirsel-native)/hirsel-native"; '
    emitter_sources = ["tools/sdk-dist/build-reader.sh", "tools/sdk-dist/reader-emit.hirsel",
                       "compiler/hirsel-compiler/**", "compiler/hirsel-source/**", "compiler/hirsel-unicode-text/**"]
    out.append("\n" + call("genrule", name="hirsel-distribution-emitter", out="reader-emit",
                            remote=True, srcs=Raw(f'glob({emitter_sources!r})'),
                            cmd=reader_driver + '"$SRCDIR/tools/sdk-dist/build-reader.sh" --emitter "$OUT"'))
    reader_sources = [
        "tools/distribution/host.hirsel", "tools/distribution/regular.hirsel",
        "tools/sdk-dist/reader.*", "tools/sdk-dist/reader-component.hirsel", "tools/sdk-dist/reader-host.hirsel",
        "tools/sdk-dist/launcher.hirsel", "tools/sdk-dist/build-reader.sh",
        "tools/self-hosting/hirsel_install_provenance.hirsel", "tools/self-hosting/hirsel_install_catalog.hirsel",
        "tools/self-hosting/hirsel_install_statements.hirsel", "core/net_client/**", "compiler/hirsel-unicode-text/**",
        "compiler/hirsel-guest-eval/docs_library.hirsel", "compiler/hirsel-guest-eval/environment_plan.hirsel",
        *[f"compiler/hirsel-cli-args/{unit}.hirsel" for unit in (
            "ed25519_core", "types", "flags", "tool_flags", "commands", "operate_commands",
            "profile_commands", "package_commands", "parse", "render",
        )],
    ]
    for arch in ["x86_64", "aarch64", "aarch64-apple-darwin"]:
        triple = arch if arch.endswith("-darwin") else arch + "-unknown-linux-gnu"
        out.append("\n" + call("genrule", name="hirsel-distribution-reader-" + arch,
                                out="libhirsel_distribution.a", remote=True,
                                srcs=Raw(f'glob({reader_sources!r})'),
                                cmd=reader_driver + 'export READER_EMITTER="$PWD/$(location :hirsel-distribution-emitter)"; '
                                    'export LLVM_SYS_231_PREFIX="$PWD/$(location toolchains//:clang)"; '
                                    'export RT_BUILD="$PWD/$(location :hirsel-runtime-build)"; '
                                    '"$SRCDIR/tools/sdk-dist/build-reader.sh" ' + triple + ' "$OUT"'))
    shared = ["tools/sdk-dist/stage.sh", "tools/sdk-dist/host.sh", "tools/sdk-dist/host/*.hirsel",
              "tools/sdk-dist/host.hcfg.in", "tools/sdk-dist/native.hirsel", "tools/sdk-dist/pack.hirsel",
              "runtime/hirsel-launcher-shell/**", "compiler/hirsel-runtime-build/**",
              "compiler/hirsel-macho-input/**", "compiler/hirsel-source/**",
              "compiler/hirsel-cli-args/ed25519_core.hirsel", "tools/self-hosting/hirsel_install_catalog.hirsel",
              "tools/self-hosting/hirsel_install_online.hirsel",
              "tools/self-hosting/hirsel_install_statements.hirsel", "core/net_client/**"]
    for name, sources in {
        "hirsel-sdk-dist": ["tools/sdk-dist/*", "tools/sdk-bindings/*.hirsel", "tools/sdk-compute/*.hirsel",
                            "tools/distribution/fixtures/corpus.json", "tools/distribution/fixtures/oracle.json",
                            "tools/distribution/*.hirsel", "tools/self-hosting/prepared_sdk_*.hirsel",
                            "tools/self-hosting/hirsel_install_transaction.hirsel",
                            "core/programs/runner/runner-manifest.hirsel", "compiler/hirsel-guest-eval/*.hirsel"],
        "hirsel-release": ["tools/sdk-dist/release*.hirsel", "tools/sdk-dist/release.hcfg",
                           "tools/distribution/archive.hirsel"],
    }.items():
        out.append("\n" + call("genrule", name=name, out=name,
                                exec_compatible_with=["root//tools/buck2:host"], cacheable=False,
                                env={"HIRSEL": sdk_compiler},
                                srcs=Raw(f'glob({shared + sources!r})'),
                                cmd='set -eu; work=`mktemp -d`; trap \'rm -rf "$work"\' EXIT; '
                                    'export PATH="$PATH:$HOME/.hirsel/bin"; '
                                    '"$SRCDIR/tools/sdk-dist/stage.sh" "$work/source" ' + name + '; '
                                    '(cd "$work/source" && "$HIRSEL" build cli --no-debug-bundle -o program); '
                                    'mv "$work/source/program" "$OUT"'))
    corpus_data = ('glob(["core/core/**", "core/std/**", "core/programs/store/*.hirsel", '
                   '"core/programs/claim_rule/*.hirsel", "core/programs/runner/*.hirsel", '
                   '"core/programs/runner/fixtures/**", "core/programs/runner/observe/*.hirsel", '
                   '"core/programs/runner/refusals/*.hirsel", "core/programs/runner/tests/**"]) + '
                   '["core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", '
                   '"core/programs/runner/hirsel.hcfg", "docs/spec/CLIENT-SPEC.md", '
                   '"core/programs/runner/frame-schema.bin", "core/tools/store_tests.py", '
                   '"core/tools/client_corpus.py", "core/tools/std_native.py", "core/tools/contract_exec.py", '
                   '"core/tools/std_contracts.py", "core/tools/case_progress.py", "tools/loopback_peer.py"]')
    for rust in (False, True):
        name = "core-client-corpus-rust" if rust else "core-client-corpus"
        prefix = "buck-out/tmp/cargo-bin-exe/" + name + "/"
        args = [prefix + "hirsel-sdk-dist"]
        binaries = {"hirsel-sdk-dist": "//:hirsel-sdk-dist"}
        files = {}
        data = corpus_data
        if rust:
            args += ["--rust", "--frames", "240", "--frame-seconds", "1"]
            files["HIRSEL_ARCHIVE_RUST"] = "toolchains//:test-rustc"
            data += ' + ["Cargo.toml", "tools/sdk-bindings/customer.hirsel", "core/tools/frame_timing.py", "core/tools/client_erasure.py"]'
        else:
            args += ["--node", prefix + "node", "--control", "all"]
            files["HIRSEL_CORE_RT_ARCHIVE"] = "//:runtime-pic"
            binaries["node"] = "//tools/buck2:sdk-node[bin/node]"
        out.append("\n" + call("hirsel_script_test", name=name, script="tools/sdk-dist/corpus.sh",
                               host=True, native_tools=True, args=args, bin_exes=binaries,
                               extra_env={"HIRSEL": sdk_compiler}, files_env=files, data=Raw(data)))
    out.append("\n" + call("hirsel_script_test", name="core-runner-frame-schema", script="core/tools/frame_schema.py",
                            production=True, native_tools=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-runner-frame-schema/hirsel", "--check"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/programs/store/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/runner/*.hirsel", "core/programs/runner/fixtures/**", "core/programs/runner/observe/*.hirsel", "core/programs/runner/refusals/*.hirsel"]) + ["tools/sdk-bindings/client/package.json", "core/programs/store/hirsel.hcfg", "core/programs/claim_rule/hirsel.hcfg", "core/programs/runner/hirsel.hcfg", "core/programs/runner/frame-schema.bin", "core/tools/store_tests.py", "core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "core/tools/case_progress.py", "tools/loopback_peer.py"]')))
    # Runner laws that launch Places need the helper in the compiler installation.
    out.append("\n" + call("genrule", name="runner-places-test-install", out="install", remote=True,
                            cmd='mkdir -p "$OUT/libexec/hirsel" && '
                            'tar -m -C "$OUT" -xf "$(location //:hirsel-toolchain-base)" && '
                            'cp "$(location //:toolchain-helpers[places_harness])/places_harness" "$OUT/libexec/hirsel/"'))
    # R1 exercises durable calls, runs-once and store refusal on Direct.
    # R0 includes crash cuts and memory retention laws.
    # Both split into <=5 min sub-targets, with non-Dir parts on RE.
    _emit_runner_splits(out, RUNNER_R1_SPLITS, RUNNER_BASE_DATA)
    _emit_runner_splits(out, RUNNER_R0_SPLITS, RUNNER_R0_DATA)
    out.append("\n" + call("hirsel_script_test", name="core-runner-wire", script="core/tools/runner_tests.py",
                            host=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-runner-wire/hirsel", "--part", "wire"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic",
                                       "HIRSEL_WIRE_FAULT_INSTALL": "//:place-fault-install"},
                            data=Raw('glob(["core/core/**", "core/std/**", "crates/hirsel-core-rt/include/**", ' + WORKSPACE + ']) + ["core/tools/runner_host_laws.py", "core/tools/store_r6.py", "core/tools/frame_vectors.py", "core/tools/runner_host.py", "core/tools/operator_fixture.py", "core/tools/runner_rest.py", "core/programs/runner/frame-vectors.json", "core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py", "tools/loopback_peer.py", "core/tools/store_tests.py", "core/tools/fault_fixture.py", "tools/tests/wire_build.py", "tools/tests/wire_admission.py", "tools/tests/wire_migration.py", "tools/tests/wire_wsock.py", "tools/tests/wire_process.py"] + ["core/tools/case_progress.py"]')))
    # The wire fixtures (core/programs/wire) and their loopback checks.
    out.append("\n" + call("hirsel_script_test", name="core-wire-fixtures", script="tools/tests/wire_gate.py",
                            host=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-wire-fixtures/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic",
                                       "HIRSEL_WIRE_FAULT_INSTALL": "//:place-fault-install"},
                            data=Raw('glob(["core/core/**", "core/std/**", ' + WORKSPACE + ']) + ["tools/tests/wire_gate.py", "tools/tests/wire_build.py", "tools/tests/wire_wsock.py", "tools/tests/wire_finish.py", "tools/tests/wire_admission.py", "tools/tests/wire_migration.py", "tools/tests/wire_process.py", "tools/loopback_peer.py"]')))
    # Dev watches an installed package through an edit on the same subscription.
    out.append("\n" + call("hirsel_script_test", name="core-wire-dev-subscription", script="tools/tests/wire_gate.py",
                            host=True,
                            args=["--case", "cli_dev_restores_subscription"],
                            files_env={"HIRSEL_PLACE_TEST_INSTALL": "//:board-served-install",
                                       "HIRSEL_PLACE_TEST_HOST": "//:board-served-install[platform-host]"},
                            data=["core/programs/wire/dev.hirsel", "core/programs/runner/fixtures/ingress.hirsel",
                                  "tools/tests/wire_admission.py", "tools/tests/wire_migration.py",
                                  "tools/tests/wire_wsock.py", "tools/tests/wire_process.py", "tools/loopback_peer.py"]))
    # The pinned Autobahn fuzzingclient (Docker), sections 1-7 and 9, against the LLVM echo:
    # every case OK or INFORMATIONAL on behavior and close.
    out.append("\n" + call("hirsel_script_test", name="core-wire-autobahn", script="tools/tests/wire_autobahn.py",
                            host=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-wire-autobahn/hirsel"],
                            # The script enters a Docker anchor's loopback-only namespace itself.
                            extra_env={"HIRSEL_TEST_OWNS_NETNS": "1"},
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic"},
                            data=Raw('glob(["core/core/**", "core/std/**", ' + WORKSPACE + ']) + ["tools/tests/wire_autobahn.py", "tools/tests/wire_build.py", "tools/tests/wire_wsock.py", "tools/tests/wire_process.py", "tools/loopback_peer.py"]')))
    # The checkbox wire laws: bit_order_msb and unchecked_u32_arg each turn their case red,
    # then HEAD passes every case against its expected board bytes.
    out.append("\n" + call("hirsel_script_test", name="core-checkbox-wire", script="tools/tests/checkbox_wire.py",
                            host=True, native_tools=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-checkbox-wire/hirsel",
                                  "--node", "buck-out/tmp/cargo-bin-exe/core-checkbox-wire/node"],
                            bin_exes={"hirsel": "//:hirsel-native",
                                      "node": "//tools/buck2:sdk-node[bin/node]"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/programs/runner/tests/client*.mjs", "tools/sdk-bindings/client/*.ts", "tools/sdk-bindings/client/*.js", "tools/sdk-bindings/client/protocol/**", ' + WORKSPACE + ']) + ["tools/sdk-bindings/client/package.json", "core/programs/checkbox/qualify.py", "core/programs/checkbox/wire-laws.mjs", "tools/tests/checkbox_wire.py", "tools/tests/library_root.py", "tools/tests/wire_process.py", "tools/loopback_peer.py"]')))
    # The Edge Front's HTTP/2 path under h2spec --strict (pinned in the script):
    # 147 executed, 145 pass + 2 exact upstream h2spec 2.6.0 hardcoded-4096 bugs.
    out.append("\n" + call("hirsel_script_test", name="core-h2spec", script="tools/tests/h2spec_gate.py",
                            host=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-h2spec/hirsel"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic",
                                       "HIRSEL_H2SPEC": "//tools/buck2:h2spec[h2spec]"},
                            data=Raw('glob(["core/core/**", "core/std/**", ' + WORKSPACE + ']) + ["tools/tests/h2spec_gate.py", "tools/tests/wire_process.py", "tools/loopback_peer.py"]')))
    # The Edge Front's HTTP/3 path under h3spec 0.1.15 (//tools/buck2:h3spec): every case but the
    # real reds executes, all pass except the exact upstream h3spec bugs. Each real red is its own
    # //:core-h3spec-<slug> target, run alone, with a tools/ci/known-reds.toml entry.
    h3spec_data = Raw('glob(["core/core/**", "core/std/**", ' + WORKSPACE + '], exclude = ["core/std/tests/**"]) + ["tools/tests/h3spec_gate.py", "tools/tests/qns_gate.py", "tools/tests/wire_process.py", "tools/loopback_peer.py", "//tools/toolchain-dist:hcfg.py"]')
    for name, red in [("core-h3spec", None)] + [("core-h3spec-" + slug, slug) for slug in ()]:
        out.append("\n" + call("hirsel_script_test", name=name, script="tools/tests/h3spec_gate.py",
                                host=True,
                                args=["--compiler", f"buck-out/tmp/cargo-bin-exe/{name}/hirsel"] + (["--red", red] if red else []),
                                bin_exes={"hirsel": "//:hirsel-native"},
                                files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic",
                                           "HIRSEL_H3SPEC": "//tools/buck2:h3spec"},
                                data=h3spec_data))
    out.append("\n" + call("hirsel_script_test", name="core-deploy-front", script="tools/tests/front_gate.py",
                            host=True,
                            files_env={"HIRSEL_PLACE_TEST_INSTALL": "//:place-test-install"},
                            data=["tools/tests/front_gate.py", "tools/tests/fixtures/front.tar.gz"]))
    # QUIC/HTTP/3 interop runner gate: runner.serve_edge_h3 (`http3`) + QUIC hq-interop cases.
    out.append("\n" + call("hirsel_script_test", name="core-qns-prep", script="tools/tests/qns_gate.py",
                            host=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-qns-prep/hirsel", "--mode", "prep"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_QNS_H3_SRC": "//tools/buck2:qns-h3-src",
                                       "HIRSEL_QNS_QUIC_SRC": "//tools/buck2:qns-quic-src",
                                       "HIRSEL_QNS_BITPACK_SRC": "//tools/buck2:qns-bitpack-src"},
                            data=Raw('glob(["core/core/**", "core/std/**", "tools/qns/**", ' + WORKSPACE + '], exclude = ["core/std/tests/**"]) + ["tools/tests/qns_gate.py", "tools/tests/wire_process.py", "tools/loopback_peer.py", "//tools/toolchain-dist:hcfg.py"]')))
    out.append("\n" + call("hirsel_script_test", name="ingress-front", script="tools/tests/ingress_front.py",
                            host=True, args=[
                                "--only", "edge_feed_follows_catalog",
                                "--compiler", "buck-out/tmp/cargo-bin-exe/ingress-front/hirsel",
                            ],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic",
                                       "HIRSEL_QNS_H3_SRC": "//tools/buck2:qns-h3-src",
                                       "HIRSEL_QNS_QUIC_SRC": "//tools/buck2:qns-quic-src",
                                       "HIRSEL_QNS_BITPACK_SRC": "//tools/buck2:qns-bitpack-src",
                                       "HIRSEL_TOOLCHAIN_BUNDLE": "//:hirsel-toolchain"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/vendor/**", "tools/qns/**", '
                                     '"tools/tests/fixtures/store-recovery-release/*", ' + WORKSPACE
                                     + '], exclude = ["core/std/tests/**"]) + ' + repr([
                                         "core/programs/fleet/netns/socket_activation.py",
                                         "core/tools/operator_fixture.py", "tools/tests/fleet_deploy_delivery.py",
                                         "tools/tests/store_object_server.py", "tools/tests/qns_gate.py",
                                         "tools/tests/wire_process.py", "tools/loopback_peer.py",
                                         "//tools/toolchain-dist:hcfg.py",
                                     ]))))
    # 168-ESM-module Edge Front latency gate prep check (preload + TLS/H2 + H3 asset serve).
    out.append("\n" + call("hirsel_script_test", name="core-edge-latency-prep", script="tools/tests/edge_latency_gate.py",
                            host=True,
                            args=["--compiler", "buck-out/tmp/cargo-bin-exe/core-edge-latency-prep/hirsel", "--mode", "prep"],
                            bin_exes={"hirsel": "//:hirsel-native"},
                            files_env={"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-pic"},
                            data=Raw('glob(["core/core/**", "core/std/**", "core/vendor/**", ' + WORKSPACE + '], exclude = ["core/std/tests/**"]) + ["core/tools/http_assets.py", "core/tools/http_assets_js.py", "tools/tests/edge_latency_fixture.py", "tools/tests/edge_latency_gate.py", "tools/tests/wire_process.py", "tools/loopback_peer.py"]')))
