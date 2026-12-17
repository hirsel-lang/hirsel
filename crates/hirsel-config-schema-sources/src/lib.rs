//! The text of each built-in config schema module, file by file, in the order
//! `hirsel_config_schema::parts` joins them. Only readers of the schema text
//! depend on this crate, so a comment edit to a schema rebuilds them and leaves
//! hirsel-config-schema and its dependents cached. hirsel-core-front's
//! `compiler_and_bootstrap_descriptors_agree` checks these files lower to the
//! embedded catalogue.

const PKG: &str = include_str!("../../hirsel-config-schema/schemas/pkg_v1.hirsel");
const USER: &str = include_str!("../../hirsel-config-schema/schemas/user_v1.hirsel");
const HOST: &str = include_str!("../../hirsel-config-schema/schemas/host_v1.hirsel");
const EXEC: &str = include_str!("../../hirsel-config-schema/schemas/exec_v1.hirsel");
const RUNNER_PROFILE: &str =
    include_str!("../../hirsel-config-schema/schemas/runner_profile_v1.hirsel");
const PRODUCT: &str = include_str!("../../hirsel-config-schema/schemas/product_v1.hirsel");
const TOOLCHAIN: &str = include_str!("../../hirsel-config-schema/schemas/toolchain_v1.hirsel");
const WORKLOADS: &str = include_str!("../../hirsel-config-schema/schemas/workloads_v1.hirsel");
const GRANTS: &str = include_str!("../../hirsel-config-schema/schemas/grants.hirsel");
const LOCK: &str = include_str!("../../../core/std/lock-schema.hirsel");
const EDGE_POLICY: &str = include_str!("../../../core/programs/runner/edge-policy-schema.hirsel");
const HOST_SETTINGS: &str = include_str!("../../../core/programs/platform/host-settings.hirsel");
const REGISTRY_POLICY: &str =
    include_str!("../../../core/programs/registry_policy/policy-schema.hirsel");

/// The files built-in `module` is joined from: each file's name and text.
pub fn schema_sources(module: &str) -> Option<&'static [(&'static str, &'static str)]> {
    Some(match module {
        "pkg_v1" => &[
            ("pkg_v1.hirsel", PKG),
            ("lock-schema.hirsel", LOCK),
            ("edge-policy-schema.hirsel", EDGE_POLICY),
            ("grants.hirsel", GRANTS),
        ],
        "registry" => &[("policy-schema.hirsel", REGISTRY_POLICY)],
        "user_v1" => &[("user_v1.hirsel", USER), ("grants.hirsel", GRANTS)],
        "host_v1" => &[
            ("host_v1.hirsel", HOST),
            ("host-settings.hirsel", HOST_SETTINGS),
            ("grants.hirsel", GRANTS),
        ],
        "exec_v1" => &[("exec_v1.hirsel", EXEC)],
        "runner_profile_v1" => &[("runner_profile_v1.hirsel", RUNNER_PROFILE)],
        "product_v1" => &[("product_v1.hirsel", PRODUCT), ("grants.hirsel", GRANTS)],
        "toolchain_v1" => &[("toolchain_v1.hirsel", TOOLCHAIN)],
        "workloads_v1" => &[
            ("workloads_v1.hirsel", WORKLOADS),
            ("grants.hirsel", GRANTS),
        ],
        _ => return None,
    })
}

#[cfg(test)]
hirsel_guard::install!();
