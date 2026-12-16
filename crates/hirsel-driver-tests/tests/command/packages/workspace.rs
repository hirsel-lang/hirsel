use crate::PackageLaw;

fn workspace_members(law: &PackageLaw, members: &[&str]) {
    let listed: Vec<String> = members.iter().map(|member| format!("{member:?}")).collect();
    law.write(
        "ws/hirsel.hcfg",
        format!("pkg_v1.Workspace(members: [{}])\n", listed.join(", ")),
    );
    for (n, member) in members.iter().enumerate() {
        law.manifest(
            &format!("ws/{member}"),
            &format!("local/{member}"),
            "1.0.0",
            r#"sources: [("main.hirsel", "main")], dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],"#,
        );
        let main = if *member == "bad" {
            "pub fn main() -> Result[(), Exit] { true }\n".to_owned()
        } else {
            format!(
                "pub type Row: codec {{ value: u64, tag: u{} }}\n\
                 pub fn main() -> Result[(), Exit] {{\n    \
                 let mut out: Bytes = list.new()\n    \
                 let c: std.codec.Codec[Row] = std.codec.of()\n    \
                 result.unwrap(std.codec.encode(c, mut out, Row(value: {n}, tag: 1)))\n    \
                 if out[0] == {n} {{ Ok(()) }} else {{ Error(Exit(status: 1)) }}\n}}\n",
                8 << n
            )
        };
        law.write(&format!("ws/{member}/main.hirsel"), main);
    }
    PackageLaw::pass(law.run(&["lock", "ws"]));
}

fn cold(law: &PackageLaw, args: &[&str], jobs: &str) -> (Option<i32>, String, String) {
    for store in ["code-store", "cache"] {
        let _ = std::fs::remove_dir_all(law.path(store));
    }
    let mut command = law.command(args, "packages");
    command.env("HIRSEL_JOBS", jobs);
    PackageLaw::output(command)
}

#[test]
fn workspace_members_build_the_bytes_each_builds_alone() {
    let law = PackageLaw::new();
    let members = ["a", "b", "c"];
    workspace_members(&law, &members);
    PackageLaw::pass(cold(&law, &["build", "--workspace", "ws"], "4"));
    let together: Vec<Vec<u8>> = members
        .iter()
        .map(|member| std::fs::read(law.path(&format!("ws/{member}/program"))).unwrap())
        .collect();
    for (member, together) in members.iter().zip(together) {
        let directory = format!("ws/{member}");
        let program = format!("{directory}/program");
        std::fs::remove_file(law.path(&program)).unwrap();
        PackageLaw::pass(cold(&law, &["build", &directory, "-o", &program], "1"));
        assert!(
            std::fs::read(law.path(&program)).unwrap() == together,
            "{member}: the workspace's executable is not the one it builds alone"
        );
        match hirsel_core_driver::host::HOST_TARGET.os() {
            hirsel_core_layout::Os::Linux => {}
            hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => continue,
        }
        let image = std::fs::read(law.path(&program)).unwrap();
        assert!(image.starts_with(b"\x7fELF"), "{member}: not an ELF image");
        let debug: Vec<_> = std::fs::read_dir(law.path(&format!("{directory}/.hirsel-debug")))
            .unwrap_or_else(|error| panic!("{member}: no .hirsel-debug: {error}"))
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert!(
            matches!(&debug[..], [name] if name.len() == 70
                && name.ends_with(".debug")
                && name[..64].bytes().all(|b| b.is_ascii_hexdigit())),
            "{member}: {debug:?}"
        );
    }
}

#[test]
fn a_workspace_member_that_fails_check_fails_alone_and_the_rest_build() {
    let law = PackageLaw::new();
    let members = ["a", "bad", "c"];
    workspace_members(&law, &members);
    let (status, stdout, stderr) = cold(&law, &["build", "--workspace", "ws"], "4");
    let (mut out, mut err, mut failed) = (String::new(), String::new(), None);
    for member in members {
        let directory = format!("ws/{member}");
        let program = format!("{directory}/program");
        let alone = cold(&law, &["build", &directory, "-o", &program], "1");
        out += &format!("== {member}\n{}", alone.1);
        err += &alone.2;
        if alone.0 != Some(0) {
            failed = Some((member, alone.0.unwrap()));
        }
    }
    let (member, code) = failed.expect("bad fails alone");
    assert_eq!(member, "bad");
    err += &format!("hirsel: members that failed: bad (exit {code})\n");
    assert_eq!((status, stdout, stderr), (Some(code), out, err));
}

#[test]
fn pack_checks_only_target_member_production_closure() {
    let law = PackageLaw::new();
    law.write(
        "work/hirsel.hcfg",
        "pkg_v1.Workspace(members: [\"member_a\", \"member_b\", \"member_c\", \"member_d\"])\n",
    );
    law.library(
        "work/member_a",
        "fixture.test/member_a",
        "1.0.0",
        "pub fn ok() -> u64 { 42 }\n",
        "dependencies: [(\"std\", Toolchain(package: \"std\", major: 1, authority: []))],",
    );
    law.library(
        "work/member_b",
        "fixture.test/member_b",
        "1.0.0",
        "pub fn broken() -> u64 { true }\n",
        "",
    );
    law.library(
        "work/member_c",
        "fixture.test/member_c",
        "1.0.0",
        "pub fn uses_b() -> u64 { member_b.broken() }\n",
        "dependencies: [(\"member_b\", Path(package: \"fixture.test/member_b\", major: 1, path: \"../member_b\", authority: []))],",
    );
    law.library(
        "work/member_d",
        "fixture.test/member_d",
        "1.0.0",
        "pub fn broken_dependent() -> u64 { true }\n",
        "dependencies: [(\"member_a\", Path(package: \"fixture.test/member_a\", major: 1, path: \"../member_a\", authority: []))],",
    );

    PackageLaw::pass(law.run(&["lock", "work"]));
    assert!(law.path("work/hirsel.lock").is_file());

    let packed = PackageLaw::pass(law.run(&[
        "pack",
        "work/member_a",
        "--locked",
        "--offline",
        "--output",
        "member_a.hpkg",
    ]));
    assert!(
        packed.starts_with("fixture.test/member_a@1 1.0.0 "),
        "{packed}"
    );
    let archive =
        hirsel_pkg::package_content::PackageArchive::open(&law.path("member_a.hpkg"), true)
            .expect("member_a.hpkg should decode as a valid archive");
    assert_eq!(
        archive.entries[&archive.head].content.id.to_string(),
        "fixture.test/member_a@1"
    );

    for (member, out) in [("member_b", "member_b.hpkg"), ("member_c", "member_c.hpkg")] {
        let (status, stdout, stderr) = law.run(&[
            "pack",
            &format!("work/{member}"),
            "--locked",
            "--offline",
            "--output",
            out,
        ]);
        assert_eq!(status, Some(2), "{member}: {stdout}\n{stderr}");
        assert!(stdout.is_empty(), "{member}: {stdout}");
        assert!(
            stderr.contains("member_b.hirsel") && stderr.contains("bool") && stderr.contains("u64"),
            "{member}: {stderr}"
        );
        assert!(
            stderr.ends_with(&format!(
                "hirsel: pack: work/{member}/hirsel.hcfg does not check; nothing was written\n"
            )),
            "{member}: {stderr}"
        );
        assert!(!law.path(out).exists(), "{out} must not be written");
    }
}
