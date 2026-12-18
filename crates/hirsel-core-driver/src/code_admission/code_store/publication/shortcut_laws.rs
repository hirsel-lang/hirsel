use super::*;
use hirsel_code_admission::{VerifyCore, prepared as index};
use hirsel_core_ir::decode::DecodeBudget;
use hirsel_core_ir::normal::MemberAbi;
use hirsel_pkg::installed::registration::{PreparedSelection, Registration};

pub(super) fn check() {
    for [requirement, missing, expected] in examples::<4, 3>("tests/shortcut_examples", 3) {
        let missing: bool = missing.parse().unwrap();
        assert_eq!(missing, expected == "Missing");
        let expected = if missing { "" } else { expected.as_str() };
        let mut fixture = Fixture::new("entry");
        let leaf = fixture.body("leaf", "()", "", "return");
        let target = fixture.group(&[(leaf, vec![])], 0);
        let group = fixture.recipe.groups[0];
        let entry = fixture.body(
            "entry",
            "()",
            "inst n1 = app@1/main/leaf [] []\nfn f1 = n1 g0 extern\n",
            "call f1 g0 ()\nreturn",
        );
        fixture.recipe.exports[0].address =
            fixture.group(&[(entry, vec![Binding::External(target)])], 0);
        // Both functions have the same literal () -> () signature.
        let signature = fixture.recipe.exports[0].signature;
        let abi = MemberAbi {
            identity: identity("leaf"),
            signature,
            slots: vec![],
            pack_export: false,
            has_pack_exports: false,
            function_count: 1,
            has_error_desc: false,
            export_decl: None,
        };
        let member = index::Member {
            has_entry_params: false,
            descriptors: vec![],
            layout: signature,
            drops: vec![],
            sources: vec![],
            sites: signature,
            requirements: vec![requirement.parse().unwrap()],
            metering: signature,
            debits: index::Debits {
                members: 2,
                slots: 2,
                bytes: 1024,
                depth: 6,
            },
            convention: signature,
            summary: hirsel_core_ir::step_contexts::Summary { launches: false },
            constants: vec![],
            bindings: Some(vec![]),
            abi: abi.encode(),
        };
        let compiler = COMPILER.0;
        let image = ContentHash([77; 32]);
        let package = hirsel_core_ids::PackageId::v1("app");
        let mut groups = vec![index::GroupRow {
            hash: group.hash,
            len: group.len,
            members: vec![leaf.body.hash],
            projection: vec![group.hash],
        }];
        let absent = ContentHash([99; 32]);
        if missing {
            // A covered projection still requires its groups from the
            // candidate. Missing wins over the installed engine error.
            groups[0].projection.push(absent);
            groups.push(index::GroupRow {
                hash: absent,
                len: group.len,
                members: vec![leaf.body.hash],
                projection: vec![absent],
            });
        }
        let raw = index::encode(
            image,
            compiler,
            TARGET,
            &[index::Supplier {
                package: package.clone(),
                toolchain: false,
            }],
            vec![index::MemberRow {
                body: leaf.body.hash,
                body_len: leaf.body.len,
                annex: leaf.annex.hash,
                annex_len: leaf.annex.len,
                supplier: Some(&package),
                record: member,
            }],
            groups,
        )
        .unwrap();
        let digest = index::digest(compiler, TARGET, &raw);
        fixture.recipe.prepared.push(digest);
        let prefix = tempfile::tempdir().unwrap();
        let path = index::path(prefix.path(), digest);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, raw).unwrap();
        let mut registration = Registration::default();
        registration.select(
            TARGET,
            PreparedSelection {
                directory: "checked".into(),
                image,
                record: digest,
            },
        );
        registration.write(prefix.path()).unwrap();
        let budget = DecodeBudget::fixture();
        let debit = budget.debit();
        let lib =
            index::PreparedIndex::read(&path, compiler, TARGET, digest, image, &debit).unwrap();
        let result = hirsel_code_admission::verify_release(
            Recipe::hash(&fixture.recipe.encode()),
            &fixture.recipe,
            fixture.objects.keys().copied(),
            &debit,
            &NativeSemantics,
            VerifyCore::Admission,
            Some(index::PreparedEvidence(&[lib])),
            |kind, object, _| {
                Ok(fixture.objects[&ObjectKey {
                    kind,
                    hash: object.hash,
                }]
                    .clone())
            },
            |_, _| Ok(()),
        );
        match result.err() {
            None => assert!(expected.is_empty() && !missing),
            Some(AdmissionError::Missing(pin)) if missing => assert_eq!(pin, absent),
            Some(AdmissionError::Binding(reason)) if !missing => assert_eq!(reason, expected),
            Some(other) => panic!("unexpected prepared refusal: {other:?}"),
        }
        let worker = prefix.path().join("bin/hirsel");
        fs::create_dir_all(worker.parent().unwrap()).unwrap();
        fs::write(&worker, []).unwrap();
        let grant = hirsel_compiler::grant::Designation::new(
            worker,
            hirsel_compiler::GrantSettings::read(None, &[], 2 << 30).unwrap(),
        );
        let provider: hirsel_core_eval::CompilerGrant =
            std::sync::Arc::new(move |op, input, _, _| {
                assert_eq!(op, hirsel_core_ir::HostOp::CheckLibrary);
                grant.check(input)
            });
        fixture_with_grant(
            &fixture,
            "tests/shortcut",
            &format!(
                "fn missing_projection() -> bool {{ {missing} }}\nfn compiler_pin() -> String {{ \"{compiler}\" }}\nfn expected() -> String {{ {expected:?} }}\nfn leaf_hash() -> Inline[u8, 32] {{ {:?} }}",
                leaf.body.hash.0
            ),
            Some(provider),
        );
    }
}
