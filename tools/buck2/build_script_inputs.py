import compiler_source

# Workspace files each Cargo-style build script reads at run time.

BUILD_SCRIPT_INPUTS = {
    "hirsel-config-schema": ["crates/hirsel-config-schema/schemas/*.hirsel", "crates/hirsel-config-schema/rules/*", "core/std/lock-schema.hirsel", "core/programs/platform/host-settings.hirsel", "core/programs/runner/edge-policy-schema.hirsel", "core/programs/registry_policy/policy-schema.hirsel"],
    "hirsel-core-ids": ["core/core/launch_grant.hirsel"],
    "hirsel-core-diag": ["docs/spec/*.md", "core/front/cases/**/*.hirsel"],
}


def workspace_inputs(reads, root, name, member, nodes, packages, members):
    if name == "hirsel-config-schema":
        generator = ".buck2/hirsel-config-export/schema-generator"
        return BUILD_SCRIPT_INPUTS[name], [], {generator: generator}
    if name == "hirsel-core-driver":
        return ["tools/native-toolchain/system-libraries.json", "tools/native-toolchain/darwin/*.symbols"], [], None
    if name == "hirsel-bundled":
        return compiler_source.bundle_inputs(reads, root)
    return BUILD_SCRIPT_INPUTS[name], [], None
