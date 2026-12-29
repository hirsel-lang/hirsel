#include "nghttp3_qpack.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum { STATIC = 1024, DYNAMIC = 512, TOTAL = 2048, PASSES = 32, ROOM = 2048, MAX_FIELDS = 16 };
static size_t index_now;
#define CHECK(test) do { if (!(test)) { \
    fprintf(stderr, "section %zu, peer.c:%d: %s\n", index_now, __LINE__, #test); \
    exit(1); \
} } while (0)

typedef nghttp3_vec Bytes;
typedef struct {
    nghttp3_nv v[MAX_FIELDS];
    size_t n;
} Fields;
typedef struct {
    Bytes instructions, section, ack;
    uint32_t inserts, used;
} Frame;
typedef struct {
    nghttp3_qpack_encoder *enc;
    nghttp3_qpack_decoder *dec;
    nghttp3_buf prefix, body, instructions, ack;
    uint8_t output[ROOM];
    Fields fields;
    size_t used;
} Codec;

static Fields sections[TOTAL];
static Frame frames[TOTAL];

static uint32_t read_number(FILE *fp) {
    uint32_t n;
    CHECK(fread(&n, sizeof(n), 1, fp) == 1);
    return n;
}

static Bytes read_blob(FILE *fp) {
    uint32_t n = read_number(fp);
    CHECK(n <= ROOM);
    uint8_t *p = malloc(n + 1);
    CHECK(p && fread(p, 1, n, fp) == n);
    p[n] = 0;
    return (Bytes){p, n};
}

static void write_number(FILE *fp, uint32_t n) {
    CHECK(fwrite(&n, sizeof(n), 1, fp) == 1);
}

static void write_blob(FILE *fp, Bytes b) {
    write_number(fp, b.len);
    CHECK(fwrite(b.base, 1, b.len, fp) == b.len);
}

static void finish(FILE *fp) {
    CHECK(fgetc(fp) == EOF && feof(fp) && !fclose(fp));
}

static void load(const char *path) {
    FILE *h = fopen("headers.bin", "rb");
    FILE *w = path ? fopen(path, "rb") : NULL;
    CHECK(h && (!path || w));
    for (size_t i = 0; i < TOTAL; ++i) {
        Fields *f = &sections[i];
        f->n = read_number(h);
        CHECK(f->n <= MAX_FIELDS);
        for (size_t j = 0; j < f->n; ++j) {
            Bytes name = read_blob(h);
            Bytes value = read_blob(h);
            int flag = fgetc(h);
            CHECK(flag == 0 || flag == 1);
            f->v[j] = (nghttp3_nv){name.base, value.base, name.len, value.len,
                                    flag ? NGHTTP3_NV_FLAG_NEVER_INDEX : 0};
        }
        if (w) {
            frames[i].instructions = read_blob(w);
            frames[i].section = read_blob(w);
            frames[i].ack = read_blob(w);
            frames[i].inserts = read_number(w);
            frames[i].used = read_number(w);
        }
    }
    finish(h);
    if (w) finish(w);
}

static void release_inputs(void) {
    for (size_t i = 0; i < TOTAL; ++i) {
        for (size_t j = 0; j < sections[i].n; ++j) {
            free((void *)sections[i].v[j].name);
            free((void *)sections[i].v[j].value);
        }
        free(frames[i].instructions.base);
        free(frames[i].section.base);
        free(frames[i].ack.base);
    }
}

static void reserve(nghttp3_buf *b, size_t n) {
    nghttp3_buf_init(b);
    CHECK(!nghttp3_buf_reserve(b, n, nghttp3_mem_default()));
}

static void init(Codec *c, size_t cap) {
    const nghttp3_mem *mem = nghttp3_mem_default();
    CHECK(!nghttp3_qpack_encoder_new2(&c->enc, cap, 0x51504143, mem));
    nghttp3_qpack_encoder_set_max_dtable_capacity(c->enc, cap);
    nghttp3_qpack_encoder_set_max_blocked_streams(c->enc, 1);
    nghttp3_qpack_encoder_set_indexing_strat(c->enc, NGHTTP3_QPACK_INDEXING_STRAT_EAGER);
    CHECK(!nghttp3_qpack_decoder_new(&c->dec, cap, 1, mem));
    reserve(&c->prefix, 64);
    reserve(&c->body, ROOM + 64);
    reserve(&c->instructions, ROOM);
    reserve(&c->ack, 64);
}

static void destroy(Codec *c) {
    nghttp3_qpack_encoder_del(c->enc);
    nghttp3_qpack_decoder_del(c->dec);
    const nghttp3_mem *mem = nghttp3_mem_default();
    nghttp3_buf_free(&c->prefix, mem);
    nghttp3_buf_free(&c->body, mem);
    nghttp3_buf_free(&c->instructions, mem);
    nghttp3_buf_free(&c->ack, mem);
}

static Bytes data(const nghttp3_buf *b) {
    return (Bytes){b->pos, nghttp3_buf_len(b)};
}

static Bytes encode(Codec *c, int64_t id, const Fields *f) {
    nghttp3_buf_reset(&c->prefix);
    c->body.pos = c->body.last = c->body.begin + 64;
    nghttp3_buf_reset(&c->instructions);
    CHECK(!nghttp3_qpack_encoder_encode(c->enc, &c->prefix, &c->body,
                                        &c->instructions, id, f->v, f->n));
    Bytes p = data(&c->prefix), body = data(&c->body);
    CHECK(p.len <= 64 && p.len + body.len <= ROOM);
    memcpy(body.base - p.len, p.base, p.len);
    return (Bytes){body.base - p.len, p.len + body.len};
}

static void emit(Codec *c, nghttp3_qpack_nv nv) {
    Bytes name = nghttp3_rcbuf_get_buf(nv.name);
    Bytes value = nghttp3_rcbuf_get_buf(nv.value);
    CHECK(c->fields.n < MAX_FIELDS && c->used + name.len + value.len <= ROOM);
    uint8_t *dst = c->output + c->used;
    memcpy(dst, name.base, name.len);
    memcpy(dst + name.len, value.base, value.len);
    c->fields.v[c->fields.n++] = (nghttp3_nv){dst, dst + name.len, name.len, value.len,
                                               nv.flags & NGHTTP3_NV_FLAG_NEVER_INDEX};
    c->used += name.len + value.len;
    nghttp3_rcbuf_decref(nv.name);
    nghttp3_rcbuf_decref(nv.value);
}

static void receive(Codec *c, Bytes ins) {
    CHECK(nghttp3_qpack_decoder_read_encoder(c->dec, ins.base, ins.len) == (nghttp3_ssize)ins.len);
    CHECK(c->dec->state == NGHTTP3_QPACK_ES_STATE_OPCODE);
}

static void feedback(Codec *c) {
    nghttp3_buf_reset(&c->ack);
    CHECK(nghttp3_qpack_decoder_get_decoder_streamlen2(c->dec) <= 64);
    nghttp3_qpack_decoder_write_decoder(c->dec, &c->ack);
}

static int request(Codec *c, int64_t id, Bytes section, Bytes ins, int delay, int cancel) {
    nghttp3_qpack_stream_context ctx;
    nghttp3_qpack_stream_context_init(&ctx, id, nghttp3_mem_default());
    c->fields.n = c->used = 0;
    int result = 0;
    size_t at = 0;
    for (;;) {
        nghttp3_qpack_nv nv;
        uint8_t flags = 0;
        nghttp3_ssize n = nghttp3_qpack_decoder_read_request(
            c->dec, &ctx, &nv, &flags, section.base + at, section.len - at, 1);
        if (n < 0) {
            result = (int)n;
            break;
        }
        at += n;
        CHECK(at <= section.len);
        if (flags & NGHTTP3_QPACK_DECODE_FLAG_BLOCKED) {
            CHECK(delay && !c->fields.n && ctx.ricnt > nghttp3_qpack_decoder_get_icnt(c->dec));
            if (cancel) {
                CHECK(!nghttp3_qpack_decoder_cancel_stream(c->dec, id));
                result = 1;
                break;
            }
            receive(c, ins);
            delay = 0;
            continue;
        }
        CHECK(!delay);
        if (flags & NGHTTP3_QPACK_DECODE_FLAG_EMIT) emit(c, nv);
        if (flags & NGHTTP3_QPACK_DECODE_FLAG_FINAL) {
            CHECK(at == section.len);
            break;
        }
        CHECK(n || (flags & NGHTTP3_QPACK_DECODE_FLAG_EMIT));
    }
    nghttp3_qpack_stream_context_free(&ctx);
    return result;
}

static void decode(Codec *c, int64_t id, Bytes ins, Bytes section, int dynamic) {
    int delay = dynamic && id % 32 == 0;
    if (dynamic && !delay) receive(c, ins);
    CHECK(!request(c, id, section, ins, delay, 0));
    if (dynamic) feedback(c);
}

static Bytes roundtrip(Codec *c, int64_t id, const Fields *f) {
    Bytes section = encode(c, id, f);
    decode(c, id, data(&c->instructions), section, 1);
    Bytes ack = data(&c->ack);
    CHECK(nghttp3_qpack_encoder_read_decoder(c->enc, ack.base, ack.len) == (nghttp3_ssize)ack.len);
    return section;
}

static void equal(const Fields *actual, const Fields *expected) {
    CHECK(actual->n == expected->n);
    for (size_t j = 0; j < expected->n; ++j) {
        const nghttp3_nv *a = &actual->v[j], *e = &expected->v[j];
        CHECK(a->namelen == e->namelen && a->valuelen == e->valuelen && a->flags == e->flags);
        CHECK(!memcmp(a->name, e->name, a->namelen) && !memcmp(a->value, e->value, a->valuelen));
    }
}

static void oracle(FILE *dest, size_t cap, size_t start, size_t count) {
    Codec c;
    init(&c, cap);
    for (size_t i = 0; i < count; ++i) {
        index_now = start + i;
        const Fields *f = &sections[index_now];
        int64_t id = 4 * i;
        const Frame *v = &frames[index_now];
        Bytes section;
        if (dest) {
            if (cap) {
                section = roundtrip(&c, id, f);
            } else {
                section = encode(&c, id, f);
                CHECK(!nghttp3_buf_len(&c.instructions));
                decode(&c, id, (Bytes){0}, section, 0);
            }
        } else {
            CHECK(cap || !v->instructions.len);
            decode(&c, id, v->instructions, v->section, cap != 0);
        }
        equal(&c.fields, f);
        uint64_t inserts = nghttp3_qpack_decoder_get_icnt(c.dec);
        size_t used = c.dec->ctx.dtable_size;
        Bytes ack = data(&c.ack);
        CHECK(used <= cap && (!cap || inserts == 3 * (i + 1) + 2 * (i / 8 + 1)));
        if (dest) {
            CHECK(c.enc->ctx.next_absidx == inserts && c.enc->ctx.dtable_size == used);
            write_blob(dest, data(&c.instructions));
            write_blob(dest, section);
            write_blob(dest, ack);
            write_number(dest, inserts);
            write_number(dest, used);
        } else {
            CHECK(ack.len == v->ack.len && !memcmp(ack.base, v->ack.base, ack.len));
            CHECK(inserts == v->inserts && used == v->used);
        }
    }
    uint64_t inserted = nghttp3_qpack_decoder_get_icnt(c.dec);
    CHECK(!cap || (inserted > 2 * (cap / 32) && inserted * 32 > c.dec->ctx.dtable_size));
    printf("%s -> nghttp3 cap=%zu sections=%zu inserts=%" PRIu64 " used=%zu\n",
           dest ? "nghttp3" : "H3", cap, count, inserted, c.dec->ctx.dtable_size);
    destroy(&c);
}

#define FIELD(k, v) {(const uint8_t *)k, (const uint8_t *)v, sizeof(k)-1, sizeof(v)-1, 0}

static void state(Codec *c, size_t used, uint64_t inserts, int byte) {
    CHECK(c->dec->ctx.dtable_size == used && nghttp3_qpack_decoder_get_icnt(c->dec) == inserts);
    feedback(c);
    CHECK(byte < 0 ? !nghttp3_buf_len(&c->ack)
                   : nghttp3_buf_len(&c->ack) == 1 && c->ack.pos[0] == byte);
}

static void controls(void) {
    Bytes v[17];
    FILE *fp = fopen("vectors.bin", "rb");
    CHECK(fp);
    for (size_t i = 0; i < 17; ++i) v[i] = read_blob(fp);
    finish(fp);
    Codec c;
    init(&c, 220);
    CHECK(!request(&c, 0, v[0], (Bytes){0}, 0, 0));
    equal(&c.fields, &(Fields){{FIELD(":path", "/index.html")}, 1});
    state(&c, 0, 0, -1);
    receive(&c, v[1]);
    CHECK(!request(&c, 4, v[2], (Bytes){0}, 0, 0));
    equal(&c.fields, &(Fields){{FIELD(":authority", "www.example.com"),
                                FIELD(":path", "/sample/path")}, 2});
    state(&c, 106, 2, 0x84);
    receive(&c, v[3]);
    state(&c, 160, 3, 0x01);
    CHECK(request(&c, 8, v[4], (Bytes){0}, 1, 1) == 1);
    state(&c, 160, 3, 0x48);
    receive(&c, v[5]);
    CHECK(!request(&c, 8, v[4], (Bytes){0}, 0, 0));
    equal(&c.fields, &(Fields){{FIELD(":authority", "www.example.com"),
                                FIELD(":path", "/"), FIELD("custom-key", "custom-value")}, 3});
    state(&c, 217, 4, 0x88);
    receive(&c, v[6]);
    state(&c, 215, 5, 0x01);
    destroy(&c);
    for (size_t i = 7; i < 17; ++i) {
        index_now = i;
        init(&c, 220);
        if (i < 15) {
            CHECK(request(&c, 0, v[i], (Bytes){0}, 0, 0) == NGHTTP3_ERR_QPACK_DECOMPRESSION_FAILED);
        } else {
            CHECK(nghttp3_qpack_decoder_read_encoder(c.dec, v[i].base, v[i].len)
                  == NGHTTP3_ERR_QPACK_ENCODER_STREAM_ERROR);
        }
        destroy(&c);
    }
    for (size_t i = 0; i < 17; ++i) free(v[i].base);
    puts("RFC 9204 B.1-B.5 and 10 typed rejections passed");
}

static uint64_t now(void) {
    struct timespec ts;
    CHECK(!clock_gettime(CLOCK_MONOTONIC, &ts));
    return (uint64_t)ts.tv_sec * 1000000000 + ts.tv_nsec;
}

static void toggle(char **fifo, const char *command) {
    if (!fifo) return;
    FILE *ctl = fopen(fifo[0], "w");
    CHECK(ctl && fputs(command, ctl) >= 0 && !fclose(ctl));
    FILE *ack = fopen(fifo[1], "r");
    char response[5];
    CHECK(ack && fread(response, 1, 5, ack) == 5 && !memcmp(response, "ack\n", 5));
    CHECK(!fclose(ack));
}

static void measure(const char *mode, char **fifo) {
    int encoding = !strcmp(mode, "encode");
    size_t cap = !strcmp(mode, "roundtrip-4k") ? 4096 : !strcmp(mode, "roundtrip-16k") ? 16384 : 0;
    CHECK(encoding || cap || !strcmp(mode, "decode"));
    size_t count = cap ? DYNAMIC : STATIC;
    size_t start = cap == 4096 ? STATIC : STATIC + DYNAMIC;
    Codec *states = calloc(PASSES, sizeof(*states));
    CHECK(states);
    for (size_t k = 0; k < PASSES; ++k) init(&states[k], cap);
    uint64_t sum = 0;
    toggle(fifo, "enable\n");
    uint64_t begin = now();
    for (size_t k = 0; k < PASSES; ++k) {
        Codec *c = &states[k];
        if (encoding) {
            for (size_t i = 0; i < count; ++i) sum += encode(c, 4 * i, &sections[i]).len;
        } else if (!cap) {
            for (size_t i = 0; i < count; ++i) {
                decode(c, 4 * i, (Bytes){0}, frames[i].section, 0);
                sum += c->fields.n;
            }
        } else {
            for (size_t i = 0; i < count; ++i) {
                roundtrip(c, 4 * i, &sections[start + i]);
                sum += c->fields.n;
            }
        }
    }
    uint64_t elapsed = now() - begin;
    toggle(fifo, "disable\n");
    for (size_t k = 0; k < PASSES; ++k) destroy(&states[k]);
    free(states);
    printf("{\"kernel_ns\":%" PRIu64 ",\"sections\":%zu,\"checksum\":%" PRIu64 "}\n",
           elapsed, count * PASSES, sum);
}

int main(int argc, char **argv) {
    CHECK(argc >= 2);
    int generate = !strcmp(argv[1], "generate");
    if (generate || !strcmp(argv[1], "verify")) {
        load(generate ? NULL : "hirsel.wire");
        FILE *dest = generate ? fopen("peer.wire", "wb") : NULL;
        CHECK(!generate || dest);
        if (!generate) controls();
        oracle(dest, 0, 0, STATIC);
        oracle(dest, 4096, STATIC, DYNAMIC);
        oracle(dest, 16384, STATIC + DYNAMIC, DYNAMIC);
        if (dest) CHECK(!fclose(dest));
        release_inputs();
        return 0;
    }
    CHECK((argc == 3 || argc == 6) && !chdir(argv[2]));
    char **fifo = NULL;
    if (argc == 6) {
        CHECK(!strcmp(argv[3], "--perf-fifo"));
        if (!access(argv[4], F_OK) && !access(argv[5], F_OK)) fifo = argv + 4;
    }
    load("peer.wire");
    measure(argv[1], fifo);
    release_inputs();
    return 0;
}
