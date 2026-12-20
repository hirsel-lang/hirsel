"""Native launcher laws."""

load(":platforms.bzl", "budget_constraint")
load(":rust_rules.bzl", "TESTS_ON_HOST", "request", "suite", "test_platform", _rust_test = "rust_test")

def hirsel_launcher_native_test(name, delegated_cgroup = [], case_filter = None, files_env = None, data = []):
    harness = "hirsel-cli-launcher-unittest"
    common = dict(
        harness = "//:" + harness + "-harness",
        data = data,
        files_env = files_env if files_env != None else {"HIRSEL_TEST_SUPERVISOR": "//:toolchain-helpers[supervisor]"},
        cwd = "crates/hirsel-cli-launcher",
        llvm = "root//tools/buck2/native-toolchain:llvm",
        llvm_libraries = "toolchains//:llvm-libraries",
        request = request(harness),
        visibility = ["PUBLIC"],
    )
    if delegated_cgroup:
        _rust_test(
            name = name,
            args = delegated_cgroup + ["--ignored", "--exact"],
            labels = ["local-execution", "requires-cgroup"],
            exec_compatible_with = [budget_constraint("host")],
            pool = False,
            extra_env = {"HIRSEL_TEST_DELEGATED_CGROUP": "1"},
            test_binary = name,
            **common
        )
        return
    _rust_test(
        name = name + "-shard-1",
        args = [case_filter, "--ignored"],
        extra_env = {"HIRSEL_TEST_SUITE_ARG_COUNT": "2"},
        exec_compatible_with = test_platform(harness),
        pool = not TESTS_ON_HOST,
        test_binary = name,
        **common
    )
    _rust_test(
        name = name + "-inventory",
        args = ["--list"],
        exec_compatible_with = test_platform(harness),
        pool = not TESTS_ON_HOST,
        **common
    )
    suite(name = name, tests = [":" + name + "-shard-1"])
