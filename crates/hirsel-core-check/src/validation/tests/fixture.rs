use super::super::Artifact;
use super::*;

pub(super) fn product(source: &str) -> (tempfile::TempDir, std::sync::Arc<crate::CheckProduct>) {
    let dir = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut req = request(source, dir.path());
    req.inputs.packages[0]
        .dependencies
        .extend([package("core"), package("std")]);
    req.inputs
        .packages
        .push(PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap());
    req.inputs
        .packages
        .push(CheckRequest::source_std(&root.join("core/std")).unwrap());
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(req, &mut Meter::new(false))
        .unwrap();
    (dir, product)
}

pub(super) fn check(source: &str) -> (Vec<String>, Vec<Artifact>) {
    let (_store, product) = product(source);
    let refused = product
        .diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect();
    (refused, product.validation.clone())
}

pub(super) fn app_hook(validation: &[Artifact]) -> &Artifact {
    let mut hooks = validation
        .iter()
        .filter(|row| row.ty.package_is("app", "1"));
    let hook = hooks.next().expect("application validation hook");
    assert!(
        hooks.next().is_none(),
        "multiple application validation hooks"
    );
    assert!(hook.digests.iter().all(Option::is_some));
    hook
}

pub(super) fn artifact(source: &str) -> Artifact {
    let (refused, validation) = check(source);
    assert!(refused.is_empty(), "{refused:?}");
    app_hook(&validation).clone()
}

pub(super) fn pool(compare: &str, doc: &str) -> String {
    format!(
        "fn ordered(low: u64, high: u64) -> bool {{ low {compare} high }}\n\
         @validate(check_pool)\n\
         type Pool {{\n{doc}    min_conns: u64,\n    max_conns: u64,\n}}\n\
         fn check_pool(p: Pool, mut c: std.data.Check[Pool]) -> () {{\n\
         \x20   if !ordered(p.min_conns, p.max_conns) {{\n\
         \x20       let low = std.data.path(p, \"min_conns\")\n\
         \x20       let high = std.data.path(p, \"max_conns\")\n\
         \x20       std.data.issue(mut c, \"pool.order\", \"min_conns must be at most max_conns\", low, Some(high))\n\
         \x20   }}\n}}\n"
    )
}
