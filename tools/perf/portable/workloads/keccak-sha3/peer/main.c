#include <fcntl.h>
#include <openssl/sha.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#include "KeccakHash.h"
#include "KeccakP-1600-SnP.h"
#include "SimpleFIPS202.h"

enum { MESSAGES = 65536, STREAMS = 256, STATES = 1024, CALLS = 262144, LONG = 64 << 20 };
static const uint64_t SEED = 0x4b45434b;

/* Rate, digest bits and suffix of Keccak-256, Keccak-512, SHA3-256 and SHA3-512. */
static const struct variant {
    unsigned rate, bits;
    unsigned char suffix;
} variants[4] = {{1088, 256, 0x01}, {576, 512, 0x01}, {1088, 256, 0x06}, {576, 512, 0x06}};
enum { KECCAK256, KECCAK512, SHA3256, SHA3512 };

static void require(int ok, const char *what) {
    if (!ok) {
        fprintf(stderr, "%s\n", what);
        exit(1);
    }
}

static void perf(const char *dir, const char *command) {
    char path[4096], got[5];
    snprintf(path, sizeof path, "%s/perf.ctl", dir);
    if (access(path, F_OK)) return;
    int out = open(path, O_WRONLY);
    snprintf(path, sizeof path, "%s/perf.ack", dir);
    int in = open(path, O_RDONLY);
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
    return t.tv_sec * 1000000000ull + t.tv_nsec;
}

static void *room(size_t n) {
    void *p = malloc(n);
    require(p != NULL, "malloc");
    return p;
}

static uint64_t next(uint64_t *state) {
    uint64_t z = *state += 0x9e3779b97f4a7c15;
    z = (z ^ z >> 30) * 0xbf58476d1ce4e5b9;
    z = (z ^ z >> 27) * 0x94d049bb133111eb;
    return z ^ z >> 31;
}

static void fill(uint64_t *state, unsigned char *out, size_t n) {
    for (size_t at = 0; at < n; at += 8) {
        uint64_t word = next(state);
        memcpy(out + at, &word, n - at < 8 ? n - at : 8);
    }
}

static unsigned char *long_buffer(void) {
    uint64_t state = SEED + 2;
    unsigned char *data = room(LONG);
    fill(&state, data, LONG);
    return data;
}

static void word(FILE *f, uint32_t x) { require(fwrite(&x, 4, 1, f) == 1, "write"); }

static void bytes(FILE *f, const void *data, size_t n) { require(fwrite(data, 1, n, f) == n, "write"); }

static FILE *opened(const char *path, const char *mode) {
    FILE *f = fopen(path, mode);
    require(f != NULL, path);
    return f;
}

static void closed(FILE *f) { require(!fclose(f), "close"); }

static void generate(void) {
    unsigned char *data = room(65536);
    uint64_t state = SEED;
    FILE *f = opened("short.bin", "wb");
    for (unsigned i = 0; i < MESSAGES; i++) {
        unsigned n = i < 257 ? i : next(&state) % 257;
        fill(&state, data, n);
        word(f, n);
        bytes(f, data, n);
    }
    closed(f);
    state = SEED + 1;
    f = opened("streams.bin", "wb");
    for (unsigned i = 0; i < STREAMS; i++) {
        unsigned size = 4096 + next(&state) % 61441, count = 0;
        uint32_t cuts[65536 / 29 + 1];
        for (unsigned at = 0; at < size; count++) {
            cuts[count] = 29 + next(&state) % 993;
            if (cuts[count] > size - at) cuts[count] = size - at;
            at += cuts[count];
        }
        fill(&state, data, size);
        word(f, size);
        word(f, count);
        bytes(f, cuts, 4 * count);
        bytes(f, data, size);
    }
    closed(f);
    /* The long buffer is made anew in every process. This copy only pins its bytes. */
    unsigned char *big = long_buffer();
    f = opened("long.bin", "wb");
    bytes(f, big, LONG);
    closed(f);
    state = SEED + 3;
    f = opened("states.bin", "wb");
    for (unsigned i = 0; i < STATES; i++) {
        fill(&state, data, 200);
        if (i < 2) memset(data, i ? 0xff : 0, 200);
        bytes(f, data, 200);
    }
    closed(f);
}

static unsigned char *load(const char *path, size_t *size) {
    FILE *f = opened(path, "rb");
    require(!fseek(f, 0, SEEK_END), path);
    long n = ftell(f);
    require(n > 0 && !fseek(f, 0, SEEK_SET), path);
    unsigned char *data = room(n);
    require(fread(data, 1, n, f) == (size_t)n, path);
    closed(f);
    *size = n;
    return data;
}

struct view {
    const unsigned char *data;
    const uint32_t *cuts;
    uint32_t size, count;
};

static uint32_t read_word(const unsigned char *data, size_t *at, size_t size) {
    uint32_t x;
    require(size - *at >= 4, "short word");
    memcpy(&x, data + *at, 4);
    *at += 4;
    return x;
}

static struct view *views(const char *path, unsigned want, int cut) {
    size_t size, at = 0;
    const unsigned char *data = load(path, &size);
    struct view *all = room(want * sizeof *all);
    for (unsigned i = 0; i < want; i++) {
        struct view *v = &all[i];
        v->size = read_word(data, &at, size);
        v->count = cut ? read_word(data, &at, size) : 0;
        uint32_t *cuts = room(4 * v->count + 1);
        for (unsigned k = 0; k < v->count; k++) cuts[k] = read_word(data, &at, size);
        v->cuts = cuts;
        require(size - at >= v->size, "short message");
        v->data = data + at;
        at += v->size;
    }
    require(at == size, "extra bytes");
    return all;
}

static inline void start(Keccak_HashInstance *h, const struct variant *v) {
    require(Keccak_HashInitialize(h, v->rate, 1600 - v->rate, v->bits, v->suffix) == KECCAK_SUCCESS, "initialize");
}

static inline void update(Keccak_HashInstance *h, const unsigned char *data, size_t n) {
    require(Keccak_HashUpdate(h, data, n * 8) == KECCAK_SUCCESS, "update");
}

static inline unsigned char *finish(Keccak_HashInstance *h, const struct variant *v, unsigned char *out) {
    require(Keccak_HashFinal(h, out) == KECCAK_SUCCESS, "final");
    return out + v->bits / 8;
}

static unsigned char *whole(const struct variant *v, const unsigned char *data, size_t n, unsigned char *out) {
    Keccak_HashInstance h;
    start(&h, v);
    update(&h, data, n);
    return finish(&h, v, out);
}

static unsigned char *sliced(const struct variant *v, const struct view *m, unsigned char *out) {
    Keccak_HashInstance h;
    const unsigned char *data = m->data;
    start(&h, v);
    for (unsigned k = 0; k < m->count; k++) {
        update(&h, data, m->cuts[k]);
        data += m->cuts[k];
    }
    return finish(&h, v, out);
}

static size_t unhex(const char *text, unsigned char *out) {
    size_t n = 0;
    unsigned x;
    if (!strcmp(text, "-")) return 0;
    for (; text[2 * n] && sscanf(text + 2 * n, "%2x", &x) == 1; n++) out[n] = x;
    return n;
}

/* The four settings above answer as published before they judge anything. */
static void published(const char *path) {
    char text[5][512];
    unsigned char message[256], want[64], got[64];
    unsigned lines = 0;
    FILE *f = opened(path, "r");
    while (fscanf(f, "%511s %511s %511s %511s %511s", text[0], text[1], text[2], text[3], text[4]) == 5) {
        size_t n = unhex(text[0], message);
        for (int k = 0; k < 4; k++) {
            size_t width = variants[k].bits / 8;
            require(unhex(text[1 + k], want) == width, "published digest length");
            require(whole(&variants[k], message, n, got) == got + width, "digest length");
            require(!memcmp(got, want, width), "published digest");
        }
        lines++;
    }
    require(feof(f) && lines == 6, "published answers");
    closed(f);
}

static void written(const char *path, const unsigned char *from, const unsigned char *to) {
    FILE *f = opened(path, "wb");
    bytes(f, from, to - from);
    closed(f);
}

static void check(const char *answers) {
    published(answers);
    unsigned char *out = room(MESSAGES * 192), *at = out;
    size_t size;
    unsigned char *states = load("states.bin", &size);
    require(size == STATES * 200, "states");
    for (unsigned i = 0; i < STATES; i++, at += 200) {
        KeccakP1600_state a;
        KeccakP1600_Initialize(&a);
        KeccakP1600_AddBytes(&a, states + 200 * i, 0, 200);
        KeccakP1600_Permute_24rounds(&a);
        KeccakP1600_ExtractBytes(&a, at, 0, 200);
    }
    written("peer.permuted", out, at);
    const struct view *messages = views("short.bin", MESSAGES, 0);
    at = out;
    for (unsigned i = 0; i < MESSAGES; i++)
        for (int k = 0; k < 4; k++) at = whole(&variants[k], messages[i].data, messages[i].size, at);
    written("peer.short", out, at);
    at = out;
    for (unsigned i = 0; i < MESSAGES; i++, at += 96) {
        require(!SHA3_256(at, messages[i].data, messages[i].size), "SHA3_256");
        require(!SHA3_512(at + 32, messages[i].data, messages[i].size), "SHA3_512");
    }
    written("peer.oneshot", out, at);
    const struct view *streams = views("streams.bin", STREAMS, 1);
    at = out;
    for (unsigned i = 0; i < STREAMS; i++)
        for (int k = 0; k < 4; k++) at = sliced(&variants[k], &streams[i], at);
    written("peer.streams", out, at);
    const unsigned char *big = long_buffer();
    at = out;
    for (int k = 0; k < 4; k++) at = whole(&variants[k], big, LONG, at);
    written("peer.long", out, at);
}

int main(int argc, char **argv) {
    require(argc == 3 || argc == 4, "usage: peer DIR generate | check ANSWERS | ROW WORK");
    const char *op = argv[2], *last = argc == 4 ? argv[3] : "";
    require(!chdir(argv[1]), "chdir");
    if (!strcmp(op, "generate")) return generate(), 0;
    if (!strcmp(op, "check")) return check(last), 0;
    unsigned char *out = room(MESSAGES * 64), *at = out, sum[32];
    uint64_t units, begin, end;
    if (!strcmp(op, "permute")) {
        KeccakP1600_state a;
        units = CALLS;
        KeccakP1600_Initialize(&a);
        perf(last, "enable\n");
        begin = now();
        for (unsigned i = 0; i < CALLS; i++) KeccakP1600_Permute_24rounds(&a);
        end = now();
        perf(last, "disable\n");
        KeccakP1600_ExtractBytes(&a, out, 0, 200);
        at += 200;
    } else if (!strcmp(op, "short-sha3-256") || !strcmp(op, "short-keccak-256")) {
        const struct variant *v = &variants[!strcmp(op, "short-sha3-256") ? SHA3256 : KECCAK256];
        const struct view *messages = views("short.bin", MESSAGES, 0);
        units = MESSAGES;
        memset(out, 0, MESSAGES * 64);
        perf(last, "enable\n");
        begin = now();
        for (unsigned i = 0; i < MESSAGES; i++) at = whole(v, messages[i].data, messages[i].size, at);
        end = now();
        perf(last, "disable\n");
    } else if (!strcmp(op, "short-sha3-256-core")) {
        const struct view *messages = views("short.bin", MESSAGES, 0);
        units = MESSAGES;
        memset(out, 0, MESSAGES * 64);
        perf(last, "enable\n");
        begin = now();
        for (unsigned i = 0; i < MESSAGES; i++, at += 32)
            require(!SHA3_256(at, messages[i].data, messages[i].size), "SHA3_256");
        end = now();
        perf(last, "disable\n");
    } else if (!strcmp(op, "sliced-sha3-256")) {
        const struct view *streams = views("streams.bin", STREAMS, 1);
        units = 0;
        for (unsigned i = 0; i < STREAMS; i++) units += streams[i].size;
        perf(last, "enable\n");
        begin = now();
        for (unsigned i = 0; i < STREAMS; i++) at = sliced(&variants[SHA3256], &streams[i], at);
        end = now();
        perf(last, "disable\n");
    } else {
        int wide = !strcmp(op, "long-sha3-512");
        require(wide || !strcmp(op, "long-sha3-256"), "unknown row");
        const unsigned char *big = long_buffer();
        units = LONG;
        perf(last, "enable\n");
        begin = now();
        at = whole(&variants[wide ? SHA3512 : SHA3256], big, LONG, at);
        end = now();
        perf(last, "disable\n");
    }
    SHA256(out, at - out, sum);
    printf("{\"op\":\"%s\",\"units\":%llu,\"digest\":\"", op, (unsigned long long)units);
    for (int i = 0; i < 32; i++) printf("%02x", sum[i]);
    printf("\",\"kernel_ns\":%llu}\n", (unsigned long long)(end - begin));
    return 0;
}
