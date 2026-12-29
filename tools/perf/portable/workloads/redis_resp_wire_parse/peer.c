#define _GNU_SOURCE
#include <errno.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#include "hiredis.h"
#include "read.h"

enum { FRAMES = 1048576 };
static const uint64_t SEED = 0x52455350ULL;
static const uint64_t MIX = 0x9e3779b97f4a7c15ULL;
static const uint64_t FNV = 0x100000001b3ULL;
static void die(const char *why);

typedef struct {
    uint32_t h[8];
    uint64_t len;
    unsigned char buf[64];
    size_t fill;
} Sha256;

static const uint32_t SHA256_K[64] = {
    0x428a2f98u,0x71374491u,0xb5c0fbcfu,0xe9b5dba5u,0x3956c25bu,0x59f111f1u,0x923f82a4u,0xab1c5ed5u,
    0xd807aa98u,0x12835b01u,0x243185beu,0x550c7dc3u,0x72be5d74u,0x80deb1feu,0x9bdc06a7u,0xc19bf174u,
    0xe49b69c1u,0xefbe4786u,0x0fc19dc6u,0x240ca1ccu,0x2de92c6fu,0x4a7484aau,0x5cb0a9dcu,0x76f988dau,
    0x983e5152u,0xa831c66du,0xb00327c8u,0xbf597fc7u,0xc6e00bf3u,0xd5a79147u,0x06ca6351u,0x14292967u,
    0x27b70a85u,0x2e1b2138u,0x4d2c6dfcu,0x53380d13u,0x650a7354u,0x766a0abbu,0x81c2c92eu,0x92722c85u,
    0xa2bfe8a1u,0xa81a664bu,0xc24b8b70u,0xc76c51a3u,0xd192e819u,0xd6990624u,0xf40e3585u,0x106aa070u,
    0x19a4c116u,0x1e376c08u,0x2748774cu,0x34b0bcb5u,0x391c0cb3u,0x4ed8aa4au,0x5b9cca4fu,0x682e6ff3u,
    0x748f82eeu,0x78a5636fu,0x84c87814u,0x8cc70208u,0x90befffau,0xa4506cebu,0xbef9a3f7u,0xc67178f2u,
};

static uint32_t rotr32(uint32_t x, unsigned n) { return (x >> n) | (x << (32u - n)); }
static void sha_block(Sha256 *s, const unsigned char b[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; ++i)
        w[i] = ((uint32_t)b[i * 4] << 24) | ((uint32_t)b[i * 4 + 1] << 16) |
               ((uint32_t)b[i * 4 + 2] << 8) | b[i * 4 + 3];
    for (int i = 16; i < 64; ++i) {
        uint32_t a = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t c = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + a + w[i - 7] + c;
    }
    uint32_t a=s->h[0], b0=s->h[1], c=s->h[2], d=s->h[3], e=s->h[4], f=s->h[5], g=s->h[6], h=s->h[7];
    for (int i = 0; i < 64; ++i) {
        uint32_t s1=rotr32(e,6)^rotr32(e,11)^rotr32(e,25), ch=(e&f)^((~e)&g);
        uint32_t t1=h+s1+ch+SHA256_K[i]+w[i];
        uint32_t s0=rotr32(a,2)^rotr32(a,13)^rotr32(a,22), maj=(a&b0)^(a&c)^(b0&c);
        uint32_t t2=s0+maj;
        h=g; g=f; f=e; e=d+t1; d=c; c=b0; b0=a; a=t1+t2;
    }
    s->h[0]+=a; s->h[1]+=b0; s->h[2]+=c; s->h[3]+=d; s->h[4]+=e; s->h[5]+=f; s->h[6]+=g; s->h[7]+=h;
}
static void sha_init(Sha256 *s) {
    static const uint32_t iv[8]={0x6a09e667u,0xbb67ae85u,0x3c6ef372u,0xa54ff53au,0x510e527fu,0x9b05688cu,0x1f83d9abu,0x5be0cd19u};
    memcpy(s->h,iv,sizeof iv); s->len=0; s->fill=0;
}
static void sha_update(Sha256 *s, const unsigned char *p, size_t n) {
    s->len += n;
    if (s->fill) {
        size_t take=64-s->fill; if (take>n) take=n;
        memcpy(s->buf+s->fill,p,take); s->fill+=take; p+=take; n-=take;
        if (s->fill==64) { sha_block(s,s->buf); s->fill=0; }
    }
    while (n>=64) { sha_block(s,p); p+=64; n-=64; }
    if (n) { memcpy(s->buf,p,n); s->fill=n; }
}
static void sha_hex(const unsigned char *p, size_t n, char out[65]) {
    Sha256 s; sha_init(&s); sha_update(&s,p,n); uint64_t bits=s.len*8;
    unsigned char pad=0x80, zero[64]={0}; sha_update(&s,&pad,1);
    if (s.fill>56) sha_update(&s,zero,64-s.fill);
    sha_update(&s,zero,56-s.fill);
    unsigned char lenb[8]; for (int i=0;i<8;++i) lenb[i]=(unsigned char)(bits>>(56-8*i)); sha_update(&s,lenb,8);
    static const char hex[]="0123456789abcdef";
    for (int i=0;i<8;++i) for (int j=0;j<8;++j) out[i*8+j]=hex[(s.h[i]>>(28-4*j))&15];
    out[64]='\0';
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) die("clock_gettime");
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}
static void perf_ctl(const char *dir, const char *command) {
    if (!dir) return;
    char path[512]; struct stat st;
    snprintf(path, sizeof path, "%s/perf.ctl", dir);
    if (stat(path, &st) != 0) return;
    FILE *f = fopen(path, "w"); if (!f) die("cannot open perf.ctl");
    if (fputs(command, f) == EOF) die("cannot write perf.ctl");
    fclose(f);
    if (!strcmp(command, "disable\n")) return;
    snprintf(path, sizeof path, "%s/perf.ack", dir);
    f = fopen(path, "r"); if (!f) die("cannot open perf.ack");
    char ack[5]; size_t got = 0;
    while (got < sizeof ack) { size_t n = fread(ack + got, 1, sizeof ack - got, f); if (!n) die("perf.ack closed"); got += n; }
    fclose(f);
    if (memcmp(ack, "ack\n\0", sizeof ack) != 0) die("perf did not acknowledge");
}

typedef struct { unsigned char *data; size_t len, cap; } Buf;
typedef struct {
    int kind;
    char key[32];
    char score[32];
    char text[80];
    size_t text_len;
    size_t batch_n;
    char *batch;
} CommandInput;
typedef struct {
    int kind;
    char key[32];
    char text[80];
    size_t text_len;
    uint64_t number;
    uint64_t fraction;
} ReplyInput;

static void die(const char *why) { fprintf(stderr, "redis_resp_wire_parse: %s\n", why); exit(1); }
static void reserve(Buf *b, size_t n) {
    if (n <= b->cap) return;
    size_t cap = b->cap ? b->cap : 256;
    while (cap < n) cap = cap < (SIZE_MAX / 2) ? cap * 2 : n;
    b->data = realloc(b->data, cap);
    if (!b->data) die("out of memory");
    b->cap = cap;
}
static void append(Buf *b, const void *p, size_t n) {
    reserve(b, b->len + n);
    memcpy(b->data + b->len, p, n);
    b->len += n;
}
static void append_u32(Buf *b, uint32_t n) { append(b, &n, sizeof n); }
static void append_text(Buf *b, const char *s) { append(b, s, strlen(s)); }
static uint64_t splitmix(uint64_t x) {
    uint64_t z = x + MIX;
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
}
static void key_text(char *dst, size_t cap, uint64_t i) { snprintf(dst, cap, "k%u", (unsigned)(i & 65535)); }
static size_t payload(char *dst, size_t cap, uint64_t i, uint64_t salt, uint64_t lo, uint64_t span) {
    size_t n = (size_t)(lo + splitmix(SEED ^ (i * MIX) ^ salt) % span);
    if (n > cap) die("payload buffer too small");
    uint64_t z = splitmix(SEED + i + salt);
    for (size_t j = 0; j < n; ++j) {
        if ((j & 7) == 0) z = splitmix(z);
        dst[j] = (char)(97 + ((z >> ((j & 7) * 8)) % 26));
    }
    return n;
}
static CommandInput command_input(uint64_t i) {
    CommandInput in = {0};
    uint64_t phase = i & 4095;
    in.kind = (int)(i & 3);
    key_text(in.key, sizeof in.key, i);
    if (phase == 4 || phase == 5) {
        in.kind = (int)phase;
        in.batch_n = 16 + (size_t)(splitmix(SEED ^ i ^ 0x4d474554ULL) % 241);
        size_t width = phase == 4 ? 32 : 112;
        in.batch = calloc(in.batch_n, width);
        if (!in.batch) die("batch allocation");
        for (size_t j = 0; j < in.batch_n; ++j) {
            char *slot = in.batch + j * width;
            key_text(slot, width, i * 257 + j);
            if (phase == 5) payload(slot + 40, width - 40, i * 257 + j, 71, 4, 61);
        }
    } else if (phase == 6) {
        in.kind = 6;
    }
    switch (in.kind) {
    case 0:
        break;
    case 1:
        in.text_len = payload(in.text, sizeof in.text, i, 17, 4, 61);
        break;
    case 2:
        in.text_len = payload(in.text, sizeof in.text, i, 29, 4, 61);
        break;
    default:
        snprintf(in.score, sizeof in.score, "%u", (unsigned)(i & 100000));
        in.text_len = payload(in.text, sizeof in.text, i, 41, 4, 61);
        break;
    }
    return in;
}
static void encode_command(Buf *out, const CommandInput *in) {
    const char *argv[513]; size_t lens[513]; int argc;
    switch (in->kind) {
    case 0: argv[0] = "GET"; argv[1] = in->key; argc = 2; break;
    case 1: argv[0] = "SET"; argv[1] = in->key; argv[2] = in->text; lens[2] = in->text_len; argc = 3; break;
    case 2: argv[0] = "HGET"; argv[1] = in->key; argv[2] = in->text; lens[2] = in->text_len; argc = 3; break;
    case 4:
        argv[0] = "MGET"; argc = (int)in->batch_n + 1;
        for (size_t j = 0; j < in->batch_n; ++j) { argv[j + 1] = in->batch + j * 32; lens[j + 1] = strlen(argv[j + 1]); }
        break;
    case 5:
        argv[0] = "MSET"; argc = (int)(in->batch_n * 2 + 1);
        for (size_t j = 0; j < in->batch_n; ++j) {
            argv[j * 2 + 1] = in->batch + j * 112;
            argv[j * 2 + 2] = in->batch + j * 112 + 40;
            lens[j * 2 + 1] = strlen(argv[j * 2 + 1]);
            lens[j * 2 + 2] = strlen(argv[j * 2 + 2]);
        }
        break;
    case 6: argv[0] = "EXEC"; argc = 1; break;
    default: argv[0] = "ZADD"; argv[1] = in->key; argv[2] = in->score; argv[3] = in->text; lens[2] = strlen(in->score); lens[3] = in->text_len; argc = 4; break;
    }
    lens[0] = strlen(argv[0]);
    if (argc > 1) lens[1] = strlen(argv[1]);
    char *wire = NULL;
    long long n = redisFormatCommandArgv(&wire, argc, argv, lens);
    if (n < 0 || !wire) die("redisFormatCommandArgv failed");
    append(out, wire, (size_t)n);
    redisFreeCommand(wire);
}
static void command(Buf *out, uint64_t i) {
    CommandInput in = command_input(i);
    encode_command(out, &in);
    free(in.batch);
}
static Buf corpus(void) {
    Buf out = {0}; reserve(&out, 64u * 1024u * 1024u);
    for (uint64_t i = 0; i < FRAMES; ++i) command(&out, i);
    return out;
}
static void head(Buf *out, char kind, uint64_t n) {
    char line[64]; int m = snprintf(line, sizeof line, "%c%" PRIu64 "\r\n", kind, n);
    if (m < 0) die("format head"); append(out, line, (size_t)m);
}
static void bulk(Buf *out, const void *data, size_t n) { head(out, '$', n); append(out, data, n); append_text(out, "\r\n"); }
static void integer(Buf *out, uint64_t n) { head(out, ':', n); }
static ReplyInput reply_input(uint64_t i) {
    ReplyInput in = {0}; in.kind = (int)(i & 3); key_text(in.key, sizeof in.key, i);
    in.number = i & 100000; in.fraction = i & 9999;
    if (in.kind == 1) in.text_len = payload(in.text, sizeof in.text, i, 53, 4, 61);
    return in;
}
static void encode_reply(Buf *out, const ReplyInput *in) {
    switch (in->kind) {
    case 0:
        head(out, '*', 3); bulk(out, "GET", 3); bulk(out, in->key, strlen(in->key)); integer(out, in->number); break;
    case 1:
        head(out, '%', 2); bulk(out, "key", 3); bulk(out, in->key, strlen(in->key)); bulk(out, "value", 5); bulk(out, in->text, in->text_len); break;
    case 2:
        head(out, '~', 3); bulk(out, in->key, strlen(in->key)); integer(out, in->number); head(out, ',', in->fraction); break;
    default: head(out, ',', in->fraction); break;
    }
}
static void reply(Buf *out, uint64_t i) {
    ReplyInput in = reply_input(i);
    encode_reply(out, &in);
}
static Buf replies(void) {
    Buf out = {0}; reserve(&out, 64u * 1024u * 1024u);
    for (uint64_t i = 0; i < FRAMES; ++i) reply(&out, i);
    return out;
}
static uint64_t hash_bytes(const unsigned char *p, size_t n) {
    uint64_t h = 0xcbf29ce484222325ULL;
    for (size_t i = 0; i < n; ++i) h = (h ^ p[i]) * FNV;
    return h;
}
static void normalize(Buf *out, const redisReply *r) {
    if (!r || r->type != REDIS_REPLY_ARRAY) die("command was not an array");
    append_u32(out, (uint32_t)r->elements);
    for (size_t i = 0; i < r->elements; ++i) {
        const redisReply *e = r->element[i];
        if (!e || e->type != REDIS_REPLY_STRING) die("command element was not bulk");
        append_u32(out, (uint32_t)e->len); append(out, e->str, e->len);
    }
}
static size_t consume(redisReader *r, Buf *normalized, size_t *count) {
    for (;;) {
        void *obj = NULL;
        if (redisReaderGetReply(r, &obj) != REDIS_OK) die(redisReaderGetError(r));
        if (!obj) break;
        normalize(normalized, obj);
        freeReplyObject(obj);
        ++*count;
    }
    return *count;
}
static size_t consume_timed(redisReader *r, size_t *count) {
    for (;;) {
        void *obj = NULL;
        if (redisReaderGetReply(r, &obj) != REDIS_OK) die(redisReaderGetError(r));
        if (!obj) break;
        freeReplyObject(obj);
        ++*count;
    }
    return *count;
}
static void parse_full(const Buf *wire, Buf *normalized, size_t *count) {
    redisReader *r = redisReaderCreate(); if (!r) die("reader create");
    if (redisReaderFeed(r, (const char *)wire->data, wire->len) != REDIS_OK) die("reader feed");
    consume(r, normalized, count); redisReaderFree(r);
}
static void parse_fragmented(const Buf *wire, Buf *normalized, size_t *count) {
    redisReader *r = redisReaderCreate(); if (!r) die("reader create");
    size_t at = 0; uint64_t chunk = 0;
    while (at < wire->len) {
        size_t width = 17 + (size_t)(splitmix(SEED + chunk * 97) % 1444);
        if (width > wire->len - at) width = wire->len - at;
        if (redisReaderFeed(r, (const char *)wire->data + at, width) != REDIS_OK) die("fragment feed");
        at += width; ++chunk; consume(r, normalized, count);
    }
    consume(r, normalized, count);
    redisReaderFree(r);
}
static void parse_full_timed(const Buf *wire, size_t *count) {
    redisReader *r = redisReaderCreate(); if (!r) die("reader create");
    if (redisReaderFeed(r, (const char *)wire->data, wire->len) != REDIS_OK) die("reader feed");
    consume_timed(r, count); redisReaderFree(r);
}
static void parse_fragmented_timed(const Buf *wire, size_t *count) {
    redisReader *r = redisReaderCreate(); if (!r) die("reader create");
    size_t at = 0; uint64_t chunk = 0;
    while (at < wire->len) {
        size_t width = 17 + (size_t)(splitmix(SEED + chunk * 97) % 1444);
        if (width > wire->len - at) width = wire->len - at;
        if (redisReaderFeed(r, (const char *)wire->data + at, width) != REDIS_OK) die("fragment feed");
        at += width; ++chunk; consume_timed(r, count);
    }
    consume_timed(r, count); redisReaderFree(r);
}
static unsigned char malformed(uint64_t i, Buf *out) {
    const char *s;
    switch (i & 7) {
    case 0: s = "*abc\r\n"; break;
    case 1: s = "*1\r\n$4x\r\nPING\r\n"; break;
    case 2: s = "*1\r\n$-2\r\n"; break;
    case 3: s = "*1\n$4\r\nPING\r\n"; break;
    case 4: s = "*1\r$4\r\nPING\r\n"; break;
    case 5: s = "*1\r\n$999999999999999999999999\r\n"; break;
    case 6: s = "*1\r\n$4\r\nPING"; break;
    default: s = "*2\r\n$3\r\nGET\r\n$-3\r\n"; break;
    }
    append_text(out, s);
    return 0;
}
static void write_file(const char *dir, const char *name, const Buf *b) {
    char path[512]; snprintf(path, sizeof path, "%s/%s", dir, name);
    FILE *f = fopen(path, "wb"); if (!f) die(path);
    if (b->len && fwrite(b->data, 1, b->len, f) != b->len) die("write");
    fclose(f);
}
static void check(const char *dir) {
    Buf wire = corpus(), parsed = {0}, fragmented = {0}, neg = {0}, out = replies();
    size_t n = 0, fn = 0; parse_full(&wire, &parsed, &n); parse_fragmented(&wire, &fragmented, &fn);
    if (n != FRAMES || fn != FRAMES) die("parser did not consume all frames");
    for (uint64_t i = 0; i < 256; ++i) {
        Buf bad = {0}; malformed(i, &bad); redisReader *r = redisReaderCreate();
        if (!r || redisReaderFeed(r, (char *)bad.data, bad.len) != REDIS_OK) die("negative feed");
        void *obj = NULL; int rc = redisReaderGetReply(r, &obj);
        unsigned char status = r->err ? 2 : ((rc == REDIS_OK && !obj) ? 1 : 0);
        if (obj) freeReplyObject(obj); redisReaderFree(r); append(&neg, &status, 1); free(bad.data);
    }
    write_file(dir, "peer.wire", &wire); write_file(dir, "peer.parsed", &parsed);
    write_file(dir, "peer.fragmented", &fragmented); write_file(dir, "peer.negative", &neg); write_file(dir, "peer.replies", &out);
    free(wire.data); free(parsed.data); free(fragmented.data); free(neg.data); free(out.data);
}
static void generate(const char *dir) { Buf wire = corpus(); write_file(dir, "peer.wire", &wire); free(wire.data); }
static void output(const char *row, const char *perf_dir) {
    Buf wire = corpus(), out = {0}; size_t units = FRAMES;
    CommandInput *commands = malloc((size_t)FRAMES * sizeof(*commands));
    ReplyInput *replies_in = malloc((size_t)FRAMES * sizeof(*replies_in));
    if (!commands || !replies_in) die("input schedule allocation");
    for (uint64_t i = 0; i < FRAMES; ++i) {
        commands[i] = command_input(i);
        replies_in[i] = reply_input(i);
    }
    uint64_t begin, elapsed;
    perf_ctl(perf_dir, "enable\n");
    begin = mono_ns();
    if (!strcmp(row, "parse-full")) { size_t n = 0; parse_full_timed(&wire, &n); if (n != FRAMES) die("timed parse count"); out = wire; wire.data = NULL; }
    else if (!strcmp(row, "parse-fragmented")) { size_t n = 0; parse_fragmented_timed(&wire, &n); if (n != FRAMES) die("timed parse count"); out = wire; wire.data = NULL; }
    else if (!strcmp(row, "encode-command")) { for (uint64_t i = 0; i < FRAMES; ++i) encode_command(&out, &commands[i]); }
    else if (!strcmp(row, "encode-reply")) { for (uint64_t i = 0; i < FRAMES; ++i) encode_reply(&out, &replies_in[i]); }
    else die("unknown row");
    elapsed = mono_ns() - begin;
    perf_ctl(perf_dir, "disable\n");
    char digest[65]; sha_hex(out.data, out.len, digest);
    printf("{\"op\":\"%s\",\"units\":%zu,\"bytes\":%zu,\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 ",\"guard\":\"0\"}\n", row, units, out.len, digest, elapsed);
    for (uint64_t i = 0; i < FRAMES; ++i) free(commands[i].batch);
    free(wire.data); free(out.data); free(commands); free(replies_in);
}
int main(int argc, char **argv) {
    if (argc < 3) die("usage: peer DIR generate|check|ROW");
    if (!strcmp(argv[2], "generate")) generate(argv[1]);
    else if (!strcmp(argv[2], "check")) check(argv[1]);
    else output(argv[2], argc >= 4 ? argv[3] : NULL);
    return 0;
}
