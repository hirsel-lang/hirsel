// Seeded corpus generator for the git-line-diff workload.
// Emits four binary pair files (short.bin, source.bin, large.bin, repeats.bin)
// whose line-length, blank-line, indentation and duplicate-line distributions
// match source code, plus edge cases and high-repetition inputs.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    uint64_t state;
} Rng;

static uint64_t rng_next(Rng *r) {
    uint64_t z = (r->state += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
}

static uint64_t rng_range(Rng *r, uint64_t bound) {
    return bound ? rng_next(r) % bound : 0;
}

typedef struct {
    uint8_t *data;
    size_t len;
    size_t cap;
} Buf;

static void buf_grow(Buf *b, size_t need) {
    if (need <= b->cap) {
        return;
    }
    size_t cap = b->cap ? b->cap : 64;
    while (cap < need) {
        cap *= 2;
    }
    uint8_t *next = (uint8_t *)realloc(b->data, cap);
    if (!next) {
        fprintf(stderr, "out of memory\n");
        exit(1);
    }
    b->data = next;
    b->cap = cap;
}

static void buf_push(Buf *b, const void *src, size_t n) {
    if (n == 0) {
        return;
    }
    buf_grow(b, b->len + n);
    memcpy(b->data + b->len, src, n);
    b->len += n;
}

static void buf_push_u64(Buf *b, uint64_t v) {
    uint8_t raw[8];
    for (int i = 0; i < 8; i++) {
        raw[i] = (uint8_t)(v >> (8 * i));
    }
    buf_push(b, raw, 8);
}

static void buf_free(Buf *b) {
    free(b->data);
    b->data = NULL;
    b->len = 0;
    b->cap = 0;
}

typedef struct {
    char **items;
    size_t *lens;
    size_t len;
    size_t cap;
} Lines;

static void lines_grow(Lines *ls, size_t need) {
    if (need <= ls->cap) {
        return;
    }
    size_t cap = ls->cap ? ls->cap : 64;
    while (cap < need) {
        cap *= 2;
    }
    char **ni = (char **)realloc(ls->items, cap * sizeof(char *));
    size_t *nl = (size_t *)realloc(ls->lens, cap * sizeof(size_t));
    if (!ni || !nl) {
        fprintf(stderr, "out of memory\n");
        exit(1);
    }
    ls->items = ni;
    ls->lens = nl;
    ls->cap = cap;
}

static void lines_push_copy(Lines *ls, const char *s, size_t n) {
    lines_grow(ls, ls->len + 1);
    char *copy = (char *)malloc(n + 1);
    if (!copy) {
        fprintf(stderr, "out of memory\n");
        exit(1);
    }
    memcpy(copy, s, n);
    copy[n] = '\0';
    ls->items[ls->len] = copy;
    ls->lens[ls->len] = n;
    ls->len++;
}

static void lines_push_cstr(Lines *ls, const char *s) {
    lines_push_copy(ls, s, strlen(s));
}

static void lines_free(Lines *ls) {
    for (size_t i = 0; i < ls->len; i++) {
        free(ls->items[i]);
    }
    free(ls->items);
    free(ls->lens);
    ls->items = NULL;
    ls->lens = NULL;
    ls->len = 0;
    ls->cap = 0;
}

static void lines_flatten(const Lines *ls, Buf *out, int strip_final_lf) {
    out->len = 0;
    for (size_t i = 0; i < ls->len; i++) {
        size_t n = ls->lens[i];
        if (strip_final_lf && i + 1 == ls->len && n > 0 && ls->items[i][n - 1] == '\n') {
            n--;
        }
        buf_push(out, ls->items[i], n);
    }
}

typedef struct {
    Buf *olds;
    Buf *news;
    size_t len;
    size_t cap;
} PairSet;

static void pairset_push(PairSet *ps, const uint8_t *a, size_t al, const uint8_t *b, size_t bl) {
    if (ps->len == ps->cap) {
        size_t cap = ps->cap ? ps->cap * 2 : 32;
        Buf *no = (Buf *)realloc(ps->olds, cap * sizeof(Buf));
        Buf *nn = (Buf *)realloc(ps->news, cap * sizeof(Buf));
        if (!no || !nn) {
            fprintf(stderr, "out of memory\n");
            exit(1);
        }
        ps->olds = no;
        ps->news = nn;
        ps->cap = cap;
    }
    Buf oa = {0}, nb = {0};
    buf_push(&oa, a, al);
    buf_push(&nb, b, bl);
    ps->olds[ps->len] = oa;
    ps->news[ps->len] = nb;
    ps->len++;
}

static void pairset_push_lines(
    PairSet *ps,
    const Lines *old_ls,
    const Lines *new_ls,
    int strip_old_lf,
    int strip_new_lf
) {
    Buf oa = {0}, nb = {0};
    lines_flatten(old_ls, &oa, strip_old_lf);
    lines_flatten(new_ls, &nb, strip_new_lf);
    pairset_push(ps, oa.data, oa.len, nb.data, nb.len);
    buf_free(&oa);
    buf_free(&nb);
}

static void pairset_write(const PairSet *ps, const char *path) {
    Buf out = {0};
    buf_push_u64(&out, (uint64_t)ps->len);
    for (size_t i = 0; i < ps->len; i++) {
        buf_push_u64(&out, (uint64_t)ps->olds[i].len);
        buf_push_u64(&out, (uint64_t)ps->news[i].len);
        buf_push(&out, ps->olds[i].data, ps->olds[i].len);
        buf_push(&out, ps->news[i].data, ps->news[i].len);
    }
    FILE *f = fopen(path, "wb");
    if (!f) {
        fprintf(stderr, "cannot open %s for writing\n", path);
        exit(1);
    }
    if (out.len > 0 && fwrite(out.data, 1, out.len, f) != out.len) {
        fprintf(stderr, "cannot write %s\n", path);
        exit(1);
    }
    if (fclose(f) != 0) {
        fprintf(stderr, "cannot close %s\n", path);
        exit(1);
    }
    buf_free(&out);
}

static void pairset_free(PairSet *ps) {
    for (size_t i = 0; i < ps->len; i++) {
        buf_free(&ps->olds[i]);
        buf_free(&ps->news[i]);
    }
    free(ps->olds);
    free(ps->news);
    ps->olds = NULL;
    ps->news = NULL;
    ps->len = 0;
    ps->cap = 0;
}

// Common recurring syntax lines at source indentation levels.
static const char *const RECURRING_SYNTAX[] = {
    "}\n",
    "    }\n",
    "        }\n",
    "            }\n",
    "        },\n",
    "            },\n",
    "    Ok(())\n",
    "        return Ok(())\n",
    "        continue\n",
    "        break\n",
    "    let mut i = 0u64\n",
    "    let mut out: List[u64] = []\n",
    "        i += 1\n",
    "        at += 1\n",
    "    None\n",
    "    true\n",
    "    false\n",
    "    let n = list.len(items)\n",
    "        return false\n",
    "        return true\n",
};

static const char *const KEYWORDS[] = {
    "let ", "let mut ", "if ", "while ", "for ", "match ", "return ", "list.push(mut ",
    "map.insert(mut ", "string.push(mut ", "order.min(", "int.wrapping_add(",
};

static const char *const IDENT_PARTS[] = {
    "line", "offset", "table", "slot", "entry", "count", "span", "index",
    "state", "bound", "anchor", "chunk", "record", "slice", "cursor", "depth",
    "left", "right", "start", "limit", "shift", "value", "score", "token",
};

// Pick 4-space indent depth matching measured MIT source proportions:
// 0: 13%, 1: 41%, 2: 21%, 3: 14%, 4: 6.5%, 5: 2.5%, 6: 2%.
static size_t sample_indent(Rng *r) {
    uint64_t p = rng_range(r, 1000);
    if (p < 130) return 0;
    if (p < 540) return 1;
    if (p < 750) return 2;
    if (p < 890) return 3;
    if (p < 955) return 4;
    if (p < 980) return 5;
    return 6;
}

// Target total line length (including LF) matching measured distribution:
// mean ~32.5 B, p10 ~6, p25 ~17, p50 ~24, p75 ~43, p90 ~67, p99 ~98.
static size_t sample_body_target(Rng *r, size_t indent_bytes) {
    uint64_t p = rng_range(r, 1000);
    size_t total;
    if (p < 180) {
        total = 6 + (size_t)rng_range(r, 11);
    } else if (p < 520) {
        total = 17 + (size_t)rng_range(r, 11);
    } else if (p < 760) {
        total = 28 + (size_t)rng_range(r, 18);
    } else if (p < 910) {
        total = 46 + (size_t)rng_range(r, 24);
    } else if (p < 988) {
        total = 70 + (size_t)rng_range(r, 28);
    } else {
        total = 98 + (size_t)rng_range(r, 24);
    }
    if (total <= indent_bytes + 6) {
        return 6;
    }
    return total - indent_bytes;
}

static size_t make_unique_line(Rng *r, uint64_t seq, char *buf, size_t cap) {
    size_t indent = sample_indent(r) * 4;
    size_t target_body = sample_body_target(r, indent);
    size_t pos = 0;
    for (size_t i = 0; i < indent && pos + 2 < cap; i++) {
        buf[pos++] = ' ';
    }
    size_t goal = indent + target_body;
    if (goal + 2 > cap) {
        goal = cap - 2;
    }
    if (target_body < 16) {
        const char *a = IDENT_PARTS[rng_range(r, sizeof(IDENT_PARTS) / sizeof(IDENT_PARTS[0]))];
        int n = snprintf(buf + pos, cap - pos, "%s_%llx", a, (unsigned long long)seq);
        if (n > 0) pos += (size_t)n;
    } else {
        const char *kw = KEYWORDS[rng_range(r, sizeof(KEYWORDS) / sizeof(KEYWORDS[0]))];
        size_t kwl = strlen(kw);
        if (pos + kwl + 24 < cap) {
            memcpy(buf + pos, kw, kwl);
            pos += kwl;
        }
        const char *a = IDENT_PARTS[rng_range(r, sizeof(IDENT_PARTS) / sizeof(IDENT_PARTS[0]))];
        int n = snprintf(buf + pos, cap - pos, "%s_%llx", a, (unsigned long long)seq);
        if (n > 0) pos += (size_t)n;
    }
    while (pos + 10 < goal) {
        const char *part = IDENT_PARTS[rng_range(r, sizeof(IDENT_PARTS) / sizeof(IDENT_PARTS[0]))];
        int m = snprintf(buf + pos, cap - pos, ", %s_%u", part, (unsigned)rng_range(r, 997));
        if (m <= 0 || pos + (size_t)m + 2 >= cap) {
            break;
        }
        pos += (size_t)m;
    }
    if (pos + 2 < cap) {
        buf[pos++] = '\n';
    }
    buf[pos] = '\0';
    return pos;
}

static void generate_source_file(Rng *r, size_t nlines, uint64_t *seq, Lines *out) {
    char pool[24][160];
    size_t pool_len[24];
    for (size_t i = 0; i < 24; i++) {
        pool_len[i] = make_unique_line(r, (*seq)++, pool[i], sizeof(pool[i]));
    }
    size_t n_syntax = sizeof(RECURRING_SYNTAX) / sizeof(RECURRING_SYNTAX[0]);
    char line[256];
    for (size_t i = 0; i < nlines; i++) {
        uint64_t roll = rng_range(r, 1000);
        if (roll < 40) {
            lines_push_copy(out, "\n", 1);
        } else if (roll < 200) {
            const char *s = RECURRING_SYNTAX[rng_range(r, n_syntax)];
            lines_push_cstr(out, s);
        } else if (roll < 310) {
            size_t idx = (size_t)rng_range(r, 24);
            lines_push_copy(out, pool[idx], pool_len[idx]);
        } else {
            size_t len = make_unique_line(r, (*seq)++, line, sizeof(line));
            lines_push_copy(out, line, len);
        }
    }
}

static void reindent_line(const char *s, size_t len, int delta, char *out, size_t *out_len) {
    if (len == 1 && s[0] == '\n') {
        out[0] = '\n';
        *out_len = 1;
        return;
    }
    if (delta > 0) {
        size_t pad = (size_t)delta;
        memset(out, ' ', pad);
        memcpy(out + pad, s, len);
        *out_len = pad + len;
    } else {
        size_t drop = (size_t)(-delta);
        size_t lead = 0;
        while (lead < drop && lead < len && s[lead] == ' ') {
            lead++;
        }
        memcpy(out, s + lead, len - lead);
        *out_len = len - lead;
    }
}

// Derive a modified copy of `src` by applying scattered edits, block moves and re-indentations.
static void mutate_source(
    Rng *r,
    const Lines *src,
    uint64_t *seq,
    size_t scattered_hunks,
    size_t moved_blocks,
    size_t reindent_blocks,
    Lines *dst
) {
    // Start with a copy of src.
    for (size_t i = 0; i < src->len; i++) {
        lines_push_copy(dst, src->items[i], src->lens[i]);
    }

    // 1. Move contiguous blocks.
    for (size_t m = 0; m < moved_blocks && dst->len >= 12; m++) {
        size_t max_blk = dst->len / 12;
        if (max_blk < 3) max_blk = 3;
        if (max_blk > 120) max_blk = 120;
        size_t blk = 2 + (size_t)rng_range(r, max_blk - 1);
        if (blk >= dst->len) continue;
        size_t from = (size_t)rng_range(r, dst->len - blk);
        size_t to = (size_t)rng_range(r, dst->len - blk);
        if (from == to) continue;

        char **saved_s = (char **)malloc(blk * sizeof(char *));
        size_t *saved_l = (size_t *)malloc(blk * sizeof(size_t));
        if (!saved_s || !saved_l) exit(1);
        memcpy(saved_s, dst->items + from, blk * sizeof(char *));
        memcpy(saved_l, dst->lens + from, blk * sizeof(size_t));
        memmove(dst->items + from, dst->items + from + blk, (dst->len - from - blk) * sizeof(char *));
        memmove(dst->lens + from, dst->lens + from + blk, (dst->len - from - blk) * sizeof(size_t));
        size_t rem = dst->len - blk;
        if (to > rem) to = rem;
        memmove(dst->items + to + blk, dst->items + to, (rem - to) * sizeof(char *));
        memmove(dst->lens + to + blk, dst->lens + to, (rem - to) * sizeof(size_t));
        memcpy(dst->items + to, saved_s, blk * sizeof(char *));
        memcpy(dst->lens + to, saved_l, blk * sizeof(size_t));
        free(saved_s);
        free(saved_l);
    }

    // 2. Re-indent contiguous blocks by +4 or -4 spaces.
    for (size_t k = 0; k < reindent_blocks && dst->len >= 8; k++) {
        size_t max_blk = dst->len / 10;
        if (max_blk < 4) max_blk = 4;
        if (max_blk > 140) max_blk = 140;
        size_t blk = 3 + (size_t)rng_range(r, max_blk - 2);
        if (blk >= dst->len) continue;
        size_t at = (size_t)rng_range(r, dst->len - blk);
        int delta = (rng_range(r, 2) == 0) ? 4 : -4;
        char tmp[300];
        for (size_t i = at; i < at + blk; i++) {
            if (dst->lens[i] + 8 >= sizeof(tmp)) continue;
            size_t nl = 0;
            reindent_line(dst->items[i], dst->lens[i], delta, tmp, &nl);
            char *copy = (char *)malloc(nl + 1);
            if (!copy) exit(1);
            memcpy(copy, tmp, nl);
            copy[nl] = '\0';
            free(dst->items[i]);
            dst->items[i] = copy;
            dst->lens[i] = nl;
        }
    }

    // 3. Apply scattered replace / insert / delete hunks.
    char line[256];
    for (size_t h = 0; h < scattered_hunks; h++) {
        uint64_t kind = rng_range(r, 3);
        if (kind == 0 && dst->len > 0) {
            // Replace 1..4 lines.
            size_t count = 1 + (size_t)rng_range(r, 4);
            size_t at = (size_t)rng_range(r, dst->len);
            if (at + count > dst->len) count = dst->len - at;
            for (size_t i = 0; i < count; i++) {
                size_t len = make_unique_line(r, (*seq)++, line, sizeof(line));
                char *copy = (char *)malloc(len + 1);
                if (!copy) exit(1);
                memcpy(copy, line, len + 1);
                free(dst->items[at + i]);
                dst->items[at + i] = copy;
                dst->lens[at + i] = len;
            }
        } else if (kind == 1) {
            // Insert 1..5 lines.
            size_t count = 1 + (size_t)rng_range(r, 5);
            size_t at = (size_t)rng_range(r, dst->len + 1);
            lines_grow(dst, dst->len + count);
            memmove(dst->items + at + count, dst->items + at, (dst->len - at) * sizeof(char *));
            memmove(dst->lens + at + count, dst->lens + at, (dst->len - at) * sizeof(size_t));
            for (size_t i = 0; i < count; i++) {
                size_t len = make_unique_line(r, (*seq)++, line, sizeof(line));
                char *copy = (char *)malloc(len + 1);
                if (!copy) exit(1);
                memcpy(copy, line, len + 1);
                dst->items[at + i] = copy;
                dst->lens[at + i] = len;
            }
            dst->len += count;
        } else if (dst->len > 4) {
            // Delete 1..4 lines.
            size_t count = 1 + (size_t)rng_range(r, 4);
            if (count >= dst->len) count = 1;
            size_t at = (size_t)rng_range(r, dst->len - count);
            for (size_t i = 0; i < count; i++) {
                free(dst->items[at + i]);
            }
            memmove(dst->items + at, dst->items + at + count, (dst->len - at - count) * sizeof(char *));
            memmove(dst->lens + at, dst->lens + at + count, (dst->len - at - count) * sizeof(size_t));
            dst->len -= count;
        }
    }
}

static void emit_short(const char *path) {
    Rng rng = {0x4749544449464601ULL};
    uint64_t seq = 1;
    PairSet ps = {0};

    // Pair 0: fixed 12-line pair with byte 0 on an unchanged line and one edit in the middle.
    {
        const char *a =
            "fn parse_header(raw: Bytes) -> u64 {\n"
            "    let mut pos = 0u64\n"
            "    let len = list.len(raw)\n"
            "    if len < 8 {\n"
            "        return 0\n"
            "    }\n"
            "    let tag = raw[pos]\n"
            "    pos += 4\n"
            "    let version = raw[pos]\n"
            "    let total = tag + version\n"
            "    total\n"
            "}\n";
        const char *b =
            "fn parse_header(raw: Bytes) -> u64 {\n"
            "    let mut pos = 0u64\n"
            "    let len = list.len(raw)\n"
            "    if len < 8 {\n"
            "        return 0\n"
            "    }\n"
            "    let tag = raw[pos]\n"
            "    pos += 8\n"
            "    let version = raw[pos]\n"
            "    let total = tag + version\n"
            "    total\n"
            "}\n";
        pairset_push(&ps, (const uint8_t *)a, strlen(a), (const uint8_t *)b, strlen(b));
    }

    // Targeted edge cases (pairs 1..15).
    {
        const char *s5 = "alpha\nbeta\ngamma\ndelta\nepsilon\n";
        pairset_push(&ps, (const uint8_t *)s5, strlen(s5), (const uint8_t *)s5, strlen(s5));
        pairset_push(&ps, (const uint8_t *)"", 0, (const uint8_t *)s5, strlen(s5));
        pairset_push(&ps, (const uint8_t *)s5, strlen(s5), (const uint8_t *)"", 0);
        pairset_push(&ps, (const uint8_t *)"only\n", 5, (const uint8_t *)"only\n", 5);
        pairset_push(&ps, (const uint8_t *)"only\n", 5, (const uint8_t *)"other\n", 6);
        pairset_push(&ps, (const uint8_t *)"a\nb\nc\n", 6, (const uint8_t *)"x\ny\nz\n", 6);
        pairset_push(&ps, (const uint8_t *)"b\nc\n", 4, (const uint8_t *)"a\nb\nc\n", 6);
        pairset_push(&ps, (const uint8_t *)"a\nb\nc\n", 6, (const uint8_t *)"a\nc\n", 4);
        pairset_push(&ps, (const uint8_t *)"a\nb\n", 4, (const uint8_t *)"a\nb\nc\n", 6);
        // Moved repeated lines exercising run sliding.
        const char *m1 = "c\nb\na\na\n";
        const char *m2 = "a\nc\na\na\nc\na\na\nb\n";
        pairset_push(&ps, (const uint8_t *)m1, strlen(m1), (const uint8_t *)m2, strlen(m2));
        // Missing final LF on old, on new, and on both.
        const char *lf = "one\ntwo\nthree\n";
        const char *nolf = "one\ntwo\nthree";
        const char *nolf2 = "one\ntwo\nfour";
        pairset_push(&ps, (const uint8_t *)nolf, strlen(nolf), (const uint8_t *)lf, strlen(lf));
        pairset_push(&ps, (const uint8_t *)lf, strlen(lf), (const uint8_t *)nolf, strlen(nolf));
        pairset_push(&ps, (const uint8_t *)nolf, strlen(nolf), (const uint8_t *)nolf, strlen(nolf));
        pairset_push(&ps, (const uint8_t *)nolf, strlen(nolf), (const uint8_t *)nolf2, strlen(nolf2));
        // CR+LF vs LF significance.
        const char *crlf = "one\r\ntwo\r\nthree\r\n";
        pairset_push(&ps, (const uint8_t *)crlf, strlen(crlf), (const uint8_t *)lf, strlen(lf));
    }

    // 584 generated short pairs (5..30 lines).
    for (size_t i = 0; i < 584; i++) {
        size_t nlines = 5 + (size_t)rng_range(&rng, 26);
        Lines old_ls = {0}, new_ls = {0};
        generate_source_file(&rng, nlines, &seq, &old_ls);
        size_t hunks = 1 + (size_t)rng_range(&rng, 4);
        size_t moves = (i % 5 == 0) ? 1 : 0;
        size_t reind = (i % 7 == 0) ? 1 : 0;
        mutate_source(&rng, &old_ls, &seq, hunks, moves, reind, &new_ls);
        int strip_old = (i % 23 == 0);
        int strip_new = (i % 29 == 0);
        pairset_push_lines(&ps, &old_ls, &new_ls, strip_old, strip_new);
        lines_free(&old_ls);
        lines_free(&new_ls);
    }

    pairset_write(&ps, path);
    pairset_free(&ps);
}

static void emit_source(const char *path) {
    Rng rng = {0x4749544449464602ULL};
    uint64_t seq = 100000;
    PairSet ps = {0};

    for (size_t i = 0; i < 16; i++) {
        size_t nlines = 2000 + (size_t)rng_range(&rng, 2501);
        Lines old_ls = {0}, new_ls = {0};
        generate_source_file(&rng, nlines, &seq, &old_ls);
        size_t hunks = 0, moves = 0, reind = 0;
        switch (i % 4) {
            case 0: // Scattered edits.
                hunks = 25 + (size_t)rng_range(&rng, 35);
                break;
            case 1: // Moved blocks + light edits.
                moves = 3 + (size_t)rng_range(&rng, 3);
                hunks = 10 + (size_t)rng_range(&rng, 15);
                break;
            case 2: // Re-indented blocks + light edits.
                reind = 4 + (size_t)rng_range(&rng, 4);
                hunks = 10 + (size_t)rng_range(&rng, 15);
                break;
            default: // Combined.
                hunks = 20 + (size_t)rng_range(&rng, 20);
                moves = 2 + (size_t)rng_range(&rng, 3);
                reind = 2 + (size_t)rng_range(&rng, 3);
                break;
        }
        mutate_source(&rng, &old_ls, &seq, hunks, moves, reind, &new_ls);
        int strip_old = (i == 13 || i == 15);
        int strip_new = (i == 14 || i == 15);
        pairset_push_lines(&ps, &old_ls, &new_ls, strip_old, strip_new);
        lines_free(&old_ls);
        lines_free(&new_ls);
    }

    pairset_write(&ps, path);
    pairset_free(&ps);
}

static void emit_large(const char *path) {
    Rng rng = {0x4749544449464603ULL};
    uint64_t seq = 1000000;
    PairSet ps = {0};

    // Pair 0: ~3 MB file (~95,000 lines) with a handful of edits.
    {
        Lines old_ls = {0}, new_ls = {0};
        generate_source_file(&rng, 94000, &seq, &old_ls);
        mutate_source(&rng, &old_ls, &seq, 8, 0, 0, &new_ls);
        pairset_push_lines(&ps, &old_ls, &new_ls, 0, 0);
        lines_free(&old_ls);
        lines_free(&new_ls);
    }

    // Pair 1: ~3 MB file (~94,000 lines) with roughly half its lines inserted (~47,000 lines),
    // plus a missing final newline on the new side.
    {
        Lines old_ls = {0}, new_ls = {0};
        generate_source_file(&rng, 94000, &seq, &old_ls);
        char line[256];
        size_t total_inserted = 0;
        size_t target_insert = 47000;
        size_t stride = 470; // ~200 insertion sites across 94,000 lines.
        for (size_t i = 0; i < old_ls.len; i++) {
            lines_push_copy(&new_ls, old_ls.items[i], old_ls.lens[i]);
            if ((i + 1) % stride == 0 && total_inserted < target_insert) {
                size_t blk = 160 + (size_t)rng_range(&rng, 160);
                if (total_inserted + blk > target_insert) {
                    blk = target_insert - total_inserted;
                }
                for (size_t k = 0; k < blk; k++) {
                    size_t len = make_unique_line(&rng, seq++, line, sizeof(line));
                    lines_push_copy(&new_ls, line, len);
                }
                total_inserted += blk;
            }
        }
        // Add a few scattered edits too.
        Lines edited = {0};
        mutate_source(&rng, &new_ls, &seq, 20, 0, 0, &edited);
        pairset_push_lines(&ps, &old_ls, &edited, 0, 1);
        lines_free(&old_ls);
        lines_free(&new_ls);
        lines_free(&edited);
    }

    pairset_write(&ps, path);
    pairset_free(&ps);
}

static void emit_repeats(const char *path) {
    Rng rng = {0x4749544449464604ULL};
    uint64_t seq = 5000000;
    PairSet ps = {0};

    static const char *const HEAVY_TEMPLATES[] = {
        "    }\n",
        "        }\n",
        "    entry.flags |= FLAG_READY\n",
        "    entry.count = entry.count + 1\n",
        "    if state == ACTIVE {\n",
        "        dispatch(mut ctx, entry)\n",
        "        return Ok(())\n",
        "    } else {\n",
        "        skip_record(mut ctx)\n",
        "    }\n",
        "    emit_marker(mut log, 0u64)\n",
        "    flush_window(mut state)\n",
    };
    const size_t n_heavy = sizeof(HEAVY_TEMPLATES) / sizeof(HEAVY_TEMPLATES[0]);

    for (size_t p = 0; p < 16; p++) {
        Lines old_ls = {0}, new_ls = {0};
        char line[256];
        if (p < 6) {
            // Heavy templates exceeding Histogram's 64-occurrence cap mixed with sparse anchors.
            size_t nlines = 1400 + (size_t)rng_range(&rng, 900);
            for (size_t i = 0; i < nlines; i++) {
                if (i % 85 == 0) {
                    size_t len = make_unique_line(&rng, seq++, line, sizeof(line));
                    lines_push_copy(&old_ls, line, len);
                } else {
                    const char *t = HEAVY_TEMPLATES[rng_range(&rng, n_heavy)];
                    lines_push_cstr(&old_ls, t);
                }
            }
            mutate_source(&rng, &old_ls, &seq, 35, 3, 0, &new_ls);
        } else if (p < 12) {
            // Pure high-frequency lines (> 90 occurrences each) forcing Histogram fallback to Myers.
            size_t nlines = 1200 + (size_t)rng_range(&rng, 600);
            size_t vocab = 8 + (p % 4);
            for (size_t i = 0; i < nlines; i++) {
                lines_push_cstr(&old_ls, HEAVY_TEMPLATES[rng_range(&rng, vocab)]);
            }
            // Modify using the same high-frequency templates so no rare anchor exists.
            for (size_t i = 0; i < old_ls.len; i++) {
                uint64_t roll = rng_range(&rng, 100);
                if (roll < 4) {
                    // Delete.
                    continue;
                } else if (roll < 8) {
                    // Replace with another heavy template.
                    lines_push_cstr(&new_ls, HEAVY_TEMPLATES[rng_range(&rng, vocab)]);
                } else if (roll < 12) {
                    // Keep + insert 2 heavy templates.
                    lines_push_copy(&new_ls, old_ls.items[i], old_ls.lens[i]);
                    lines_push_cstr(&new_ls, HEAVY_TEMPLATES[rng_range(&rng, vocab)]);
                    lines_push_cstr(&new_ls, HEAVY_TEMPLATES[rng_range(&rng, vocab)]);
                } else {
                    lines_push_copy(&new_ls, old_ls.items[i], old_ls.lens[i]);
                }
            }
        } else {
            // Tied rarity-1 anchor runs separated by frequent filler, exercising firm_anchors
            // and isolated_match.
            char anchors[12][128];
            size_t anchor_len[12];
            for (size_t a = 0; a < 12; a++) {
                int n = snprintf(
                    anchors[a], sizeof(anchors[a]),
                    "    // section anchor %zu_%llx\n", a, (unsigned long long)(seq++)
                );
                anchor_len[a] = (size_t)n;
            }
            for (size_t blk = 0; blk < 12; blk++) {
                lines_push_copy(&old_ls, anchors[blk], anchor_len[blk]);
                lines_push_cstr(&old_ls, HEAVY_TEMPLATES[0]);
                lines_push_cstr(&old_ls, HEAVY_TEMPLATES[1]);
                for (size_t k = 0; k < 90; k++) {
                    lines_push_cstr(&old_ls, HEAVY_TEMPLATES[rng_range(&rng, n_heavy)]);
                }
            }
            // Build new_ls with reordered/inserted filler and equal-length anchor runs.
            for (size_t blk = 0; blk < 12; blk++) {
                size_t pick = (blk == 5) ? 6 : (blk == 6 ? 5 : blk);
                lines_push_copy(&new_ls, anchors[pick], anchor_len[pick]);
                lines_push_cstr(&new_ls, HEAVY_TEMPLATES[0]);
                lines_push_cstr(&new_ls, HEAVY_TEMPLATES[1]);
                for (size_t k = 0; k < 95; k++) {
                    if (k == 40) {
                        size_t len = make_unique_line(&rng, seq++, line, sizeof(line));
                        lines_push_copy(&new_ls, line, len);
                    } else {
                        lines_push_cstr(&new_ls, HEAVY_TEMPLATES[rng_range(&rng, n_heavy)]);
                    }
                }
            }
        }
        int strip_old = (p == 14);
        int strip_new = (p == 15);
        pairset_push_lines(&ps, &old_ls, &new_ls, strip_old, strip_new);
        lines_free(&old_ls);
        lines_free(&new_ls);
    }

    pairset_write(&ps, path);
    pairset_free(&ps);
}

int main(int argc, char **argv) {
    if (argc != 2) {
        fprintf(stderr, "usage: %s OUT_DIR\n", argv[0]);
        return 2;
    }
    char path[4096];
    snprintf(path, sizeof(path), "%s/short.bin", argv[1]);
    emit_short(path);
    snprintf(path, sizeof(path), "%s/source.bin", argv[1]);
    emit_source(path);
    snprintf(path, sizeof(path), "%s/large.bin", argv[1]);
    emit_large(path);
    snprintf(path, sizeof(path), "%s/repeats.bin", argv[1]);
    emit_repeats(path);
    return 0;
}
