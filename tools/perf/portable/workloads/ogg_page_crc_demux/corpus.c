#define _POSIX_C_SOURCE 200809L
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define SEED_OGGS UINT64_C(0x4f474753)

static uint64_t sm64_next(uint64_t *state) {
    uint64_t z = (*state += UINT64_C(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
    return z ^ (z >> 31);
}

static uint32_t ref_crc_update(uint32_t crc, const uint8_t *buf, size_t len) {
    for (size_t i = 0; i < len; i++) {
        crc ^= ((uint32_t)buf[i]) << 24;
        for (int b = 0; b < 8; b++) {
            if (crc & UINT32_C(0x80000000)) {
                crc = (crc << 1) ^ UINT32_C(0x04c11db7);
            } else {
                crc <<= 1;
            }
        }
    }
    return crc;
}

static void put_u32_le(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)(v & 0xffu);
    p[1] = (uint8_t)((v >> 8) & 0xffu);
    p[2] = (uint8_t)((v >> 16) & 0xffu);
    p[3] = (uint8_t)((v >> 24) & 0xffu);
}

static void put_u64_le(uint8_t *p, uint64_t v) {
    put_u32_le(p, (uint32_t)(v & 0xffffffffu));
    put_u32_le(p + 4, (uint32_t)(v >> 32));
}

static void seal_page_crc(uint8_t *page, size_t page_len) {
    page[22] = 0;
    page[23] = 0;
    page[24] = 0;
    page[25] = 0;
    uint32_t crc = ref_crc_update(0, page, page_len);
    put_u32_le(page + 22, crc);
}

typedef struct {
    uint8_t *data;
    size_t len;
    size_t cap;
} ByteBuf;

static void bb_init(ByteBuf *b, size_t cap) {
    b->data = cap ? (uint8_t *)malloc(cap) : NULL;
    if (cap && !b->data) {
        fprintf(stderr, "oom\n");
        exit(1);
    }
    b->len = 0;
    b->cap = cap;
}

static void bb_reserve(ByteBuf *b, size_t add) {
    if (b->len + add <= b->cap) return;
    size_t nc = b->cap ? b->cap : 4096;
    while (nc < b->len + add) nc *= 2;
    uint8_t *p = (uint8_t *)realloc(b->data, nc);
    if (!p) {
        fprintf(stderr, "oom\n");
        exit(1);
    }
    b->data = p;
    b->cap = nc;
}

static void bb_push(ByteBuf *b, const void *src, size_t n) {
    if (!n) return;
    bb_reserve(b, n);
    memcpy(b->data + b->len, src, n);
    b->len += n;
}

static void bb_push_u32(ByteBuf *b, uint32_t v) {
    uint8_t tmp[4];
    put_u32_le(tmp, v);
    bb_push(b, tmp, 4);
}

static void bb_push_u64(ByteBuf *b, uint64_t v) {
    uint8_t tmp[8];
    put_u64_le(tmp, v);
    bb_push(b, tmp, 8);
}

static void bb_free(ByteBuf *b) {
    free(b->data);
    b->data = NULL;
    b->len = 0;
    b->cap = 0;
}

typedef struct {
    uint32_t stream_idx;
    uint32_t flags;
    uint64_t granule;
    uint32_t offset;
    uint32_t length;
} PktDesc;

typedef struct {
    uint32_t serial;
    uint32_t pageno;
    int bos;
    int eos;
    uint64_t granulepos;
    uint8_t *body;
    size_t body_len;
    size_t body_cap;
    int *laces;
    uint64_t *granules;
    size_t lace_len;
    size_t lace_cap;
} RefStream;

static void rs_init(RefStream *s, uint32_t serial) {
    memset(s, 0, sizeof(*s));
    s->serial = serial;
    s->body_cap = 65536;
    s->body = (uint8_t *)malloc(s->body_cap);
    s->lace_cap = 2048;
    s->laces = (int *)malloc(s->lace_cap * sizeof(int));
    s->granules = (uint64_t *)malloc(s->lace_cap * sizeof(uint64_t));
    if (!s->body || !s->laces || !s->granules) {
        fprintf(stderr, "oom\n");
        exit(1);
    }
}

static void rs_free(RefStream *s) {
    free(s->body);
    free(s->laces);
    free(s->granules);
}

static void rs_packetin(RefStream *s, const uint8_t *data, size_t len, uint64_t granule, int eos) {
    size_t nlaces = len / 255 + 1;
    if (s->body_len + len > s->body_cap) {
        while (s->body_len + len > s->body_cap) s->body_cap *= 2;
        s->body = (uint8_t *)realloc(s->body, s->body_cap);
    }
    if (s->lace_len + nlaces > s->lace_cap) {
        while (s->lace_len + nlaces > s->lace_cap) s->lace_cap *= 2;
        s->laces = (int *)realloc(s->laces, s->lace_cap * sizeof(int));
        s->granules = (uint64_t *)realloc(s->granules, s->lace_cap * sizeof(uint64_t));
    }
    if (!s->body || !s->laces || !s->granules) {
        fprintf(stderr, "oom\n");
        exit(1);
    }
    if (len) memcpy(s->body + s->body_len, data, len);
    s->body_len += len;
    for (size_t i = 0; i + 1 < nlaces; i++) {
        s->laces[s->lace_len + i] = 255;
        s->granules[s->lace_len + i] = s->granulepos;
    }
    s->laces[s->lace_len + nlaces - 1] = (int)(len % 255);
    s->granulepos = s->granules[s->lace_len + nlaces - 1] = granule;
    s->laces[s->lace_len] |= 0x100;
    s->lace_len += nlaces;
    if (eos) s->eos = 1;
}

static int rs_flush_i(RefStream *s, ByteBuf *out, int force, uint64_t *pages_out) {
    size_t maxvals = s->lace_len > 255 ? 255 : s->lace_len;
    if (maxvals == 0) return 0;
    size_t vals = 0;
    uint64_t granule_pos = UINT64_MAX;
    if (s->bos == 0) {
        granule_pos = 0;
        for (vals = 0; vals < maxvals; vals++) {
            if ((s->laces[vals] & 0xff) < 255) {
                vals++;
                break;
            }
        }
        force = 1;
    } else {
        int packets_done = 0;
        int packet_just_done = 0;
        size_t acc = 0;
        for (vals = 0; vals < maxvals; vals++) {
            if (acc > 4096 && packet_just_done >= 4) {
                force = 1;
                break;
            }
            acc += (size_t)(s->laces[vals] & 0xff);
            if ((s->laces[vals] & 0xff) < 255) {
                granule_pos = s->granules[vals];
                packet_just_done = ++packets_done;
            } else {
                packet_just_done = 0;
            }
        }
        if (vals == 255) force = 1;
    }
    if (!force) return 0;

    uint8_t header[282];
    memcpy(header, "OggS", 4);
    header[4] = 0;
    uint8_t flags = 0;
    if ((s->laces[0] & 0x100) == 0) flags |= 1;
    if (s->bos == 0) flags |= 2;
    if (s->eos && s->lace_len == vals) flags |= 4;
    header[5] = flags;
    s->bos = 1;

    put_u64_le(header + 6, granule_pos);
    put_u32_le(header + 14, s->serial);
    put_u32_le(header + 18, s->pageno++);
    put_u32_le(header + 22, 0);
    header[26] = (uint8_t)vals;

    size_t body_bytes = 0;
    for (size_t i = 0; i < vals; i++) {
        uint8_t lv = (uint8_t)(s->laces[i] & 0xff);
        header[27 + i] = lv;
        body_bytes += lv;
    }

    uint32_t crc = ref_crc_update(0, header, 27 + vals);
    crc = ref_crc_update(crc, s->body, body_bytes);
    put_u32_le(header + 22, crc);

    bb_push(out, header, 27 + vals);
    bb_push(out, s->body, body_bytes);
    if (pages_out) (*pages_out)++;

    s->lace_len -= vals;
    if (s->lace_len) {
        memmove(s->laces, s->laces + vals, s->lace_len * sizeof(int));
        memmove(s->granules, s->granules + vals, s->lace_len * sizeof(uint64_t));
    }
    s->body_len -= body_bytes;
    if (s->body_len) {
        memmove(s->body, s->body + body_bytes, s->body_len);
    }
    return 1;
}

static void rs_drain(RefStream *s, ByteBuf *out, int flush_now, uint64_t *pages_out) {
    if (flush_now) {
        while (rs_flush_i(s, out, 1, pages_out)) {}
    } else {
        for (;;) {
            int force = (s->eos && s->lace_len > 0) || (s->lace_len > 0 && s->bos == 0);
            if (!rs_flush_i(s, out, force, pages_out)) break;
        }
    }
}

static void write_file(const char *path, const uint8_t *data, size_t len) {
    FILE *f = fopen(path, "wb");
    if (!f) {
        perror(path);
        exit(1);
    }
    if (len && fwrite(data, 1, len, f) != len) {
        perror(path);
        exit(1);
    }
    if (fclose(f) != 0) {
        perror(path);
        exit(1);
    }
}

static void fill_random(uint64_t *rng, uint8_t *dst, size_t len) {
    size_t i = 0;
    while (i + 8 <= len) {
        uint64_t v = sm64_next(rng);
        put_u64_le(dst + i, v);
        i += 8;
    }
    if (i < len) {
        uint64_t v = sm64_next(rng);
        while (i < len) {
            dst[i++] = (uint8_t)(v & 0xffu);
            v >>= 8;
        }
    }
}

static void write_pkts_file(
    const char *path,
    uint32_t stream_count,
    const uint32_t *serials,
    const PktDesc *pkts,
    size_t pkt_count,
    const ByteBuf *payload
) {
    ByteBuf out;
    bb_init(&out, 24 + stream_count * 4 + pkt_count * 24 + payload->len);
    bb_push_u32(&out, UINT32_C(0x544b504f));
    bb_push_u32(&out, stream_count);
    bb_push_u64(&out, (uint64_t)pkt_count);
    bb_push_u64(&out, (uint64_t)payload->len);
    for (uint32_t i = 0; i < stream_count; i++) {
        bb_push_u32(&out, serials[i]);
    }
    for (size_t i = 0; i < pkt_count; i++) {
        bb_push_u32(&out, pkts[i].stream_idx);
        bb_push_u32(&out, pkts[i].flags);
        bb_push_u64(&out, pkts[i].granule);
        bb_push_u32(&out, pkts[i].length);
        bb_push_u32(&out, 0);
    }
    bb_push(&out, payload->data, payload->len);
    write_file(path, out.data, out.len);
    bb_free(&out);
}

static void build_small(uint64_t *rng, uint64_t *pages_out, size_t *bytes_out) {
    const uint32_t serial = UINT32_C(0x11000001);
    const size_t target_pages = 12800;
    RefStream rs;
    rs_init(&rs, serial);
    ByteBuf ogg_out, pkt_bytes;
    bb_init(&ogg_out, 9 * 1024 * 1024);
    bb_init(&pkt_bytes, 8 * 1024 * 1024);
    size_t pkt_cap = 65536;
    PktDesc *pkts = (PktDesc *)malloc(pkt_cap * sizeof(PktDesc));
    size_t pkt_len = 0;
    uint64_t pages = 0;
    uint64_t granule = 0;

    uint8_t head[19] = {
        'O','p','u','s','H','e','a','d', 1, 2, 0x38, 0x01, 0x80, 0xbb, 0, 0, 0, 0, 0
    };
    pkts[pkt_len++] = (PktDesc){0, 1u, 0, 0, 19};
    bb_push(&pkt_bytes, head, 19);
    rs_packetin(&rs, head, 19, 0, 0);
    rs_drain(&rs, &ogg_out, 1, &pages);

    for (size_t p = 1; p < target_pages; p++) {
        int is_last_page = (p + 1 == target_pages);
        size_t n_in_page = 2 + (size_t)(sm64_next(rng) % 5);
        for (size_t k = 0; k < n_in_page; k++) {
            size_t len;
            if (k == 0 && (p % 64) == 0) {
                len = 255;
            } else if (k == 0 && (p % 64) == 32) {
                len = 0;
            } else {
                len = 60 + (size_t)(sm64_next(rng) % 161);
            }
            if (pkt_len == pkt_cap) {
                pkt_cap *= 2;
                pkts = (PktDesc *)realloc(pkts, pkt_cap * sizeof(PktDesc));
            }
            granule += 960;
            size_t off = pkt_bytes.len;
            bb_reserve(&pkt_bytes, len);
            fill_random(rng, pkt_bytes.data + off, len);
            pkt_bytes.len += len;
            int flush = (k + 1 == n_in_page);
            int eos = (is_last_page && flush);
            pkts[pkt_len++] = (PktDesc){
                0,
                (flush ? 1u : 0u) | (eos ? 2u : 0u),
                granule,
                (uint32_t)off,
                (uint32_t)len,
            };
            rs_packetin(&rs, pkt_bytes.data + off, len, granule, eos);
            if (flush) rs_drain(&rs, &ogg_out, 1, &pages);
        }
    }

    write_file("small.ogg", ogg_out.data, ogg_out.len);
    write_pkts_file("small.pkts", 1, &serial, pkts, pkt_len, &pkt_bytes);
    *pages_out = pages;
    *bytes_out = ogg_out.len;
    free(pkts);
    bb_free(&ogg_out);
    bb_free(&pkt_bytes);
    rs_free(&rs);
}

static void build_continued(uint64_t *rng, uint64_t *pages_out, size_t *bytes_out) {
    const uint32_t serial = UINT32_C(0x22000002);
    const size_t n_large = 116;
    RefStream rs;
    rs_init(&rs, serial);
    ByteBuf ogg_out, pkt_bytes;
    bb_init(&ogg_out, 40 * 1024 * 1024);
    bb_init(&pkt_bytes, 40 * 1024 * 1024);
    PktDesc *pkts = (PktDesc *)malloc((n_large + 1) * sizeof(PktDesc));
    size_t pkt_len = 0;
    uint64_t pages = 0;
    uint64_t granule = 0;

    uint8_t bos_pkt[32];
    memcpy(bos_pkt, "HIRSEL-OGG-CONTINUED-STREAM-0001", 32);
    pkts[pkt_len++] = (PktDesc){0, 0u, 0, 0, 32};
    bb_push(&pkt_bytes, bos_pkt, 32);
    rs_packetin(&rs, bos_pkt, 32, 0, 0);
    rs_drain(&rs, &ogg_out, 0, &pages);

    static const size_t exact_multiples[5] = {
        255u * 510u,
        255u * 765u,
        255u * 1020u,
        255u * 450u,
        255u * 1530u,
    };

    for (size_t i = 0; i < n_large; i++) {
        size_t len;
        if ((i % 10) == 0) {
            len = exact_multiples[(i / 10) % 5];
        } else {
            len = 102400u + (size_t)(sm64_next(rng) % (524288u - 102400u + 1u));
        }
        granule += 48000;
        int eos = (i + 1 == n_large);
        size_t off = pkt_bytes.len;
        bb_reserve(&pkt_bytes, len);
        fill_random(rng, pkt_bytes.data + off, len);
        pkt_bytes.len += len;
        pkts[pkt_len++] = (PktDesc){
            0,
            eos ? 2u : 0u,
            granule,
            (uint32_t)off,
            (uint32_t)len,
        };
        rs_packetin(&rs, pkt_bytes.data + off, len, granule, eos);
        rs_drain(&rs, &ogg_out, 0, &pages);
    }

    write_file("continued.ogg", ogg_out.data, ogg_out.len);
    write_pkts_file("continued.pkts", 1, &serial, pkts, pkt_len, &pkt_bytes);
    *pages_out = pages;
    *bytes_out = ogg_out.len;
    free(pkts);
    bb_free(&ogg_out);
    bb_free(&pkt_bytes);
    rs_free(&rs);
}

static void build_muxed(uint64_t *rng, uint64_t *pages_out, size_t *bytes_out) {
    const uint32_t serials[4] = {
        UINT32_C(0x4f470001),
        UINT32_C(0x4f470002),
        UINT32_C(0x4f470003),
        UINT32_C(0x4f470004),
    };
    const size_t counts[4] = {1050, 12000, 72, 110};
    RefStream rs[4];
    for (int s = 0; s < 4; s++) rs_init(&rs[s], serials[s]);

    ByteBuf ogg_out, pkt_bytes;
    bb_init(&ogg_out, 24 * 1024 * 1024);
    bb_init(&pkt_bytes, 24 * 1024 * 1024);
    size_t pkt_cap = 32768;
    PktDesc *pkts = (PktDesc *)malloc(pkt_cap * sizeof(PktDesc));
    size_t pkt_len = 0;
    uint64_t pages = 0;
    uint64_t granules[4] = {0, 0, 0, 0};
    size_t sent[4] = {0, 0, 0, 0};

    for (uint32_t s = 0; s < 4; s++) {
        uint8_t bos[24];
        memcpy(bos, "HIRSEL-MUX-STREAM-000000", 24);
        bos[23] = (uint8_t)('1' + s);
        size_t off = pkt_bytes.len;
        bb_push(&pkt_bytes, bos, 24);
        int flush = (s == 0);
        pkts[pkt_len++] = (PktDesc){s, flush ? 1u : 0u, 0, (uint32_t)off, 24};
        rs_packetin(&rs[s], bos, 24, 0, 0);
        rs_drain(&rs[s], &ogg_out, flush, &pages);
    }

    while (sent[0] < counts[0] || sent[1] < counts[1] || sent[2] < counts[2] || sent[3] < counts[3]) {
        uint64_t r = sm64_next(rng) % 100;
        uint32_t s = (r < 25) ? 0 : (r < 85) ? 1 : (r < 92) ? 2 : 3;
        if (sent[s] >= counts[s]) {
            for (uint32_t k = 0; k < 4; k++) {
                if (sent[k] < counts[k]) {
                    s = k;
                    break;
                }
            }
        }
        if (s == 0) {
            int is_last = (sent[0] + 1 == counts[0]);
            size_t n_in_page = 2 + (size_t)(sm64_next(rng) % 3);
            for (size_t k = 0; k < n_in_page; k++) {
                size_t len = 80 + (size_t)(sm64_next(rng) % 180);
                if (pkt_len == pkt_cap) {
                    pkt_cap *= 2;
                    pkts = (PktDesc *)realloc(pkts, pkt_cap * sizeof(PktDesc));
                }
                granules[0] += 960;
                size_t off = pkt_bytes.len;
                bb_reserve(&pkt_bytes, len);
                fill_random(rng, pkt_bytes.data + off, len);
                pkt_bytes.len += len;
                int flush = (k + 1 == n_in_page);
                int eos = (is_last && flush);
                pkts[pkt_len++] = (PktDesc){
                    0,
                    (flush ? 1u : 0u) | (eos ? 2u : 0u),
                    granules[0],
                    (uint32_t)off,
                    (uint32_t)len,
                };
                rs_packetin(&rs[0], pkt_bytes.data + off, len, granules[0], eos);
                if (flush) rs_drain(&rs[0], &ogg_out, 1, &pages);
            }
            sent[0]++;
        } else {
            size_t len;
            if (s == 1) {
                len = 220 + (size_t)(sm64_next(rng) % 340);
                granules[1] += 1024;
            } else if (s == 2) {
                len = ((sent[2] % 9) == 0)
                    ? (255u * 510u)
                    : (96000u + (size_t)(sm64_next(rng) % 140000u));
                granules[2] += 3600;
            } else {
                len = ((sent[3] % 11) == 0)
                    ? (255u * 255u)
                    : (24000u + (size_t)(sm64_next(rng) % 80000u));
                granules[3] += 3000;
            }
            sent[s]++;
            int eos = (sent[s] == counts[s]);
            if (pkt_len == pkt_cap) {
                pkt_cap *= 2;
                pkts = (PktDesc *)realloc(pkts, pkt_cap * sizeof(PktDesc));
            }
            size_t off = pkt_bytes.len;
            bb_reserve(&pkt_bytes, len);
            fill_random(rng, pkt_bytes.data + off, len);
            pkt_bytes.len += len;
            pkts[pkt_len++] = (PktDesc){
                s,
                eos ? 2u : 0u,
                granules[s],
                (uint32_t)off,
                (uint32_t)len,
            };
            rs_packetin(&rs[s], pkt_bytes.data + off, len, granules[s], eos);
            rs_drain(&rs[s], &ogg_out, 0, &pages);
        }
    }

    write_file("muxed.ogg", ogg_out.data, ogg_out.len);
    write_pkts_file("muxed.pkts", 4, serials, pkts, pkt_len, &pkt_bytes);
    *pages_out = pages;
    *bytes_out = ogg_out.len;
    free(pkts);
    bb_free(&ogg_out);
    bb_free(&pkt_bytes);
    for (int s = 0; s < 4; s++) rs_free(&rs[s]);
}

enum {
    KIND_TRUNCATED = 1,
    KIND_CAPTURE = 2,
    KIND_VERSION = 3,
    KIND_FLAGS = 4,
    KIND_CHECKSUM = 5,
    KIND_DISCONTINUITY = 6,
};

static void make_page(
    ByteBuf *out,
    uint8_t flags,
    uint64_t granule,
    uint32_t serial,
    uint32_t seq,
    const uint8_t *laces,
    uint8_t nseg,
    const uint8_t *body,
    size_t body_len
) {
    uint8_t hdr[282];
    memcpy(hdr, "OggS", 4);
    hdr[4] = 0;
    hdr[5] = flags;
    put_u64_le(hdr + 6, granule);
    put_u32_le(hdr + 14, serial);
    put_u32_le(hdr + 18, seq);
    put_u32_le(hdr + 22, 0);
    hdr[26] = nseg;
    if (nseg) memcpy(hdr + 27, laces, nseg);
    uint32_t crc = ref_crc_update(0, hdr, 27u + nseg);
    crc = ref_crc_update(crc, body, body_len);
    put_u32_le(hdr + 22, crc);
    bb_push(out, hdr, 27u + nseg);
    bb_push(out, body, body_len);
}

typedef struct {
    ByteBuf buf;
    uint32_t serial;
    size_t p1_off;
    size_t p1_len;
    size_t p2_off;
    size_t p2_len;
} BaseStream;

static void add_bad(
    ByteBuf *bad_bin,
    uint32_t *id,
    uint32_t serial,
    uint32_t expected_kind,
    const uint8_t *data,
    size_t len
) {
    bb_push_u32(bad_bin, (*id)++);
    bb_push_u32(bad_bin, serial);
    bb_push_u32(bad_bin, expected_kind);
    bb_push_u32(bad_bin, (uint32_t)len);
    bb_push(bad_bin, data, len);
}

static void build_bad_controls(uint64_t *rng) {
    BaseStream base[4];
    uint8_t tmp_body[65025];
    uint8_t tmp_laces[255];

    base[0].serial = UINT32_C(0x50000001);
    bb_init(&base[0].buf, 256);
    fill_random(rng, tmp_body, 40);
    tmp_laces[0] = 40;
    make_page(&base[0].buf, 0x06, 960, base[0].serial, 0, tmp_laces, 1, tmp_body, 40);
    base[0].p1_off = 0;
    base[0].p1_len = base[0].buf.len;
    base[0].p2_off = 0;
    base[0].p2_len = 0;

    base[1].serial = UINT32_C(0x50000002);
    bb_init(&base[1].buf, 512);
    fill_random(rng, tmp_body, 32);
    tmp_laces[0] = 32;
    make_page(&base[1].buf, 0x02, 0, base[1].serial, 0, tmp_laces, 1, tmp_body, 32);
    base[1].p1_off = base[1].buf.len;
    fill_random(rng, tmp_body, 90);
    tmp_laces[0] = 40;
    tmp_laces[1] = 50;
    make_page(&base[1].buf, 0x00, 1920, base[1].serial, 1, tmp_laces, 2, tmp_body, 90);
    base[1].p1_len = base[1].buf.len - base[1].p1_off;
    base[1].p2_off = base[1].buf.len;
    fill_random(rng, tmp_body, 64);
    tmp_laces[0] = 64;
    make_page(&base[1].buf, 0x04, 2880, base[1].serial, 2, tmp_laces, 1, tmp_body, 64);
    base[1].p2_len = base[1].buf.len - base[1].p2_off;

    base[2].serial = UINT32_C(0x50000003);
    bb_init(&base[2].buf, 1024);
    fill_random(rng, tmp_body, 255);
    tmp_laces[0] = 255;
    make_page(&base[2].buf, 0x02, UINT64_MAX, base[2].serial, 0, tmp_laces, 1, tmp_body, 255);
    base[2].p1_off = base[2].buf.len;
    fill_random(rng, tmp_body, 255);
    tmp_laces[0] = 255;
    make_page(&base[2].buf, 0x01, UINT64_MAX, base[2].serial, 1, tmp_laces, 1, tmp_body, 255);
    base[2].p1_len = base[2].buf.len - base[2].p1_off;
    base[2].p2_off = base[2].buf.len;
    tmp_laces[0] = 0;
    make_page(&base[2].buf, 0x05, 510, base[2].serial, 2, tmp_laces, 1, tmp_body, 0);
    base[2].p2_len = base[2].buf.len - base[2].p2_off;

    base[3].serial = UINT32_C(0x50000004);
    bb_init(&base[3].buf, 70000);
    memset(tmp_laces, 255, 255);
    fill_random(rng, tmp_body, 65025);
    make_page(&base[3].buf, 0x02, UINT64_MAX, base[3].serial, 0, tmp_laces, 255, tmp_body, 65025);
    base[3].p1_off = base[3].buf.len;
    tmp_laces[0] = 17;
    fill_random(rng, tmp_body, 17);
    make_page(&base[3].buf, 0x05, 65042, base[3].serial, 1, tmp_laces, 1, tmp_body, 17);
    base[3].p1_len = base[3].buf.len - base[3].p1_off;
    base[3].p2_off = 0;
    base[3].p2_len = 0;

    ByteBuf base_bin;
    bb_init(&base_bin, 72000);
    bb_push_u32(&base_bin, UINT32_C(0x5341424f));
    bb_push_u32(&base_bin, 4);
    for (int i = 0; i < 4; i++) {
        bb_push_u32(&base_bin, base[i].serial);
        bb_push_u32(&base_bin, (uint32_t)base[i].buf.len);
        bb_push(&base_bin, base[i].buf.data, base[i].buf.len);
    }
    write_file("base.bin", base_bin.data, base_bin.len);
    bb_free(&base_bin);

    ByteBuf bad_bin;
    bb_init(&bad_bin, 512 * 1024);
    bb_push_u32(&bad_bin, UINT32_C(0x4441424f));
    bb_push_u32(&bad_bin, 128);
    uint32_t id = 0;

    uint8_t mut_buf[70000];

    /* 22 bad OggS capture cases (0..21) */
    for (int i = 0; i < 22; i++) {
        int b = i % 4;
        size_t len = base[b].buf.len;
        memcpy(mut_buf, base[b].buf.data, len);
        size_t page_off = (i >= 12 && base[b].p1_off > 0) ? base[b].p1_off : 0;
        if (i == 20) {
            memset(mut_buf, 0, 32);
            add_bad(&bad_bin, &id, base[0].serial, KIND_CAPTURE, mut_buf, 32);
            continue;
        }
        if (i == 21) {
            mut_buf[0] = 'X';
            memcpy(mut_buf + 1, base[0].buf.data, base[0].buf.len);
            add_bad(&bad_bin, &id, base[0].serial, KIND_CAPTURE, mut_buf, base[0].buf.len + 1);
            continue;
        }
        mut_buf[page_off + (size_t)(i % 4)] ^= (uint8_t)(1u << (i % 7));
        add_bad(&bad_bin, &id, base[b].serial, KIND_CAPTURE, mut_buf, len);
    }

    /* 21 non-zero version cases (22..42) */
    static const uint8_t bad_versions[21] = {
        1, 2, 3, 4, 5, 7, 8, 15, 16, 31, 32, 63, 64, 99, 127, 128, 129, 192, 240, 254, 255
    };
    for (int i = 0; i < 21; i++) {
        int b = i % 4;
        size_t len = base[b].buf.len;
        memcpy(mut_buf, base[b].buf.data, len);
        size_t po = (i >= 11 && base[b].p1_off > 0) ? base[b].p1_off : 0;
        size_t pl = (po > 0) ? base[b].p1_len : (base[b].p1_off > 0 ? base[b].p1_off : len);
        mut_buf[po + 4] = bad_versions[i];
        seal_page_crc(mut_buf + po, pl);
        add_bad(&bad_bin, &id, base[b].serial, KIND_VERSION, mut_buf, len);
    }

    /* 22 invalid flag bits cases (43..64) */
    static const uint8_t bad_flags[22] = {
        0x08, 0x10, 0x20, 0x40, 0x80, 0x0a, 0x0c, 0x0e, 0x12, 0x24, 0x42,
        0x84, 0x86, 0xaa, 0xf8, 0xff, 0x03, 0x07, 0x03, 0x07, 0x0b, 0x0f
    };
    for (int i = 0; i < 22; i++) {
        int b = i % 4;
        size_t len = base[b].buf.len;
        memcpy(mut_buf, base[b].buf.data, len);
        size_t po = (i >= 12 && i < 16 && base[b].p1_off > 0) ? base[b].p1_off : 0;
        size_t pl = (po > 0) ? base[b].p1_len : (base[b].p1_off > 0 ? base[b].p1_off : len);
        mut_buf[po + 5] = bad_flags[i];
        seal_page_crc(mut_buf + po, pl);
        add_bad(&bad_bin, &id, base[b].serial, KIND_FLAGS, mut_buf, len);
    }

    /* 21 single-bit CRC-32 corruption cases (65..85) */
    for (int i = 0; i < 21; i++) {
        int b = i % 4;
        size_t len = base[b].buf.len;
        memcpy(mut_buf, base[b].buf.data, len);
        size_t pay0 = 27u + (size_t)mut_buf[26];
        size_t pos;
        if (i < 4) pos = 6 + (size_t)i;
        else if (i < 8) pos = 14 + (size_t)(i - 4);
        else if (i < 12) pos = 22 + (size_t)(i - 8);
        else if (i < 16) pos = pay0 + (size_t)(i - 12);
        else if (i == 16) pos = len - 1;
        else if (i == 17) pos = pay0 + (len - pay0) / 2;
        else if (i == 18) {
            size_t po = (base[b].p1_off > 0) ? base[b].p1_off : 0;
            pos = po + 27u + (size_t)mut_buf[po + 26];
        }
        else if (i == 19) pos = pay0 + (30000u % (len - pay0));
        else pos = pay0 + (60000u % (len - pay0));
        mut_buf[pos] ^= (uint8_t)(1u << (i % 8));
        add_bad(&bad_bin, &id, base[b].serial, KIND_CHECKSUM, mut_buf, len);
    }

    /* 21 sequence-number gap / discontinuity cases (86..106) */
    for (int i = 0; i < 21; i++) {
        if (i < 6) {
            /* sequence gaps on page 1 or page 2 of base[1] */
            static const uint32_t bad_seqs[6] = {2, 3, 5, 100, 0x7fffffffu, 0xffffffffu};
            size_t len = base[1].buf.len;
            memcpy(mut_buf, base[1].buf.data, len);
            size_t po = (i < 4) ? base[1].p1_off : base[1].p2_off;
            size_t pl = (i < 4) ? base[1].p1_len : base[1].p2_len;
            put_u32_le(mut_buf + po + 18, bad_seqs[i]);
            seal_page_crc(mut_buf + po, pl);
            add_bad(&bad_bin, &id, base[1].serial, KIND_DISCONTINUITY, mut_buf, len);
        } else if (i < 9) {
            /* repeated sequence number or non-zero initial sequence */
            size_t len = base[1].buf.len;
            memcpy(mut_buf, base[1].buf.data, len);
            if (i == 6) {
                put_u32_le(mut_buf + base[1].p1_off + 18, 0);
                seal_page_crc(mut_buf + base[1].p1_off, base[1].p1_len);
            } else if (i == 7) {
                put_u32_le(mut_buf + base[1].p2_off + 18, 1);
                seal_page_crc(mut_buf + base[1].p2_off, base[1].p2_len);
            } else {
                put_u32_le(mut_buf + 18, 1);
                seal_page_crc(mut_buf, base[1].p1_off);
            }
            add_bad(&bad_bin, &id, base[1].serial, KIND_DISCONTINUITY, mut_buf, len);
        } else if (i < 12) {
            /* wrong serial on page 0 or page 1 */
            size_t len = base[1].buf.len;
            memcpy(mut_buf, base[1].buf.data, len);
            size_t po = (i == 9) ? 0 : (i == 10) ? base[1].p1_off : base[1].p2_off;
            size_t pl = (i == 9) ? base[1].p1_off : (i == 10) ? base[1].p1_len : base[1].p2_len;
            put_u32_le(mut_buf + po + 14, UINT32_C(0x99999999));
            seal_page_crc(mut_buf + po, pl);
            add_bad(&bad_bin, &id, base[1].serial, KIND_DISCONTINUITY, mut_buf, len);
        } else if (i < 15) {
            /* missing BOS on page 0, or duplicate BOS on page 1 */
            size_t len = base[1].buf.len;
            memcpy(mut_buf, base[1].buf.data, len);
            if (i == 12) {
                mut_buf[5] = 0x00;
                seal_page_crc(mut_buf, base[1].p1_off);
            } else if (i == 13) {
                mut_buf[5] = 0x04;
                seal_page_crc(mut_buf, base[1].p1_off);
            } else {
                mut_buf[base[1].p1_off + 5] = 0x02;
                seal_page_crc(mut_buf + base[1].p1_off, base[1].p1_len);
            }
            add_bad(&bad_bin, &id, base[1].serial, KIND_DISCONTINUITY, mut_buf, len);
        } else if (i < 18) {
            /* bad continued flag transitions */
            if (i == 15) {
                size_t len = base[1].buf.len;
                memcpy(mut_buf, base[1].buf.data, len);
                mut_buf[base[1].p1_off + 5] = 0x01;
                seal_page_crc(mut_buf + base[1].p1_off, base[1].p1_len);
                add_bad(&bad_bin, &id, base[1].serial, KIND_DISCONTINUITY, mut_buf, len);
            } else if (i == 16) {
                size_t len = base[2].buf.len;
                memcpy(mut_buf, base[2].buf.data, len);
                mut_buf[base[2].p1_off + 5] = 0x00;
                seal_page_crc(mut_buf + base[2].p1_off, base[2].p1_len);
                add_bad(&bad_bin, &id, base[2].serial, KIND_DISCONTINUITY, mut_buf, len);
            } else {
                size_t len = base[2].buf.len;
                memcpy(mut_buf, base[2].buf.data, len);
                mut_buf[base[2].p2_off + 5] = 0x04;
                seal_page_crc(mut_buf + base[2].p2_off, base[2].p2_len);
                add_bad(&bad_bin, &id, base[2].serial, KIND_DISCONTINUITY, mut_buf, len);
            }
        } else if (i < 20) {
            /* page after EOS */
            ByteBuf extra;
            bb_init(&extra, base[0].buf.len + 128);
            bb_push(&extra, base[0].buf.data, base[0].buf.len);
            tmp_laces[0] = 16;
            fill_random(rng, tmp_body, 16);
            make_page(
                &extra,
                (i == 18) ? 0x00 : 0x04,
                1920,
                base[0].serial,
                1,
                tmp_laces,
                1,
                tmp_body,
                16
            );
            add_bad(&bad_bin, &id, base[0].serial, KIND_DISCONTINUITY, extra.data, extra.len);
            bb_free(&extra);
        } else {
            /* EOS page ending on a 255 lace (incomplete packet at EOS) */
            ByteBuf eos_inc;
            bb_init(&eos_inc, 512);
            tmp_laces[0] = 255;
            fill_random(rng, tmp_body, 255);
            make_page(&eos_inc, 0x06, 255, base[0].serial, 0, tmp_laces, 1, tmp_body, 255);
            add_bad(&bad_bin, &id, base[0].serial, KIND_DISCONTINUITY, eos_inc.data, eos_inc.len);
            bb_free(&eos_inc);
        }
    }

    /* 21 truncated cases (107..127) */
    for (int i = 0; i < 21; i++) {
        if (i == 0) {
            add_bad(&bad_bin, &id, base[0].serial, KIND_TRUNCATED, mut_buf, 0);
        } else if (i == 1) {
            add_bad(&bad_bin, &id, base[0].serial, KIND_TRUNCATED, base[0].buf.data, 1);
        } else if (i == 2) {
            add_bad(&bad_bin, &id, base[0].serial, KIND_TRUNCATED, base[0].buf.data, 3);
        } else if (i == 3) {
            add_bad(&bad_bin, &id, base[0].serial, KIND_TRUNCATED, base[0].buf.data, 4);
        } else if (i == 4) {
            add_bad(&bad_bin, &id, base[0].serial, KIND_TRUNCATED, base[0].buf.data, 26);
        } else if (i == 5) {
            add_bad(&bad_bin, &id, base[0].serial, KIND_TRUNCATED, base[0].buf.data, 27);
        } else if (i == 6) {
            add_bad(&bad_bin, &id, base[0].serial, KIND_TRUNCATED, base[0].buf.data, 28);
        } else if (i == 7) {
            add_bad(&bad_bin, &id, base[0].serial, KIND_TRUNCATED, base[0].buf.data, base[0].buf.len - 1);
        } else if (i == 8) {
            add_bad(&bad_bin, &id, base[0].serial, KIND_TRUNCATED, base[0].buf.data, base[0].buf.len - 17);
        } else if (i == 9) {
            add_bad(&bad_bin, &id, base[1].serial, KIND_TRUNCATED, base[1].buf.data, base[1].p1_off + 1);
        } else if (i == 10) {
            add_bad(&bad_bin, &id, base[1].serial, KIND_TRUNCATED, base[1].buf.data, base[1].p1_off + 26);
        } else if (i == 11) {
            add_bad(&bad_bin, &id, base[1].serial, KIND_TRUNCATED, base[1].buf.data, base[1].p1_off + 28);
        } else if (i == 12) {
            add_bad(&bad_bin, &id, base[1].serial, KIND_TRUNCATED, base[1].buf.data, base[1].p2_off + 20);
        } else if (i == 13) {
            add_bad(&bad_bin, &id, base[1].serial, KIND_TRUNCATED, base[1].buf.data, base[1].buf.len - 1);
        } else if (i == 14) {
            add_bad(&bad_bin, &id, base[2].serial, KIND_TRUNCATED, base[2].buf.data, base[2].p1_off + 100);
        } else if (i == 15) {
            add_bad(&bad_bin, &id, base[2].serial, KIND_TRUNCATED, base[2].buf.data, base[2].buf.len - 1);
        } else if (i == 16) {
            add_bad(&bad_bin, &id, base[3].serial, KIND_TRUNCATED, base[3].buf.data, 100);
        } else if (i == 17) {
            add_bad(&bad_bin, &id, base[3].serial, KIND_TRUNCATED, base[3].buf.data, 281);
        } else if (i == 18) {
            add_bad(&bad_bin, &id, base[3].serial, KIND_TRUNCATED, base[3].buf.data, 32768);
        } else if (i == 19) {
            add_bad(&bad_bin, &id, base[3].serial, KIND_TRUNCATED, base[3].buf.data, base[3].p1_off - 1);
        } else {
            add_bad(&bad_bin, &id, base[3].serial, KIND_TRUNCATED, base[3].buf.data, base[3].buf.len - 1);
        }
    }

    if (id != 128) {
        fprintf(stderr, "expected 128 bad controls, got %u\n", id);
        exit(1);
    }
    write_file("bad.bin", bad_bin.data, bad_bin.len);
    bb_free(&bad_bin);
    for (int i = 0; i < 4; i++) bb_free(&base[i].buf);
}

int main(void) {
    uint64_t rng = SEED_OGGS;
    uint64_t p_small = 0, p_cont = 0, p_mux = 0;
    size_t b_small = 0, b_cont = 0, b_mux = 0;
    build_small(&rng, &p_small, &b_small);
    build_continued(&rng, &p_cont, &b_cont);
    build_muxed(&rng, &p_mux, &b_mux);
    build_bad_controls(&rng);
    printf(
        "small pages=%" PRIu64 " bytes=%zu\n"
        "continued pages=%" PRIu64 " bytes=%zu\n"
        "muxed pages=%" PRIu64 " bytes=%zu\n"
        "total pages=%" PRIu64 " bytes=%zu\n",
        p_small, b_small,
        p_cont, b_cont,
        p_mux, b_mux,
        p_small + p_cont + p_mux, b_small + b_cont + b_mux
    );
    return 0;
}
