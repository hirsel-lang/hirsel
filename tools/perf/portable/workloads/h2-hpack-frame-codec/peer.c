#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include "nghttp2_frame.h"

enum { TOTAL = 16384, FIXTURES = 3283, ALL = TOTAL + FIXTURES,
       ROOM = 65536, BAD = 256, REFUSALS = 4096 };
static size_t index_now;
#define CHECK(x) do { if (!(x)) { \
    fprintf(stderr, "block %zu line %d: %s\n", index_now, __LINE__, #x); exit(1); \
} } while (0)

typedef struct { uint8_t *p; size_t len; } Bytes;
typedef struct { nghttp2_nv *v; size_t n; } Fields;
typedef struct { uint32_t fresh, limit; Fields fields; } Block;

static Block rows[ALL];
static Bytes wire[ALL], bad[BAD];
static uint8_t buffer[ROOM], joined[ROOM], storage[ROOM];
static nghttp2_nv decoded[128];

static FILE *open_file(const char *path, const char *mode) {
    FILE *f = fopen(path, mode);
    CHECK(f);
    return f;
}

static void finish(FILE *f) {
    CHECK(fgetc(f) == EOF && feof(f) && !fclose(f));
}

static uint32_t number(FILE *f) {
    uint32_t n;
    CHECK(fread(&n, 4, 1, f) == 1);
    return n;
}

static void put(FILE *f, uint32_t n) {
    CHECK(fwrite(&n, 4, 1, f) == 1);
}

static Bytes blob(FILE *f) {
    size_t n = number(f);
    CHECK(n <= ROOM);
    uint8_t *p = malloc(n + 1);
    CHECK(p && fread(p, 1, n, f) == n);
    return (Bytes){ p, n };
}

static void write_blob(FILE *f, const uint8_t *p, size_t n) {
    put(f, n);
    CHECK(fwrite(p, 1, n, f) == n);
}

static Fields read_fields(FILE *f) {
    size_t n = number(f);
    CHECK(n <= 128);
    nghttp2_nv *v = calloc(n, sizeof(*v));
    CHECK(v);
    for (size_t j = 0; j < n; ++j) {
        Bytes name = blob(f), value = blob(f);
        int secret = fgetc(f);
        CHECK(secret == 0 || secret == 1);
        v[j] = (nghttp2_nv){ name.p, value.p, name.len, value.len,
                            secret ? NGHTTP2_NV_FLAG_NO_INDEX : NGHTTP2_NV_FLAG_NONE };
    }
    return (Fields){v, n};
}

static void release(Fields fields) {
    for (size_t j = 0; j < fields.n; ++j) {
        free(fields.v[j].name);
        free(fields.v[j].value);
    }
    free(fields.v);
}

static void equal(const nghttp2_nv *a, const nghttp2_nv *b) {
    CHECK(a->namelen == b->namelen && !memcmp(a->name, b->name, a->namelen));
    CHECK(a->valuelen == b->valuelen && !memcmp(a->value, b->value, a->valuelen));
    CHECK(!((a->flags ^ b->flags) & NGHTTP2_NV_FLAG_NO_INDEX));
}

static size_t encode(nghttp2_hd_deflater *enc, const Block *row) {
    if (row->limit != UINT32_MAX)
        CHECK(!nghttp2_hd_deflate_change_table_size(enc, row->limit));
    nghttp2_ssize n = nghttp2_hd_deflate_hd2(enc, buffer, ROOM, row->fields.v, row->fields.n);
    CHECK(n > 0);
    return (size_t)n;
}

static int decode(nghttp2_hd_inflater *dec, uint32_t limit, Bytes b) {
    if (limit != UINT32_MAX) CHECK(!nghttp2_hd_inflate_change_table_size(dec, limit));
    size_t used = 0, pos = 0;
    int count = 0;
    for (;;) {
        nghttp2_nv nv;
        int flags;
        nghttp2_ssize n = nghttp2_hd_inflate_hd2(dec, &nv, &flags, b.p + pos, b.len - pos, 1);
        if (n < 0) return (int)n;
        pos += n;
        CHECK(pos <= b.len);
        if (flags & NGHTTP2_HD_INFLATE_EMIT) {
            CHECK(count < 128 && used + nv.namelen + nv.valuelen <= ROOM);
            nghttp2_nv *field = &decoded[count++];
            field->name = storage + used;
            field->namelen = nv.namelen;
            memcpy(field->name, nv.name, nv.namelen);
            used += nv.namelen;
            field->value = storage + used;
            field->valuelen = nv.valuelen;
            memcpy(field->value, nv.value, nv.valuelen);
            used += nv.valuelen;
            field->flags = nv.flags & NGHTTP2_NV_FLAG_NO_INDEX;
        }
        if (flags & NGHTTP2_HD_INFLATE_FINAL) break;
        CHECK(n || (flags & NGHTTP2_HD_INFLATE_EMIT));
    }
    CHECK(pos == b.len && !nghttp2_hd_inflate_end_headers(dec));
    return count;
}

static void snapshot(FILE *f, nghttp2_hd_deflater *enc, nghttp2_hd_inflater *dec) {
    size_t n = enc ? nghttp2_hd_deflate_get_num_table_entries(enc)
                   : nghttp2_hd_inflate_get_num_table_entries(dec);
    put(f, enc ? nghttp2_hd_deflate_get_dynamic_table_size(enc)
               : nghttp2_hd_inflate_get_dynamic_table_size(dec));
    put(f, enc ? nghttp2_hd_deflate_get_max_dynamic_table_size(enc)
               : nghttp2_hd_inflate_get_max_dynamic_table_size(dec));
    CHECK(n >= 61);
    put(f, n - 61);
    for (size_t j = 62; j <= n; ++j) {
        const nghttp2_nv *nv = enc ? nghttp2_hd_deflate_get_table_entry(enc, j)
                                   : nghttp2_hd_inflate_get_table_entry(dec, j);
        CHECK(nv && !(nv->flags & NGHTTP2_NV_FLAG_NO_INDEX));
        write_blob(f, nv->name, nv->namelen);
        write_blob(f, nv->value, nv->valuelen);
        CHECK(fputc(0, f) == 0);
    }
}

static void generate(void) {
    FILE *f = open_file("peer.wire", "wb");
    FILE *t = open_file("peer.table", "wb");
    nghttp2_hd_deflater *enc = NULL;
    for (size_t i = 0; i < ALL; ++i) {
        index_now = i;
        if (rows[i].fresh) {
            if (enc) nghttp2_hd_deflate_del(enc);
            CHECK(!nghttp2_hd_deflate_new(&enc, 8192));
        }
        size_t n = encode(enc, rows + i);
        write_blob(f, buffer, n);
        snapshot(t, enc, NULL);
    }
    nghttp2_hd_deflate_del(enc);
    CHECK(!fclose(f) && !fclose(t));
}

static void verify(const char *file, const char *table, int fixture) {
    FILE *f = open_file(file, "rb");
    FILE *t = open_file(table, "wb");
    nghttp2_hd_inflater *dec = NULL;
    for (size_t i = 0; i < (fixture ? FIXTURES : ALL); ++i) {
        index_now = i;
        uint32_t fresh = fixture ? number(f) : rows[i].fresh;
        uint32_t limit = fixture ? number(f) : rows[i].limit;
        Bytes b = blob(f);
        Fields expected = fixture ? read_fields(f) : rows[i].fields;
        if (fresh) {
            if (dec) nghttp2_hd_inflate_del(dec);
            CHECK(!nghttp2_hd_inflate_new(&dec));
            if (fixture && limit == 256) {
                uint8_t prefix[] = {0x3f, 0xe1, 0x01};
                CHECK(!decode(dec, 256, (Bytes){prefix, sizeof(prefix)}));
            }
        }
        CHECK(decode(dec, limit, b) == (int)expected.n);
        for (size_t j = 0; j < expected.n; ++j) equal(expected.v + j, decoded + j);
        snapshot(t, NULL, dec);
        if (fixture) release(expected);
        free(b.p);
    }
    nghttp2_hd_inflate_del(dec);
    finish(f);
    CHECK(!fclose(t));
    printf("nghttp2 verified %s ordered fields and flags\n", file);
}

static size_t framing(Bytes b, size_t i, FILE *save) {
    nghttp2_frame_hd h;
    int32_t id = 2 * i + 1;
    size_t pos = 0, len = 0, data = b.len < 64 ? b.len : 64;
    do {
        size_t n = b.len - pos;
        if (n > 16384) n = 16384;
        nghttp2_frame_hd_init(&h, n, pos ? NGHTTP2_CONTINUATION : NGHTTP2_HEADERS,
                              pos + n == b.len ? NGHTTP2_FLAG_END_HEADERS : 0, id);
        CHECK(len + 9 + n <= ROOM);
        nghttp2_frame_pack_frame_hd(buffer + len, &h);
        memcpy(buffer + len + 9, b.p + pos, n);
        pos += n;
        len += 9 + n;
    } while (pos < b.len);
    CHECK(len + 9 + data <= ROOM);
    nghttp2_frame_hd_init(&h, data, NGHTTP2_DATA, NGHTTP2_FLAG_END_STREAM, id);
    nghttp2_frame_pack_frame_hd(buffer + len, &h);
    memcpy(buffer + len + 9, b.p, data);
    len += 9 + data;
    size_t at = 0, used = 0;
    for (;;) {
        CHECK(at + 9 <= len);
        nghttp2_frame_unpack_frame_hd(&h, buffer + at);
        CHECK(h.stream_id == id && h.type == (at ? NGHTTP2_CONTINUATION : NGHTTP2_HEADERS));
        at += 9;
        CHECK(h.length <= 16384 && at + h.length <= len);
        memcpy(joined + used, buffer + at, h.length);
        used += h.length;
        at += h.length;
        if (h.flags == NGHTTP2_FLAG_END_HEADERS) break;
        CHECK(!h.flags);
    }
    CHECK(at + 9 <= len);
    nghttp2_frame_unpack_frame_hd(&h, buffer + at);
    CHECK(h.type == NGHTTP2_DATA && h.stream_id == id && h.flags == NGHTTP2_FLAG_END_STREAM);
    at += 9;
    CHECK(h.length == data && at + data == len);
    memcpy(joined + used, buffer + at, data);
    used += data;
    if (save) {
        CHECK(used == b.len + data && !memcmp(joined, b.p, b.len));
        CHECK(!memcmp(joined + b.len, b.p, data));
        write_blob(save, buffer, len);
    }
    return len + used + joined[i % used];
}

static void controls(void) {
    for (size_t i = 0; i < BAD; ++i) {
        index_now = i;
        nghttp2_hd_inflater *dec;
        CHECK(!nghttp2_hd_inflate_new(&dec));
        CHECK(decode(dec, UINT32_MAX, bad[i]) == NGHTTP2_ERR_HEADER_COMP);
        nghttp2_hd_inflate_del(dec);
    }
    FILE *f = open_file("peer.frames", "wb");
    for (size_t i = 0; i < TOTAL; ++i) {
        index_now = i;
        CHECK(framing(wire[i], i, f) > 0);
    }
    CHECK(!fclose(f));
    puts("nghttp2 rejected 256/256 and reassembled 16384 blocks");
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
    int encoding = !strcmp(mode, "encode"), decoding = !strcmp(mode, "decode");
    int refuse = !strcmp(mode, "refuse");
    CHECK(encoding || decoding || refuse || !strcmp(mode, "frame"));
    nghttp2_hd_inflater *dec[2], *rejects[REFUSALS];
    nghttp2_hd_deflater *enc[2];
    for (size_t i = 0; i < 2; ++i) {
        CHECK(!nghttp2_hd_deflate_new(enc + i, 8192));
        CHECK(!nghttp2_hd_inflate_new(dec + i));
    }
    if (refuse)
        for (size_t i = 0; i < REFUSALS; ++i)
            CHECK(!nghttp2_hd_inflate_new(rejects + i));
    uint64_t sum = 0;
    toggle(fifo, "enable\n");
    uint64_t begin = now();
    if (encoding) {
        for (size_t i = 0; i < TOTAL; ++i) sum += encode(enc[i / 8192], rows + i);
    } else if (decoding) {
        for (size_t i = 0; i < TOTAL; ++i) {
            int n = decode(dec[i / 8192], rows[i].limit, wire[i]);
            CHECK(n >= 0);
            sum += n;
        }
    } else if (refuse) {
        for (size_t i = 0; i < REFUSALS; ++i) {
            CHECK(decode(rejects[i], UINT32_MAX, bad[i % BAD]) == NGHTTP2_ERR_HEADER_COMP);
            ++sum;
        }
    } else {
        for (size_t i = 0; i < TOTAL; ++i) sum += framing(wire[i], i, NULL);
    }
    uint64_t elapsed = now() - begin;
    toggle(fifo, "disable\n");
    if (encoding) CHECK(sum == 8750728);
    for (size_t i = 0; i < 2; ++i) {
        nghttp2_hd_deflate_del(enc[i]);
        nghttp2_hd_inflate_del(dec[i]);
    }
    if (refuse)
        for (size_t i = 0; i < REFUSALS; ++i) nghttp2_hd_inflate_del(rejects[i]);
    printf("{\"kernel_ns\":%" PRIu64 ",\"blocks\":%d,\"checksum\":%" PRIu64 "}\n",
           elapsed, refuse ? REFUSALS : TOTAL, sum);
}

int main(int argc, char **argv) {
    CHECK(argc >= 2);
    int check = !strcmp(argv[1], "verify");
    if (!check) CHECK((argc == 3 || argc == 6) && !chdir(argv[2]));
    FILE *f = open_file("headers.bin", "rb");
    for (size_t i = 0; i < ALL; ++i) {
        rows[i].fresh = number(f);
        rows[i].limit = number(f);
        rows[i].fields = read_fields(f);
    }
    finish(f);
    if (check) {
        generate();
        verify("fixtures.bin", "fixtures.table", 1);
        verify("peer.wire", "peer.inflated", 0);
        verify("hirsel.wire", "hirsel.inflated", 0);
    }
    f = open_file("peer.wire", "rb");
    for (size_t i = 0; i < ALL; ++i) wire[i] = blob(f);
    finish(f);
    f = open_file("invalid.bin", "rb");
    for (size_t i = 0; i < BAD; ++i) bad[i] = blob(f);
    finish(f);
    if (check) {
        controls();
    } else {
        char **fifo = NULL;
        if (argc == 6) {
            CHECK(!strcmp(argv[3], "--perf-fifo"));
            if (!access(argv[4], F_OK) && !access(argv[5], F_OK)) fifo = argv + 4;
        }
        measure(argv[1], fifo);
    }
    for (size_t i = 0; i < ALL; ++i) {
        release(rows[i].fields);
        free(wire[i].p);
    }
    for (size_t i = 0; i < BAD; ++i) free(bad[i].p);
    return 0;
}
