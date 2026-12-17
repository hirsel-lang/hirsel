#[test]
fn prog_7_expected_tokens_and_names_include_the_compared_facts() {
    for (source, declared, required) in [
        ("fn f(x u64) {}", "u64", ":"),
        ("fn if() {}", "if", "non-keyword identifier"),
        (
            "@compact(u8) type T {}",
            "u8",
            "u16, u32 or u64 compact width",
        ),
        (
            "@bad",
            "bad",
            "test, compact, codec_value, private_kernel or validate",
        ),
        (
            "type T = A(x: u64, u64) | B",
            "positional payload",
            "labelled payload",
        ),
    ] {
        let p = parse(source, ParseMode::Source);
        let d = &p.diagnostics[0];
        assert_eq!(d.declared.as_deref(), Some(declared));
        assert_eq!(d.required.as_deref(), Some(required));
        let json = serde_json::to_value(d).unwrap();
        assert_eq!(json["declared"], declared);
        assert_eq!(json["required"], required);
    }
    let d = &lex("$").diagnostics[0];
    assert!(
        d.declared.is_none() && d.required.is_none(),
        "source validity compares no declaration"
    );
}

#[test]
fn derived_inline_reservations_follow_the_type_arguments() {
    let source = "type Cell: codec { a: u16, b: u8 }
type Words: codec { xs: Inline[u32, 3] }
type Rows: codec { xs: Inline[Cell, 5u64] }
type Grid: codec { xs: Inline[Inline[u8, 4], 2] }
type Empty: codec { tag: u16, xs: Inline[u64, 0] }
type Split: codec { xs: Inline[
    Inline[
        u8,
        4u64,
    ],
    2,
] }
type Comment: codec { xs: Inline[u16, 3 // count, in elements
] }
";
    let mut symbols = Symbols::default();
    let mode = ParseMode::Source;
    let parsed = crate::parse(source, mode, &mut symbols);
    let output = derive(
        parsed,
        mode,
        &mut symbols,
        &Derive {
            codec: "codec.".into(),
            package: "app".into(),
            path: "app.main".into(),
        },
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert_eq!(output.resource_refusal, None);
    let hints: Vec<_> = output
        .syntax
        .items()
        .filter_map(|item| {
            let tokens =
                &item.tree.tokens[item.range.tokens.start as usize..item.range.tokens.end as usize];
            let text = |t: &Token| &item.text[t.span.start as usize..t.span.end as usize];
            let call = tokens.windows(3).find(|w| text(&w[0]) == "reserve_hint")?;
            Some((
                item.tree
                    .token_text(item.text, item.tree.node(item.root).token.unwrap()),
                text(&call[2]),
            ))
        })
        .collect();
    assert_eq!(
        hints,
        [
            ("Cell$encode", "3u64"),
            ("Words$encode", "12u64"),
            ("Rows$encode", "15u64"),
            ("Grid$encode", "8u64"),
            ("Empty$encode", "2u64"),
            ("Split$encode", "8u64"),
            ("Comment$encode", "6u64"),
        ]
    );
}

#[test]
fn derived_inline_literal_errors_point_to_the_authored_count() {
    for (count, rule, token) in [
        ("-1", "LANG-5", "-"),
        ("3u65", "LANG-3", "3u65"),
        ("1 + 2", "LANG-5", "+"),
    ] {
        let source = format!("type Row: codec {{ xs: Inline[u8, {count}] }}");
        let p = parse(&source, ParseMode::Source);
        let d = &p.diagnostics[0];
        let start = source.find(token).unwrap() as u32;
        assert_eq!(
            (&*d.rule, d.primary),
            (
                rule,
                Span {
                    start,
                    end: start + token.len() as u32
                }
            ),
            "{count}"
        );
    }
}
