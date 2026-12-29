#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#include "archive.h"
#include "archive_entry.h"

/* ---------------- SHA-256 (FIPS 180-4, untimed oracle only) ---------------- */

typedef struct {
    uint32_t h[8];
    uint64_t len;
    uint8_t buf[64];
    size_t fill;
} Sha256;

static const uint32_t SHA256_K[64] = {
    0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u,
    0x3956c25bu, 0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u,
    0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u,
    0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u, 0xc19bf174u,
    0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu,
    0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau,
    0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u,
    0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u,
    0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu, 0x53380d13u,
    0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
    0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u,
    0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u,
    0x19a4c116u, 0x1e376c08u, 0x2748774cu, 0x34b0bcb5u,
    0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
    0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u,
    0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u
};

static inline uint32_t rotr32(uint32_t x, unsigned n) {
    return (x >> n) | (x << (32u - n));
}

static void sha256_block(Sha256 *s, const uint8_t b[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = ((uint32_t)b[i * 4] << 24) | ((uint32_t)b[i * 4 + 1] << 16) |
               ((uint32_t)b[i * 4 + 2] << 8) | (uint32_t)b[i * 4 + 3];
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = s->h[0], b0 = s->h[1], c = s->h[2], d = s->h[3];
    uint32_t e = s->h[4], f = s->h[5], g = s->h[6], h = s->h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t S1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t t1 = h + S1 + ch + SHA256_K[i] + w[i];
        uint32_t S0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
        uint32_t maj = (a & b0) ^ (a & c) ^ (b0 & c);
        uint32_t t2 = S0 + maj;
        h = g; g = f; f = e; e = d + t1;
        d = c; c = b0; b0 = a; a = t1 + t2;
    }
    s->h[0] += a; s->h[1] += b0; s->h[2] += c; s->h[3] += d;
    s->h[4] += e; s->h[5] += f; s->h[6] += g; s->h[7] += h;
}

static void sha256_init(Sha256 *s) {
    s->h[0] = 0x6a09e667u; s->h[1] = 0xbb67ae85u;
    s->h[2] = 0x3c6ef372u; s->h[3] = 0xa54ff53au;
    s->h[4] = 0x510e527fu; s->h[5] = 0x9b05688cu;
    s->h[6] = 0x1f83d9abu; s->h[7] = 0x5be0cd19u;
    s->len = 0;
    s->fill = 0;
}

static void sha256_update(Sha256 *s, const uint8_t *p, size_t n) {
    s->len += (uint64_t)n;
    if (s->fill > 0) {
        size_t take = 64 - s->fill;
        if (take > n) take = n;
        memcpy(s->buf + s->fill, p, take);
        s->fill += take;
        p += take;
        n -= take;
        if (s->fill == 64) {
            sha256_block(s, s->buf);
            s->fill = 0;
        }
    }
    while (n >= 64) {
        sha256_block(s, p);
        p += 64;
        n -= 64;
    }
    if (n > 0) {
        memcpy(s->buf, p, n);
        s->fill = n;
    }
}

static void sha256_hex(const uint8_t *p, size_t n, char out[65]) {
    Sha256 s;
    sha256_init(&s);
    sha256_update(&s, p, n);
    uint64_t bits = s.len * 8u;
    uint8_t pad = 0x80u;
    sha256_update(&s, &pad, 1);
    uint8_t zero = 0;
    while (s.fill != 56) sha256_update(&s, &zero, 1);
    uint8_t lenb[8];
    for (int i = 0; i < 8; i++) lenb[i] = (uint8_t)(bits >> (56 - i * 8));
    sha256_update(&s, lenb, 8);
    static const char hex[] = "0123456789abcdef";
    for (int i = 0; i < 8; i++) {
        uint32_t v = s.h[i];
        for (int j = 0; j < 8; j++) {
            out[i * 8 + j] = hex[(v >> (28 - j * 4)) & 0xfu];
        }
    }
    out[64] = '\0';
}

/* ---------------- Utilities ---------------- */

static void die(const char *msg) {
    fprintf(stderr, "peer: %s\n", msg);
    exit(1);
}

static void *xmalloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (!p) die("out of memory");
    return p;
}

static void *xrealloc(void *p, size_t n) {
    void *q = realloc(p, n ? n : 1);
    if (!q) die("out of memory");
    return q;
}

typedef struct {
    uint8_t *data;
    size_t len;
    size_t cap;
} Buf;

static void buf_reserve(Buf *b, size_t need) {
    if (b->cap >= need) return;
    size_t c = b->cap ? b->cap : 64;
    while (c < need) c *= 2;
    b->data = xrealloc(b->data, c);
    b->cap = c;
}

static void buf_append(Buf *b, const void *src, size_t n) {
    if (n == 0) return;
    buf_reserve(b, b->len + n);
    memcpy(b->data + b->len, src, n);
    b->len += n;
}

static void buf_push(Buf *b, uint8_t v) {
    buf_reserve(b, b->len + 1);
    b->data[b->len++] = v;
}

static void buf_fill(Buf *b, size_t n, uint8_t v) {
    if (n == 0) return;
    buf_reserve(b, b->len + n);
    memset(b->data + b->len, v, n);
    b->len += n;
}

static void buf_u32_le(Buf *b, uint32_t v) {
    uint8_t t[4] = {
        (uint8_t)(v & 0xffu), (uint8_t)((v >> 8) & 0xffu),
        (uint8_t)((v >> 16) & 0xffu), (uint8_t)((v >> 24) & 0xffu)
    };
    buf_append(b, t, 4);
}

static uint32_t read_u32_le(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) |
           ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static void buf_free(Buf *b) {
    free(b->data);
    b->data = NULL;
    b->len = 0;
    b->cap = 0;
}

static void write_file(const char *dir, const char *name, const uint8_t *data, size_t len) {
    char path[4096];
    snprintf(path, sizeof(path), "%s/%s", dir, name);
    FILE *f = fopen(path, "wb");
    if (!f) die("cannot open file for write");
    if (len > 0 && fwrite(data, 1, len, f) != len) die("short write");
    if (fclose(f) != 0) die("close failed");
}

static uint8_t *read_file(const char *dir, const char *name, size_t *out_len) {
    char path[4096];
    snprintf(path, sizeof(path), "%s/%s", dir, name);
    FILE *f = fopen(path, "rb");
    if (!f) die("cannot open file for read");
    if (fseek(f, 0, SEEK_END) != 0) die("fseek failed");
    long sz = ftell(f);
    if (sz < 0) die("ftell failed");
    if (fseek(f, 0, SEEK_SET) != 0) die("fseek 0 failed");
    uint8_t *p = xmalloc((size_t)sz);
    if (sz > 0 && fread(p, 1, (size_t)sz, f) != (size_t)sz) die("short read");
    fclose(f);
    *out_len = (size_t)sz;
    return p;
}

static inline uint64_t mix64(uint64_t h, uint64_t x) {
    return (h ^ x) * 1099511628211ULL;
}

static uint64_t splitmix64(uint64_t *state) {
    uint64_t z = (*state += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) die("clock_gettime failed");
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

static void perf_ctl(const char *dir, const char *cmd) {
    if (!dir) return;
    char path[4096];
    snprintf(path, sizeof(path), "%s/perf.ctl", dir);
    struct stat st;
    if (stat(path, &st) != 0) return;
    int fd = open(path, O_WRONLY);
    if (fd < 0) die("cannot open perf.ctl");
    size_t n = strlen(cmd);
    if (write(fd, cmd, n) != (ssize_t)n) die("cannot write perf.ctl");
    close(fd);
    snprintf(path, sizeof(path), "%s/perf.ack", dir);
    fd = open(path, O_RDONLY);
    if (fd < 0) die("cannot open perf.ack");
    char ack[5];
    size_t got = 0;
    while (got < 5) {
        ssize_t r = read(fd, ack + got, 5 - got);
        if (r <= 0) die("perf.ack closed");
        got += (size_t)r;
    }
    close(fd);
    if (memcmp(ack, "ack\n\0", 5) != 0) die("perf did not acknowledge");
}

static bool is_symbol_index_name(const char *name) {
    if (!name) return true;
    return strcmp(name, "/") == 0 ||
           strcmp(name, "//") == 0 ||
           strcmp(name, "/SYM64/") == 0 ||
           strcmp(name, "__.SYMDEF") == 0 ||
           strcmp(name, "__.SYMDEF SORTED") == 0 ||
           strcmp(name, "__.SYMDEF_64") == 0 ||
           strcmp(name, "__.SYMDEF_64 SORTED") == 0;
}

/* ---------------- Corpus Generation ---------------- */

static void fill_payload(uint8_t *dst, size_t n, uint64_t *rng) {
    size_t i = 0;
    while (i + 8 <= n) {
        uint64_t v = splitmix64(rng);
        memcpy(dst + i, &v, 8);
        i += 8;
    }
    if (i < n) {
        uint64_t v = splitmix64(rng);
        memcpy(dst + i, &v, n - i);
    }
}

static void append_ar_header(
    Buf *out,
    const char *name_field,
    uint64_t mtime,
    uint64_t uid,
    uint64_t gid,
    uint64_t mode,
    uint64_t size,
    bool blank_meta
) {
    char h[60];
    memset(h, ' ', 60);
    size_t nl = strlen(name_field);
    if (nl > 16) die("ar name field > 16");
    memcpy(h, name_field, nl);
    if (!blank_meta) {
        char tmp[32];
        int k = snprintf(tmp, sizeof(tmp), "%" PRIu64, mtime);
        memcpy(h + 16, tmp, (size_t)k);
        k = snprintf(tmp, sizeof(tmp), "%" PRIu64, uid);
        memcpy(h + 28, tmp, (size_t)k);
        k = snprintf(tmp, sizeof(tmp), "%" PRIu64, gid);
        memcpy(h + 34, tmp, (size_t)k);
        k = snprintf(tmp, sizeof(tmp), "%" PRIo64, mode);
        memcpy(h + 40, tmp, (size_t)k);
    }
    char sz[32];
    int k = snprintf(sz, sizeof(sz), "%" PRIu64, size);
    memcpy(h + 48, sz, (size_t)k);
    h[58] = '`';
    h[59] = '\n';
    buf_append(out, h, 60);
}

static void generate_gnu_archive(
    int arch_idx,
    size_t count,
    size_t min_body,
    size_t body_span,
    uint64_t *rng,
    Buf *out_archive,
    char *target_name_out,
    Buf *gnu0_names_out,
    Buf *gnu0_target_body_out
) {
    typedef struct {
        char name[64];
        size_t name_len;
        uint64_t mtime, uid, gid, mode;
        uint8_t *body;
        size_t body_len;
        bool is_long;
        size_t strtab_off;
    } GenMem;

    GenMem *mems = xmalloc(count * sizeof(GenMem));
    Buf strtab = {0};

    for (size_t i = 0; i < count; i++) {
        GenMem *m = &mems[i];
        bool is_long = (i % 5 != 0) && (i % 5 != 3);
        if (is_long) {
            if (i % 17 == 0) {
                snprintf(m->name, sizeof(m->name), "g%02d m%04zu unit_%04x.o",
                         arch_idx, i, (unsigned)(splitmix64(rng) & 0xffffu));
            } else {
                snprintf(m->name, sizeof(m->name), "g%02d_m%04zu_long_object_unit_%04x.o",
                         arch_idx, i, (unsigned)(splitmix64(rng) & 0xffffu));
            }
        } else {
            snprintf(m->name, sizeof(m->name), "s%02d_%04zu.o", arch_idx, i);
        }
        m->name_len = strlen(m->name);
        m->is_long = is_long;
        if (is_long) {
            m->strtab_off = strtab.len;
            buf_append(&strtab, m->name, m->name_len);
            buf_append(&strtab, "/\n", 2);
        }
        m->mtime = 1700000000ULL + (splitmix64(rng) % 10000000ULL);
        m->uid = splitmix64(rng) % 1000ULL;
        m->gid = splitmix64(rng) % 1000ULL;
        m->mode = (i % 7 == 0) ? 0100755ULL : 0100644ULL;
        m->body_len = (i % 64 == 0) ? 0 : (min_body + (size_t)(splitmix64(rng) % body_span));
        m->body = xmalloc(m->body_len);
        fill_payload(m->body, m->body_len, rng);
    }

    size_t target_idx = (count * 3) / 4;
    if (target_idx % 64 == 0 && target_idx + 1 < count) target_idx++;
    strcpy(target_name_out, mems[target_idx].name);
    if (gnu0_names_out) {
        for (size_t i = 0; i < count; i++) {
            buf_append(gnu0_names_out, mems[i].name, mems[i].name_len);
            buf_push(gnu0_names_out, '\n');
        }
    }
    if (gnu0_target_body_out) {
        buf_append(gnu0_target_body_out, mems[target_idx].body, mems[target_idx].body_len);
    }

    buf_append(out_archive, "!<arch>\n", 8);

    /* GNU "/" symbol table header */
    uint8_t symtab[32];
    memset(symtab, 0, sizeof(symtab));
    symtab[3] = 2; /* 2 big-endian symbols */
    memcpy(symtab + 12, "sym_a\0sym_b\0", 12);
    append_ar_header(out_archive, "/", 0, 0, 0, 0, sizeof(symtab), false);
    buf_append(out_archive, symtab, sizeof(symtab));

    /* GNU "//" long filename table */
    if (strtab.len > 0) {
        size_t padded = strtab.len + (strtab.len % 2);
        append_ar_header(out_archive, "//", 0, 0, 0, 0, padded, true);
        buf_append(out_archive, strtab.data, strtab.len);
        if (strtab.len % 2 != 0) buf_push(out_archive, '\n');
    }

    for (size_t i = 0; i < count; i++) {
        GenMem *m = &mems[i];
        char tag[32];
        if (m->is_long) {
            snprintf(tag, sizeof(tag), "/%zu", m->strtab_off);
        } else {
            snprintf(tag, sizeof(tag), "%s/", m->name);
        }
        append_ar_header(out_archive, tag, m->mtime, m->uid, m->gid, m->mode, m->body_len, false);
        buf_append(out_archive, m->body, m->body_len);
        if (m->body_len % 2 != 0) buf_push(out_archive, '\n');
        free(m->body);
    }
    buf_free(&strtab);
    free(mems);
}

static void generate_bsd_archive(
    int arch_idx,
    size_t count,
    size_t min_body,
    size_t body_span,
    uint64_t *rng,
    Buf *out_archive,
    char *target_name_out
) {
    buf_append(out_archive, "!<arch>\n", 8);

    /* BSD __.SYMDEF SORTED table */
    uint8_t symdef[32];
    memset(symdef, 0, sizeof(symdef));
    append_ar_header(out_archive, "__.SYMDEF SORTED", 0, 0, 0, 0100644, sizeof(symdef), false);
    buf_append(out_archive, symdef, sizeof(symdef));

    size_t target_idx = (count * 3) / 4;
    if (target_idx % 64 == 0 && target_idx + 1 < count) target_idx++;
    for (size_t i = 0; i < count; i++) {
        char name[64];
        bool use_ext = false;
        bool pad8 = false;
        size_t kind = i % 20;
        if (kind < 7) {
            snprintf(name, sizeof(name), "b%02d_%04zu.o", arch_idx, i);
            use_ext = false;
        } else if (kind < 14) {
            snprintf(name, sizeof(name), "bsd%02d_member_%04zu_%04x.o",
                     arch_idx, i, (unsigned)(splitmix64(rng) & 0xffffu));
            use_ext = true;
            pad8 = false;
        } else if (kind < 18) {
            snprintf(name, sizeof(name), "bsd%02d_aligned_%04zu_%04x.o",
                     arch_idx, i, (unsigned)(splitmix64(rng) & 0xffffu));
            use_ext = true;
            pad8 = true;
        } else {
            snprintf(name, sizeof(name), "bsd%02d unit %04zu.o", arch_idx, i);
            use_ext = true;
            pad8 = true;
        }
        size_t nlen = strlen(name);
        if (i == target_idx) strcpy(target_name_out, name);

        uint64_t mtime = 1700000000ULL + (splitmix64(rng) % 10000000ULL);
        uint64_t uid = splitmix64(rng) % 1000ULL;
        uint64_t gid = splitmix64(rng) % 1000ULL;
        uint64_t mode = (i % 7 == 0) ? 0100755ULL : 0100644ULL;
        size_t body_len = (i % 64 == 0) ? 0 : (min_body + (size_t)(splitmix64(rng) % body_span));
        uint8_t *body = xmalloc(body_len);
        fill_payload(body, body_len, rng);

        if (!use_ext) {
            append_ar_header(out_archive, name, mtime, uid, gid, mode, body_len, false);
            buf_append(out_archive, body, body_len);
            if (body_len % 2 != 0) buf_push(out_archive, '\n');
        } else {
            size_t name_size = nlen;
            if (pad8) {
                name_size = nlen + (8 - ((out_archive->len + 60 + nlen) % 8)) % 8;
            }
            size_t total = name_size + body_len;
            char tag[32];
            snprintf(tag, sizeof(tag), "#1/%zu", name_size);
            append_ar_header(out_archive, tag, mtime, uid, gid, mode, total, false);
            buf_append(out_archive, name, nlen);
            buf_fill(out_archive, name_size - nlen, 0);
            buf_append(out_archive, body, body_len);
            if (total % 2 != 0) buf_push(out_archive, '\n');
        }
        free(body);
    }
}

static void generate_deb_archive(
    int arch_idx,
    uint64_t *rng,
    Buf *out_archive,
    char *target_name_out
) {
    static const char *ctrl_names[4] = {
        "control.tar", "control.tar.gz", "control.tar.xz", "control.tar.zst"
    };
    static const char *data_names[6] = {
        "data.tar", "data.tar.gz", "data.tar.bz2", "data.tar.lzma", "data.tar.xz", "data.tar.zst"
    };
    const char *cname = ctrl_names[arch_idx % 4];
    const char *dname = data_names[arch_idx % 6];
    strcpy(target_name_out, dname);

    uint64_t mtime = 1700000000ULL + (splitmix64(rng) % 1000000ULL);
    size_t clen = 8192 + (size_t)(splitmix64(rng) % 8192);
    size_t dlen = 393216 + (size_t)(splitmix64(rng) % 262144);
    uint8_t *cbuf = xmalloc(clen);
    uint8_t *dbuf = xmalloc(dlen);
    fill_payload(cbuf, clen, rng);
    fill_payload(dbuf, dlen, rng);

    buf_append(out_archive, "!<arch>\n", 8);
    append_ar_header(out_archive, "debian-binary", 0, 0, 0, 0100644, 4, false);
    buf_append(out_archive, "2.0\n", 4);
    append_ar_header(out_archive, cname, mtime, 0, 0, 0100644, clen, false);
    buf_append(out_archive, cbuf, clen);
    if (clen % 2 != 0) buf_push(out_archive, '\n');
    append_ar_header(out_archive, dname, mtime, 0, 0, 0100644, dlen, false);
    buf_append(out_archive, dbuf, dlen);
    if (dlen % 2 != 0) buf_push(out_archive, '\n');

    free(cbuf);
    free(dbuf);
}

static void push_case(Buf *cases, const char *id, const uint8_t *data, size_t len) {
    uint32_t ilen = (uint32_t)strlen(id);
    buf_u32_le(cases, ilen);
    buf_u32_le(cases, (uint32_t)len);
    buf_append(cases, id, ilen);
    buf_append(cases, data, len);
}

static Buf make_valid_gnu_small(void) {
    Buf b = {0};
    buf_append(&b, "!<arch>\n", 8);
    append_ar_header(&b, "//", 0, 0, 0, 0, 26, true);
    buf_append(&b, "very_long_member_name.o/\n\n", 26);
    append_ar_header(&b, "a.o/", 100, 0, 0, 0100644, 3, false);
    buf_append(&b, "abc\n", 4);
    append_ar_header(&b, "/0", 100, 0, 0, 0100644, 5, false);
    buf_append(&b, "hello\n", 6);
    return b;
}

static Buf make_valid_bsd_small(void) {
    Buf b = {0};
    buf_append(&b, "!<arch>\n", 8);
    append_ar_header(&b, "#1/8", 100, 0, 0, 0100644, 11, false);
    buf_append(&b, "long.o\0\0abc\n", 12);
    return b;
}

static void generate_negative_cases(Buf *cases) {
    char id[64];

    /* 1. Bad/truncated magic (16 cases) */
    for (int i = 0; i < 8; i++) {
        snprintf(id, sizeof(id), "neg_magic_trunc_%02d", i);
        push_case(cases, id, (const uint8_t *)"!<arch>\n", (size_t)i);
    }
    const char *bad_magics[8] = {
        "!<arch>\r", "!<ARCH>\n", "!<arhc>\n", "PK\x03\x04\x00\x00\x00\x00",
        "ustar\x00\x30\x30", "\x00\x00\x00\x00\x00\x00\x00\x00", "!<arch> ", "!<arch>\x00"
    };
    for (int i = 0; i < 8; i++) {
        snprintf(id, sizeof(id), "neg_magic_wrong_%02d", i);
        push_case(cases, id, (const uint8_t *)bad_magics[i], 8);
    }

    /* 2. Truncated header (16 cases) */
    Buf base = make_valid_gnu_small();
    size_t hdr_cuts[16] = {9, 10, 16, 24, 32, 40, 50, 67, 95, 100, 120, 140, 152, 160, 180, 210};
    for (int i = 0; i < 16; i++) {
        snprintf(id, sizeof(id), "neg_trunc_hdr_%02d", i);
        size_t cut = hdr_cuts[i];
        if (cut >= base.len) cut = base.len - 1;
        push_case(cases, id, base.data, cut);
    }

    /* 3. Corrupt header trailer `\n (16 cases) */
    const uint8_t bad_fmags[8][2] = {
        {'`', ' '}, {'`', '\0'}, {'`', '\r'}, {' ', '\n'},
        {'\'', '\n'}, {'\0', '\0'}, {'\xff', '\n'}, {'`', 'X'}
    };
    for (int i = 0; i < 8; i++) {
        Buf c = make_valid_gnu_small();
        c.data[8 + 58] = bad_fmags[i][0];
        c.data[8 + 59] = bad_fmags[i][1];
        snprintf(id, sizeof(id), "neg_fmag_first_%02d", i);
        push_case(cases, id, c.data, c.len);
        buf_free(&c);
    }
    for (int i = 0; i < 8; i++) {
        Buf c = make_valid_gnu_small();
        size_t off = 8 + 60 + 26 + 60 + 4; /* third header */
        c.data[off + 58] = bad_fmags[i][0];
        c.data[off + 59] = bad_fmags[i][1];
        snprintf(id, sizeof(id), "neg_fmag_later_%02d", i);
        push_case(cases, id, c.data, c.len);
        buf_free(&c);
    }

    /* 4. Bad GNU // string table & offsets (20 cases) */
    for (int i = 0; i < 20; i++) {
        Buf c = {0};
        snprintf(id, sizeof(id), "neg_strtab_%02d", i);
        if (i < 4) {
            /* Out of bounds offset into // */
            const char *offs[4] = {"/26", "/25", "/999", "/999999"};
            c = make_valid_gnu_small();
            size_t off = 8 + 60 + 26 + 60 + 4;
            memset(c.data + off, ' ', 16);
            memcpy(c.data + off, offs[i], strlen(offs[i]));
        } else if (i < 7) {
            /* Reference /0 without any // table */
            buf_append(&c, "!<arch>\n", 8);
            const char *refs[3] = {"/0", "/1", "/10"};
            append_ar_header(&c, refs[i - 4], 100, 0, 0, 0100644, 4, false);
            buf_append(&c, "abcd", 4);
        } else if (i < 10) {
            /* Duplicate // table */
            c = make_valid_gnu_small();
            append_ar_header(&c, "//", 0, 0, 0, 0, 6, true);
            buf_append(&c, "x.o/\n\n", 6);
            if (i == 8) {
                append_ar_header(&c, "/0", 100, 0, 0, 0100644, 2, false);
                buf_append(&c, "ok", 2);
            } else if (i == 9) {
                append_ar_header(&c, "b.o/", 100, 0, 0, 0100644, 2, false);
                buf_append(&c, "ok", 2);
            }
        } else if (i < 13) {
            /* Non-digit / negative / trailing junk in /<offset> */
            const char *tags[3] = {"/abc", "/-1", "/0x"};
            c = make_valid_gnu_small();
            size_t off = 8 + 60 + 26 + 60 + 4;
            memset(c.data + off, ' ', 16);
            memcpy(c.data + off, tags[i - 10], strlen(tags[i - 10]));
        } else if (i < 16) {
            /* Mid-name offset into // (valid in libarchive C-string, invalid name boundary in Hirsel) */
            const char *offs[3] = {"/1", "/5", "/10"};
            c = make_valid_gnu_small();
            size_t off = 8 + 60 + 26 + 60 + 4;
            memset(c.data + off, ' ', 16);
            memcpy(c.data + off, offs[i - 13], strlen(offs[i - 13]));
        } else {
            /* Malformed // table content (no slash before newline, no newline, bad trailing pad) */
            buf_append(&c, "!<arch>\n", 8);
            const char *tabs[4] = {"no_slash\n\n", "no_newline", "a.o/\nX", "/\n"};
            size_t tl = strlen(tabs[i - 16]);
            append_ar_header(&c, "//", 0, 0, 0, 0, tl, true);
            buf_append(&c, tabs[i - 16], tl);
            if (tl % 2 != 0) buf_push(&c, '\n');
            append_ar_header(&c, "/0", 100, 0, 0, 0100644, 2, false);
            buf_append(&c, "hi", 2);
        }
        push_case(cases, id, c.data, c.len);
        buf_free(&c);
    }

    /* 5. Bad numeric fields & empty name (20 cases) */
    for (int i = 0; i < 20; i++) {
        Buf c = {0};
        buf_append(&c, "!<arch>\n", 8);
        append_ar_header(&c, "a.o/", 100, 0, 0, 0100644, 4, false);
        buf_append(&c, "abcd", 4);
        snprintf(id, sizeof(id), "neg_field_%02d", i);
        if (i < 4) {
            /* Non-decimal / blank / negative size */
            const char *s[4] = {"4x        ", "          ", "-4        ", " 4        "};
            memcpy(c.data + 8 + 48, s[i], 10);
        } else if (i < 8) {
            /* Bad mtime */
            const char *s[4] = {"12a         ", "            ", "-1          ", " 100        "};
            memcpy(c.data + 8 + 16, s[i - 4], 12);
        } else if (i < 12) {
            /* Bad mode (non-octal 8/9, alpha, blank) */
            const char *s[4] = {"100684  ", "999     ", "abc     ", "        "};
            memcpy(c.data + 8 + 40, s[i - 8], 8);
        } else if (i < 16) {
            /* Bad uid / gid */
            if (i == 12) memcpy(c.data + 8 + 28, "12a   ", 6);
            else if (i == 13) memcpy(c.data + 8 + 28, "-1    ", 6);
            else if (i == 14) memcpy(c.data + 8 + 34, "12a   ", 6);
            else memcpy(c.data + 8 + 34, "-1    ", 6);
        } else {
            /* Empty all-space name or invalid characters in short name */
            if (i == 16) memset(c.data + 8, ' ', 16);
            else if (i == 17) { memset(c.data + 8, ' ', 16); memcpy(c.data + 8, "a\0b/", 4); }
            else if (i == 18) { memset(c.data + 8, ' ', 16); memcpy(c.data + 8, "a:b/", 4); }
            else { memset(c.data + 8, ' ', 16); memcpy(c.data + 8, "a\\b/", 4); }
        }
        push_case(cases, id, c.data, c.len);
        buf_free(&c);
    }

    /* 6. Truncated payloads & odd-byte padding errors (16 cases) */
    for (int i = 0; i < 16; i++) {
        Buf c = {0};
        snprintf(id, sizeof(id), "neg_body_pad_%02d", i);
        if (i < 8) {
            /* Truncated payload (declared 20, actual 0..19) */
            size_t actual[8] = {0, 1, 5, 10, 15, 18, 19, 19};
            buf_append(&c, "!<arch>\n", 8);
            append_ar_header(&c, "t.o/", 100, 0, 0, 0100644, 20, false);
            buf_fill(&c, actual[i], 'z');
            if (i == 7) {
                /* Declared 21 (odd), 21 bytes present, missing pad byte */
                c.len = 0;
                buf_append(&c, "!<arch>\n", 8);
                append_ar_header(&c, "t.o/", 100, 0, 0, 0100644, 21, false);
                buf_fill(&c, 21, 'z');
            }
        } else if (i < 12) {
            /* Wrong odd-byte pad character at EOF */
            const uint8_t pads[4] = {' ', '\0', 'X', '\r'};
            buf_append(&c, "!<arch>\n", 8);
            append_ar_header(&c, "odd.o/", 100, 0, 0, 0100644, 3, false);
            buf_append(&c, "abc", 3);
            buf_push(&c, pads[i - 8]);
        } else {
            /* Wrong odd-byte pad character before second valid member */
            const uint8_t pads[4] = {' ', '\0', 'X', '\r'};
            buf_append(&c, "!<arch>\n", 8);
            append_ar_header(&c, "odd.o/", 100, 0, 0, 0100644, 3, false);
            buf_append(&c, "abc", 3);
            buf_push(&c, pads[i - 12]);
            append_ar_header(&c, "next.o/", 100, 0, 0, 0100644, 4, false);
            buf_append(&c, "wxyz", 4);
        }
        push_case(cases, id, c.data, c.len);
        buf_free(&c);
    }

    /* 7. Bad BSD #1/ inline names (24 cases to reach 128 total negative cases) */
    for (int i = 0; i < 24; i++) {
        Buf c = {0};
        snprintf(id, sizeof(id), "neg_bsd_%02d", i);
        if (i < 4) {
            /* #1/0, #1/12x, #1/abc, #1/-1 */
            const char *tags[4] = {"#1/0", "#1/12x", "#1/abc", "#1/-1"};
            buf_append(&c, "!<arch>\n", 8);
            append_ar_header(&c, tags[i], 100, 0, 0, 0100644, 4, false);
            buf_append(&c, "abcd", 4);
        } else if (i < 10) {
            /* #1/len > member size */
            size_t lens[6] = {5, 8, 16, 100, 4096, 9999999};
            char tag[32];
            snprintf(tag, sizeof(tag), "#1/%zu", lens[i - 4]);
            buf_append(&c, "!<arch>\n", 8);
            append_ar_header(&c, tag, 100, 0, 0, 0100644, 4, false);
            buf_append(&c, "abcd", 4);
        } else if (i < 14) {
            /* Truncated inside #1/ name or body */
            c = make_valid_bsd_small();
            size_t cuts[4] = {68, 70, 74, 78};
            c.len = cuts[i - 10];
        } else if (i < 18) {
            /* All-NUL name, internal NUL, newline in name, non-UTF8 in #1/ */
            buf_append(&c, "!<arch>\n", 8);
            append_ar_header(&c, "#1/4", 100, 0, 0, 0100644, 8, false);
            if (i == 14) buf_append(&c, "\0\0\0\0body", 8);
            else if (i == 15) buf_append(&c, "a\0b\0body", 8);
            else if (i == 16) buf_append(&c, "a\nb\0body", 8);
            else buf_append(&c, "\xff\xfe.o" "body", 8);
        } else {
            /* Path traversal & unsafe names in #1/ */
            const char *badnames[6] = {
                "../evil.o", "/abs.o", "a/../b.o", "dir/", "a\\b.o", "C:a.o"
            };
            const char *nm = badnames[i - 18];
            size_t nl = strlen(nm);
            char tag[32];
            snprintf(tag, sizeof(tag), "#1/%zu", nl);
            buf_append(&c, "!<arch>\n", 8);
            append_ar_header(&c, tag, 100, 0, 0, 0100644, nl + 4, false);
            buf_append(&c, nm, nl);
            buf_append(&c, "body", 4);
            if ((nl + 4) % 2 != 0) buf_push(&c, '\n');
        }
        push_case(cases, id, c.data, c.len);
        buf_free(&c);
    }

    /* 8. Format boundaries (8 cases: documented contract differences) */
    {
        /* boundary_00: GNU thin archive */
        const char *thin =
            "!<thin>\n"
            "//                                              30        `\n"
            "first.o/\nquite-a-long-name.o/\n"
            "/0              0           0     0     644     3         `\n"
            "/9              0           0     0     644     4         `\n";
        push_case(cases, "boundary_00_thin", (const uint8_t *)thin, strlen(thin));

        /* boundary_01: /SYM64/ symbol index */
        Buf c = {0};
        buf_append(&c, "!<arch>\n", 8);
        append_ar_header(&c, "/SYM64/", 0, 0, 0, 0, 8, true);
        buf_fill(&c, 8, 0);
        push_case(cases, "boundary_01_sym64", c.data, c.len);
        buf_free(&c);

        /* boundary_02: __.SYMDEF index */
        buf_append(&c, "!<arch>\n", 8);
        append_ar_header(&c, "__.SYMDEF", 0, 0, 0, 0100644, 8, false);
        buf_fill(&c, 8, 0);
        push_case(cases, "boundary_02_symdef", c.data, c.len);
        buf_free(&c);

        /* boundary_03: empty // table */
        buf_append(&c, "!<arch>\n", 8);
        append_ar_header(&c, "//", 0, 0, 0, 0, 0, true);
        push_case(cases, "boundary_03_empty_strtab", c.data, c.len);
        buf_free(&c);

        /* boundary_04: path traversal in GNU // */
        buf_append(&c, "!<arch>\n", 8);
        append_ar_header(&c, "//", 0, 0, 0, 0, 12, true);
        buf_append(&c, "../evil.o/\n\n", 12);
        append_ar_header(&c, "/0", 100, 0, 0, 0100644, 4, false);
        buf_append(&c, "body", 4);
        push_case(cases, "boundary_04_gnu_traversal", c.data, c.len);
        buf_free(&c);

        /* boundary_05: non-UTF-8 in GNU // */
        buf_append(&c, "!<arch>\n", 8);
        append_ar_header(&c, "//", 0, 0, 0, 0, 8, true);
        buf_append(&c, "\xff\xfe.o/\n\n\n", 8);
        append_ar_header(&c, "/0", 100, 0, 0, 0100644, 4, false);
        buf_append(&c, "body", 4);
        push_case(cases, "boundary_05_gnu_nonutf8", c.data, c.len);
        buf_free(&c);

        /* boundary_06: odd-sized GNU // table with record-level \n pad */
        buf_append(&c, "!<arch>\n", 8);
        append_ar_header(&c, "//", 0, 0, 0, 0, 7, true);
        buf_append(&c, "abc.o/\n\n", 8);
        append_ar_header(&c, "/0", 100, 0, 0, 0100644, 4, false);
        buf_append(&c, "body", 4);
        push_case(cases, "boundary_06_odd_strtab", c.data, c.len);
        buf_free(&c);

        /* boundary_07: valid member followed by corrupt second member */
        buf_append(&c, "!<arch>\n", 8);
        append_ar_header(&c, "good.o/", 100, 0, 0, 0100644, 4, false);
        buf_append(&c, "good", 4);
        append_ar_header(&c, "bad.o/", 100, 0, 0, 0100644, 100, false);
        buf_append(&c, "short", 5);
        push_case(cases, "boundary_07_member_then_bad", c.data, c.len);
        buf_free(&c);
    }

    buf_free(&base);
}

static void cmd_generate(const char *dir) {
    uint64_t rng = 0x41524348ULL;
    Buf gnu_bin = {0}, bsd_bin = {0}, deb_bin = {0}, cases_bin = {0};
    Buf gnu0_names = {0}, gnu0_target_body = {0};
    char gnu0_target[64] = {0};

    /* 64 GNU archives */
    buf_u32_le(&gnu_bin, 64);
    for (int i = 0; i < 64; i++) {
        size_t count, min_body, span;
        if (i < 8) {
            count = 4096;
            min_body = 64;
            span = 320;
        } else if (i < 24) {
            count = 1024 + (size_t)(splitmix64(&rng) % 1025);
            min_body = 256;
            span = 768;
        } else {
            count = 512 + (size_t)(splitmix64(&rng) % 513);
            min_body = 512;
            span = 1280;
        }
        Buf arch = {0};
        char target[64];
        generate_gnu_archive(
            i, count, min_body, span, &rng, &arch, target,
            i == 0 ? &gnu0_names : NULL,
            i == 0 ? &gnu0_target_body : NULL
        );
        if (i == 0) strcpy(gnu0_target, target);
        uint32_t tlen = (uint32_t)strlen(target);
        buf_u32_le(&gnu_bin, tlen);
        buf_u32_le(&gnu_bin, (uint32_t)arch.len);
        buf_append(&gnu_bin, target, tlen);
        buf_append(&gnu_bin, arch.data, arch.len);
        buf_free(&arch);
    }

    /* 48 BSD archives */
    buf_u32_le(&bsd_bin, 48);
    for (int i = 0; i < 48; i++) {
        size_t count, min_body, span;
        if (i < 16) {
            count = 1024 + (size_t)(splitmix64(&rng) % 1025);
            min_body = 128;
            span = 384;
        } else {
            count = 512 + (size_t)(splitmix64(&rng) % 513);
            min_body = 256;
            span = 512;
        }
        Buf arch = {0};
        char target[64];
        generate_bsd_archive(i, count, min_body, span, &rng, &arch, target);
        uint32_t tlen = (uint32_t)strlen(target);
        buf_u32_le(&bsd_bin, tlen);
        buf_u32_le(&bsd_bin, (uint32_t)arch.len);
        buf_append(&bsd_bin, target, tlen);
        buf_append(&bsd_bin, arch.data, arch.len);
        buf_free(&arch);
    }

    /* 16 .deb archives */
    buf_u32_le(&deb_bin, 16);
    for (int i = 0; i < 16; i++) {
        Buf arch = {0};
        char target[64];
        generate_deb_archive(i, &rng, &arch, target);
        uint32_t tlen = (uint32_t)strlen(target);
        buf_u32_le(&deb_bin, tlen);
        buf_u32_le(&deb_bin, (uint32_t)arch.len);
        buf_append(&deb_bin, target, tlen);
        buf_append(&deb_bin, arch.data, arch.len);
        buf_free(&arch);
    }

    generate_negative_cases(&cases_bin);

    write_file(dir, "gnu.bin", gnu_bin.data, gnu_bin.len);
    write_file(dir, "bsd.bin", bsd_bin.data, bsd_bin.len);
    write_file(dir, "deb.bin", deb_bin.data, deb_bin.len);
    write_file(dir, "cases.bin", cases_bin.data, cases_bin.len);
    write_file(dir, "gnu0.names", gnu0_names.data, gnu0_names.len);
    write_file(dir, "gnu0.target", (const uint8_t *)gnu0_target, strlen(gnu0_target));
    write_file(dir, "gnu0.target.bin", gnu0_target_body.data, gnu0_target_body.len);

    buf_free(&gnu_bin);
    buf_free(&bsd_bin);
    buf_free(&deb_bin);
    buf_free(&cases_bin);
    buf_free(&gnu0_names);
    buf_free(&gnu0_target_body);
}

/* ---------------- Archive Bundle Loading ---------------- */

typedef struct {
    char *target;
    uint8_t *data;
    size_t len;
} ArchBuf;

typedef struct {
    ArchBuf *items;
    size_t count;
    uint8_t *backing;
} ArchList;

static ArchList load_arch_list(const char *dir, const char *name) {
    size_t raw_len = 0;
    uint8_t *raw = read_file(dir, name, &raw_len);
    if (raw_len < 4) die("short archive list");
    uint32_t count = read_u32_le(raw);
    size_t at = 4;
    ArchList list;
    list.items = xmalloc(count * sizeof(ArchBuf));
    list.count = count;
    list.backing = raw;
    for (uint32_t i = 0; i < count; i++) {
        if (at + 8 > raw_len) die("short frame header");
        uint32_t tlen = read_u32_le(raw + at);
        uint32_t alen = read_u32_le(raw + at + 4);
        at += 8;
        if (at + tlen + alen > raw_len) die("short frame payload");
        char *t = xmalloc(tlen + 1);
        memcpy(t, raw + at, tlen);
        t[tlen] = '\0';
        at += tlen;
        list.items[i].target = t;
        list.items[i].data = raw + at;
        list.items[i].len = alen;
        at += alen;
    }
    return list;
}

static void free_arch_list(ArchList *list) {
    for (size_t i = 0; i < list->count; i++) free(list->items[i].target);
    free(list->items);
    free(list->backing);
}

/* ---------------- Libarchive Operations ---------------- */

typedef struct {
    char *name;
    size_t name_len;
    uint8_t *body;
    size_t body_len;
    uint64_t mode, uid, gid, mtime;
} MemItem;

typedef struct {
    MemItem *items;
    size_t count;
    size_t cap;
} MemTable;

static void mem_table_free(MemTable *t) {
    for (size_t i = 0; i < t->count; i++) {
        free(t->items[i].name);
        free(t->items[i].body);
    }
    free(t->items);
    t->items = NULL;
    t->count = 0;
    t->cap = 0;
}

static void read_archive_to_table(const uint8_t *data, size_t len, MemTable *out) {
    struct archive *a = archive_read_new();
    if (!a) die("archive_read_new failed");
    if (archive_read_support_format_ar(a) != ARCHIVE_OK) die("support_format_ar failed");
    if (archive_read_open_memory(a, data, len) != ARCHIVE_OK) die("open_memory failed");
    struct archive_entry *e = NULL;
    int r;
    while ((r = archive_read_next_header(a, &e)) == ARCHIVE_OK) {
        const char *name = archive_entry_pathname(e);
        if (is_symbol_index_name(name)) continue;
        int64_t sz = archive_entry_size(e);
        if (sz < 0) die("negative size");
        if (out->count == out->cap) {
            out->cap = out->cap ? out->cap * 2 : 64;
            out->items = xrealloc(out->items, out->cap * sizeof(MemItem));
        }
        MemItem *m = &out->items[out->count++];
        m->name_len = strlen(name);
        m->name = xmalloc(m->name_len + 1);
        memcpy(m->name, name, m->name_len + 1);
        m->body_len = (size_t)sz;
        m->body = xmalloc(m->body_len);
        size_t off = 0;
        while (off < m->body_len) {
            ssize_t n = archive_read_data(a, m->body + off, m->body_len - off);
            if (n <= 0) die("archive_read_data failed");
            off += (size_t)n;
        }
        m->mode = (uint64_t)archive_entry_mode(e);
        m->uid = (uint64_t)archive_entry_uid(e);
        m->gid = (uint64_t)archive_entry_gid(e);
        m->mtime = (uint64_t)archive_entry_mtime(e);
    }
    if (r != ARCHIVE_EOF) die("archive_read_next_header failed");
    archive_read_free(a);
}

static void append_manifest_for_archive(
    size_t arch_idx,
    const uint8_t *data,
    size_t len,
    Buf *manifest
) {
    MemTable t = {0};
    read_archive_to_table(data, len, &t);
    char line[512];
    char hex[65];
    for (size_t i = 0; i < t.count; i++) {
        MemItem *m = &t.items[i];
        sha256_hex(m->body, m->body_len, hex);
        int k = snprintf(
            line, sizeof(line), "%zu\t%s\t%zu\t%" PRIu64 "\t%" PRIu64 "\t%" PRIu64 "\t%" PRIu64 "\t%s\n",
            arch_idx, m->name, m->body_len, m->mode, m->uid, m->gid, m->mtime, hex
        );
        buf_append(manifest, line, (size_t)k);
    }
    mem_table_free(&t);
}

static size_t write_one_archive(
    const MemTable *t,
    bool gnu,
    uint8_t *out_buf,
    size_t out_cap
) {
    struct archive *a = archive_write_new();
    if (!a) die("archive_write_new failed");
    int r = gnu ? archive_write_set_format_ar_svr4(a) : archive_write_set_format_ar_bsd(a);
    if (r != ARCHIVE_OK) die("set_format_ar failed");
    archive_write_set_bytes_per_block(a, 0);
    size_t used = 0;
    if (archive_write_open_memory(a, out_buf, out_cap, &used) != ARCHIVE_OK) {
        die("write_open_memory failed");
    }
    struct archive_entry *e = archive_entry_new();
    if (!e) die("archive_entry_new failed");

    if (gnu) {
        Buf strtab = {0};
        for (size_t i = 0; i < t->count; i++) {
            if (t->items[i].name_len > 15) {
                buf_append(&strtab, t->items[i].name, t->items[i].name_len);
                buf_append(&strtab, "/\n", 2);
            }
        }
        if (strtab.len > 0) {
            if (strtab.len % 2 != 0) buf_push(&strtab, '\n');
            archive_entry_clear(e);
            archive_entry_set_pathname(e, "//");
            archive_entry_set_size(e, (la_int64_t)strtab.len);
            if (archive_write_header(a, e) != ARCHIVE_OK) die("write // header failed");
            if (archive_write_data(a, strtab.data, strtab.len) != (ssize_t)strtab.len) {
                die("write // data failed");
            }
        }
        buf_free(&strtab);
    }

    for (size_t i = 0; i < t->count; i++) {
        const MemItem *m = &t->items[i];
        archive_entry_clear(e);
        archive_entry_set_pathname(e, m->name);
        archive_entry_set_size(e, (la_int64_t)m->body_len);
        archive_entry_set_filetype(e, AE_IFREG);
        archive_entry_set_mode(e, (mode_t)m->mode);
        archive_entry_set_uid(e, (la_int64_t)m->uid);
        archive_entry_set_gid(e, (la_int64_t)m->gid);
        archive_entry_set_mtime(e, (time_t)m->mtime, 0);
        if (archive_write_header(a, e) != ARCHIVE_OK) {
            fprintf(stderr, "write header failed for %s: %s\n", m->name, archive_error_string(a));
            exit(1);
        }
        if (m->body_len > 0) {
            if (archive_write_data(a, m->body, m->body_len) != (ssize_t)m->body_len) {
                die("write data failed");
            }
        }
    }

    archive_entry_free(e);
    if (archive_write_close(a) != ARCHIVE_OK) die("write_close failed");
    archive_write_free(a);
    return used;
}

static const char *verdict_one(const uint8_t *data, size_t len) {
    struct archive *a = archive_read_new();
    if (!a) die("archive_read_new failed");
    archive_read_support_format_ar(a);
    if (archive_read_open_memory(a, data, len) != ARCHIVE_OK) {
        archive_read_free(a);
        return "rejected_open";
    }
    struct archive_entry *e = NULL;
    int r;
    uint8_t sink[4096];
    while ((r = archive_read_next_header(a, &e)) == ARCHIVE_OK) {
        int64_t rem = archive_entry_size(e);
        if (rem < 0) {
            archive_read_free(a);
            return "rejected_data";
        }
        while (rem > 0) {
            size_t want = (size_t)rem < sizeof(sink) ? (size_t)rem : sizeof(sink);
            ssize_t n = archive_read_data(a, sink, want);
            if (n <= 0) {
                archive_read_free(a);
                return "rejected_data";
            }
            rem -= n;
        }
    }
    archive_read_free(a);
    if (r != ARCHIVE_EOF) return "rejected_header";
    return "accepted";
}

static void cmd_check(const char *dir) {
    ArchList gnu = load_arch_list(dir, "gnu.bin");
    ArchList bsd = load_arch_list(dir, "bsd.bin");
    ArchList deb = load_arch_list(dir, "deb.bin");

    Buf manifest = {0};
    Buf peer_gnu_bin = {0};
    Buf peer_bsd_bin = {0};
    uint8_t *scratch = xmalloc(8 * 1024 * 1024);

    buf_u32_le(&peer_gnu_bin, (uint32_t)gnu.count);
    for (size_t i = 0; i < gnu.count; i++) {
        append_manifest_for_archive(i, gnu.items[i].data, gnu.items[i].len, &manifest);
        MemTable t = {0};
        read_archive_to_table(gnu.items[i].data, gnu.items[i].len, &t);
        size_t used = write_one_archive(&t, true, scratch, 8 * 1024 * 1024);
        uint32_t tlen = (uint32_t)strlen(gnu.items[i].target);
        buf_u32_le(&peer_gnu_bin, tlen);
        buf_u32_le(&peer_gnu_bin, (uint32_t)used);
        buf_append(&peer_gnu_bin, gnu.items[i].target, tlen);
        buf_append(&peer_gnu_bin, scratch, used);
        mem_table_free(&t);
    }

    buf_u32_le(&peer_bsd_bin, (uint32_t)bsd.count);
    for (size_t i = 0; i < bsd.count; i++) {
        append_manifest_for_archive(gnu.count + i, bsd.items[i].data, bsd.items[i].len, &manifest);
        MemTable t = {0};
        read_archive_to_table(bsd.items[i].data, bsd.items[i].len, &t);
        size_t used = write_one_archive(&t, false, scratch, 8 * 1024 * 1024);
        uint32_t tlen = (uint32_t)strlen(bsd.items[i].target);
        buf_u32_le(&peer_bsd_bin, tlen);
        buf_u32_le(&peer_bsd_bin, (uint32_t)used);
        buf_append(&peer_bsd_bin, bsd.items[i].target, tlen);
        buf_append(&peer_bsd_bin, scratch, used);
        mem_table_free(&t);
    }

    for (size_t i = 0; i < deb.count; i++) {
        append_manifest_for_archive(gnu.count + bsd.count + i, deb.items[i].data, deb.items[i].len, &manifest);
    }

    write_file(dir, "peer.manifest", manifest.data, manifest.len);
    write_file(dir, "peer_gnu.bin", peer_gnu_bin.data, peer_gnu_bin.len);
    write_file(dir, "peer_bsd.bin", peer_bsd_bin.data, peer_bsd_bin.len);

    /* Negative & boundary verdicts */
    size_t clen = 0;
    uint8_t *cbuf = read_file(dir, "cases.bin", &clen);
    Buf verdicts = {0};
    size_t at = 0;
    while (at < clen) {
        if (clen - at < 8) die("short case header");
        uint32_t ilen = read_u32_le(cbuf + at);
        uint32_t dlen = read_u32_le(cbuf + at + 4);
        at += 8;
        if (clen - at < ilen + dlen) die("short case body");
        buf_append(&verdicts, cbuf + at, ilen);
        at += ilen;
        buf_push(&verdicts, '\t');
        const char *v = verdict_one(cbuf + at, dlen);
        buf_append(&verdicts, v, strlen(v));
        buf_push(&verdicts, '\n');
        at += dlen;
    }
    write_file(dir, "peer.verdicts", verdicts.data, verdicts.len);

    free(cbuf);
    free(scratch);
    buf_free(&verdicts);
    buf_free(&manifest);
    buf_free(&peer_gnu_bin);
    buf_free(&peer_bsd_bin);
    free_arch_list(&gnu);
    free_arch_list(&bsd);
    free_arch_list(&deb);
}

static void cmd_read_back(const char *dir) {
    ArchList gnu = load_arch_list(dir, "hirsel_gnu.bin");
    ArchList bsd = load_arch_list(dir, "hirsel_bsd.bin");
    ArchList deb = load_arch_list(dir, "hirsel_deb.bin");
    Buf manifest = {0};
    for (size_t i = 0; i < gnu.count; i++) {
        append_manifest_for_archive(i, gnu.items[i].data, gnu.items[i].len, &manifest);
    }
    for (size_t i = 0; i < bsd.count; i++) {
        append_manifest_for_archive(gnu.count + i, bsd.items[i].data, bsd.items[i].len, &manifest);
    }
    for (size_t i = 0; i < deb.count; i++) {
        append_manifest_for_archive(gnu.count + bsd.count + i, deb.items[i].data, deb.items[i].len, &manifest);
    }
    write_file(dir, "cross_peer.manifest", manifest.data, manifest.len);
    buf_free(&manifest);
    free_arch_list(&gnu);
    free_arch_list(&bsd);
    free_arch_list(&deb);
}

/* ---------------- Timed Kernels ---------------- */

static void load_all_archives(const char *dir, ArchList lists[3]) {
    lists[0] = load_arch_list(dir, "gnu.bin");
    lists[1] = load_arch_list(dir, "bsd.bin");
    lists[2] = load_arch_list(dir, "deb.bin");
}

static void free_all_archives(ArchList lists[3]) {
    free_arch_list(&lists[0]);
    free_arch_list(&lists[1]);
    free_arch_list(&lists[2]);
}

static void cmd_index(const char *dir, const char *perf_dir) {
    ArchList lists[3];
    load_all_archives(dir, lists);

    uint64_t units = 0;
    uint64_t acc = 14695981039346656037ULL;

    perf_ctl(perf_dir, "enable\n");
    uint64_t begin = mono_ns();

    for (int g = 0; g < 3; g++) {
        for (size_t i = 0; i < lists[g].count; i++) {
            struct archive *a = archive_read_new();
            if (!a) die("archive_read_new");
            if (archive_read_support_format_ar(a) != ARCHIVE_OK) die("support_format_ar");
            if (archive_read_open_memory(a, lists[g].items[i].data, lists[g].items[i].len) != ARCHIVE_OK) {
                die("open_memory");
            }
            struct archive_entry *e = NULL;
            int r;
            while ((r = archive_read_next_header(a, &e)) == ARCHIVE_OK) {
                const char *name = archive_entry_pathname(e);
                if (is_symbol_index_name(name)) continue;
                size_t nl = strlen(name);
                acc = mix64(acc, (uint64_t)nl);
                acc = mix64(acc, (uint64_t)(uint8_t)name[0]);
                acc = mix64(acc, (uint64_t)(uint8_t)name[nl - 1]);
                acc = mix64(acc, (uint64_t)archive_entry_size(e));
                acc = mix64(acc, (uint64_t)archive_entry_mode(e));
                acc = mix64(acc, (uint64_t)archive_entry_uid(e));
                acc = mix64(acc, (uint64_t)archive_entry_gid(e));
                acc = mix64(acc, (uint64_t)archive_entry_mtime(e));
                units++;
            }
            if (r != ARCHIVE_EOF) die("next_header");
            archive_read_free(a);
        }
    }

    uint64_t ns = mono_ns() - begin;
    perf_ctl(perf_dir, "disable\n");

    char msg[128], digest[65];
    int k = snprintf(msg, sizeof(msg), "%" PRIu64 ":%" PRIu64, units, acc);
    sha256_hex((const uint8_t *)msg, (size_t)k, digest);
    printf("{\"op\":\"index\",\"units\":%" PRIu64 ",\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
           units, digest, ns);
    free_all_archives(lists);
}

static void cmd_lookup_one(const char *dir, const char *perf_dir) {
    ArchList lists[3];
    load_all_archives(dir, lists);

    size_t buf_cap = 1024 * 1024;
    uint8_t *buf = xmalloc(buf_cap);
    memset(buf, 1, buf_cap);

    uint64_t units = 0;
    uint64_t acc = 14695981039346656037ULL;

    perf_ctl(perf_dir, "enable\n");
    uint64_t begin = mono_ns();

    for (int g = 0; g < 3; g++) {
        for (size_t i = 0; i < lists[g].count; i++) {
            const char *target = lists[g].items[i].target;
            struct archive *a = archive_read_new();
            if (!a) die("archive_read_new");
            if (archive_read_support_format_ar(a) != ARCHIVE_OK) die("support_format_ar");
            if (archive_read_open_memory(a, lists[g].items[i].data, lists[g].items[i].len) != ARCHIVE_OK) {
                die("open_memory");
            }
            struct archive_entry *e = NULL;
            int r;
            bool found = false;
            while ((r = archive_read_next_header(a, &e)) == ARCHIVE_OK) {
                const char *name = archive_entry_pathname(e);
                if (name && strcmp(name, target) == 0) {
                    size_t sz = (size_t)archive_entry_size(e);
                    if (sz > buf_cap) {
                        buf_cap = sz;
                        buf = xrealloc(buf, buf_cap);
                    }
                    size_t off = 0;
                    while (off < sz) {
                        ssize_t n = archive_read_data(a, buf + off, sz - off);
                        if (n <= 0) die("read_data");
                        off += (size_t)n;
                    }
                    uint64_t bsum = 0;
                    for (size_t j = 0; j < sz; j++) bsum += buf[j];
                    acc = mix64(acc, (uint64_t)sz);
                    if (sz > 0) {
                        acc = mix64(acc, (uint64_t)buf[0]);
                        acc = mix64(acc, (uint64_t)buf[sz / 2]);
                        acc = mix64(acc, (uint64_t)buf[sz - 1]);
                    }
                    acc = mix64(acc, bsum);
                    units++;
                    found = true;
                    break;
                }
            }
            if (!found) die("lookup target not found");
            archive_read_free(a);
        }
    }

    uint64_t ns = mono_ns() - begin;
    perf_ctl(perf_dir, "disable\n");

    char msg[128], digest[65];
    int k = snprintf(msg, sizeof(msg), "%" PRIu64 ":%" PRIu64, units, acc);
    sha256_hex((const uint8_t *)msg, (size_t)k, digest);
    printf("{\"op\":\"lookup-one\",\"units\":%" PRIu64 ",\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
           units, digest, ns);
    free(buf);
    free_all_archives(lists);
}

static void cmd_extract(const char *dir, const char *perf_dir) {
    ArchList lists[3];
    load_all_archives(dir, lists);

    uint64_t units = 0;
    uint64_t acc = 14695981039346656037ULL;

    perf_ctl(perf_dir, "enable\n");
    uint64_t begin = mono_ns();

    for (int g = 0; g < 3; g++) {
        for (size_t i = 0; i < lists[g].count; i++) {
            MemTable t = {0};
            read_archive_to_table(lists[g].items[i].data, lists[g].items[i].len, &t);
            for (size_t j = 0; j < t.count; j++) {
                MemItem *m = &t.items[j];
                acc = mix64(acc, (uint64_t)m->name_len);
                acc = mix64(acc, (uint64_t)(uint8_t)m->name[0]);
                acc = mix64(acc, (uint64_t)m->body_len);
                acc = mix64(acc, m->mode);
                acc = mix64(acc, m->uid);
                acc = mix64(acc, m->gid);
                acc = mix64(acc, m->mtime);
                if (m->body_len > 0) {
                    acc = mix64(acc, (uint64_t)m->body[0]);
                    acc = mix64(acc, (uint64_t)m->body[m->body_len - 1]);
                }
                units++;
            }
            mem_table_free(&t);
        }
    }

    uint64_t ns = mono_ns() - begin;
    perf_ctl(perf_dir, "disable\n");

    char msg[128], digest[65];
    int k = snprintf(msg, sizeof(msg), "%" PRIu64 ":%" PRIu64, units, acc);
    sha256_hex((const uint8_t *)msg, (size_t)k, digest);
    printf("{\"op\":\"extract\",\"units\":%" PRIu64 ",\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
           units, digest, ns);
    free_all_archives(lists);
}

static void cmd_write(const char *dir, const char *perf_dir, bool gnu) {
    ArchList list = load_arch_list(dir, gnu ? "gnu.bin" : "bsd.bin");
    MemTable *tables = xmalloc(list.count * sizeof(MemTable));
    uint8_t **outs = xmalloc(list.count * sizeof(uint8_t *));
    size_t *out_caps = xmalloc(list.count * sizeof(size_t));
    size_t *out_used = xmalloc(list.count * sizeof(size_t));
    uint64_t units = 0;

    for (size_t i = 0; i < list.count; i++) {
        memset(&tables[i], 0, sizeof(MemTable));
        read_archive_to_table(list.items[i].data, list.items[i].len, &tables[i]);
        units += tables[i].count;
        out_caps[i] = list.items[i].len + 262144;
        outs[i] = NULL;
        out_used[i] = 0;
    }

    perf_ctl(perf_dir, "enable\n");
    uint64_t begin = mono_ns();

    for (size_t i = 0; i < list.count; i++) {
        outs[i] = xmalloc(out_caps[i]);
        out_used[i] = write_one_archive(&tables[i], gnu, outs[i], out_caps[i]);
    }

    uint64_t ns = mono_ns() - begin;
    perf_ctl(perf_dir, "disable\n");

    Buf manifest = {0};
    for (size_t i = 0; i < list.count; i++) {
        append_manifest_for_archive(i, outs[i], out_used[i], &manifest);
    }
    char digest[65];
    sha256_hex(manifest.data, manifest.len, digest);
    printf("{\"op\":\"%s\",\"units\":%" PRIu64 ",\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
           gnu ? "write-gnu" : "write-bsd", units, digest, ns);

    buf_free(&manifest);
    for (size_t i = 0; i < list.count; i++) {
        mem_table_free(&tables[i]);
        free(outs[i]);
    }
    free(tables);
    free(outs);
    free(out_caps);
    free(out_used);
    free_arch_list(&list);
}

int main(int argc, char **argv) {
    if (argc < 3) die("usage: peer DIR op [perf_dir]");
    const char *dir = argv[1];
    const char *op = argv[2];
    const char *perf_dir = argc >= 4 ? argv[3] : NULL;
    if (strcmp(op, "generate") == 0) cmd_generate(dir);
    else if (strcmp(op, "check") == 0) cmd_check(dir);
    else if (strcmp(op, "read-back") == 0) cmd_read_back(dir);
    else if (strcmp(op, "index") == 0) cmd_index(dir, perf_dir);
    else if (strcmp(op, "lookup-one") == 0) cmd_lookup_one(dir, perf_dir);
    else if (strcmp(op, "extract") == 0) cmd_extract(dir, perf_dir);
    else if (strcmp(op, "write-gnu") == 0) cmd_write(dir, perf_dir, true);
    else if (strcmp(op, "write-bsd") == 0) cmd_write(dir, perf_dir, false);
    else die("unknown operation");
    return 0;
}
