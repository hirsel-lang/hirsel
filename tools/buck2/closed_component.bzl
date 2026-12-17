"""Closed native components for the runtime and release tools."""

load("@root//tools/toolchain-dist:product.bzl", "EMBED_RUNTIME_TARGETS", "RUNTIME_TARGETS")
load(":runtime_archives.bzl", "runtime_target_key")
load(":rust_rules.bzl", "SCRATCH_SH", "component_target")
load(":toolchain_dist.bzl", "PRODUCT_MEMORY_LIMIT")

def _closed_component_impl(ctx):
    sources = ctx.actions.symlinked_dir("component-sources", {source.short_path: source for source in ctx.attrs.sources})
    entries = {}
    views = {}
    for triple in ctx.attrs.triples:
        path = triple + "/libhirsel_" + ctx.attrs.component + ".a"
        archive = ctx.actions.declare_output(path)
        ctx.actions.run(
            cmd_args("/bin/sh", "-c", SCRATCH_SH + 'exec python3 "$@" "$scratch"', "sh",
                     ctx.attrs.script, ctx.attrs.hirsel[DefaultInfo].default_outputs[0], sources,
                     cmd_args(ctx.attrs._llvm[DefaultInfo].default_outputs[0], format = "{}/bin/llvm-ar"),
                     archive.as_output(), triple),
            env = {"HIRSEL_MEMORY_LIMIT": PRODUCT_MEMORY_LIMIT, "HIRSEL_JOBS": "1", "HIRSEL_NO_RESIDENT": "1"},
            category = ctx.attrs.component,
            identifier = triple,
        )
        entries[path] = archive
        sub_targets = {}
        if ctx.attrs.component == "release_zstd":
            library = ctx.actions.symlinked_dir(triple + "/lib", {archive.basename: archive})
            sub_targets["lib"] = [DefaultInfo(default_output = library)]
        views[runtime_target_key(triple)] = [DefaultInfo(default_output = archive, sub_targets = sub_targets)]
    return [DefaultInfo(default_output = ctx.actions.symlinked_dir(ctx.label.name, entries), sub_targets = views)]

_closed_component = rule(
    impl = _closed_component_impl,
    attrs = {
        "hirsel": attrs.configured_dep(),
        "sources": attrs.list(attrs.source()),
        "script": attrs.source(),
        "component": attrs.string(),
        "triples": attrs.list(attrs.string()),
        "_llvm": attrs.dep(default = "toolchains//:clang"),
    },
)

def hirsel_data_decode_component(hirsel, **kwargs):
    _closed_component(
        hirsel = (component_target(hirsel), "root//tools/buck2:checked"),
        component = "data_decode_component",
        script = "root//tools/toolchain-dist:data_decode_component.py",
        triples = RUNTIME_TARGETS.keys() + EMBED_RUNTIME_TARGETS.keys(),
        **kwargs
    )

def hirsel_release_zstd_component(**kwargs):
    _closed_component(
        hirsel = ("root//:hirsel-release-zstd-bootstrap", "root//tools/buck2:checked"),
        component = "release_zstd",
        script = "root//tools/toolchain-dist:release_zstd_component.py",
        triples = RUNTIME_TARGETS.keys(),
        **kwargs
    )
