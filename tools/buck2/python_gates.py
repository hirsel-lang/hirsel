"""Buck runners for Python tool unit suites."""

import json

from runner_gates import RUNNER_PLACES_ENV, WORKSPACE
from starlark_emit import Raw, call, starlark


def python_gates(out, reads, root):
    out.append("\n" + call("hirsel_script_test", name="test-filter", script="tools/tests/test_filter.py",
                           data=["tools/test-filter", "tools/consumers", "//tools/buck2:event_logs.py",
                                 "//tools/buck2:stall_watch.py", "//tools/buck2:generated.py"]))
    out.append("\n" + call("hirsel_script_test", name="test-consumers", script="tools/tests/consumers.py",
                           args=["-v"],
                           data=Raw('["tools/consumers", "tools/capped", '
                                    '"//tools/buck2:sync.py", "//tools/buck2:starlark_emit.py", "//tools/buck2:host_test_timing.py", "//tools/buck2:runner_gates.py", "//tools/buck2:test_inputs.py", '
                                    '"//tools/buck2:core_gates.py", "//tools/buck2:distribution_gates.py", "//tools/buck2:python_gates.py", '
                                    '"//tools/buck2:generated.py", "//tools/buck2:action_sizes_from_log.py", '
                                    '"//tools/buck2:test_sizes_from_usage.py", "//tools/buck2:test_requirements.bzl"]')))
    out.append("\n" + call("hirsel_script_test", name="test-source-updates", script="tools/tests/source_updates.py",
                            data=[], host=True, needs_llvm=False, files_env={"HIRSEL_PREPARED_INSTALL": "//:hirsel-repro"}))
    out.append("\n" + call("hirsel_script_test", name="test-runner-subscriptions",
                            script="core/programs/runner/models/subs_model.py", needs_llvm=False,
                            data=["core/programs/runner/models/shared_views.py"]))
    out.append("\n" + call("hirsel_script_test", name="test-ownership-soundness-fuzz",
                            script="core/tools/test_ownership_soundness_fuzz.py", needs_llvm=False,
                            data=Raw('glob(["core/tools/ownership_soundness_*.py"]) + '
                                     '["core/tools/contract_exec.py", "core/tools/case_progress.py", '
                                     '"tools/sanitizers/run.py"]')))
    netns ="core/programs/fleet/netns"
    hooks = [f"{netns}/{name}.py" for name in ("observers", "holder", "two_hub", "run")]
    hooks.extend(["core/tools/bench_cpus.py", "//tools/toolchain-dist:hcfg.py", "//tools/lib:hcfg.py"])
    out.append("\n" + call("hirsel_script_test", name="test-fleet-holder", script=f"{netns}/test_holder.py",
                            needs_llvm=False, data=hooks))
    out.append("\n" + call("hirsel_script_test", name="test-fleet-launch", script=f"{netns}/test_launch.py",
                            needs_llvm=False, data=hooks + [f"{netns}/wake_holder.py",
                            "crates/hirsel-cli-launcher/src/launcher/fixtures/socket_activation.py"]))
    receipt = "tools/tests/fixtures/fleet-receipt"
    out.append("\n" + call("hirsel_script_test", name="test-fleet-receipt", script=f"{receipt}/test_receipt.py",
                            data=[f"{receipt}/{name}" for name in ("build.py", "hirsel.hcfg", "main.hirsel")],
                            native_tools=True,
                            files_env={"HIRSEL_PREPARED_INSTALL": "//:hirsel-repro-platform"}))
    for part in ("delivery", "runner", "store", "deploy"):
        name = "core-runner-http-" + ("delivery" if part == "delivery" else f"keyed-{part}")
        args = [] if part == "delivery" else ["--keyed-replay", part]
        files = ({"HIRSEL_CORE_RT_ARCHIVE": "//:runtime-contained-pic"} if part == "delivery" else
                 {"HIRSEL_CORE_RT_RECORD_ARCHIVE": "//:runtime-record-pic"})
        if part == "runner":
            files["HIRSEL_RUNNER_TEST_INSTALL"] = RUNNER_PLACES_ENV["HIRSEL_RUNNER_TEST_INSTALL"]
        else:
            files["HIRSEL_HTTP_COMPILER"] = "//:hirsel-native"
        out.append("\n" + call("hirsel_script_test", name=name, script="core/tools/runner_http_delivery_test.py",
                                host=True, native_tools=True, args=args, files_env=files,
                                data=Raw('glob(["core/core/**", "core/std/**", "core/vendor/**", '
                                         '"core/programs/runner/tests/http_*_trace.c", '
                                         '"crates/hirsel-core-rt/include/**", ' + WORKSPACE + '])')))
    exporter = {"HIRSEL_CONFIG_EXPORTER": "//:config-exporter"}
    inventory = "tools/sdk-dist/host-inventory-v1.hcfg"
    product = ["//tools/toolchain-dist:product.py", "//tools/toolchain-dist:hcfg.py", "//tools/toolchain-dist:product.hcfg", inventory]
    sync_test_sources = ["//tools/buck2:" + file for file in (
        "sync.py", "starlark_emit.py", "host_test_timing.py", "prepare.py", "cargo_units.py", "rust_environment.py", "generated.py",
        "action_sizes_from_log.py", "test_sizes_from_usage.py", "supply_chain.py", "bootstrap_store.py",
        "bootstrap_llvm.py", "runner_gates.py", "test_inputs.py", "core_gates.py", "distribution_gates.py",
        "python_gates.py", "apple_records.py", "build_script_inputs.py", "compiler_source.py",
        "bootstrap_client.py", "bootstrap_config_exporter.py", "merging.py", "project_config.py", "remote_prepare.py",
        "pins.json",
    )] + product + ["tools/native-toolchain/llvm_lock.py", "tools/check_boundaries.py", "tools/check_file_lengths.py"]
    out.append("\n" + call("hirsel_script_test", name="test-buck2-preparation", script="tools/tests/buck2_preparation.py",
                            data=sync_test_sources + [
                                "//tools/buck2/preparation:action.py",
                                "tools/compiler_cycle/__init__.py",
                                "tools/compiler_cycle/cache.py",
                                "tools/compiler_cycle/errors.py",
                            ], needs_llvm=False))
    out.append("\n" + call("hirsel_script_test", name="test-native-scratch-tools", script="tools/tests/buck2_sync.py",
                            args=["AtomicScratch", "ProductionFeatures", "CargoUnits", "ExecutorConfiguration", "ProjectionStamp", "AppleTargetRecords"],
                            data=sync_test_sources + ["tools/native-toolchain/apple-targets.json",
                                                      "//third-party:reindeer.toml"], files_env=exporter))
    out.append("\n" + call("hirsel_script_test", name="test-toolchain-std-closure", script="tools/tests/buck2_toolchain.py",
                            args=["ToolchainStdClosure.test_only_the_bundle_targets_contribute_release_std"], needs_llvm=False,
                            data=sync_test_sources + ["BUCK", "//third-party:reindeer.toml"], files_env=exporter))
    out.append("\n" + call("filegroup", name="perf-native-sources", copy=False,
                            visibility=["//bench/perf-canary:"], srcs={
        "hirsel": "//:hirsel-native",
        "runtime.a": "//:hirsel-core-rt-archives-host[x86_64]",
        # publish_product reads the sealed decode component beside the runtime.
        "libhirsel_data_decode_component.a": "//:hirsel-data-decode-component[x86_64]",
        "claim_rule-1.hpkg": "//:toolchain-package-claim_rule",
        "store-1.hpkg": "//:toolchain-package-store",
        "link-kit": "//tools/buck2/native-toolchain:kit",
        "llvm": "toolchains//:llvm",
    }))
    for peer_name, prefix, control_path in (
        ("wire-peer", "bench/wire/", "bench/wire/control.json"),
        ("core-std-peer", "bench/core-std/rust/", "bench/core-std/control.json"),
    ):
        peer = json.loads(reads.text(root / control_path))
        sources = {}
        for path, digest in peer["sha256"].items():
            target = f"{peer_name}-" + path.removeprefix(prefix).replace("/", "-")
            url = f"https://raw.githubusercontent.com/hirsel-lang/hirsel/{peer['revision']}/{path}"
            out.append("\n" + call("http_file", name=target, urls=[url], sha256=digest))
            sources[path] = ":" + target
        out.append("\n" + call("filegroup", name=peer_name, copy=False, srcs=sources,
                                visibility=["//bench/perf-canary:"]))
    wire = json.loads(reads.text(root / "bench/wire/control.json"))
    core_std = json.loads(reads.text(root / "bench/core-std/control.json"))
    arena = reads.text(root / "core/langarena/rust/crates.tsv").splitlines()
    crates = {}
    for name, version, checksum in [*(row.split("\t") for row in arena), *wire["registry"], *core_std["registry"]]:
        key = f"{name}-{version}"
        if crates.setdefault(key, (name, version, checksum)) != (name, version, checksum):
            raise ValueError(f"perf peer lock checksums disagree for {key}")
    for key, (name, version, checksum) in sorted(crates.items()):
        out.append("\n" + call("http_archive", name="perf-peer-crate-" + key,
                   urls=[f"https://static.crates.io/crates/{name}/{name}-{version}.crate"],
                   type="tar.gz", sha256=checksum, strip_prefix=key))
    out.append("\n" + call("filegroup", name="perf-peer-crates", copy=False,
                            visibility=["//bench/perf-canary:"], srcs={
                                key: ":perf-peer-crate-" + key for key in sorted(crates)}))
    std_inputs = ["core/tools/std_native.py", "core/tools/contract_exec.py", "core/tools/std_contracts.py",
                  "core/tools/case_progress.py", "tools/loopback_peer.py"]
    tools_lib_map = {
        f"tools/lib/{name}": f"//tools/lib:{name}"
        for name in ("__init__.py", "atomic.py", "hashutil.py", "hcfg.py")
    }
    out.append("\n" + call("hirsel_script_test", name="test-affected", script="tools/tests/affected.py", host=True,
                           data=["tools/affected", "//tools/toolchain-dist:hcfg.py"], files_env=exporter))
    qualification = ["//tools/toolchain-dist:full-tests", "//tools/buck2:event_logs.py",
                     "//tools/buck2:stall_watch.py", "//tools/buck2:sentinel_depot.py",
                     "//tools/buck2:test_qualification.py", "//tools/buck2:test_supervisor.py"]
    out.append("\n" + call("hirsel_script_test", name="test-main-sentinel", script="tools/tests/main_sentinel.py",
                           host=True, needs_llvm=False, data=["tools/main-sentinel", "tools/ci/tiers.py",
                           *qualification,
                           "deploy/main-sentinel/hirsel-main-sentinel.service",
                           "deploy/main-sentinel/hirsel-main-sentinel.timer"]))
    out.append("\n" + call("hirsel_script_test", name="test-full-tests", script="tools/tests/full_tests.py",
                           host=True, needs_llvm=False, data=qualification))
    out.append("\n" + call("hirsel_script_test", name="test-ci-dispatch", script="tools/tests/ci_dispatch.py",
                           host=True, needs_llvm=False,
                           data=["tools/ci-dispatch", "tools/editor_clients.py", "//tools/toolchain-dist:release_version.py",
                                 "//tools/toolchain-dist:release_decision.py", "//tools/toolchain-dist:fixtures/verification.py"]))
    out.append("\n" + call("hirsel_script_test", name="test-bb9-accept", script="tools/bb9/test_accept.py",
                           needs_llvm=False, data=["tools/bb9/accept.py", "tools/bb9/observe.py"]))
    out.append("\n" + call("hirsel_script_test", name="test-external-dx-drill",
                           script="tools/external-dx/test_drill.py", host=True, needs_llvm=False,
                           data=["tools/external-dx/drill.sh", "tools/external-dx/drill.py",
                                 "tools/external-dx/fixtures/install.sh", "tools/external-dx/fixtures/curl",
                                 "tools/external-dx/fixtures/hirsel"]))
    out.append("\n" + call("hirsel_script_test", name="test-fmt", script="tools/tests/fmt.py", host=True,
                           data=["//tools/buck2:" + file for file in ("fmt.py", "lint.py", "ci_gates.py", "gate_paths.py")]
                                + ["tools/fmt_corpus.py", "tools/format_printer.py", "tools/format_cases.py"]))
    out.append("\n" + call("genrule", name="test-identity", srcs=["tools/tests/_support/identity.go"],
                           remote=True, out="identity", executable=True,
                           cmd='export GOROOT="$PWD/$(location //tools/buck2:fixture-go)" GOCACHE="$TMP/cache" '
                               'CGO_ENABLED=0 GOTOOLCHAIN=local GO111MODULE=off && '
                               '"$GOROOT/bin/go" build -trimpath -o "$OUT" "$SRCS"'))
    out.append("\n" + call("hirsel_script_test", name="test-upgrade-read", script="tools/tests/upgrade_read.py",
                           host=True, needs_llvm=False, data=[],
                           files_env={"HIRSEL_UPGRADE_TEST_DRIVER": "//:hirsel-native"}))
    out.append("\n" + call("hirsel_script_test", name="test-upgrade-apply", script="tools/tests/upgrade_apply.py",
                           host=True, needs_llvm=False,
                           data=product + ["tools/compiler_cycle/" + f for f in ("__init__.py", "errors.py", "seed.py", "session.py")] +
                                ["//tools/lib:__init__.py", "//tools/lib:atomic.py", "//tools/lib:hashutil.py",
                                 "tools/distribution/fixtures/discovery.json", "tools/distribution/fixtures/corpus.json",
                                 "tools/tests/upgrade_read.py", "tools/tests/upgrade_launcher.py", "//tools/toolchain-dist:fixtures/synthetic_releases.py",
                                           "//tools/toolchain-dist:install.sh.in", "//tools/toolchain-dist:validate-install"],
                           files_env={**exporter, "HIRSEL_UPGRADE_TEST_DRIVER": "//:hirsel-native",
                                      "HIRSEL_RELEASE_TOOL": "//:hirsel-release",
                                      "HIRSEL_UPGRADE_TEST_SDK": "//:hirsel-sdk-dist",
                                      "HIRSEL_UPGRADE_TEST_WORKER": "//:hirsel-distribution-bin-hirsel-install",
                                      "HIRSEL_UPGRADE_TEST_LAUNCHER": "//:hirsel-distribution-bin-hirsel-launcher",
                                      "HIRSEL_UPGRADE_TEST_FAULT_WORKER": "//:hirsel-distribution-example-fault-worker"}))
    out.append("\n" + call("hirsel_script_test", name="test-buck2-client", script="tools/tests/buck2_client.py",
                           files_env=exporter, data=["tools/tests/llvm_projection_fixture.py",
                                 "tools/compiler_cycle/__init__.py",
                                 "tools/compiler_cycle/cache.py", "tools/compiler_cycle/errors.py",
                                 "//tools/buck2:bootstrap_client.py", "//tools/buck2:bootstrap_config_exporter.py",
                                 "//tools/buck2:bootstrap_store.py", "//tools/buck2:bootstrap_llvm.py",
                                 "//tools/buck2:client.py", "//tools/buck2:generated.py", "//tools/buck2:merging.py",
                                 "//tools/buck2:llvm-cxx-headers-lock.json", "tools/native-toolchain/native.lock.json",
                                 "//tools/buck2:pins.json", "tools/native-toolchain/llvm-23.lock", "tools/native-toolchain/llvm_lock.py", *product]))
    python_units = [
        ("test-config-exporter-cache", "tools/tests/config_exporter_cache.py",
         ["//tools/buck2:bootstrap_config_exporter.py",
          *(tools_lib_map[f"tools/lib/{name}"] for name in ("__init__.py", "hashutil.py"))]),
        ("test-merging", "tools/tests/merging.py", ["//tools/buck2:merging.py"]),
        ("test-native-toolchain", "tools/tests/native_toolchain.py",
         ["//tools/buck2/native-toolchain:unpack-source", "tools/native-toolchain/engine_llvm.py", "//tools/buck2:runtime_parts.py",
          "tools/native-toolchain/engine_guard.py", "tools/native-toolchain/llvm_lock.py", "tools/native-toolchain/build-libllvm", "tools/native-toolchain/llvm-23.lock",
          "tools/native-toolchain/wasm32/runtime_archive.py", "tools/native-toolchain/wasm32/wasm_object.py",
          *(f"tools/native-toolchain/wasm32/rt/{name}" for name in (
              "abi.h", "abort.c", "causes.h", "compute-rt.json", "drop.h", "heap.h", "map.h", "packet.h", "packet_owner.h",
              "packet_rt.c", "resource.h", "runtime.c", "runtime.h", "steps.h", "writers.h")),
          "core/tools/langarena.py", "core/tools/m1.py", "core/tools/m2b.py",
          "core/tools/measure.py", "core/tools/measurement_artifacts.py",
          "core/langarena/run.py", "core/langarena/layout/measure.py", "core/langarena/layout/run.py",
          "core/langarena/layout/service.py", "core/langarena/layout/service_build.py"] + std_inputs + product),
        ("test-prelude-overlay", "tools/tests/prelude_overlay.py", ["//tools/buck2:prelude_overlay.py"]),
        ("test-deb-unpack", "tools/tests/deb_unpack.py",
         ["//tools/lib:deb_unpack.py"]),
        ("test-bootstrap-llvm", "tools/tests/bootstrap_llvm.py", ["tools/tests/llvm_projection_fixture.py",
         "//tools/buck2:bootstrap_llvm.py", "//tools/buck2:bootstrap_store.py", "//tools/buck2:pins.json",
         "//tools/buck2:llvm-cxx-headers-lock.json", "tools/native-toolchain/native.lock.json", "tools/native-toolchain/llvm-23.lock", "tools/native-toolchain/llvm_lock.py", *product]),
        ("test-action-sizes", "tools/tests/action_sizes.py", ["//tools/buck2:action_sizes_from_log.py"]),
        ("test-pool-usage", "tools/tests/pool_usage.py", ["//tools/buck2:pool_usage.py", "//tools/buck2:event_logs.py", "//tools/buck2:action_sizes_from_log.py"]),
        ("test-sizes-from-usage", "tools/tests/test_sizes_from_usage.py", ["//tools/buck2:test_sizes_from_usage.py", "//tools/buck2:event_logs.py"]),
        ("test-check-target", "tools/test_check_target.py", ["tools/check_target.py", "tools/check_file_lengths.py", "//tools/buck2:defs.bzl"]),
        ("test-check-pool-budgets", "tools/test_check_pool_budgets.py", ["tools/check_pool_budgets.py", "tools/check_file_lengths.py"]),
        ("test-core-measurement-artifacts", "core/tools/test_measurement_artifacts.py",
         ["core/tools/measurement_artifacts.py", "core/tools/measure.py"] + std_inputs),
        ("test-http-assets", "core/tools/test_http_assets.py",
         ["core/tools/http_assets.py", "core/tools/http_assets_js.py"]),
        ("test-aarch64-modes", "core/tools/test_aarch64.py",
         ["core/tools/aarch64.py", "core/tools/front_native.py", "core/tools/m1.py",
          "core/tools/std_native_owners.json"] + std_inputs),
        ("test-std-native", "core/tools/test_std_native.py",
         ["core/tools/gate_native_laws.py", "core/tools/sdk_package.py",
          "core/tools/std_native_owners.json", "core/std/http.hirsel"]
         + [f"core/std/tests/{name}.hirsel" for name in ("io", "http_connection_request", "http_writer", "net", "noalloc")]
         + [f"core/std/http-{name}.hirsel" for name in ("app", "body", "ingress", "promotion", "reader", "server", "serving", "trailers")]
         + std_inputs),
        ("test-sim-campaign", "tools/test_sim_campaign.py", ["tools/sim-campaign", "core/tools/vopr_canary.py"]),
        ("test-decoder-core-projections", "tools/tests/decoder_core_projections.py",
         ["//tools/decoder-fuzz:fixtures.py", "core/std/tests/json.hirsel", "core/std/tests/jwt.hirsel",
          "core/programs/store/store_format14_laws.hirsel",
          "core/programs/store/store_corpus_format25.hirsel", "core/programs/store/corpus/format-25/directory/MANIFEST.a",
          "core/programs/store/corpus/format-25/directory/p-11"]
         + ["core/tests/decoder-corpus/{}.json".format(stem)
            for stem in ("json", "jwt", "quic-tls", "qpack", "store-format25")]),
        ("test-decoder-fuzz", "tools/tests/test_decoder_fuzz.py",
         ["//tools/decoder-fuzz:discover.py", "//tools/decoder-fuzz:native_worker.py",
          "//tools/decoder-fuzz:fixtures.py", "core/tests/decoder-corpus/qpack.json",
          "core/tools/pinned_workspace.py", "//tools/toolchain-dist:hcfg.py"] + std_inputs),
        ("test-recovery-fuzz", "tools/tests/test_recovery_fuzz.py",
         ["tools/recovery_fuzz.py", "tools/frontend_fuzz.py"]),
        ("test-store-chaos", "tools/store-chaos/test_harness.py",
         ["tools/store-chaos/history.py", "tools/store-chaos/linux.py", "tools/store-chaos/log_writes.py",
          "tools/store-chaos/recover.py", "tools/store-chaos/relay.py", "tools/store-chaos/linux_recovery.py",
          "tools/store-chaos/fault_disk.py", "tools/store-chaos/linux_devices.py", "tools/store-chaos/linux_guest.py"]),
        ("test-mac-aggregate", "tools/ci/test_mac_aggregate.py",
         [".github/workflows/mac-ci.yml", "tools/ci/mac_aggregate.py"]),
        ("test-ci-tiers", "tools/ci/test_tiers.py", ["tools/ci/tiers.py", "tools/ci/known-reds.toml",
                                                  ".github/workflows/linux-ci.yml", "tools/check_ci_reach.py",
                                                  "tools/ci/cadence.py"]),
        ("test-redteam-ctf", "tools/redteam_ctf/test_oracle.py",
         ["tools/redteam_ctf/ctf.py", "tools/redteam_ctf/oracle.py", "tools/redteam_ctf/stub_host.py",
          "tools/redteam_ctf/challenges/control_benign.hirsel", "tools/redteam_ctf/challenges/mod_truncated.hirsel"]),
        ("test-app-acceptance-fixtures", "tools/tests/test_app_acceptance_fixtures.py",
         ["tools/tests/app_acceptance_fixtures.py", "tools/tests/app_acceptance_workspaces.py"]),
        ("test-deploy-e2e-dev-wait", "tools/tests/test_deploy_e2e_dev_wait.py",
         ["tools/tests/deploy_e2e_golden_path.py", "tools/tests/deploy_e2e_processes.py",
          "tools/tests/deploy_e2e_golden_manifest.py"]),
        ("test-tools-lib", "tools/tests/test_tools_lib.py",
         ["//tools/buck2:bootstrap_reindeer.py", "//tools/buck2:bootstrap_store.py"]),
        ("test-store-crash-sim-gate", "tools/tests/test_store_crash_sim_gate.py",
         ["tools/tests/store_crash_sim_gate.py"]),
        ("test-runner-partition", "tools/tests/runner_partition.py",
         ["core/tools/runner_tests.py", "core/tools/runner_host_laws.py", "core/tools/store_r6.py", "core/tools/runner_host.py",
          "core/tools/runner_rest.py", "core/tools/frame_vectors.py", "core/tools/operator_fixture.py",
          "core/tools/scratch_xdg.py",
          "core/tools/store_tests.py",
          "core/tools/gate_native_laws.py", "core/tools/sdk_package.py",
          "core/tools/aarch64.py", "core/tools/front_native.py", "core/tools/m1.py",
          "core/tools/store_crash_tests.py", "core/tools/fault_fixture.py",
          "//tools/buck2:runner_gates.py", "//tools/buck2:starlark_emit.py",
          "//tools/buck2:core_gates.py", "//tools/buck2:distribution_gates.py",
          "//tools/buck2:host_test_timing.py",
          "//tools/buck2:action_sizes_from_log.py", "//tools/buck2:cargo_units.py",
          "//tools/buck2:test_inputs.py", "//tools/buck2:rust_environment.py"] + std_inputs
         + [f"core/programs/runner/runner-front-{name}-law.hirsel"
            for name in ("h2", "h3", "route", "edge", "fairness", "row", "h3-early", "link")]),
    ]
    for target, script, inputs in python_units:
        files_env = exporter if product[0] in inputs else {}
        out.append("\n" + call("hirsel_script_test", name=target, script=script, data=inputs, files_env=files_env))
    out.append("\n" + call("filegroup", name="checker-right-include", copy=True,
                            srcs={"receive_right.inc": "crates/hirsel-core-layout/src/stack/receive_right.inc"}))
    for target, sources, flags in (
        ("checker-entry-law", ["tools/self-hosting/checker-x86_64.s", "tools/tests/checker-probe-x86_64.s"],
         "-nostdlib -static -I$(location :checker-right-include)"),
        ("checker-files-law", ["tools/self-hosting/checker-files-x86_64.s", "tools/tests/checker-files.c"],
         "-Wall -Werror -O2"),
        ("generation-platform-law", ["tools/self-hosting/checker-files-x86_64.s",
                                     "tools/self-hosting/generation-x86_64.s", "tools/tests/generation-platform.c"],
         "-Wall -Werror -O2"),
    ):
        out.append("\n" + call(
            "genrule", name=target, srcs=[*sources, "tools/self-hosting/checker-stat-x86_64.s"],
            remote=True, out="probe", executable=True,
            cmd="$(location //tools/buck2/native-toolchain:llvm)/bin/clang -fuse-ld=lld "
                + flags + " -Wl,-z,noexecstack $SRCS -o $OUT",
        ))
    # The private AF_UNIX handoff runs inside its own bubblewrap namespace.
    compiler_cycle_data = (["tools/self-hosting/registered_shell.py",
                            "tools/tests/checker_custody.py", "tools/tests/generation_platform.py"]
                           + [f"tools/compiler_cycle/{name}" for name in (
                               "__init__.py", "cases.py", "cli.py", "errors.py", "runner.py", "seed.py",
                               "construction.py", "declared.py", "fixtures/e1_construction.graph",
                               "minimum.py", "fixtures/e2_literal_range.hirsel", "fixtures/e2_literal_operands.hirsel",
                               "scoped.py", "session.py", "fixtures/e3_driver.json", "fixtures/e5_ripple.json",
                               "fixtures/MANIFEST.json", "fixtures/e1_failure_edge.graph",
                               "fixtures/e1_source_witness.hirsel", "fixtures/e2_literal_refusal.hirsel",
                               "fixtures/e2_loan_refusal.hirsel", "fixtures/e4_arithmetic.hirsel")])
    out.append("\n" + call("hirsel_script_test", name="test-compiler-cycle", script="tools/tests/test_compiler_cycle.py",
                           host=True, needs_llvm=False, extra_env={"HIRSEL_TEST_OWNS_NETNS": "1"},
                           files_env={"HIRSEL_CHECKER_ENTRY": "//:checker-entry-law",
                                      "HIRSEL_CHECKER_FILES": "//:checker-files-law",
                                      "HIRSEL_GENERATION_PLATFORM": "//:generation-platform-law"},
                           data=compiler_cycle_data))
    # The Direct image budget law reuses the compiler-cycle fixtures and bubblewrap runner.
    out.append("\n" + call("hirsel_script_test", name="test-layout-budget", script="tools/tests/test_layout_budget.py",
                           host=True, needs_llvm=False, extra_env={"HIRSEL_TEST_OWNS_NETNS": "1"},
                           data=compiler_cycle_data + ["tools/tests/test_compiler_cycle.py"]))
    out.append("\n" + call("hirsel_script_test", name="test-pinned-workspace",
                           script="tools/tests/test_pinned_workspace.py", needs_llvm=False, files_env=exporter,
                           data=Raw('glob(["core/programs/realtime_cohort/**", "core/vendor/**"]) + '
                                    '["core/tools/external_pins.py", "core/tools/pinned_workspace.py"]')))
    workflow_tools = ["tools/check_workflows.py", "tools/check_ci_reach.py", "tools/ci/cadence.py", "tools/ci/tiers.py"]
    out.append("\n" + call("hirsel_script_test", name="test-check-workflows", script="tools/test_check_workflows.py",
                           data=Raw('glob([".github/workflows/*.yml", ".github/workflows/*.yaml"]) + '
                                    + starlark(workflow_tools))))
    out.append("\n" + call("hirsel_script_test", name="test-ci-cadence", script="tools/ci/test_cadence.py", needs_llvm=False,
                           data=["tools/ci/cadence.py", "tools/ci/tiers.py"],
                           files_env={"HIRSEL_TEST_GIT": "//tools/buck2/native-toolchain:git"}))
    out.append("\n" + call("hirsel_script_test", name="test-rust-mutants", script="tools/test_rust_mutants.py", needs_llvm=False,
                           data=["tools/rust_mutants.py",
                                 "crates/hirsel-rt-host/src/os_tls/cache.rs",
                                 "crates/hirsel-guard/src/admission/budget.rs",
                                 "crates/hirsel-pack/src/code/slot.rs",
                                 "crates/hirsel-client/src/tap.rs"]))
    out.append("\n" + call("hirsel_script_test", name="test-hirsel-mutants", script="tools/test_hirsel_mutants.py", needs_llvm=False,
                           data=["tools/hirsel_mutants.py", "core/programs/store/store-tiered-cache.hirsel"]))
    out.append("\n" + call("hirsel_script_test", name="test-darwin-sdk-symbols", script="tools/tests/darwin_symbol_laws.py", needs_llvm=False,
                           data=["//tools/buck2/native-toolchain:darwin_symbols.py", "//tools/buck2/native-toolchain:link-kit-source",
                                 "tools/native-toolchain/apple-targets.json", "tools/native-toolchain/system-libraries.json", "tools/native-toolchain/native.lock.json",
                                 "tools/native-toolchain/darwin/libSystem.symbols", "tools/native-toolchain/darwin/Security.symbols"],
                           files_env={"HIRSEL_ZIG_TBD": "//tools/buck2/native-toolchain:link-kit-libSystem-tbd",
                                      "HIRSEL_YAML_WHEEL": "//tools/buck2/native-toolchain:sdk-yaml"}))
    out.append("\n" + call("hirsel_script_test", name="test-install-cargo-toolchain",
                           script="tools/tests/install_cargo_toolchain.py", needs_llvm=False,
                           files_env=exporter,
                           data=Raw('glob(["tools/native-toolchain/darwin/*", "core/programs/*/hirsel.hcfg", "core/programs/*/fixtures/example_client/**", '
                                    '"compiler/hirsel-source/*.hirsel", "compiler/hirsel-unicode-text/*.hirsel", '
                                    '"compiler/hirsel-compiler/*.hirsel", "compiler/hirsel-workspace-analysis/*.hirsel"]) + ' + repr([
                               "tools/install-cargo-toolchain.sh", "core/programs/toolchain-packages.hcfg", "//tools/toolchain-dist:compute_smoke.py",
                               "//tools/toolchain-dist:toolchain_programs.py",
                               "//tools/toolchain-dist:darwin_host.py", "//tools/toolchain-dist:darwin_foreign.py",
                               "//tools/buck2:apple_records.py", "//tools/buck2:generated.py",
                               "//tools/buck2/native-toolchain:link-kit-source",
                               "tools/native-toolchain/system-libraries.json", "tools/native-toolchain/apple-targets.json", "tools/native-toolchain/llvm-23.lock",
                               *product,
                           ]))))
    out.append("\n" + call("hirsel_script_test", name="test-doc-constants-self-test",
                           script="tools/doc_constants.py", args=["--self-test"],
                           data=Raw('glob(["core/programs/store/*.hirsel", "core/programs/claim_rule/*.hirsel", "core/programs/store/*.md"])'),
                           needs_llvm=False))
    out.append("\n" + call("hirsel_script_test", name="test-release-canary",
                            script="//tools/toolchain-dist:test_canary.py", needs_llvm=False,
                            files_env={"HIRSEL_TEST_GIT": "//tools/buck2/native-toolchain:git"},
                            data=["//tools/toolchain-dist:canary", "//tools/toolchain-dist:linux_cut.py",
                                  "//tools/toolchain-dist:release_decision.py",
                                  "//tools/toolchain-dist:release_record.py", "//tools/toolchain-dist:release_version.py",
                                  "//tools/toolchain-dist:product.py", "//tools/toolchain-dist:hcfg.py",
                                  "deploy/toolchain-canary/hirsel-canary.service", "deploy/toolchain-canary/hirsel-canary.timer"]))
    out.append("\n" + call("hirsel_script_test", name="test-verified-figments-kit",
                            script="//tools/toolchain-dist:test_verified_kit.py", needs_llvm=False,
                            data=["//tools/toolchain-dist:verified_kit.py"]))
    out.append("\n" + call("hirsel_script_test", name="test-toolchain-build-record",
                            script="//tools/toolchain-dist:test_build.py", needs_llvm=False,
                            files_env={"SOURCE_WORKER": "//:hirsel-read-source",
                                       "SOURCE_PIN": "//:hirsel-read-source[pin]",
                                       "ARM_SOURCE_WORKER": "//:hirsel-read-source-arm",
                                       "ARM_SOURCE_PIN": "//:hirsel-read-source-arm[pin]"},
                            data=["//tools/toolchain-dist:" + path for path in (
                                "build", "compute_smoke.py", "hcfg.py", "notices.py", "product.py",
                                "release_version.py", "version_stamp.py")]))
    out.append("\n" + call("hirsel_script_test", name="test-release-catalog",
                            script="//tools/toolchain-dist:test_catalog.py",
                            data=product + ["//tools/toolchain-dist:catalog", "//tools/toolchain-dist:sign-release",
                                  "//tools/toolchain-dist:canary", "//tools/toolchain-dist:linux_cut.py",
                                  "//tools/toolchain-dist:release_decision.py",
                                  "//tools/toolchain-dist:release_version.py",
                                  "//tools/toolchain-dist:release_record.py", "//tools/toolchain-dist:fixtures/synthetic_releases.py",
                                  "//tools/toolchain-dist:fixtures/verification.py",
                                  "tools/native-toolchain/apple-targets.json",
                                  "tools/distribution/fixtures/oracle.json",
                                  "tools/distribution/fixtures/corpus.json"],
                            files_env={**exporter, "HIRSEL_RELEASE_TOOL": "//:hirsel-release"},
                            needs_llvm=False))
    # These tests still use host services or a host checkout. List their
    # source and fixture inputs independently of the host launcher's bind.
    event_log_source = "//tools/buck2:event_logs.py"
    source_checks = ["tools/check_file_lengths.py", "tools/file_length_ratchet.json"]
    vopr = Raw('glob(["core/tools/*.py", "core/tools/*.json", "core/programs/**/*.hirsel", '
               '"core/programs/**/*.hcfg", "core/programs/**/*.lock", "core/core/**", "core/std/**", "core/vendor/**"]) '
               '+ ["tools/nightly-vopr.sh", "tools/sim-campaign", '
               '"tools/loopback_peer.py", "//tools/toolchain-dist:hcfg.py", "core/tools/sim_campaign.py"]')
    arena = Raw('glob(["core/langarena/**/*.py", "core/langarena/**/*.rs", "core/langarena/**/*.hirsel", '
                '"core/langarena/**/*.toml", "core/langarena/**/*.lock", "core/tools/*.py", "core/tools/*.json", '
                '"core/core/**", "core/std/**"]) + ["tools/capped", "//tools/toolchain-dist:hcfg.py"]')
    for target, script, data in [
        ("test-capped", "tools/tests/capped.py",
         ["tools/capped", "//tools/buck2:stall_watch.py", "core/tools/timing_shield.py", "core/tools/bench_cpus.py"]),
        ("test-event-logs", "tools/tests/event_logs.py", [event_log_source, "//tools/buck2:stall_watch.py"]),
        ("test-stall-watch", "tools/tests/stall_watch.py",
         ["tools/capped", "tools/test-filter", "tools/consumers", event_log_source, "//tools/buck2:stall_watch.py"]),
        ("test-fmt-checkers", "tools/tests/fmt_checkers.py",
         ["tools/check_agent_docs.py", "tools/check_doc_refs.py", "tools/check_repo_hygiene.py", "tools/check_spec_narration.py",
          "tools/check_workflows.py", "tools/doc_gate.py", "tools/doc_constants.py", "tools/sanitizers/run.py"]),
        ("test-check-doc-refs", "tools/test_check_doc_refs.py", ["tools/check_doc_refs.py"]),
        ("test-check-file-lengths", "tools/test_check_file_lengths.py", source_checks),
        ("test-check-bug-classes", "tools/test_check_bug_classes.py",
         ["tools/check_bug_classes.py", "tools/bug_class_baseline.tsv"]),
        ("test-check-boundaries", "tools/test_check_boundaries.py", ["tools/check_boundaries.py", *source_checks]),
        ("test-check-engine-free", "tools/test_check_engine_free.py", ["tools/check_engine_free.py"]),
        ("test-check-runtime-kit", "tools/test_check_runtime_kit.py",
         ["tools/check_runtime_kit.py", "tools/check_engine_free.py", "tools/test_check_engine_free.py"]),
        ("test-ignored-tests", "tools/tests/ignored_tests.py", ["tools/check_test_runners.py", event_log_source]),
        ("test-vopr-failure-groups", "core/tools/test_vopr_failure_groups.py", vopr),
        ("test-vopr-nightly-receipt", "core/tools/test_vopr_nightly_receipt.py", vopr),
        ("test-store-cross-build", "core/tools/test_store_cross_build.py", vopr),
        ("test-hot-files", "tools/tests/hot_files.py",
         [".gitattributes", "tools/check-hot-files", "//tools/buck2:merging.py", "//tools/buck2:fmt.py",
          "//tools/buck2:gate_paths.py"]),
        ("test-langarena-peak", "core/langarena/layout/test_peak.py", ["core/langarena/layout/peak.py"]),
        ("test-langarena-service-build", "core/langarena/layout/test_service_build.py", arena),
    ]:
        out.append("\n" + call("hirsel_script_test", name=target, script=script, host=True, data=data))
    out.append("\n" + call("hirsel_script_test", name="test-langarena", script="core/langarena/test_run.py",
                            data=arena, host=True, files_env={"HIRSEL_LANGARENA": "//bench/perf-canary:arena-peer",
                                                         "HIRSEL_LANGARENA_MATCHED": "//:langarena-matched"}))
