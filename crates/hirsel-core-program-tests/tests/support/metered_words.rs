pub(super) const SOURCE: &str = r#"
fn twice(x: u64) -> u64 noalloc { int.wrapping_add(x, x) }
fn mix_word(acc: u64, x: u64) -> u64 noalloc {
    twice(int.rotate_left(int.wrapping_add(acc, twice(x)), 1))
}
fn mix_four(mut out: Inline[u64, 4], a: u64, b: u64, c: u64, d: u64) noalloc {
    out[0] = mix_word(out[0], a)
    out[1] = mix_word(out[1], b)
    out[2] = mix_word(out[2], c)
    out[3] = mix_word(out[3], d)
}
fn mix_words(mut out: Inline[u64, 4], raw: Bytes, end: u64) noalloc {
    let mut at = 0u64
    while end - at >= 32 {
        mix_four(mut out, list.word_le(raw, at), list.word_le(raw, at + 8),
            list.word_le(raw, at + 16), list.word_le(raw, at + 24))
        at += 32
    }
}
"#;

pub(super) const CHECK: &str = r#"
    // Four loads, a call, four seven-step updates and the backedge.
    // The final store is visible even if the backedge itself is refused.
    uint64_t words[] = {1, 2, 3, 4, 5, 6, 7, 8};
    Buffer input = {(uint8_t *)words, sizeof words, sizeof words};
    for (unsigned budget = 0; budget <= 69; ++budget) {
        uint64_t lanes[4] = {0};
        assert(hirsel_core_step_enter(ctx, slot, budget));
        assert(MIX_WORDS(ctx, lanes, &input, 64, 0) == (budget < 68));
        if (budget < 68) {
            assert(hirsel_core_step_catch(ctx).caught);
        } else {
            assert(hirsel_core_step_remaining(ctx) == budget - 68);
            hirsel_core_step_leave(ctx);
        }
        for (unsigned i = 0; i < 4; ++i) {
            unsigned first = 12 + 7 * i;
            uint64_t expected = budget < first ? 0 : 8 * words[i];
            if (budget >= first + 34) expected = 4 * expected + 8 * words[i + 4];
            assert(lanes[i] == expected);
        }
    }
"#;
