#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

void *ZSTD_createCCtx(void);
size_t ZSTD_freeCCtx(void *ctx);
size_t ZSTD_CCtx_setParameter(void *ctx, int param, int value);
size_t ZSTD_compress2(void *ctx, void *out, size_t cap, const void *in, size_t n);
size_t ZSTD_decompress(void *out, size_t cap, const void *in, size_t n);
unsigned ZSTD_isError(size_t code);

typedef struct {
    const uint8_t *next_in;
    unsigned avail_in;
    unsigned long total_in;
    uint8_t *next_out;
    unsigned avail_out;
    unsigned long total_out;
    const char *msg;
    void *state, *zalloc, *zfree, *opaque;
    int data_type;
    unsigned long adler, reserved;
} z_stream;
int deflateInit2_(z_stream *, int, int, int, int, int, const char *, int);
int deflate(z_stream *, int);
int deflateEnd(z_stream *);
int inflateInit2_(z_stream *, int, const char *, int);
int inflate(z_stream *, int);
int inflateEnd(z_stream *);
const char *zlibVersion(void);

enum { ZSTD_LEVEL = 100, ZSTD_CHECKSUM = 201 };
enum { RING = 8, LIMIT = 16777216, MEMBERS = 10100, BLOCK = 512 };

typedef struct {
    char name[16];
    uint8_t folder;
    size_t start, size;
} Member;

typedef struct {
    size_t first, end, start, size;
} Entry;

static Member members[MEMBERS];
static Entry entries[MEMBERS];
static char names[MEMBERS * 100];
static uint8_t *corpus;
static size_t corpus_len;

static void require(int ok, const char *what) {
    if (!ok) {
        fprintf(stderr, "%s\n", what);
        exit(1);
    }
}

static uint8_t *buffer(void) {
    uint8_t *p = malloc(LIMIT);
    require(p != NULL, "memory");
    memset(p, 0, LIMIT);
    return p;
}

static void perf_toggle(const char *ctl, const char *ack, const char *command) {
    char got[5];
    int out = open(ctl, O_WRONLY), in = open(ack, O_RDONLY);
    ssize_t n = strlen(command);
    require(out >= 0 && in >= 0 && write(out, command, n) == n, "perf.ctl");
    for (size_t at = 0; at < 5; at += n) require((n = read(in, got + at, 5 - at)) > 0, "perf.ack");
    require(!memcmp(got, "ack\n", 5), "perf.ack");
    close(out);
    close(in);
}

static uint64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000000ULL + t.tv_nsec;
}

static void fixture(void) {
    uint32_t state = 17;
    Member *m = members;
    corpus = buffer();
    for (int group = 0; group < 100; ++group) {
        *m = (Member){.folder = 1, .start = corpus_len};
        sprintf(m++->name, "d%d/", group);
        for (int j = 0; j < 100; ++j) {
            int i = group * 100 + j;
            char *at = (char *)corpus + corpus_len, *end = at;
            end += sprintf(end, "The brown hare crossed the meadow near station %d at dusk.\n", i % 41);
            end += sprintf(end, "{\"id\":%d,\"user\":\"person-%d\",\"active\":true,\"tags\":[\"night\",\"run\"]}\n", i, i % 711);
            end += sprintf(end, "fn update_%d(n: u64) -> u64 { (n + %d) %% 1009 }\n", i, i);
            for (int k = 0; k < 3; ++k)
                end += sprintf(end, "2024-01-02T03:04:05Z INFO GET /api/group/%d status=200 bytes=%d\n", group, i);
            for (int k = 0; k < 128; ++k) {
                state = state * 1664525 + 1013904223;
                *end++ = state >> 24;
            }
            *m = (Member){.start = corpus_len, .size = end - at};
            sprintf(m++->name, "d%d/f%d", group, j);
            corpus_len += end - at;
        }
    }
}

static int by_name(const void *a, const void *b) {
    return strcmp((*(const Member *const *)a)->name, (*(const Member *const *)b)->name);
}

static void octal(uint8_t *at, int digits, uint64_t value) {
    while (digits--) {
        at[digits] = '0' + (value & 7);
        value >>= 3;
    }
}

static unsigned checksum(const uint8_t *h) {
    unsigned sum = 8 * ' ';
    for (int i = 0; i < 148; ++i) sum += h[i];
    for (int i = 156; i < BLOCK; ++i) sum += h[i];
    return sum;
}

static size_t create(uint8_t *tar) {
    static const Member *order[MEMBERS];
    for (int i = 0; i < MEMBERS; ++i) order[i] = &members[i];
    qsort(order, MEMBERS, sizeof *order, by_name);
    uint8_t *at = tar;
    for (int i = 0; i < MEMBERS; ++i) {
        const Member *m = order[i];
        memset(at, 0, BLOCK);
        strcpy((char *)at, m->name);
        octal(at + 100, 7, m->folder ? 0755 : 0644);
        octal(at + 108, 7, 0);
        octal(at + 116, 7, 0);
        octal(at + 124, 11, m->size);
        octal(at + 136, 11, 0);
        at[156] = m->folder ? '5' : '0';
        memcpy(at + 257, "ustar\00000", 8);
        octal(at + 148, 6, checksum(at));
        at[155] = ' ';
        at += BLOCK;
        memcpy(at, corpus + m->start, m->size);
        at += m->size;
        size_t pad = -m->size % BLOCK;
        memset(at, 0, pad);
        at += pad;
    }
    size_t n = at - tar + 2 * BLOCK, end = (n + 10239) / 10240 * 10240;
    memset(at, 0, end - (at - tar));
    return end;
}

static uint64_t field(const uint8_t *at, int digits) {
    uint64_t value = 0;
    for (int i = 0; i < digits; ++i) {
        require(at[i] >= '0' && at[i] <= '7', "octal");
        value = value << 3 | (at[i] - '0');
    }
    return value;
}

static size_t extract(const uint8_t *tar, size_t len, uint8_t *out, size_t *count) {
    static const uint8_t zero[BLOCK];
    size_t at = 0, written = 0, n = 0, named = 0;
    for (;;) {
        require(len - at >= 2 * BLOCK, "truncated");
        const uint8_t *h = tar + at;
        if (!memcmp(h, zero, BLOCK)) {
            require(!memcmp(h + BLOCK, zero, BLOCK), "end");
            break;
        }
        require(!memcmp(h + 257, "ustar", 6) && field(h + 148, 6) == checksum(h), "header");
        require(h[156] == '0' || h[156] == '5', "kind");
        require(n < MEMBERS, "members");
        size_t size = field(h + 124, 11), pad = -size % BLOCK;
        at += BLOCK;
        require(size <= len - at && pad <= len - at - size && size <= LIMIT - written, "truncated");
        size_t name = strnlen((const char *)h, 100);
        memcpy(names + named, h, name);
        entries[n].first = named;
        entries[n].end = named += name;
        entries[n].start = written;
        entries[n++].size = size;
        memcpy(out + written, tar + at, size);
        written += size;
        at += size;
        require(!memcmp(tar + at, zero, pad), "padding");
        at += pad;
    }
    *count = n;
    return written;
}

static uint64_t digest(uint64_t seed, const void *data, size_t n) {
    uint64_t h = seed ^ n;
    for (size_t at = 0; at < n; at += 8) {
        uint64_t w = 0;
        memcpy(&w, (const uint8_t *)data + at, n - at < 8 ? n - at : 8);
        h ^= w;
        h = (h << 29 | h >> 35) * 0x9e3779b97f4a7c15;
    }
    return h;
}

static size_t encode(int zstd, uint8_t *out) {
    if (zstd) {
        void *ctx = ZSTD_createCCtx();
        require(ctx != NULL, "memory");
        require(!ZSTD_isError(ZSTD_CCtx_setParameter(ctx, ZSTD_LEVEL, 3)), "zstd level");
        require(!ZSTD_isError(ZSTD_CCtx_setParameter(ctx, ZSTD_CHECKSUM, 1)), "zstd checksum");
        size_t n = ZSTD_compress2(ctx, out, LIMIT, corpus, corpus_len);
        ZSTD_freeCCtx(ctx);
        require(!ZSTD_isError(n), "zstd encode");
        return n;
    }
    z_stream z = {.next_in = corpus, .avail_in = corpus_len, .next_out = out, .avail_out = LIMIT};
    require(deflateInit2_(&z, 6, 8, 31, 8, 0, zlibVersion(), sizeof z) == 0, "deflateInit");
    require(deflate(&z, 4) == 1, "deflate");
    deflateEnd(&z);
    return z.total_out;
}

static size_t decode(int zstd, const uint8_t *in, size_t len, uint8_t *out) {
    if (zstd) {
        size_t n = ZSTD_decompress(out, LIMIT, in, len);
        require(!ZSTD_isError(n), "zstd decode");
        return n;
    }
    z_stream z = {.next_in = in, .avail_in = len, .next_out = out, .avail_out = LIMIT};
    require(inflateInit2_(&z, 31, zlibVersion(), sizeof z) == 0, "inflateInit");
    require(inflate(&z, 4) == 1 && z.avail_in == 0, "inflate");
    inflateEnd(&z);
    return z.total_out;
}

static size_t load(const char *path, uint8_t *out) {
    FILE *f = fopen(path, "rb");
    require(f != NULL, "cannot read INPUT");
    size_t n = fread(out, 1, LIMIT, f);
    require(!ferror(f) && n < LIMIT, "cannot read INPUT");
    fclose(f);
    return n;
}

static void save(const char *path, const uint8_t *data, size_t n) {
    FILE *f = fopen(path, "wb");
    require(f && fwrite(data, 1, n, f) == n && fclose(f) == 0, "cannot write OUT");
}

static void pack(const char *what, const char *path) {
    uint8_t *out = buffer();
    if (!strcmp(what, "corpus")) save(path, corpus, corpus_len);
    else if (!strcmp(what, "tar")) save(path, out, create(out));
    else save(path, out, encode(!strcmp(what, "zstd"), out));
}

static void unpack(const char *what, const char *from, const char *to) {
    uint8_t *in = buffer(), *out = buffer();
    size_t n = load(from, in), count;
    if (strcmp(what, "tar")) {
        save(to, out, decode(!strcmp(what, "zstd"), in, n, out));
        return;
    }
    extract(in, n, out, &count);
    FILE *f = fopen(to, "wb");
    require(f != NULL, "cannot write OUT");
    for (size_t i = 0; i < count; ++i) {
        fwrite(names + entries[i].first, 1, entries[i].end - entries[i].first, f);
        fprintf(f, " %zu\n", entries[i].size);
        fwrite(out + entries[i].start, 1, entries[i].size, f);
    }
    require(fclose(f) == 0, "cannot write OUT");
}

static const char *ctl, *ack;
static uint64_t start;

static void begin(void) {
    if (ctl) perf_toggle(ctl, ack, "enable\n");
    start = now();
}

static uint64_t finish(void) {
    uint64_t ns = now() - start;
    if (ctl) perf_toggle(ctl, ack, "disable\n");
    return ns;
}

int main(int argc, char **argv) {
    require(argc >= 4, "ROW ROUNDS INPUT time [CTL ACK] | pack WHAT OUT | unpack WHAT IN OUT");
    const char *row = argv[1];
    fixture();
    if (!strcmp(row, "pack")) {
        pack(argv[2], argv[3]);
        return 0;
    }
    require(argc >= 5, "arguments");
    if (!strcmp(row, "unpack")) {
        unpack(argv[2], argv[3], argv[4]);
        return 0;
    }
    uint64_t rounds = strtoull(argv[2], NULL, 10), ns, h;
    require(rounds > 0, "ROUNDS");
    if (argc == 7) {
        ctl = argv[5];
        ack = argv[6];
    }
    uint8_t *out = buffer();
    size_t bytes = 0, packed = 0;
    if (!strncmp(row, "tar-", 4)) {
        uint8_t *tars[RING];
        size_t count, n = 0;
        for (int i = 0; i < RING; ++i) bytes = create(tars[i] = buffer());
        if (!strcmp(row, "tar-create")) {
            begin();
            for (uint64_t i = 0; i < rounds; ++i) bytes = create(tars[i % RING]);
            ns = finish();
            h = digest(0, tars[(rounds - 1) % RING], bytes);
        } else {
            extract(tars[0], bytes, out, &count);
            begin();
            for (uint64_t i = 0; i < rounds; ++i) n = extract(tars[i % RING], bytes, out, &count);
            ns = finish();
            h = digest(0, out, n);
            for (size_t i = 0; i < count; ++i)
                h = digest(h ^ entries[i].size, names + entries[i].first, entries[i].end - entries[i].first);
        }
    } else {
        int zstd = !strncmp(row, "zstd-", 5);
        require(zstd || !strncmp(row, "gzip-", 5), "ROW");
        uint8_t *back = buffer();
        if (strstr(row, "-encode")) {
            encode(zstd, out);
            begin();
            for (uint64_t i = 0; i < rounds; ++i) packed = encode(zstd, out);
            ns = finish();
            bytes = decode(zstd, out, packed, back);
        } else {
            size_t n = load(argv[3], out);
            decode(zstd, out, n, back);
            begin();
            for (uint64_t i = 0; i < rounds; ++i) bytes = decode(zstd, out, n, back);
            ns = finish();
        }
        h = digest(0, back, bytes);
    }
    printf("{\"bytes\":%zu,\"compressed_bytes\":%zu,\"digest\":\"%lu\",\"kernel_ns\":%lu}\n",
           (size_t)rounds * bytes, (size_t)rounds * packed, h, ns);
}
