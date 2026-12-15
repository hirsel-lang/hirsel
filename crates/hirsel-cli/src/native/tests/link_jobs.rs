use super::{PackageLaw, overlapping_tests};
use std::os::unix::fs::{PermissionsExt, symlink};

#[test]
fn grouped_tests_share_linker_jobs() {
    match hirsel_core_driver::host::HOST_TARGET.object_format() {
        hirsel_core_layout::ObjectFormat::Elf => {}
        hirsel_core_layout::ObjectFormat::MachO => return,
    }
    let clang = hirsel_driver_fixtures::test_cc();
    for (jobs, link_only) in [(1, true), (1, false), (2, true), (2, false)] {
        let law = overlapping_tests(8, 4, "f");
        symlink(clang.parent().unwrap(), law.path("tools")).unwrap();
        let cc =
            hirsel_driver_fixtures::appending_driver(law.dir.path(), "clang", r#"-B"${0%/*}""#);
        law.write(
            "ld.lld",
            r#"#!/bin/sh
set -eu
dir=${0%/*}
for arg do
    case "$arg" in --threads=*) threads=${arg#--threads=};; esac
done
echo "$threads" >> "$dir/events"
"$dir/tools/ld.lld" "$@"
echo "-$threads" >> "$dir/events""#,
        );
        std::fs::set_permissions(law.path("ld.lld"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
        let count = jobs.to_string();
        let mut args = vec![
            "test",
            "app",
            "--backend",
            "cranelift",
            // Give each law a full ELF link instead of sharing a slab host.
            "--debug-lines",
            "on",
            "--json",
            "--cc",
            cc.to_str().unwrap(),
            "-j",
            &count,
        ];
        if link_only {
            args.push("--link-only");
        }
        let names = (0..4)
            .map(|i| format!("local/app@1/main/law_{i:03}"))
            .collect::<Vec<_>>();
        for name in &names {
            args.extend(["--exact", name]);
        }
        let mut command = law.command(&args, "packages");
        command
            .env("HIRSEL_JOBS", "4")
            .env("HIRSEL_NO_RESIDENT", "1");
        let stdout = PackageLaw::pass(PackageLaw::output(command));
        let report = serde_json::from_str::<serde_json::Value>(&stdout).unwrap();
        let rows = report["result"]["tests"].as_array().unwrap();
        assert_eq!(rows.len(), names.len(), "{report}");
        for (row, name) in rows.iter().zip(&names) {
            assert_eq!(row["definition"], *name);
            assert_eq!(
                row[if link_only { "linked" } else { "passed" }],
                true,
                "{row}"
            );
        }
        let events = std::fs::read_to_string(law.path("events")).unwrap();
        let mut active = 0;
        let mut links = 0;
        for line in events.lines() {
            let change = line.parse::<i32>().unwrap();
            assert_ne!(change, 0);
            links += usize::from(change > 0);
            active += change;
            assert!((0..=jobs).contains(&active), "{args:?}\n{events}");
        }
        assert_eq!(active, 0);
        assert!(links >= names.len(), "{events}");
    }
}
