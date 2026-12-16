"""The deploy golden path's `app.hirsel` composition and member staging helpers."""

from pathlib import Path

SECRET_NAME = "golden_api_key"


def render_golden_app(*, include_sidecar=True, published_items=False, allow_fork=False, item_origin=None):
    """Render the golden-path `app.hirsel` from App composition constructors."""
    setup = [
        '    let hub = app.place("hub", "hub")',
        '    let hub_api = http.site("hub.golden.test", hub)',
        '    let item_worker = app.template("item_worker", "item_worker")',
    ]
    if item_origin is not None:
        setup.append(f'    let item_origin_site = http.site("{item_origin}", hub)')
    if include_sidecar:
        setup.extend([
            '    let sidecar = app.place("sidecar", "sidecar")',
            '    let sidecar_api = http.site("sidecar.golden.test", sidecar)',
            '    let session_worker = app.template("session_worker", "session_worker")',
        ])

    item_code = "app.published(item_worker, 4u64)" if published_items else "app.pinned(item_worker)"
    session_code = "app.published(item_worker, 4u64)" if published_items else "app.pinned(session_worker)"

    sessions = "None" if published_items else (
        "Some(app.Delegation(rights: [app.Ensure, app.List], depth: 1u32, births: 4u32, "
        "retained_bytes: 0, templates: 0u32, builds: 0u32))"
    )
    decls = [
        "        app.host(hub),",
        "        http.publish(hub_api),",
    ]
    if item_origin is not None:
        decls.append("        http.publish(item_origin_site),")
    room = "Process" if item_origin is not None else "Packed"
    origin = f'Some(app.Suffix("{item_origin}"))' if item_origin is not None else "None"
    decls.extend([
        "        app.limits(hub, 536870912u64),",
        '        app.placement(hub, "local-eu"),',
        f'        app.class(hub, "items", {item_code}, app.ClassPolicy(children: 4u64, memory: 268435456u64, retire: app.Keep, room: app.{room}, fork: {str(allow_fork).lower()}, origin: {origin}, asset_bytes: 0, net_allowances: None, delegation: None)),',
        f'        app.class(hub, "process_items", {item_code}, app.ClassPolicy(children: 4u64, memory: 268435456u64, retire: app.Keep, room: app.Process, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None)),',
        f'        app.class(hub, "sessions", {session_code}, app.ClassPolicy(children: 4u64, memory: 268435456u64, retire: app.Keep, room: app.Packed, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: {sessions})),',
    ])
    if include_sidecar:
        decls.extend([
            "        app.host(sidecar),",
            "        http.publish(sidecar_api),",
            "        app.limits(sidecar, 268435456u64),",
            '        app.placement(sidecar, "local-eu"),',
        ])

    return (
        "pub fn compose() -> app.App {\n"
        + "\n".join(setup)
        + '\n\n    app.new("golden", [\n'
        + "\n".join(decls)
        + "\n    ])\n}\n"
    )


def _package_manifest(name, version, grants, *, extra_dependencies=(), manifest_only=False):
    deps = [
        *extra_dependencies,
        '("std", Toolchain(package: "std", major: 1, authority: [])),',
        '("store", Toolchain(package: "store", major: 1, authority: [])),',
        '("runner", Toolchain(package: "runner", major: 1, authority: [])),',
    ]
    dep_lines = "\n".join(f"        {row}" for row in deps)
    grant_lines = "\n".join(f"        {row}," for row in grants)
    sources = "[]" if manifest_only else '[("main.hirsel", "main")]'
    return (
        "pkg_v1.Package(\n"
        f'    name: "{name}",\n'
        f'    version: "{version}",\n'
        '    min_hirsel: "0.6.0",\n'
        "    charge: ChargeV1,\n"
        f"    sources: {sources},\n"
        "    dependencies: [\n"
        f"{dep_lines}\n"
        "    ],\n"
        "    program: Some(Program(grants: Some([\n"
        f"{grant_lines}\n"
        "    ]))),\n"
        ")\n"
    )


def stage_golden_app(
    directory,
    *,
    hub_version="1.0.0",
    sidecar_version="1.0.0",
    item_version="1.0.0",
    include_sidecar=True,
    published_items=False,
    allow_fork=False,
    item_origin=None,
    extra_item_dependencies=(),
):
    """Stage the golden-path `app.hirsel` workspace and clean member `hirsel.hcfg` manifests."""
    root = Path(directory)
    root.mkdir(parents=True, exist_ok=True)
    members = ["hub"]
    if not published_items:
        members.append("item_worker")
    if include_sidecar:
        members.extend(["sidecar", "session_worker"])
    member_list = ", ".join(f'"{m}"' for m in members)
    (root / "hirsel.hcfg").write_text(f"pkg_v1.Workspace(members: [{member_list}])\n")
    (root / "app.hirsel").write_text(
        render_golden_app(
            include_sidecar=include_sidecar,
            published_items=published_items,
            allow_fork=allow_fork,
            item_origin=item_origin,
        )
    )

    hub_grants = [
        'Dir(".")',
        "Clock",
        "Random",
        "Tasks",
        "Stdin",
        "Stderr",
        f'Secret(parameter: "api_key", source: Sealed("{SECRET_NAME}"), policy: "mac")',
    ]
    sidecar_grants = ['Dir(".")', "Clock", "Random", "Tasks"]
    item_grants = ['Dir(".")', "Clock", "Random", "Tasks"]
    if not published_items:
        item_grants.extend([
            'Hub(parameter: "vendor", entry: "attest")',
            'Places(parameter: "sessions", class: "sessions")',
        ])

    specs = [
        ("hub", "local/golden_hub", hub_version, hub_grants, (), False),
        ("item_worker", "local/golden_item", item_version, item_grants, extra_item_dependencies, published_items),
    ]
    if include_sidecar:
        specs.extend([
            ("sidecar", "local/golden_sidecar", sidecar_version, sidecar_grants, (), False),
            ("session_worker", "local/golden_session_worker", "1.0.0", sidecar_grants, (), False),
        ])
    for rel, pkg_name, version, grants, extra_deps, manifest_only in specs:
        member_dir = root / rel
        member_dir.mkdir(exist_ok=True)
        (member_dir / "hirsel.hcfg").write_text(
            _package_manifest(
                pkg_name,
                version,
                grants,
                extra_dependencies=extra_deps,
                manifest_only=manifest_only,
            )
        )
        if not manifest_only:
            (member_dir / "main.hirsel").write_text("pub fn main() {}\n")
    return root / "app.hirsel"


def golden_deploy_args(
    hub_recipe,
    sidecar_recipe=None,
    item_recipe=None,
    session_recipe=None,
    *,
    include_sidecar=True,
    published_items=False,
):
    """Return keyed `--recipe` and operator `--set` flags for deploying the golden App."""
    args = [
        "--recipe", f"hub={hub_recipe}",
        "--set", "deploy.tenant.hub=golden",
        "--set", "deploy.trusted.hub=true",
    ]
    if include_sidecar:
        assert sidecar_recipe is not None
        args.extend([
            "--recipe", f"sidecar={sidecar_recipe}",
            "--set", "deploy.tenant.sidecar=golden",
            "--set", "deploy.trusted.sidecar=true",
        ])
    if not published_items:
        assert item_recipe is not None
        args.extend(["--recipe", f"item_worker={item_recipe}"])
        if include_sidecar:
            assert session_recipe is not None
            args.extend(["--recipe", f"session_worker={session_recipe}"])
    return args
