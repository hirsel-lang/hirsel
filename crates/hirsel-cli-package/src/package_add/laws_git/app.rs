use super::*;
#[test]
fn app_snapshot_reopens_offline() {
    use crate::apps::{self, Floor, Previous};
    use hirsel_core_driver::app::{
        Command, Evaluator, Selection,
        distribution::{AppRoot, Lineage, ReleaseStatement},
    };
    use hirsel_pkg::{origin::Origin, package_manifest::GitSource, package_store::Transport};
    use hirsel_pkg_registry::package_sources::PackageSources;
    use std::fs;
    hirsel_core_eval::validate::install();
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    let tree = Tree::default()
        .file(
            "example/hirsel.hcfg",
            r#"pkg_v1.Workspace(members: ["api", "jobs"])"#,
        )
        .file(
            "example/app.hirsel",
            r#"pub fn compose() -> app.App {
    let a = app.place("api", "api")
    let b = app.place("jobs", "jobs")
    app.new("notes", [app.host(a), app.host(b), http.publish(http.site(app.origin("web"), a))])
}"#,
        );
    let mut tree = tree;
    for (key, name) in [("api", "pkg.example/ada/api"), ("jobs", "local/jobs")] {
        tree=tree.file(&format!("example/{key}/hirsel.hcfg"),format!(r#"pkg_v1.Package(name: "{name}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([]))))"#))
            .file(&format!("example/{key}/main.hirsel"),"pub fn main() -> Result[(), ()] { Ok(()) }");
    }
    let mut objects = Objects::default();
    let rev = objects.commit(&tree, None, 100, "App");
    let linked = objects.commit(&tree.clone().link("example/foo", "bar"), None, 101, "link");
    let repo = dir.join("repo");
    for (id, (kind, content)) in objects.0 {
        let path = repo.join(".git/objects").join(&id[..2]);
        fs::create_dir_all(&path).unwrap();
        let mut bytes = format!("{} {}\0", kind.name(), content.len()).into_bytes();
        bytes.extend_from_slice(&content);
        fs::write(
            path.join(&id[2..]),
            miniz_oxide::deflate::compress_to_vec_zlib(&bytes, 6),
        )
        .unwrap();
    }
    let mut git = GitSource {
        url: format!("file://{}", repo.display()),
        rev,
        dir: Some("example".into()),
        reference: None,
    };
    let store =
        PackageSources::with_transport(Some(dir.join("cache")), Transport::offline()).unwrap();
    let mut evaluator =
        Evaluator::new(hirsel_compiler_id::IDENTITY, &dir.join("compiler")).unwrap();
    let src = dir.join("src");
    hirsel_pkg_registry::package_git::visit_app(&store, &git, |p, b| {
        let p = src.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b).unwrap();
        Ok(())
    })
    .unwrap();
    let original = apps::capture(&mut evaluator, &src, store.clone()).unwrap();
    let pin = original.root();
    assert_eq!(
        apps::snapshot(&mut evaluator, &store, &git, AppRoot([0; 32]))
            .unwrap_err()
            .to_string(),
        "Git App root mismatch"
    );
    let bytes = apps::snapshot(&mut evaluator, &store, &git, pin).unwrap();
    git.rev = linked;
    assert!(
        apps::snapshot(&mut evaluator, &store, &git, pin)
            .unwrap_err()
            .to_string()
            .contains("link or submodule")
    );
    fs::remove_dir_all(&src).unwrap();
    fs::remove_dir_all(repo).unwrap();
    let path = dir.join("release.hpkg");
    fs::write(&path, bytes).unwrap();
    let deploy = Selection {
        command: Command::Deploy,
        offline: true,
        ..Default::default()
    };
    let raw = format!("sha256:{}", hirsel_core_ids::hex::encode(&pin.0));
    let mut resolved = apps::resolve(
        &mut evaluator,
        path.to_str().unwrap(),
        Some(&raw),
        &deploy,
        Some(&dir.join("empty")),
        true,
    )
    .unwrap();
    assert_eq!(resolved.app.content.members(), original.members());
    assert_eq!(resolved.app.plan.release.roots, ["api", "jobs"]);
    let settings = ["deploy.origin.web=One.example".into()];
    let (sites, report) = resolved
        .review("personal", false, None, None, &settings)
        .unwrap();
    assert_eq!(report["bindings"][0], "deploy.origin.web=one.example");
    assert_eq!(
        resolved
            .review("personal", true, None, None, &settings)
            .unwrap_err(),
        "installation update requires authenticated lineage"
    );
    let mut statement = ReleaseStatement {
        lineage: Lineage {
            origin: Origin::parse("https://pkg.example").unwrap(),
            scope: "pkg.example/ada".into(),
            genesis: [1; 32],
        },
        scoped_name: "pkg.example/ada/notes".into(),
        version: "1.0.0".into(),
        root: pin,
        declarations: original.declarations(),
        requirements: original.requirements().clone(),
    };
    let mut prior = Previous {
        repair: false,
        revision: [2; 32],
        id: [3; 16],
        floor: Some(Floor::from_release(&statement).unwrap()),
        bindings: sites.encode(),
        members: vec!["api".into(), "jobs".into()],
    };
    resolved.app.release = Some(statement.clone());
    assert!(
        resolved
            .review("personal", true, Some(&prior), None, &[])
            .is_err()
    );
    assert!(
        resolved
            .review_retirement("personal", &prior, None, &[])
            .is_err()
    );
    let members = std::mem::take(&mut prior.members);
    resolved
        .review_retirement("personal", &prior, Some(prior.revision), &[])
        .unwrap();
    assert!(
        resolved
            .review_retirement("personal", &prior, Some([4; 32]), &[])
            .is_err()
    );
    assert!(
        resolved
            .review_retirement(
                "personal",
                &prior,
                None,
                &["deploy.origin.web=other.example".into()]
            )
            .is_err()
    );
    prior.repair = true;
    assert!(
        resolved
            .review_retirement("personal", &prior, None, &[])
            .is_err()
    );
    prior.members = members;
    resolved
        .review("personal", true, Some(&prior), None, &[])
        .unwrap();
    resolved.app.release.as_mut().unwrap().version = "1.0.0+replacement".into();
    assert!(
        resolved
            .review("personal", true, Some(&prior), None, &[])
            .is_err()
    );
    prior.repair = false;
    statement.version = "2.0.0".into();
    resolved.app.release = Some(statement);
    let members = std::mem::take(&mut prior.members);
    assert!(
        resolved
            .review_retirement("personal", &prior, None, &[])
            .is_err()
    );
    prior.members = members;
    let update = |guard| resolved.review("personal", true, Some(&prior), Some(guard), &[]);
    assert_eq!(update([0; 32]).unwrap_err(), "App predecessor conflict");
    let (inherited, report) = update([2; 32]).unwrap();
    assert_eq!(inherited.encode(), sites.encode());
    assert_eq!(report["carried"][0], "web");
    assert_eq!(report["installation"], "03".repeat(16));
}
