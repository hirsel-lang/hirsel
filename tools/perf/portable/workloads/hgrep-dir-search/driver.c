#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

/* ---- SHA-256 ---- */

typedef struct {
    uint32_t h[8];
    uint8_t buf[64];
    size_t buf_len;
    uint64_t total_len;
} Sha256;

static const uint32_t SHA_K[64] = {
    0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u, 0x3956c25bu, 0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u,
    0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u, 0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u, 0xc19bf174u,
    0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu, 0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau,
    0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u, 0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u,
    0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu, 0x53380d13u, 0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
    0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u, 0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u,
    0x19a4c116u, 0x1e376c08u, 0x2748774cu, 0x34b0bcb5u, 0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
    0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u, 0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u,
};

static inline uint32_t rotr32(uint32_t x, unsigned n) {
    return (x >> n) | (x << (32u - n));
}

static void sha256_init(Sha256 *ctx) {
    ctx->h[0] = 0x6a09e667u;
    ctx->h[1] = 0xbb67ae85u;
    ctx->h[2] = 0x3c6ef372u;
    ctx->h[3] = 0xa54ff53au;
    ctx->h[4] = 0x510e527fu;
    ctx->h[5] = 0x9b05688cu;
    ctx->h[6] = 0x1f83d9abu;
    ctx->h[7] = 0x5be0cd19u;
    ctx->buf_len = 0;
    ctx->total_len = 0;
}

static void sha256_block(Sha256 *ctx, const uint8_t blk[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = ((uint32_t)blk[4 * i] << 24) |
               ((uint32_t)blk[4 * i + 1] << 16) |
               ((uint32_t)blk[4 * i + 2] << 8) |
               ((uint32_t)blk[4 * i + 3]);
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = ctx->h[0], b = ctx->h[1], c = ctx->h[2], d = ctx->h[3];
    uint32_t e = ctx->h[4], f = ctx->h[5], g = ctx->h[6], h = ctx->h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t s1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t t1 = h + s1 + ch + SHA_K[i] + w[i];
        uint32_t s0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t t2 = s0 + maj;
        h = g;
        g = f;
        f = e;
        e = d + t1;
        d = c;
        c = b;
        b = a;
        a = t1 + t2;
    }
    ctx->h[0] += a;
    ctx->h[1] += b;
    ctx->h[2] += c;
    ctx->h[3] += d;
    ctx->h[4] += e;
    ctx->h[5] += f;
    ctx->h[6] += g;
    ctx->h[7] += h;
}

static void sha256_update(Sha256 *ctx, const void *data, size_t len) {
    const uint8_t *p = (const uint8_t *)data;
    ctx->total_len += len;
    if (ctx->buf_len > 0) {
        size_t take = 64 - ctx->buf_len;
        if (take > len) {
            take = len;
        }
        memcpy(ctx->buf + ctx->buf_len, p, take);
        ctx->buf_len += take;
        p += take;
        len -= take;
        if (ctx->buf_len == 64) {
            sha256_block(ctx, ctx->buf);
            ctx->buf_len = 0;
        }
    }
    while (len >= 64) {
        sha256_block(ctx, p);
        p += 64;
        len -= 64;
    }
    if (len > 0) {
        memcpy(ctx->buf, p, len);
        ctx->buf_len = len;
    }
}

static void sha256_final_hex(Sha256 *ctx, char out_hex[65]) {
    uint64_t bit_len = ctx->total_len * 8u;
    uint8_t pad = 0x80u;
    sha256_update(ctx, &pad, 1);
    uint8_t zero = 0;
    while (ctx->buf_len != 56) {
        sha256_update(ctx, &zero, 1);
    }
    uint8_t len_be[8];
    for (int i = 0; i < 8; i++) {
        len_be[i] = (uint8_t)(bit_len >> (56 - 8 * i));
    }
    sha256_update(ctx, len_be, 8);
    static const char HEX[] = "0123456789abcdef";
    for (int i = 0; i < 8; i++) {
        for (int j = 0; j < 8; j++) {
            out_hex[i * 8 + j] = HEX[(ctx->h[i] >> (28 - 4 * j)) & 0xfu];
        }
    }
    out_hex[64] = '\0';
}

/* ---- Helpers ---- */

typedef struct {
    char *data;
    size_t len;
    size_t cap;
} Buf;

static void buf_init(Buf *b) {
    b->data = NULL;
    b->len = 0;
    b->cap = 0;
}

static void buf_free(Buf *b) {
    free(b->data);
    b->data = NULL;
    b->len = 0;
    b->cap = 0;
}

static void buf_reserve(Buf *b, size_t extra) {
    if (b->len + extra + 1 <= b->cap) {
        return;
    }
    size_t next = b->cap ? b->cap * 2 : 1024;
    while (next < b->len + extra + 1) {
        next *= 2;
    }
    char *p = (char *)realloc(b->data, next);
    if (!p) {
        perror("realloc");
        exit(1);
    }
    b->data = p;
    b->cap = next;
}

static void buf_append(Buf *b, const void *src, size_t n) {
    buf_reserve(b, n);
    if (n > 0) {
        memcpy(b->data + b->len, src, n);
    }
    b->len += n;
    b->data[b->len] = '\0';
}

static void buf_puts(Buf *b, const char *s) {
    buf_append(b, s, strlen(s));
}

static void buf_putc(Buf *b, char c) {
    buf_append(b, &c, 1);
}

static char *xstrdup(const char *s) {
    size_t n = strlen(s);
    char *p = (char *)malloc(n + 1);
    if (!p) {
        perror("malloc");
        exit(1);
    }
    memcpy(p, s, n + 1);
    return p;
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) {
        perror("clock_gettime");
        exit(1);
    }
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static uint64_t sm64_next(uint64_t *state) {
    uint64_t z = (*state += 0x9e3779b97f4a7c15ull);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
    return z ^ (z >> 31);
}

static void mkdir_p(const char *path) {
    char tmp[1024];
    size_t len = strlen(path);
    if (len >= sizeof(tmp)) {
        fprintf(stderr, "path too long: %s\n", path);
        exit(1);
    }
    memcpy(tmp, path, len + 1);
    for (size_t i = 1; i < len; i++) {
        if (tmp[i] == '/') {
            tmp[i] = '\0';
            if (mkdir(tmp, 0755) != 0 && errno != EEXIST) {
                fprintf(stderr, "mkdir(%s): %s\n", tmp, strerror(errno));
                exit(1);
            }
            tmp[i] = '/';
        }
    }
    if (mkdir(tmp, 0755) != 0 && errno != EEXIST) {
        fprintf(stderr, "mkdir(%s): %s\n", tmp, strerror(errno));
        exit(1);
    }
}

static void write_file_bytes(const char *path, const void *data, size_t len) {
    const char *slash = strrchr(path, '/');
    if (slash && slash > path) {
        char dir[1024];
        size_t dlen = (size_t)(slash - path);
        if (dlen >= sizeof(dir)) {
            fprintf(stderr, "dir too long\n");
            exit(1);
        }
        memcpy(dir, path, dlen);
        dir[dlen] = '\0';
        mkdir_p(dir);
    }
    FILE *fp = fopen(path, "wb");
    if (!fp) {
        fprintf(stderr, "fopen(%s): %s\n", path, strerror(errno));
        exit(1);
    }
    if (len > 0 && fwrite(data, 1, len, fp) != len) {
        fprintf(stderr, "fwrite(%s): %s\n", path, strerror(errno));
        exit(1);
    }
    if (fclose(fp) != 0) {
        fprintf(stderr, "fclose(%s): %s\n", path, strerror(errno));
        exit(1);
    }
}

/* ---- Deterministic Corpus Generator (SplitMix64 seed 0x48475250) ---- */

static const char *const TOP_DIRS[8] = {
    "svc0", "svc1", "svc2", "svc3", "core", "net", "storage", "runtime",
};

static const char *const WORDS[32] = {
    "packet", "frame", "lease", "buffer", "stream", "socket", "router", "worker",
    "cursor", "header", "offset", "window", "bucket", "ledger", "metric", "signal",
    "parser", "engine", "policy", "digest", "schema", "region", "handle", "record",
    "redispatch", "dispatch_loop", "pre_dispatch", "dispatcher", "backoff_ms", "retry_count", "token_state", "queue_depth",
};

static const char *const MODULES[16] = {
    "ingest", "egress", "codec", "crypto", "index", "merge", "cache", "raft",
    "quic", "http", "grpc", "wal", "compactor", "planner", "executor", "monitor",
};

static const char *const LEVELS[4] = {
    "INFO", "DEBUG", "TRACE", "NOTICE",
};

static void emit_normal_line(Buf *b, uint64_t *rng, uint64_t file_id, uint64_t line_no, int is_log) {
    uint64_t r1 = sm64_next(rng);
    uint64_t r2 = sm64_next(rng);
    char line[256];
    int n;
    if (is_log) {
        n = snprintf(
            line, sizeof(line),
            "2026-12-28T%02u:%02u:%02u.%03uZ %s mod=%s seq=%llu %s=%u %s=%08x\n",
            (unsigned)((r1 >> 0) % 24),
            (unsigned)((r1 >> 5) % 60),
            (unsigned)((r1 >> 11) % 60),
            (unsigned)((r1 >> 17) % 1000),
            LEVELS[(r1 >> 27) & 3],
            MODULES[(r1 >> 29) & 15],
            (unsigned long long)(file_id * 1000ull + line_no),
            WORDS[(r2 >> 0) & 31],
            (unsigned)((r2 >> 8) & 0xfff),
            WORDS[(r2 >> 20) & 31],
            (unsigned)(r2 >> 32));
    } else {
        uint64_t kind = r1 & 3;
        if (kind == 0) {
            n = snprintf(
                line, sizeof(line),
                "fn %s_%s_%llu(ctx: %s, len: u64) -> u64 { return len + %u; }\n",
                MODULES[(r1 >> 4) & 15],
                WORDS[(r1 >> 8) & 31],
                (unsigned long long)line_no,
                WORDS[(r2 >> 0) & 31],
                (unsigned)((r2 >> 8) & 0x3ff));
        } else if (kind == 1) {
            n = snprintf(
                line, sizeof(line),
                "    let %s_%u = compute_%s(state.%s, %u); // node %04x\n",
                WORDS[(r1 >> 4) & 31],
                (unsigned)(line_no & 0xff),
                MODULES[(r1 >> 12) & 15],
                WORDS[(r2 >> 0) & 31],
                (unsigned)((r2 >> 8) & 0xffff),
                (unsigned)((r2 >> 24) & 0xffff));
        } else if (kind == 2) {
            n = snprintf(
                line, sizeof(line),
                "    // note: %s %s caf\xc3\xa9 \xce\xb1\xce\xb2 id=%08x\n",
                MODULES[(r1 >> 4) & 15],
                WORDS[(r2 >> 0) & 31],
                (unsigned)(r2 >> 32));
        } else {
            n = snprintf(
                line, sizeof(line),
                "    if (state.%s > %u && state.%s != %u) { advance(%u); }\n",
                WORDS[(r1 >> 4) & 31],
                (unsigned)((r1 >> 12) & 0xff),
                WORDS[(r2 >> 0) & 31],
                (unsigned)((r2 >> 8) & 0xff),
                (unsigned)((r2 >> 16) & 0xfff));
        }
    }
    if (n > 0) {
        buf_append(b, line, (size_t)n);
    }
}

static void maybe_emit_hit(Buf *b, uint64_t *rng, uint64_t file_id, uint64_t line_no) {
    uint64_t r = sm64_next(rng);
    char line[256];
    int n = 0;
    uint64_t bucket = r % 2600;
    if (bucket < 5) {
        n = snprintf(line, sizeof(line),
                     "event file=%llu line=%llu code=ERR_CONN_RESET_7F peer=%04x\n",
                     (unsigned long long)file_id, (unsigned long long)line_no, (unsigned)(r >> 32) & 0xffff);
    } else if (bucket < 11) {
        static const char *const VARIANTS[3] = {
            "auth_token_expired", "Auth_Token_Expired", "AUTH_TOKEN_EXPIRED",
        };
        n = snprintf(line, sizeof(line),
                     "session=%llu status=%s epoch=%u\n",
                     (unsigned long long)(file_id * 17 + line_no),
                     VARIANTS[(r >> 16) % 3],
                     (unsigned)((r >> 24) & 0xfff));
    } else if (bucket < 19) {
        n = snprintf(line, sizeof(line),
                     "    dispatch(worker_%u, slot_%llu); // live\n",
                     (unsigned)((r >> 16) & 63), (unsigned long long)line_no);
    } else if (bucket < 26) {
        static const char *const ALTS[3] = {
            "WARN_QUEUE_FULL", "ERR_DISK_QUOTA", "PANIC_LEASE_LOST",
        };
        n = snprintf(line, sizeof(line),
                     "alert=%s shard=%u line=%llu\n",
                     ALTS[(r >> 16) % 3],
                     (unsigned)((r >> 24) & 31),
                     (unsigned long long)line_no);
    } else if (bucket < 31) {
        n = snprintf(line, sizeof(line),
                     "sched retry_backoff=%ums attempt=%u\n",
                     (unsigned)(((r >> 16) & 511) + 10),
                     (unsigned)(((r >> 25) & 7) + 1));
    }
    if (n > 0) {
        buf_append(b, line, (size_t)n);
    }
}

static void emit_long_line_file(Buf *b, uint64_t *rng, uint64_t file_id) {
    /* A realistic file with normal header lines and a ~76 KiB line crossing 65536 bytes. */
    for (uint64_t l = 0; l < 4; l++) {
        emit_normal_line(b, rng, file_id, l, 1);
    }
    /* Build a long line where ERR_CONN_RESET_7F appears before, straddling 65536, and after. */
    size_t line_start = b->len;
    buf_puts(b, "long_record prefix=");
    while (b->len < 65528) {
        char chunk[64];
        uint64_t r = sm64_next(rng);
        int n = snprintf(chunk, sizeof(chunk), "%016llx:", (unsigned long long)r);
        size_t rem = 65528 - b->len;
        if ((size_t)n > rem) {
            n = (int)rem;
        }
        buf_append(b, chunk, (size_t)n);
    }
    /* Straddles the 65536-byte read boundary! */
    buf_puts(b, "ERR_CONN_RESET_7F_BOUNDARY_");
    buf_puts(b, "Auth_Token_Expired_");
    buf_puts(b, " dispatch ");
    buf_puts(b, "WARN_QUEUE_FULL ");
    buf_puts(b, "retry_backoff ");
    while (b->len - line_start < 76000) {
        char chunk[64];
        uint64_t r = sm64_next(rng);
        int n = snprintf(chunk, sizeof(chunk), "%016llx;", (unsigned long long)r);
        buf_append(b, chunk, (size_t)n);
    }
    buf_puts(b, "tail=ERR_CONN_RESET_7F\n");
    for (uint64_t l = 0; l < 6; l++) {
        emit_normal_line(b, rng, file_id, 100 + l, 1);
    }
}

static void emit_decoy_file(const char *path, const char *tag) {
    char content[512];
    int n = snprintf(
        content, sizeof(content),
        "# decoy %s — MUST BE IGNORED/SKIPPED\n"
        "ERR_CONN_RESET_7F\n"
        "auth_token_expired AUTH_TOKEN_EXPIRED\n"
        "dispatch(x)\n"
        "WARN_QUEUE_FULL ERR_DISK_QUOTA PANIC_LEASE_LOST\n"
        "retry_backoff=100ms\n"
        "ERROR_TIMEOUT_RETRY\n",
        tag);
    write_file_bytes(path, content, (size_t)n);
}

typedef struct {
    char *rel;
    char sha[65];
} ManifestRow;

typedef struct {
    ManifestRow *rows;
    size_t len;
    size_t cap;
    uint64_t total_bytes;
} Manifest;

static void manifest_push(Manifest *m, const char *rel, const char sha[65]) {
    if (m->len == m->cap) {
        m->cap = m->cap ? m->cap * 2 : 512;
        m->rows = (ManifestRow *)realloc(m->rows, m->cap * sizeof(ManifestRow));
        if (!m->rows) {
            perror("realloc");
            exit(1);
        }
    }
    m->rows[m->len].rel = xstrdup(rel);
    memcpy(m->rows[m->len].sha, sha, 65);
    m->len++;
}

static int cmp_manifest_row(const void *a, const void *b) {
    const ManifestRow *ra = (const ManifestRow *)a;
    const ManifestRow *rb = (const ManifestRow *)b;
    return strcmp(ra->rel, rb->rel);
}

static void sha256_file(const char *path, char out_hex[65], uint64_t *size_out) {
    FILE *fp = fopen(path, "rb");
    if (!fp) {
        fprintf(stderr, "fopen(%s): %s\n", path, strerror(errno));
        exit(1);
    }
    Sha256 ctx;
    sha256_init(&ctx);
    uint8_t buf[65536];
    uint64_t sz = 0;
    for (;;) {
        size_t n = fread(buf, 1, sizeof(buf), fp);
        if (n > 0) {
            sha256_update(&ctx, buf, n);
            sz += n;
        }
        if (n < sizeof(buf)) {
            if (ferror(fp)) {
                fprintf(stderr, "fread(%s): %s\n", path, strerror(errno));
                exit(1);
            }
            break;
        }
    }
    fclose(fp);
    sha256_final_hex(&ctx, out_hex);
    if (size_out) {
        *size_out = sz;
    }
}

static void walk_manifest(const char *base_dir, const char *rel_prefix, Manifest *m) {
    char full_dir[1024];
    if (rel_prefix[0] == '\0') {
        snprintf(full_dir, sizeof(full_dir), "%s", base_dir);
    } else {
        snprintf(full_dir, sizeof(full_dir), "%s/%s", base_dir, rel_prefix);
    }
    DIR *d = opendir(full_dir);
    if (!d) {
        fprintf(stderr, "opendir(%s): %s\n", full_dir, strerror(errno));
        exit(1);
    }
    struct dirent *ent;
    while ((ent = readdir(d)) != NULL) {
        if (strcmp(ent->d_name, ".") == 0 || strcmp(ent->d_name, "..") == 0) {
            continue;
        }
        char rel[1024];
        char full[2048];
        if (rel_prefix[0] == '\0') {
            snprintf(rel, sizeof(rel), "%s", ent->d_name);
        } else {
            snprintf(rel, sizeof(rel), "%.500s/%.500s", rel_prefix, ent->d_name);
        }
        snprintf(full, sizeof(full), "%.900s/%.1024s", base_dir, rel);
        struct stat st;
        if (lstat(full, &st) != 0) {
            fprintf(stderr, "lstat(%s): %s\n", full, strerror(errno));
            exit(1);
        }
        if (S_ISDIR(st.st_mode)) {
            walk_manifest(base_dir, rel, m);
        } else if (S_ISREG(st.st_mode)) {
            char hex[65];
            uint64_t sz = 0;
            sha256_file(full, hex, &sz);
            manifest_push(m, rel, hex);
            m->total_bytes += sz;
        }
    }
    closedir(d);
}

static void write_manifest(const char *tree_dir, const char *manifest_path) {
    Manifest m;
    memset(&m, 0, sizeof(m));
    walk_manifest(tree_dir, "", &m);
    qsort(m.rows, m.len, sizeof(ManifestRow), cmp_manifest_row);
    Buf out;
    buf_init(&out);
    for (size_t i = 0; i < m.len; i++) {
        buf_puts(&out, m.rows[i].sha);
        buf_puts(&out, "  ");
        buf_puts(&out, m.rows[i].rel);
        buf_putc(&out, '\n');
        free(m.rows[i].rel);
    }
    free(m.rows);
    write_file_bytes(manifest_path, out.data, out.len);
    buf_free(&out);
}

static int cmd_generate(const char *root) {
    uint64_t rng = 0x48475250ull;
    char path[1024];
    Buf b;
    buf_init(&b);

    snprintf(path, sizeof(path), "%s/corpus", root);
    mkdir_p(path);

    /* Root and nested .gitignore rules */
    snprintf(path, sizeof(path), "%s/corpus/.gitignore", root);
    const char *root_gi =
        "build/\n"
        "vendor/\n"
        "*.tmp\n"
        "*.bak\n"
        "generated/*.log\n"
        "!generated/keep.log\n";
    write_file_bytes(path, root_gi, strlen(root_gi));

    snprintf(path, sizeof(path), "%s/corpus/svc0/.gitignore", root);
    const char *svc0_gi = "scratch_*.log\n";
    write_file_bytes(path, svc0_gi, strlen(svc0_gi));

    snprintf(path, sizeof(path), "%s/corpus/net/.gitignore", root);
    const char *net_gi = "dump_*.txt\n";
    write_file_bytes(path, net_gi, strlen(net_gi));

    /* 4,096 UTF-8 source/log files across depths 1..8 totaling ~48 MiB */
    static const char *const EXTS[8] = {
        ".rs", ".hirsel", ".c", ".h", ".ts", ".log", ".log", ".txt",
    };
    uint64_t searched_bytes = 0;
    for (uint64_t i = 0; i < 4096; i++) {
        uint64_t depth = 1 + (i % 8);
        uint64_t pr = sm64_next(&rng);
        const char *ext = EXTS[(i / 8 + (pr & 7)) & 7];
        int is_log = (strcmp(ext, ".log") == 0 || strcmp(ext, ".txt") == 0);
        int is_trace_log = (strcmp(ext, ".log") == 0 && ((i % 3) == 0));

        char rel[512];
        char dirpart[384];
        dirpart[0] = '\0';
        size_t pos = 0;
        if (depth >= 2) {
            pos += (size_t)snprintf(dirpart + pos, sizeof(dirpart) - pos, "%s", TOP_DIRS[(i / 8) & 7]);
        }
        if (depth >= 3) {
            pos += (size_t)snprintf(dirpart + pos, sizeof(dirpart) - pos, "/a%u", (unsigned)((pr >> 3) & 3));
        }
        if (depth >= 4) {
            pos += (size_t)snprintf(dirpart + pos, sizeof(dirpart) - pos, "/b%u", (unsigned)((pr >> 5) & 1));
        }
        if (depth >= 5) {
            pos += (size_t)snprintf(dirpart + pos, sizeof(dirpart) - pos, "/c%u", (unsigned)((pr >> 6) & 1));
        }
        if (depth >= 6) {
            pos += (size_t)snprintf(dirpart + pos, sizeof(dirpart) - pos, "/d%u", (unsigned)((pr >> 7) & 1));
        }
        if (depth >= 7) {
            pos += (size_t)snprintf(dirpart + pos, sizeof(dirpart) - pos, "/e%u", (unsigned)((pr >> 8) & 1));
        }
        if (depth >= 8) {
            pos += (size_t)snprintf(dirpart + pos, sizeof(dirpart) - pos, "/f%u", (unsigned)((pr >> 9) & 1));
        }

        if (depth == 1) {
            snprintf(rel, sizeof(rel), "%s%04llu%s",
                     is_trace_log ? "trace_" : "mod_",
                     (unsigned long long)i, ext);
        } else {
            snprintf(rel, sizeof(rel), "%s/%s%04llu%s",
                     dirpart,
                     is_trace_log ? "trace_" : "mod_",
                     (unsigned long long)i, ext);
        }

        b.len = 0;
        if ((i % 128) == 17) {
            emit_long_line_file(&b, &rng, i);
        } else {
            size_t target = 10400 + (size_t)(sm64_next(&rng) % 2800);
            uint64_t line_no = 0;
            while (b.len < target) {
                emit_normal_line(&b, &rng, i, line_no, is_log);
                maybe_emit_hit(&b, &rng, i, line_no);
                line_no++;
            }
        }
        snprintf(path, sizeof(path), "%s/corpus/%s", root, rel);
        write_file_bytes(path, b.data, b.len);
        searched_bytes += b.len;
    }

    /* Whitelisted generated/keep.log (negated .gitignore rule) */
    snprintf(path, sizeof(path), "%s/corpus/generated/keep.log", root);
    const char *keep_log =
        "2026-12-28T00:00:01Z INFO generated keep ERR_CONN_RESET_7F retry_backoff=25ms\n"
        "2026-12-28T00:00:02Z INFO generated keep dispatch(keep) WARN_QUEUE_FULL\n";
    write_file_bytes(path, keep_log, strlen(keep_log));
    searched_bytes += strlen(keep_log);

    /* Ignored subtrees (build, vendor, generated logs, tmp/bak, nested rules) */
    for (int i = 0; i < 64; i++) {
        snprintf(path, sizeof(path), "%s/corpus/build/obj_%d/sub_%d/art_%02d.log",
                 root, i % 4, (i / 4) % 4, i);
        emit_decoy_file(path, "build");
        snprintf(path, sizeof(path), "%s/corpus/vendor/pkg_%d/src/lib_%02d.rs",
                 root, i % 8, i);
        emit_decoy_file(path, "vendor");
    }
    for (int i = 0; i < 16; i++) {
        snprintf(path, sizeof(path), "%s/corpus/generated/drop_%02d.log", root, i);
        emit_decoy_file(path, "generated_drop");
    }
    for (int i = 0; i < 8; i++) {
        snprintf(path, sizeof(path), "%s/corpus/svc0/scratch_%02d.log", root, i);
        emit_decoy_file(path, "svc0_scratch");
        snprintf(path, sizeof(path), "%s/corpus/net/dump_%02d.txt", root, i);
        emit_decoy_file(path, "net_dump");
        snprintf(path, sizeof(path), "%s/corpus/temp_%02d.tmp", root, i);
        emit_decoy_file(path, "root_tmp");
        snprintf(path, sizeof(path), "%s/corpus/core/save_%02d.bak", root, i);
        emit_decoy_file(path, "core_bak");
    }

    /* Hidden files and hidden directory */
    snprintf(path, sizeof(path), "%s/corpus/.env.local", root);
    emit_decoy_file(path, "hidden_env");
    snprintf(path, sizeof(path), "%s/corpus/.secret.log", root);
    emit_decoy_file(path, "hidden_log");
    snprintf(path, sizeof(path), "%s/corpus/svc1/.hidden_state.rs", root);
    emit_decoy_file(path, "hidden_rs");
    snprintf(path, sizeof(path), "%s/corpus/.hidden_dir/leak.log", root);
    emit_decoy_file(path, "hidden_dir");

    /* Binary files with NUL bytes in the first 64 KiB block and decoy pattern bytes */
    for (int i = 0; i < 16; i++) {
        b.len = 0;
        buf_puts(&b, "BINHDR_v1\npre_nul ERR_CONN_RESET_7F dispatch WARN_QUEUE_FULL\n");
        uint8_t nul_chunk[64];
        for (int k = 0; k < 64; k++) {
            nul_chunk[k] = (k % 7 == 0) ? 0u : (uint8_t)(0x80 + ((i + k) & 0x7f));
        }
        buf_append(&b, nul_chunk, sizeof(nul_chunk));
        buf_puts(&b, "\npost_nul ERR_CONN_RESET_7F auth_token_expired retry_backoff\n");
        for (int k = 0; k < 48; k++) {
            uint64_t r = sm64_next(&rng);
            buf_append(&b, &r, sizeof(r));
        }
        snprintf(path, sizeof(path), "%s/corpus/assets/blob_%02d.bin", root, i);
        write_file_bytes(path, b.data, b.len);
    }

    /* Small tree for startup-heavy query (16 UTF-8 files across depths 1..3, ~64 KiB) */
    snprintf(path, sizeof(path), "%s/small/.gitignore", root);
    const char *small_gi = "build/\n*.tmp\n";
    write_file_bytes(path, small_gi, strlen(small_gi));
    snprintf(path, sizeof(path), "%s/small/build/ignored.log", root);
    emit_decoy_file(path, "small_build");
    snprintf(path, sizeof(path), "%s/small/stale.tmp", root);
    emit_decoy_file(path, "small_tmp");
    snprintf(path, sizeof(path), "%s/small/.hidden.log", root);
    emit_decoy_file(path, "small_hidden");

    uint64_t small_bytes = 0;
    for (uint64_t i = 0; i < 16; i++) {
        b.len = 0;
        uint64_t line_no = 0;
        while (b.len < 4000) {
            emit_normal_line(&b, &rng, 5000 + i, line_no, 1);
            if ((i % 3 == 0) && (line_no == 12 || line_no == 38)) {
                char hit[128];
                int n = snprintf(hit, sizeof(hit),
                                 "2026-12-28T01:02:03.004Z ERROR_TIMEOUT_RETRY slot=%llu line=%llu\n",
                                 (unsigned long long)i, (unsigned long long)line_no);
                buf_append(&b, hit, (size_t)n);
            }
            line_no++;
        }
        if (i < 6) {
            snprintf(path, sizeof(path), "%s/small/s_%02llu.log", root, (unsigned long long)i);
        } else if (i < 11) {
            snprintf(path, sizeof(path), "%s/small/mod%llu/s_%02llu.rs",
                     root, (unsigned long long)(i & 1), (unsigned long long)i);
        } else {
            snprintf(path, sizeof(path), "%s/small/mod%llu/deep/s_%02llu.hirsel",
                     root, (unsigned long long)(i & 1), (unsigned long long)i);
        }
        write_file_bytes(path, b.data, b.len);
        small_bytes += b.len;
    }

    buf_free(&b);

    /* Write deterministic manifests for sha256sum verification */
    char mpath[1024], tdir[1024];
    snprintf(tdir, sizeof(tdir), "%s/corpus", root);
    snprintf(mpath, sizeof(mpath), "%s/corpus.manifest", root);
    write_manifest(tdir, mpath);

    snprintf(tdir, sizeof(tdir), "%s/small", root);
    snprintf(mpath, sizeof(mpath), "%s/small.manifest", root);
    write_manifest(tdir, mpath);

    printf("{\"generated\":true,\"corpus_files\":4096,\"corpus_utf8_bytes\":%llu,\"small_files\":16,\"small_utf8_bytes\":%llu}\n",
           (unsigned long long)searched_bytes, (unsigned long long)small_bytes);
    return 0;
}

/* ---- Query Catalog ---- */

typedef enum {
    QMODE_TEXT = 0,
    QMODE_PATHS = 1,
    QMODE_JSON = 2,
    QMODE_ERROR = 3,
} QueryMode;

typedef struct {
    const char *id;
    const char *tree;
    QueryMode mode;
    int expected_exit;
    int timed;
    const char *args[12]; /* NULL-terminated query flags + pattern + path */
} QuerySpec;

static const QuerySpec QUERIES[] = {
    {
        "small-literal", "small", QMODE_TEXT, 0, 1,
        { "-F", "-n", "--no-require-git", "ERROR_TIMEOUT_RETRY", "small", NULL }
    },
    {
        "fixed-literal", "corpus", QMODE_TEXT, 0, 1,
        { "-F", "-n", "--no-require-git", "ERR_CONN_RESET_7F", "corpus", NULL }
    },
    {
        "case-folded", "corpus", QMODE_TEXT, 0, 1,
        { "-i", "-n", "--no-require-git", "auth_token_expired", "corpus", NULL }
    },
    {
        "word-bounded", "corpus", QMODE_TEXT, 0, 1,
        { "-w", "-n", "--no-require-git", "dispatch", "corpus", NULL }
    },
    {
        "alternation-regex", "corpus", QMODE_TEXT, 0, 1,
        { "-n", "--no-require-git", "WARN_QUEUE_FULL|ERR_DISK_QUOTA|PANIC_LEASE_LOST", "corpus", NULL }
    },
    {
        "glob-filtered", "corpus", QMODE_TEXT, 0, 1,
        { "-n", "-g", "*.log", "-g", "!*trace*", "--no-require-git", "retry_backoff", "corpus", NULL }
    },
    {
        "count", "corpus", QMODE_TEXT, 0, 1,
        { "-c", "--no-require-git", "WARN_QUEUE_FULL|ERR_DISK_QUOTA", "corpus", NULL }
    },
    {
        "files-with-matches", "corpus", QMODE_PATHS, 0, 1,
        { "-l", "--no-require-git", "ERR_CONN_RESET_7F", "corpus", NULL }
    },
    {
        "json-events", "corpus", QMODE_JSON, 0, 1,
        { "--json", "--no-require-git", "ERR_CONN_RESET_7F", "corpus", NULL }
    },
    {
        "no-match", "corpus", QMODE_TEXT, 1, 0,
        { "-F", "-n", "--no-require-git", "ZZZ_NEVER_PRESENT_TOKEN_999", "corpus", NULL }
    },
    {
        "invalid-regex", "corpus", QMODE_ERROR, 2, 0,
        { "-n", "--no-require-git", "[unclosed(group", "corpus", NULL }
    },
    {
        "missing-path", "corpus", QMODE_ERROR, 2, 0,
        { "-F", "-n", "--no-require-git", "ERR_CONN_RESET_7F", "corpus/does_not_exist_404", NULL }
    },
};

static const size_t NUM_QUERIES = sizeof(QUERIES) / sizeof(QUERIES[0]);

static const QuerySpec *find_query(const char *id) {
    for (size_t i = 0; i < NUM_QUERIES; i++) {
        if (strcmp(QUERIES[i].id, id) == 0) {
            return &QUERIES[i];
        }
    }
    return NULL;
}

static void build_argv(const QuerySpec *q, int is_rg, char *argv[32]) {
    size_t k = 0;
    argv[k++] = (char *)(is_rg ? "rg" : "hgrep");
    if (is_rg) {
        argv[k++] = "--no-config";
        argv[k++] = "--no-ignore-global";
        argv[k++] = "--no-ignore-parent";
    }
    argv[k++] = "--color=never";
    argv[k++] = "--threads";
    argv[k++] = "1";
    for (size_t i = 0; q->args[i] != NULL; i++) {
        argv[k++] = (char *)q->args[i];
    }
    argv[k] = NULL;
}

/* ---- Process Capture ---- */

typedef struct {
    int exit_code;
    Buf out;
    Buf err;
} Capture;

static char *const CLEAN_ENV[2] = { "LC_ALL=C", NULL };

static Capture run_capture(const char *binary, char *const argv[]) {
    int out_pipe[2], err_pipe[2];
    if (pipe(out_pipe) != 0 || pipe(err_pipe) != 0) {
        perror("pipe");
        exit(1);
    }
    posix_spawn_file_actions_t actions;
    posix_spawn_file_actions_init(&actions);
    posix_spawn_file_actions_addclose(&actions, out_pipe[0]);
    posix_spawn_file_actions_addclose(&actions, err_pipe[0]);
    posix_spawn_file_actions_adddup2(&actions, out_pipe[1], STDOUT_FILENO);
    posix_spawn_file_actions_adddup2(&actions, err_pipe[1], STDERR_FILENO);
    posix_spawn_file_actions_addclose(&actions, out_pipe[1]);
    posix_spawn_file_actions_addclose(&actions, err_pipe[1]);

    pid_t pid = 0;
    int rc = posix_spawn(&pid, binary, &actions, NULL, argv, CLEAN_ENV);
    posix_spawn_file_actions_destroy(&actions);
    close(out_pipe[1]);
    close(err_pipe[1]);
    if (rc != 0) {
        fprintf(stderr, "posix_spawn(%s): %s\n", binary, strerror(rc));
        exit(1);
    }

    Capture cap;
    cap.exit_code = -1;
    buf_init(&cap.out);
    buf_init(&cap.err);
    buf_reserve(&cap.out, 4096);
    buf_reserve(&cap.err, 256);

    struct pollfd pfds[2];
    pfds[0].fd = out_pipe[0];
    pfds[0].events = POLLIN;
    pfds[1].fd = err_pipe[0];
    pfds[1].events = POLLIN;
    int open_fds = 2;
    char tmp[65536];

    while (open_fds > 0) {
        int pr = poll(pfds, 2, -1);
        if (pr < 0) {
            if (errno == EINTR) {
                continue;
            }
            perror("poll");
            exit(1);
        }
        for (int k = 0; k < 2; k++) {
            if (pfds[k].fd < 0) {
                continue;
            }
            if (pfds[k].revents & (POLLIN | POLLHUP | POLLERR)) {
                ssize_t n = read(pfds[k].fd, tmp, sizeof(tmp));
                if (n > 0) {
                    buf_append(k == 0 ? &cap.out : &cap.err, tmp, (size_t)n);
                } else if (n == 0 || (n < 0 && errno != EINTR)) {
                    close(pfds[k].fd);
                    pfds[k].fd = -1;
                    open_fds--;
                }
            }
        }
    }

    int status = 0;
    while (waitpid(pid, &status, 0) < 0) {
        if (errno != EINTR) {
            perror("waitpid");
            exit(1);
        }
    }
    cap.exit_code = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
    return cap;
}

static void free_capture(Capture *c) {
    buf_free(&c->out);
    buf_free(&c->err);
}

/* ---- Canonical Path-Sorted Output & JSON Event Normalization ---- */

typedef struct {
    char *path;
    Buf body;
} FileGroup;

static int cmp_group(const void *a, const void *b) {
    const FileGroup *ga = (const FileGroup *)a;
    const FileGroup *gb = (const FileGroup *)b;
    return strcmp(ga->path, gb->path);
}

static int has_leaked_path(const char *path, int has_glob) {
    if (strstr(path, "/build/") || strstr(path, "/vendor/") ||
        strstr(path, "/.hidden_dir/") ||
        strstr(path, ".tmp") || strstr(path, ".bak") ||
        strstr(path, ".bin")) {
        return 1;
    }
    if (!has_glob) {
        if (strstr(path, "/generated/drop_") || strstr(path, "/scratch_") ||
            strstr(path, "/dump_") || strstr(path, "/.env") ||
            strstr(path, "/.secret") || strstr(path, "/.hidden")) {
            return 1;
        }
    } else {
        if (strstr(path, "trace_")) {
            return 1;
        }
    }
    return 0;
}

static void extract_json_u64(const char *line, size_t len, const char *key, uint64_t *out) {
    char needle[64];
    snprintf(needle, sizeof(needle), "\"%s\":", key);
    const char *p = strstr(line, needle);
    if (!p || (size_t)(p - line) >= len) {
        fprintf(stderr, "missing JSON numeric key %s in: %.*s\n", key, (int)(len < 200 ? len : 200), line);
        exit(1);
    }
    p += strlen(needle);
    char *end = NULL;
    *out = strtoull(p, &end, 10);
    if (end == p) {
        fprintf(stderr, "invalid JSON integer for %s\n", key);
        exit(1);
    }
}

static void extract_json_path(const char *line, size_t len, char *out, size_t out_cap) {
    const char *needle = "\"path\":{\"text\":\"";
    const char *p = strstr(line, needle);
    if (!p || (size_t)(p - line) >= len) {
        fprintf(stderr, "missing JSON path in: %.*s\n", (int)(len < 200 ? len : 200), line);
        exit(1);
    }
    p += strlen(needle);
    const char *q = strchr(p, '"');
    if (!q || (size_t)(q - p) + 1 >= out_cap) {
        fprintf(stderr, "malformed JSON path\n");
        exit(1);
    }
    size_t plen = (size_t)(q - p);
    memcpy(out, p, plen);
    out[plen] = '\0';
}

static void canonicalize_output(QueryMode mode, int has_glob, const Buf *raw, Buf *canon) {
    buf_init(canon);
    if (raw->len == 0) {
        return;
    }
    FileGroup *groups = NULL;
    size_t ngroups = 0, cap = 0;
    Buf summary_line;
    buf_init(&summary_line);
    int saw_summary = 0;

    const char *p = raw->data;
    const char *end = raw->data + raw->len;
    while (p < end) {
        const char *nl = (const char *)memchr(p, '\n', (size_t)(end - p));
        size_t llen = nl ? (size_t)(nl - p) : (size_t)(end - p);
        size_t step = nl ? llen + 1 : llen;

        if (mode == QMODE_TEXT || mode == QMODE_PATHS) {
            char fpath[1024];
            if (mode == QMODE_PATHS) {
                if (llen >= sizeof(fpath)) {
                    fprintf(stderr, "path line too long\n");
                    exit(1);
                }
                memcpy(fpath, p, llen);
                fpath[llen] = '\0';
            } else {
                const char *colon = (const char *)memchr(p, ':', llen);
                if (!colon) {
                    fprintf(stderr, "expected path: prefix in line: %.*s\n", (int)(llen < 120 ? llen : 120), p);
                    exit(1);
                }
                size_t plen = (size_t)(colon - p);
                if (plen >= sizeof(fpath)) {
                    fprintf(stderr, "path too long\n");
                    exit(1);
                }
                memcpy(fpath, p, plen);
                fpath[plen] = '\0';
            }
            if (has_leaked_path(fpath, has_glob)) {
                fprintf(stderr, "ORACLE VIOLATION: ignored/hidden/binary file leaked: %s\n", fpath);
                exit(1);
            }
            if (ngroups == 0 || strcmp(groups[ngroups - 1].path, fpath) != 0) {
                if (ngroups == cap) {
                    cap = cap ? cap * 2 : 128;
                    groups = (FileGroup *)realloc(groups, cap * sizeof(FileGroup));
                    if (!groups) {
                        perror("realloc");
                        exit(1);
                    }
                }
                groups[ngroups].path = xstrdup(fpath);
                buf_init(&groups[ngroups].body);
                ngroups++;
            }
            buf_append(&groups[ngroups - 1].body, p, step);
        } else if (mode == QMODE_JSON) {
            /* Copy single line into NUL-terminated scratch for strstr parsing */
            char *lcopy = (char *)malloc(llen + 1);
            if (!lcopy) {
                perror("malloc");
                exit(1);
            }
            memcpy(lcopy, p, llen);
            lcopy[llen] = '\0';

            if (strncmp(lcopy, "{\"type\":\"summary\",", 18) == 0 ||
                (llen >= 18 && strcmp(lcopy + llen - 18, ",\"type\":\"summary\"}") == 0)) {
                if (saw_summary) {
                    fprintf(stderr, "duplicate JSON summary event\n");
                    exit(1);
                }
                saw_summary = 1;
                uint64_t searches, swm, mlines, matches, bprint, bsearch;
                extract_json_u64(lcopy, llen, "searches", &searches);
                extract_json_u64(lcopy, llen, "searches_with_match", &swm);
                extract_json_u64(lcopy, llen, "matched_lines", &mlines);
                extract_json_u64(lcopy, llen, "matches", &matches);
                extract_json_u64(lcopy, llen, "bytes_printed", &bprint);
                extract_json_u64(lcopy, llen, "bytes_searched", &bsearch);
                char norm[256];
                int nn = snprintf(norm, sizeof(norm),
                                  "summary %llu %llu %llu %llu %llu %llu\n",
                                  (unsigned long long)searches,
                                  (unsigned long long)swm,
                                  (unsigned long long)mlines,
                                  (unsigned long long)matches,
                                  (unsigned long long)bprint,
                                  (unsigned long long)bsearch);
                buf_append(&summary_line, norm, (size_t)nn);
            } else {
                if (saw_summary) {
                    fprintf(stderr, "unexpected JSON event after summary\n");
                    exit(1);
                }
                char fpath[1024];
                extract_json_path(lcopy, llen, fpath, sizeof(fpath));
                if (has_leaked_path(fpath, has_glob)) {
                    fprintf(stderr, "ORACLE VIOLATION: ignored/hidden/binary file leaked in JSON: %s\n", fpath);
                    exit(1);
                }
                if (ngroups == 0 || strcmp(groups[ngroups - 1].path, fpath) != 0) {
                    if (ngroups == cap) {
                        cap = cap ? cap * 2 : 128;
                        groups = (FileGroup *)realloc(groups, cap * sizeof(FileGroup));
                        if (!groups) {
                            perror("realloc");
                            exit(1);
                        }
                    }
                    groups[ngroups].path = xstrdup(fpath);
                    buf_init(&groups[ngroups].body);
                    ngroups++;
                }
                if (strncmp(lcopy, "{\"type\":\"end\",", 14) == 0) {
                    uint64_t searches, swm, mlines, matches, bprint, bsearch;
                    extract_json_u64(lcopy, llen, "searches", &searches);
                    extract_json_u64(lcopy, llen, "searches_with_match", &swm);
                    extract_json_u64(lcopy, llen, "matched_lines", &mlines);
                    extract_json_u64(lcopy, llen, "matches", &matches);
                    extract_json_u64(lcopy, llen, "bytes_printed", &bprint);
                    extract_json_u64(lcopy, llen, "bytes_searched", &bsearch);
                    const char *bo_str = "null";
                    char bo_buf[32];
                    const char *bop = strstr(lcopy, "\"binary_offset\":");
                    if (bop) {
                        bop += strlen("\"binary_offset\":");
                        if (strncmp(bop, "null", 4) != 0) {
                            uint64_t bov = strtoull(bop, NULL, 10);
                            snprintf(bo_buf, sizeof(bo_buf), "%llu", (unsigned long long)bov);
                            bo_str = bo_buf;
                        }
                    }
                    char norm[512];
                    int nn = snprintf(norm, sizeof(norm),
                                      "end %s %s %llu %llu %llu %llu %llu %llu\n",
                                      fpath, bo_str,
                                      (unsigned long long)searches,
                                      (unsigned long long)swm,
                                      (unsigned long long)mlines,
                                      (unsigned long long)matches,
                                      (unsigned long long)bprint,
                                      (unsigned long long)bsearch);
                    buf_append(&groups[ngroups - 1].body, norm, (size_t)nn);
                } else {
                    /* begin, match, context events compared byte-for-byte verbatim */
                    buf_append(&groups[ngroups - 1].body, p, step);
                }
            }
            free(lcopy);
        }
        p += step;
    }

    if (mode == QMODE_JSON && !saw_summary) {
        fprintf(stderr, "missing JSON summary event\n");
        exit(1);
    }

    if (ngroups > 1) {
        qsort(groups, ngroups, sizeof(FileGroup), cmp_group);
    }
    for (size_t i = 0; i < ngroups; i++) {
        buf_append(canon, groups[i].body.data, groups[i].body.len);
        free(groups[i].path);
        buf_free(&groups[i].body);
    }
    free(groups);
    if (summary_line.len > 0) {
        buf_append(canon, summary_line.data, summary_line.len);
    }
    buf_free(&summary_line);
}

/* ---- Oracle Command ---- */

static int cmd_oracle(const char *root, const char *hgrep_bin, const char *rg_bin) {
    if (chdir(root) != 0) {
        fprintf(stderr, "chdir(%s): %s\n", root, strerror(errno));
        return 1;
    }
    for (size_t i = 0; i < NUM_QUERIES; i++) {
        const QuerySpec *q = &QUERIES[i];
        char *h_argv[32], *r_argv[32];
        build_argv(q, 0, h_argv);
        build_argv(q, 1, r_argv);

        Capture hc = run_capture(hgrep_bin, h_argv);
        Capture rc = run_capture(rg_bin, r_argv);

        if (hc.exit_code != q->expected_exit || rc.exit_code != q->expected_exit) {
            fprintf(stderr, "FAIL %s: exit mismatch expected=%d hgrep=%d rg=%d\n",
                    q->id, q->expected_exit, hc.exit_code, rc.exit_code);
            fprintf(stderr, "  hgrep stderr: %.*s\n  rg stderr: %.*s\n",
                    (int)hc.err.len, hc.err.data ? hc.err.data : "",
                    (int)rc.err.len, rc.err.data ? rc.err.data : "");
            return 1;
        }
        if (q->mode == QMODE_ERROR) {
            if (hc.out.len != 0 || rc.out.len != 0) {
                fprintf(stderr, "FAIL %s: expected empty stdout on error (hgrep=%zu rg=%zu)\n",
                        q->id, hc.out.len, rc.out.len);
                return 1;
            }
            if (hc.err.len == 0 || rc.err.len == 0) {
                fprintf(stderr, "FAIL %s: expected non-empty stderr on error (hgrep=%zu rg=%zu)\n",
                        q->id, hc.err.len, rc.err.len);
                return 1;
            }
            printf("%s exit=%d bytes=0 sha256=e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\n",
                   q->id, hc.exit_code);
        } else {
            if (hc.err.len != 0 || rc.err.len != 0) {
                fprintf(stderr, "FAIL %s: unexpected stderr hgrep='%s' rg='%s'\n",
                        q->id,
                        hc.err.data ? hc.err.data : "",
                        rc.err.data ? rc.err.data : "");
                return 1;
            }
            int has_glob = (strcmp(q->id, "glob-filtered") == 0);
            Buf hcan, rcan;
            canonicalize_output(q->mode, has_glob, &hc.out, &hcan);
            canonicalize_output(q->mode, has_glob, &rc.out, &rcan);
            if (hcan.len != rcan.len || (hcan.len > 0 && memcmp(hcan.data, rcan.data, hcan.len) != 0)) {
                size_t off = 0;
                while (off < hcan.len && off < rcan.len && hcan.data[off] == rcan.data[off]) {
                    off++;
                }
                size_t start = off > 80 ? off - 80 : 0;
                fprintf(stderr, "FAIL %s: canonical stdout differs at byte %zu (hgrep=%zu rg=%zu)\n",
                        q->id, off, hcan.len, rcan.len);
                fprintf(stderr, "  hgrep: %.*s\n", (int)(hcan.len - start > 200 ? 200 : hcan.len - start), hcan.data + start);
                fprintf(stderr, "  rg   : %.*s\n", (int)(rcan.len - start > 200 ? 200 : rcan.len - start), rcan.data + start);
                return 1;
            }
            Sha256 sha;
            sha256_init(&sha);
            if (hcan.len > 0) {
                sha256_update(&sha, hcan.data, hcan.len);
            }
            char hex[65];
            sha256_final_hex(&sha, hex);
            printf("%s exit=%d bytes=%zu sha256=%s\n", q->id, hc.exit_code, hcan.len, hex);
            buf_free(&hcan);
            buf_free(&rcan);
        }
        free_capture(&hc);
        free_capture(&rc);
    }
    return 0;
}

/* ---- Page Cache Warmup ---- */

static uint64_t warm_tree_rec(const char *dir) {
    DIR *d = opendir(dir);
    if (!d) {
        fprintf(stderr, "opendir(%s): %s\n", dir, strerror(errno));
        exit(1);
    }
    uint64_t bytes = 0;
    uint8_t sink[65536];
    struct dirent *ent;
    while ((ent = readdir(d)) != NULL) {
        if (strcmp(ent->d_name, ".") == 0 || strcmp(ent->d_name, "..") == 0) {
            continue;
        }
        char full[2048];
        snprintf(full, sizeof(full), "%.1024s/%.512s", dir, ent->d_name);
        struct stat st;
        if (lstat(full, &st) != 0) {
            continue;
        }
        if (S_ISDIR(st.st_mode)) {
            bytes += warm_tree_rec(full);
        } else if (S_ISREG(st.st_mode)) {
            int fd = open(full, O_RDONLY);
            if (fd >= 0) {
                ssize_t n;
                while ((n = read(fd, sink, sizeof(sink))) > 0) {
                    bytes += (uint64_t)n;
                }
                close(fd);
            }
        }
    }
    closedir(d);
    return bytes;
}

/* ---- Perf Window FIFO ---- */

static void perf_toggle(const char *ctl, const char *ack, const char *cmd) {
    if (!ctl || !ack) {
        return;
    }
    int fd = open(ctl, O_WRONLY);
    if (fd < 0) {
        perror("open perf.ctl");
        exit(1);
    }
    size_t len = strlen(cmd);
    if (write(fd, cmd, len) != (ssize_t)len) {
        perror("write perf.ctl");
        exit(1);
    }
    close(fd);
    int afd = open(ack, O_RDONLY);
    if (afd < 0) {
        perror("open perf.ack");
        exit(1);
    }
    char buf[5];
    size_t got = 0;
    while (got < sizeof(buf)) {
        ssize_t n = read(afd, buf + got, sizeof(buf) - got);
        if (n <= 0) {
            fprintf(stderr, "perf.ack short read\n");
            exit(1);
        }
        got += (size_t)n;
    }
    close(afd);
    if (memcmp(buf, "ack\n\0", 5) != 0) {
        fprintf(stderr, "perf.ack bad reply\n");
        exit(1);
    }
}

static int cmp_u64(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a;
    uint64_t y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}

/* ---- Bench Command ---- */

static int cmd_bench(const char *root, const char *engine, const char *binary,
                     const char *query_id, uint64_t rounds,
                     const char *ctl, const char *ack) {
    const QuerySpec *q = find_query(query_id);
    if (!q || !q->timed) {
        fprintf(stderr, "unknown or untimed query: %s\n", query_id);
        return 2;
    }
    int is_rg = (strcmp(engine, "rg") == 0);
    if (!is_rg && strcmp(engine, "hgrep") != 0 && strcmp(engine, "hirsel") != 0) {
        fprintf(stderr, "unknown engine: %s\n", engine);
        return 2;
    }
    if (chdir(root) != 0) {
        fprintf(stderr, "chdir(%s): %s\n", root, strerror(errno));
        return 1;
    }

    char *argv[32];
    build_argv(q, is_rg, argv);

    /* Warm directory metadata and file bytes in page cache (excluded from timing) */
    uint64_t tree_bytes = warm_tree_rec(q->tree);

    /* Untimed warmup + canonical digest verification (excluded from timing) */
    Capture warm = run_capture(binary, argv);
    if (warm.exit_code != q->expected_exit || warm.err.len != 0) {
        fprintf(stderr, "warmup failed for %s (%s): exit=%d stderr=%.*s\n",
                q->id, engine, warm.exit_code, (int)warm.err.len, warm.err.data ? warm.err.data : "");
        return 1;
    }
    int has_glob = (strcmp(q->id, "glob-filtered") == 0);
    Buf canon;
    canonicalize_output(q->mode, has_glob, &warm.out, &canon);
    Sha256 sha;
    sha256_init(&sha);
    if (canon.len > 0) {
        sha256_update(&sha, canon.data, canon.len);
    }
    char digest[65];
    sha256_final_hex(&sha, digest);
    size_t out_bytes = canon.len;
    buf_free(&canon);
    free_capture(&warm);

    int devnull = open("/dev/null", O_WRONLY);
    if (devnull < 0) {
        perror("open /dev/null");
        return 1;
    }
    posix_spawn_file_actions_t actions;
    posix_spawn_file_actions_init(&actions);
    posix_spawn_file_actions_adddup2(&actions, devnull, STDOUT_FILENO);
    posix_spawn_file_actions_adddup2(&actions, devnull, STDERR_FILENO);

    int use_fifo = 0;
    if (ctl && ack) {
        struct stat st1, st2;
        if (stat(ctl, &st1) == 0 && stat(ack, &st2) == 0) {
            use_fifo = 1;
        }
    }

    uint64_t *latencies = (uint64_t *)malloc(rounds * sizeof(uint64_t));
    if (!latencies) {
        perror("malloc");
        return 1;
    }
    uint64_t total_ns = 0;
    long max_rss_kb = 0;

    if (use_fifo) {
        perf_toggle(ctl, ack, "enable\n");
    }
    for (uint64_t r = 0; r < rounds; r++) {
        uint64_t t0 = mono_ns();
        pid_t pid = 0;
        int rc = posix_spawn(&pid, binary, &actions, NULL, argv, CLEAN_ENV);
        if (rc != 0) {
            fprintf(stderr, "posix_spawn(%s): %s\n", binary, strerror(rc));
            return 1;
        }
        int status = 0;
        struct rusage ru;
        while (wait4(pid, &status, 0, &ru) < 0) {
            if (errno != EINTR) {
                perror("wait4");
                return 1;
            }
        }
        uint64_t dt = mono_ns() - t0;
        if (!WIFEXITED(status) || WEXITSTATUS(status) != q->expected_exit) {
            fprintf(stderr, "round %llu exit mismatch: status=%d expected=%d\n",
                    (unsigned long long)r, status, q->expected_exit);
            return 1;
        }
        latencies[r] = dt;
        total_ns += dt;
        if (ru.ru_maxrss > max_rss_kb) {
            max_rss_kb = ru.ru_maxrss;
        }
    }
    if (use_fifo) {
        perf_toggle(ctl, ack, "disable\n");
    }

    posix_spawn_file_actions_destroy(&actions);
    close(devnull);

    qsort(latencies, (size_t)rounds, sizeof(uint64_t), cmp_u64);
    uint64_t median_ns = latencies[rounds / 2];
    uint64_t p99_idx = (rounds * 99) / 100;
    if (p99_idx >= rounds) {
        p99_idx = rounds - 1;
    }
    uint64_t p99_ns = latencies[p99_idx];
    uint64_t peak_rss_bytes = (uint64_t)max_rss_kb * 1024ull;
    free(latencies);

    printf("{\"case\":\"%s\",\"engine\":\"%s\",\"rounds\":%llu,\"units\":%llu,\"tree_bytes\":%llu,\"kernel_ns\":%llu,\"median_ns\":%llu,\"p99_ns\":%llu,\"peak_rss_bytes\":%llu,\"exit_code\":%d,\"out_bytes\":%zu,\"digest\":\"%s\"}\n",
           q->id, engine,
           (unsigned long long)rounds,
           (unsigned long long)rounds,
           (unsigned long long)tree_bytes,
           (unsigned long long)total_ns,
           (unsigned long long)median_ns,
           (unsigned long long)p99_ns,
           (unsigned long long)peak_rss_bytes,
           q->expected_exit,
           out_bytes,
           digest);
    return 0;
}

int main(int argc, char **argv) {
    if (argc == 3 && strcmp(argv[1], "generate") == 0) {
        return cmd_generate(argv[2]);
    }
    if (argc == 5 && strcmp(argv[1], "oracle") == 0) {
        return cmd_oracle(argv[2], argv[3], argv[4]);
    }
    if (argc >= 7 && strcmp(argv[1], "bench") == 0) {
        uint64_t rounds = strtoull(argv[6], NULL, 10);
        const char *ctl = NULL, *ack = NULL;
        if (argc >= 10 && strcmp(argv[7], "--perf-fifo") == 0) {
            ctl = argv[8];
            ack = argv[9];
        }
        return cmd_bench(argv[2], argv[3], argv[4], argv[5], rounds, ctl, ack);
    }
    fprintf(stderr, "usage:\n"
            "  driver generate <dir>\n"
            "  driver oracle <dir> <hgrep-bin> <rg-bin>\n"
            "  driver bench <dir> <hgrep|rg> <bin> <query-id> <rounds> [--perf-fifo <ctl> <ack>]\n");
    return 2;
}
