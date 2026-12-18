use super::*;
use crate::SecretGrant;

fn row(fields: &str) -> String {
    with_meaning(&"a".repeat(64), fields)
}

const REVIEWED_MEANING: &str = "10a3ac31a43a006e88a836b64328cd875026331f53333b1706708c3b6fa5eda4";
const ORDINARY_FIELDS: &str = "0 0 0 1 - inherit_narrowed 1 ikm kdf existing 0";

fn with_meaning(meaning: &str, fields: &str) -> String {
    let fields = format!("{meaning} {fields}");
    format!("{} {fields}\n", hex::encode(&digest(&fields)))
}

fn id(row: &str) -> [u8; 32] {
    hex::decode_lower_32(&row[..64]).unwrap()
}

fn inventory(mut rows: Vec<&str>) -> Inventory {
    rows.sort_unstable();
    Inventory::parse(rows.concat().leak()).unwrap()
}

fn held(table: &Inventory, text: &str) -> SecretPolicy {
    SecretPolicy::Protected(table.rights(text.split(' ')).unwrap())
}

fn input(policy: &SecretPolicy, source_len: usize) -> InputGrant<'_> {
    InputGrant {
        policy,
        source_len,
        payload: Payload::Bytes,
    }
}

#[test]
fn canonical_inventory_rejects_malformed_or_ambiguous_authority() {
    let one = with_meaning(REVIEWED_MEANING, ORDINARY_FIELDS);
    let other = row("4 0 32 2 - kdf_restricted 0");
    let mut reversed = [&one, &other];
    reversed.sort_unstable_by(|a, b| b.cmp(a));
    for malformed in [
        one.trim_end().to_owned(),
        one.replace('\n', "\r\n"),
        one.replace("ikm", "left"),
        one.repeat(2),
        format!("{}{}", reversed[0], reversed[1]),
        row("0 0 0 1 - inherit_narrowed 1 ikm kdf existing 00"),
        row("0 0 0 1 - inherit_narrowed 1 ikm kdf existing 0 extra"),
        row("0 0 0 1 - inherit_narrowed 2 a kdf existing 0 b kdf existing 0"),
        row("0 0 0 0 - exact_uses:3:16..32 2 a kdf existing 0 a kdf existing 0"),
        row("0 0 0 0 - exact_uses:3:16..32 5"),
        row("0 0 0 0 - exact_uses:32:16..32 1 a kdf existing 0"),
        row("4 0 32 2 public kdf_restricted 0"),
        row("2 0 64 0 - - 1 a unlisted existing 0"),
        row("2 0 64 0 key - 1 a mac operator-provisioned 0"),
        row("0 0 64 0 - exact:bad:role:cap:64..64 1 a root operator-provisioned 32"),
        row(&format!(
            "0 0 64 0 - exact:{}:role:cap:64..64 1 a root operator-provisioned 32",
            &one[..64]
        )),
    ] {
        assert!(Inventory::parse(malformed.leak()).is_none());
    }
    for name in ["sign(unlisted)", "seed(unlisted)", "kdf sign(unlisted)"] {
        assert!(SecretGrant::new("test", "env:TEST", name).is_none());
    }
}

#[test]
fn internal_restricted_output_has_no_operator_right() {
    let s = row("4 0 32 2 - kdf_restricted 0");
    let t = inventory(vec![&s]);
    let call = |mask, len, private| t.validate_invoke(&id(&s), &[], mask, len, private);
    let policy = call(0, 32, true).unwrap().policy.unwrap();
    assert_eq!(policy.text(), "kdf");
    assert!(
        t.rights([format!("{}:source:kdf", &s[..64]).as_str()].into_iter())
            .is_none()
    );
    assert!(call(0, 32, false).is_err());
    assert!(call(0, 31, true).is_err());
    assert!(call(128, 32, true).is_err());
    assert!(
        t.validate_invoke(&id(&s), &[input(&policy, 32)], 0, 32, true)
            .is_err()
    );
}

#[test]
fn ordinary_power_is_bound_to_the_reviewed_contract() {
    let reviewed = with_meaning(REVIEWED_MEANING, ORDINARY_FIELDS);
    assert!(kit().unwrap().contains(&id(&reviewed)));
    let approved = inventory(vec![&reviewed]);
    let parent = SecretPolicy::parse("kdf").unwrap();
    let invoke =
        |contract| approved.validate_invoke(&contract, &[input(&parent, 32)], 3, 32, false);
    assert!(invoke(id(&reviewed)).is_ok());
    // Each changed record has its own correctly recomputed ID.
    for changed in [
        row(ORDINARY_FIELDS),
        with_meaning(
            REVIEWED_MEANING,
            "0 0 0 1 - inherit_narrowed 1 ikm kdf existing 32",
        ),
        with_meaning(
            REVIEWED_MEANING,
            "0 0 0 0 - inherit_narrowed 1 ikm kdf existing 0",
        ),
    ] {
        assert_eq!(invoke(id(&changed)), Err(Denied));
        assert!(Inventory::parse(changed.leak()).is_none());
    }
}

#[test]
fn recorded_restriction_requires_the_reviewed_parent_and_only_issues_its_exact_child() {
    let root = with_meaning(REVIEWED_MEANING, ORDINARY_FIELDS);
    let fields = "0 0 32 1 - exact_uses:3:32..32 1 ikm kdf existing 0";
    let narrow = with_meaning(REVIEWED_MEANING, fields);
    let parent = SecretPolicy::parse("kdf").unwrap();
    let mac = SecretPolicy::parse("mac").unwrap();
    let original = inventory(vec![&root]);
    let extended = inventory(vec![&root, &narrow]);
    let invoke = |table: &Inventory, row: &str, policy: &SecretPolicy, uses: &str, len| {
        table.validate_invoke(
            &id(row),
            &[input(policy, 22)],
            requested_uses(uses.as_bytes())?,
            len,
            false,
        )
    };
    assert_eq!(invoke(&original, &narrow, &parent, "mac", 32), Err(Denied));
    let child = invoke(&extended, &narrow, &parent, "mac", 32).unwrap();
    assert_eq!(child.record, 1);
    assert_eq!(child.policy.as_ref(), Some(&mac));
    assert_eq!(invoke(&extended, &narrow, &mac, "mac", 32), Err(Denied));
    for (uses, len) in [
        ("mac", 31),
        ("mac", 33),
        ("kdf", 32),
        ("mac kdf", 32),
        ("verify", 32),
    ] {
        assert!(invoke(&extended, &narrow, &parent, uses, len).is_err());
        let approved = invoke(&original, &root, &parent, uses, len).unwrap();
        assert_eq!(invoke(&extended, &root, &parent, uses, len), Ok(approved));
    }
    assert!(Inventory::parse(narrow.clone().leak()).is_none());
    for changed in [
        row(fields),
        with_meaning(REVIEWED_MEANING, &fields.replace("ikm", "other")),
        with_meaning(REVIEWED_MEANING, &fields.replace("kdf", "mac")),
        with_meaning(
            REVIEWED_MEANING,
            &fields.replace("existing 0", "existing 32"),
        ),
        with_meaning(REVIEWED_MEANING, &fields.replace("32..32", "16..32")),
        with_meaning(REVIEWED_MEANING, &fields.replace("32", "15")),
        with_meaning(REVIEWED_MEANING, &fields.replace("32", "8161")),
        with_meaning(REVIEWED_MEANING, &fields.replace("3:", "32:")),
        with_meaning(REVIEWED_MEANING, &fields.replace("1 -", "1 public")),
        with_meaning(REVIEWED_MEANING, &fields.replace("1 -", "0 -")),
        with_meaning(
            REVIEWED_MEANING,
            &fields.replace("1 ikm", "2 other consume operator-provisioned 32 ikm"),
        ),
    ] {
        let mut rows = [root.as_str(), changed.as_str()];
        rows.sort();
        assert!(
            Inventory::parse(rows.concat().leak()).is_none(),
            "{changed}"
        );
    }
}

#[test]
fn variable_parent_preserves_derived_floor_nonce_and_use_rules() {
    let r = with_meaning(REVIEWED_MEANING, ORDINARY_FIELDS);
    let t = inventory(vec![&r]);
    let parent = SecretPolicy::parse("kdf").unwrap();
    let invoke = |uses: &str, len| {
        t.validate_invoke(
            &id(&r),
            &[input(&parent, 22)],
            requested_uses(uses.as_bytes())?,
            len,
            false,
        )
    };
    for (name, n) in [
        ("mac", 16),
        ("kdf", 8160),
        ("verify", 24),
        ("nonce(aes128-gcm)", 12),
        ("mac aead(aes256-gcm)", 32),
    ] {
        assert_eq!(
            invoke(name, n).unwrap().policy.unwrap(),
            SecretPolicy::parse(name).unwrap()
        );
    }
    for (name, n) in [
        ("mac", 12),
        ("mac", 15),
        ("kdf", 8161),
        ("nonce(aes128-gcm)", 16),
        ("wrap", 32),
        ("sign(ed25519)", 32),
        ("mac mac", 32),
        ("", 32),
        ("tls_send(a.test)", 32),
    ] {
        assert!(invoke(name, n).is_err());
    }
    for mask in [2, 4, 32, u64::MAX, 1 << 35] {
        assert!(
            t.validate_invoke(&id(&r), &[input(&parent, 22)], mask, 32, false)
                .is_err()
        );
    }
}

#[test]
fn ordered_roles_bind_meaning_and_output_powers() {
    let r = row(
        "0 0 32 0 - exact_uses:3:32..32 2 left consume operator-provisioned 16 right mix operator-provisioned 24",
    );
    let broadened = row(
        "0 0 32 0 - exact_uses:131:32..32 2 left consume operator-provisioned 16 right mix operator-provisioned 24",
    );
    let t = inventory(vec![&r, &broadened]);
    let a = held(&t, &format!("{}:left:consume", &r[..64]));
    let b = held(&t, &format!("{}:right:mix", &r[..64]));
    let stale = held(&t, &format!("{}:right:mix", &broadened[..64]));
    let inputs = [input(&a, 16), input(&b, 24)];
    let check =
        |grants: &[InputGrant<'_>], mask| t.validate_invoke(&id(&r), grants, mask, 32, false);
    assert_eq!(check(&inputs, 3).unwrap().policy.unwrap().text(), "mac");
    assert!(check(&inputs, 131).is_err());
    assert!(check(&inputs[..1], 3).is_err());
    for wrong in [
        [input(&b, 16), input(&a, 24)],
        [input(&a, 16), input(&a, 24)],
        [input(&a, 16), input(&stale, 24)],
        [input(&a, 16), input(&b, 23)],
    ] {
        assert!(check(&wrong, 3).is_err());
    }
    assert!(
        t.validate_invoke(&id(&broadened), &inputs, 131, 32, false)
            .is_err()
    );
    assert!(a.intersect(&b).is_none());
    assert!(!a.fits(16));
}

#[test]
fn expansion_signing_and_readback_are_independent_grants() {
    let sign = row("1 32 64 0 signature - 1 signer sign operator-provisioned 64");
    let read = row("2 0 32 0 public_key - 1 signer public_key operator-provisioned 64");
    let signing = format!("{}:signer:sign", &sign[..64]);
    let reading = format!("{}:signer:public_key", &read[..64]);
    let expand = row(&format!(
        "0 0 64 0 - exact:{signing}:64..64 1 seed expand_seed operator-provisioned 32"
    ));
    let t = inventory(vec![&sign, &read, &expand]);
    let seed = held(&t, &format!("{}:seed:expand_seed", &expand[..64]));
    let signer = held(&t, &signing);
    let reader = held(&t, &reading);
    for policy in [&seed, &signer, &reader] {
        assert!(SecretGrant::with_policy("key", "env:KEY", policy.clone()).is_ok());
        assert!(!policy.fits(policy.exact_len().unwrap()));
    }
    let run = |op: &str, p: &SecretPolicy, len| {
        t.validate_invoke(
            &id(op),
            &[input(p, p.exact_len().unwrap() as usize)],
            0,
            len,
            false,
        )
    };
    let child = run(&expand, &seed, 64).unwrap().policy.unwrap();
    assert_eq!(child, signer);
    assert_eq!(child.text(), signing);
    assert!(run(&sign, &child, 64).unwrap().policy.is_none());
    assert!(run(&read, &reader, 32).unwrap().policy.is_none());
    for (op, holder, len) in [
        (&sign, &seed, 64),
        (&read, &child, 32),
        (&expand, &child, 64),
        (&sign, &reader, 64),
        (&expand, &reader, 64),
        (&read, &seed, 32),
    ] {
        assert!(run(op, holder, len).is_err());
    }
    assert!(
        t.validate_invoke(&id(&expand), &[input(&seed, 32)], 3, 64, false)
            .is_err()
    );
    let mut tokens = [signing, reading];
    tokens.sort();
    let both = held(&t, &tokens.join(" "));
    assert_eq!(both.intersect(&child), Some(child.clone()));
    assert!(child.within(&both));
    assert!(!both.within(&child));
    assert!(child.intersect(&reader).is_none());
}

#[test]
fn explicit_transitions_cannot_be_forged_or_relabelled() {
    let sink = row("2 0 16 0 tag - 1 key authenticate child-only 24");
    let other = row("2 0 16 0 check - 1 key check operator-provisioned 24");
    let mut dst = [
        format!("{}:key:authenticate", &sink[..64]),
        format!("{}:key:check", &other[..64]),
    ];
    dst.sort();
    let source = row(&format!(
        "0 0 24 0 - exact:{}:24..24,exact:{}:24..24 1 seed issue operator-provisioned 32",
        dst[0], dst[1]
    ));
    let t = inventory(vec![&sink, &other, &source]);
    let root = held(&t, &format!("{}:seed:issue", &source[..64]));
    let child = t
        .validate_invoke(&id(&source), &[input(&root, 32)], 0, 24, false)
        .unwrap()
        .policy
        .unwrap();
    assert_eq!(child.text(), dst.join(" "));
    assert!(!child.grantable());
    assert!(SecretGrant::with_policy("key", "env:KEY", child.clone()).is_err());
    assert!(
        t.validate_invoke(&id(&sink), &[input(&child, 24)], 0, 16, false)
            .is_ok()
    );
    assert!(
        t.validate_invoke(&id(&other), &[input(&child, 24)], 0, 16, false)
            .is_ok()
    );
    assert!(
        t.parse_rights(&format!("{}:key:check", &sink[..64]))
            .is_none()
    );
    assert!(t.parse_rights(&format!("{} {}", dst[1], dst[0])).is_none());
    assert!(t.parse_rights(&format!("{} {}", dst[0], dst[0])).is_none());
    assert!(root.intersect(&child).is_none());
}

#[test]
fn combined_result_has_one_reviewed_split_and_nominal_payload() {
    let layout = "a".repeat(64);
    let update = row(&format!(
        "6 0 4 0 status:1 - 1 pair replace child-only@{layout}.1.2 3"
    ));
    let child = format!("{}:pair:replace", &update[..64]);
    let create = |width: &str, range: &str| {
        row(&format!(
            "5 0 4 0 status:{width} exact:{child}:{range} 2 left mix operator-provisioned 1 right mix operator-provisioned 2"
        ))
    };
    let combined = create("1", "3..3");
    let t = inventory(vec![&update, &combined]);
    let left = held(&t, &format!("{}:left:mix", &combined[..64]));
    let right = held(&t, &format!("{}:right:mix", &combined[..64]));
    let grants = [input(&left, 1), input(&right, 2)];
    let out = t
        .validate_invoke(&id(&combined), &grants, 0, 4, false)
        .unwrap();
    let pair = Payload::Pair {
        layout: [0xaa; 32],
        first: 1,
        second: 2,
    };
    assert_eq!((out.payload, out.public_len), (pair, 1));
    let policy = out.policy.unwrap();
    let update_pair = |payload| {
        t.validate_invoke(
            &id(&update),
            &[InputGrant {
                payload,
                ..input(&policy, 3)
            }],
            0,
            4,
            false,
        )
    };
    assert_eq!(update_pair(pair).unwrap().public_len, 1);
    for payload in [
        Payload::Pair {
            layout: [0xff; 32],
            first: 1,
            second: 2,
        },
        Payload::Pair {
            layout: [0xaa; 32],
            first: 2,
            second: 1,
        },
    ] {
        assert_eq!(update_pair(payload), Err(Denied));
    }
    assert_eq!(policy.text(), child);
    assert!(!policy.grantable());
    assert_eq!(
        t.validate_invoke(&id(&update), &[input(&policy, 3)], 0, 4, false),
        Err(Denied)
    );
    for malformed in [
        create("0", "3..3"),
        create("2", "3..3"),
        create("1", "2..3"),
        create("01", "3..3"),
    ] {
        let mut rows = [&malformed, &update];
        rows.sort();
        assert!(Inventory::parse(format!("{}{}", rows[0], rows[1]).leak()).is_none());
    }
}
