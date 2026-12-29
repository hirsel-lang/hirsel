#define _POSIX_C_SOURCE 200809L
#include <inttypes.h>
#include <ogg/ogg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) {
        perror("clock_gettime");
        exit(1);
    }
    return (uint64_t)ts.tv_sec * UINT64_C(1000000000) + (uint64_t)ts.tv_nsec;
}

static uint32_t get_u32_le(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static uint64_t get_u64_le(const uint8_t *p) {
    return (uint64_t)get_u32_le(p) | ((uint64_t)get_u32_le(p + 4) << 32);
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

typedef struct {
    uint32_t h[8];
    uint64_t bits;
    uint8_t buf[64];
    size_t len;
} Sha256;

static const uint32_t SHA256_K[64] = {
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

static void sha256_init(Sha256 *s) {
    s->h[0] = 0x6a09e667u;
    s->h[1] = 0xbb67ae85u;
    s->h[2] = 0x3c6ef372u;
    s->h[3] = 0xa54ff53au;
    s->h[4] = 0x510e527fu;
    s->h[5] = 0x9b05688cu;
    s->h[6] = 0x1f83d9abu;
    s->h[7] = 0x5be0cd19u;
    s->bits = 0;
    s->len = 0;
}

static void sha256_block(Sha256 *s, const uint8_t blk[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = ((uint32_t)blk[i * 4] << 24) | ((uint32_t)blk[i * 4 + 1] << 16)
             | ((uint32_t)blk[i * 4 + 2] << 8) | (uint32_t)blk[i * 4 + 3];
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = s->h[0], b = s->h[1], c = s->h[2], d = s->h[3];
    uint32_t e = s->h[4], f = s->h[5], g = s->h[6], h = s->h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t S1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t t1 = h + S1 + ch + SHA256_K[i] + w[i];
        uint32_t S0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t t2 = S0 + maj;
        h = g; g = f; f = e; e = d + t1;
        d = c; c = b; b = a; a = t1 + t2;
    }
    s->h[0] += a; s->h[1] += b; s->h[2] += c; s->h[3] += d;
    s->h[4] += e; s->h[5] += f; s->h[6] += g; s->h[7] += h;
}

static void sha256_update(Sha256 *s, const uint8_t *data, size_t len) {
    s->bits += (uint64_t)len * 8u;
    if (s->len > 0) {
        size_t take = 64u - s->len;
        if (len < take) take = len;
        memcpy(s->buf + s->len, data, take);
        s->len += take;
        data += take;
        len -= take;
        if (s->len == 64u) {
            sha256_block(s, s->buf);
            s->len = 0;
        }
    }
    while (len >= 64u) {
        sha256_block(s, data);
        data += 64u;
        len -= 64u;
    }
    if (len > 0) {
        memcpy(s->buf, data, len);
        s->len = len;
    }
}

static void sha256_hex(Sha256 *s, char out[65]) {
    s->buf[s->len++] = 0x80u;
    if (s->len > 56u) {
        memset(s->buf + s->len, 0, 64u - s->len);
        sha256_block(s, s->buf);
        s->len = 0;
    }
    memset(s->buf + s->len, 0, 56u - s->len);
    for (int i = 0; i < 8; i++) {
        s->buf[56 + i] = (uint8_t)(s->bits >> (56 - i * 8));
    }
    sha256_block(s, s->buf);
    static const char hex[] = "0123456789abcdef";
    for (int i = 0; i < 8; i++) {
        uint32_t v = s->h[i];
        for (int j = 0; j < 8; j++) {
            out[i * 8 + j] = hex[(v >> (28 - j * 4)) & 0xfu];
        }
    }
    out[64] = '\0';
}

static uint8_t *read_file(const char *dir, const char *name, size_t *len_out) {
    char path[1024];
    snprintf(path, sizeof(path), "%s/%s", dir, name);
    FILE *f = fopen(path, "rb");
    if (!f) {
        perror(path);
        exit(1);
    }
    if (fseek(f, 0, SEEK_END) != 0) {
        perror(path);
        exit(1);
    }
    long sz = ftell(f);
    if (sz < 0) {
        perror(path);
        exit(1);
    }
    if (fseek(f, 0, SEEK_SET) != 0) {
        perror(path);
        exit(1);
    }
    uint8_t *buf = (uint8_t *)malloc((size_t)sz + 1u);
    if (!buf) {
        fprintf(stderr, "oom\n");
        exit(1);
    }
    if (sz > 0 && fread(buf, 1, (size_t)sz, f) != (size_t)sz) {
        perror(path);
        exit(1);
    }
    fclose(f);
    *len_out = (size_t)sz;
    return buf;
}

static void perf_ctl(const char *fifo_dir, const char *cmd) {
    if (!fifo_dir) return;
    char ctl_path[1024], ack_path[1024];
    snprintf(ctl_path, sizeof(ctl_path), "%s/perf.ctl", fifo_dir);
    snprintf(ack_path, sizeof(ack_path), "%s/perf.ack", fifo_dir);
    FILE *f = fopen(ctl_path, "wb");
    if (!f) {
        perror(ctl_path);
        exit(1);
    }
    size_t n = strlen(cmd);
    if (fwrite(cmd, 1, n, f) != n || fclose(f) != 0) {
        perror(ctl_path);
        exit(1);
    }
    FILE *a = fopen(ack_path, "rb");
    if (!a) {
        perror(ack_path);
        exit(1);
    }
    char ack[8];
    size_t got = fread(ack, 1, 5, a);
    fclose(a);
    if (got != 5 || memcmp(ack, "ack\n\0", 5) != 0) {
        fprintf(stderr, "perf did not acknowledge\n");
        exit(1);
    }
}

static const char *detect_fifo_dir(const char *arg) {
    if (!arg || !arg[0]) return NULL;
    char path[1024];
    snprintf(path, sizeof(path), "%s/perf.ctl", arg);
    FILE *f = fopen(path, "rb");
    if (f) {
        fclose(f);
        return arg;
    }
    return NULL;
}

typedef struct {
    uint32_t stream_idx;
    uint32_t flags;
    uint64_t granule;
    uint32_t offset;
    uint32_t length;
} PktMeta;

typedef struct {
    uint32_t stream_count;
    uint32_t serials[8];
    size_t pkt_count;
    PktMeta *pkts;
    uint8_t *payload;
    size_t payload_len;
    uint8_t *raw;
} PktFile;

static PktFile load_pkts(const char *dir, const char *name) {
    size_t len = 0;
    uint8_t *raw = read_file(dir, name, &len);
    if (len < 24 || get_u32_le(raw) != UINT32_C(0x544b504f)) {
        fprintf(stderr, "bad pkts header: %s\n", name);
        exit(1);
    }
    PktFile pf;
    memset(&pf, 0, sizeof(pf));
    pf.raw = raw;
    pf.stream_count = get_u32_le(raw + 4);
    pf.pkt_count = (size_t)get_u64_le(raw + 8);
    pf.payload_len = (size_t)get_u64_le(raw + 16);
    if (pf.stream_count == 0 || pf.stream_count > 8) {
        fprintf(stderr, "bad stream_count\n");
        exit(1);
    }
    size_t off = 24;
    for (uint32_t i = 0; i < pf.stream_count; i++) {
        pf.serials[i] = get_u32_le(raw + off);
        off += 4;
    }
    pf.pkts = (PktMeta *)malloc(pf.pkt_count * sizeof(PktMeta));
    if (!pf.pkts) {
        fprintf(stderr, "oom\n");
        exit(1);
    }
    size_t pay_off = 0;
    for (size_t i = 0; i < pf.pkt_count; i++) {
        pf.pkts[i].stream_idx = get_u32_le(raw + off);
        pf.pkts[i].flags = get_u32_le(raw + off + 4);
        pf.pkts[i].granule = get_u64_le(raw + off + 8);
        pf.pkts[i].length = get_u32_le(raw + off + 16);
        pf.pkts[i].offset = (uint32_t)pay_off;
        pay_off += pf.pkts[i].length;
        off += 24;
    }
    if (pay_off != pf.payload_len || off + pf.payload_len != len) {
        fprintf(stderr, "pkts length mismatch: %s\n", name);
        exit(1);
    }
    pf.payload = raw + off;
    return pf;
}

static void free_pkts(PktFile *pf) {
    free(pf->pkts);
    free(pf->raw);
}

typedef struct {
    uint32_t serial;
    uint32_t sequence;
    uint64_t granule;
    uint8_t flags;
    uint8_t pad[3];
    uint32_t payload_len;
    uint64_t next_off;
} ParsedHeader;

static void hash_headers(const ParsedHeader *hdrs, size_t n, char out[65]) {
    Sha256 s;
    sha256_init(&s);
    uint8_t rec[29];
    for (size_t i = 0; i < n; i++) {
        put_u32_le(rec + 0, hdrs[i].serial);
        put_u32_le(rec + 4, hdrs[i].sequence);
        put_u64_le(rec + 8, hdrs[i].granule);
        rec[16] = hdrs[i].flags;
        put_u32_le(rec + 17, hdrs[i].payload_len);
        put_u64_le(rec + 21, hdrs[i].next_off);
        sha256_update(&s, rec, 29);
    }
    sha256_hex(&s, out);
}

static size_t scan_stream_into(
    ogg_sync_state *oy,
    ParsedHeader *dst,
    size_t max_dst,
    size_t expected_len
) {
    ogg_page og;
    size_t count = 0;
    size_t at = 0;
    while (at < expected_len) {
        int r = ogg_sync_pageout(oy, &og);
        if (r != 1) {
            fprintf(stderr, "scan failed at %zu (ret=%d)\n", at, r);
            exit(1);
        }
        if (count >= max_dst) {
            fprintf(stderr, "scan header overflow\n");
            exit(1);
        }
        at += (size_t)(og.header_len + og.body_len);
        uint8_t flags = (uint8_t)(
            (ogg_page_continued(&og) ? 1u : 0u)
            | (ogg_page_bos(&og) ? 2u : 0u)
            | (ogg_page_eos(&og) ? 4u : 0u)
        );
        dst[count].serial = (uint32_t)ogg_page_serialno(&og);
        dst[count].sequence = (uint32_t)ogg_page_pageno(&og);
        dst[count].granule = (uint64_t)ogg_page_granulepos(&og);
        dst[count].flags = flags;
        dst[count].payload_len = (uint32_t)og.body_len;
        dst[count].next_off = (uint64_t)at;
        count++;
    }
    return count;
}

typedef struct {
    uint8_t *data;
    size_t len;
    size_t cap;
    uint64_t pkt_count;
} DemuxOut;

static void demux_out_init(DemuxOut *d, size_t cap) {
    d->data = (uint8_t *)malloc(cap);
    if (!d->data) {
        fprintf(stderr, "oom\n");
        exit(1);
    }
    d->len = 0;
    d->cap = cap;
    d->pkt_count = 0;
}

static size_t demux_stream_into(
    ogg_sync_state *oy,
    size_t expected_len,
    uint32_t stream_count,
    const uint32_t *serials,
    ogg_stream_state *streams,
    DemuxOut *out
) {
    ogg_page og;
    ogg_packet op;
    size_t at = 0;
    size_t pages = 0;
    while (at < expected_len) {
        int r = ogg_sync_pageout(oy, &og);
        if (r != 1) {
            fprintf(stderr, "demux pageout failed at %zu\n", at);
            exit(1);
        }
        at += (size_t)(og.header_len + og.body_len);
        pages++;
        uint32_t serial = (uint32_t)ogg_page_serialno(&og);
        uint32_t sidx = 0;
        if (stream_count > 1) {
            bool found = false;
            for (uint32_t k = 0; k < stream_count; k++) {
                if (serials[k] == serial) {
                    sidx = k;
                    found = true;
                    break;
                }
            }
            if (!found) {
                fprintf(stderr, "unknown serial 0x%08x\n", serial);
                exit(1);
            }
        }
        if (ogg_stream_pagein(&streams[sidx], &og) != 0) {
            fprintf(stderr, "ogg_stream_pagein failed\n");
            exit(1);
        }
        for (;;) {
            int pr = ogg_stream_packetout(&streams[sidx], &op);
            if (pr == 0) break;
            if (pr < 0) {
                fprintf(stderr, "ogg_stream_packetout gap\n");
                exit(1);
            }
            size_t need = 8u + (size_t)op.bytes;
            if (out->len + need > out->cap) {
                fprintf(stderr, "demux output buffer overflow\n");
                exit(1);
            }
            put_u32_le(out->data + out->len, sidx);
            put_u32_le(out->data + out->len + 4, (uint32_t)op.bytes);
            if (op.bytes > 0) {
                memcpy(out->data + out->len + 8, op.packet, (size_t)op.bytes);
            }
            out->len += need;
            out->pkt_count++;
        }
    }
    return pages;
}

static size_t mux_pkts_into(
    const PktFile *pf,
    ogg_stream_state *streams,
    uint8_t *out_buf,
    size_t out_cap,
    size_t *out_len_out
) {
    ogg_page og;
    size_t out_len = 0;
    size_t pages = 0;
    for (size_t i = 0; i < pf->pkt_count; i++) {
        const PktMeta *pm = &pf->pkts[i];
        uint32_t s = pm->stream_idx;
        ogg_packet op;
        op.packet = pf->payload + pm->offset;
        op.bytes = (long)pm->length;
        op.b_o_s = 0;
        op.e_o_s = (pm->flags & 2u) ? 1 : 0;
        op.granulepos = (ogg_int64_t)pm->granule;
        op.packetno = 0;
        if (ogg_stream_packetin(&streams[s], &op) != 0) {
            fprintf(stderr, "ogg_stream_packetin failed\n");
            exit(1);
        }
        int do_flush = (pm->flags & 1u) != 0;
        for (;;) {
            int got = do_flush ? ogg_stream_flush(&streams[s], &og) : ogg_stream_pageout(&streams[s], &og);
            if (got == 0) break;
            size_t need = (size_t)og.header_len + (size_t)og.body_len;
            if (out_len + need > out_cap) {
                fprintf(stderr, "mux output overflow\n");
                exit(1);
            }
            memcpy(out_buf + out_len, og.header, (size_t)og.header_len);
            out_len += (size_t)og.header_len;
            if (og.body_len > 0) {
                memcpy(out_buf + out_len, og.body, (size_t)og.body_len);
                out_len += (size_t)og.body_len;
            }
            pages++;
        }
    }
    *out_len_out = out_len;
    return pages;
}

static void verify_demux_matches_pkts(const char *label, const PktFile *pf, const DemuxOut *out) {
    size_t next_idx[8] = {0};
    size_t pos = 0;
    size_t seen = 0;
    while (pos < out->len) {
        uint32_t sidx = get_u32_le(out->data + pos);
        uint32_t plen = get_u32_le(out->data + pos + 4);
        const uint8_t *pdata = out->data + pos + 8;
        pos += 8u + plen;
        size_t k = next_idx[sidx];
        while (k < pf->pkt_count && pf->pkts[k].stream_idx != sidx) k++;
        if (k >= pf->pkt_count) {
            fprintf(stderr, "%s: extra packet on stream %u\n", label, sidx);
            exit(1);
        }
        if (pf->pkts[k].length != plen
            || (plen > 0 && memcmp(pf->payload + pf->pkts[k].offset, pdata, plen) != 0)) {
            fprintf(stderr, "%s: packet mismatch at %zu (stream %u)\n", label, k, sidx);
            exit(1);
        }
        next_idx[sidx] = k + 1;
        seen++;
    }
    if (seen != pf->pkt_count) {
        fprintf(stderr, "%s: packet count mismatch (%zu vs %zu)\n", label, seen, pf->pkt_count);
        exit(1);
    }
}

static const char *classify_stream(const uint8_t *buf, size_t len, uint32_t expected_serial) {
    if (len == 0) return "truncated";
    ogg_sync_state oy;
    ogg_sync_init(&oy);
    char *dst = ogg_sync_buffer(&oy, (long)len);
    if (!dst) {
        ogg_sync_clear(&oy);
        return "other";
    }
    memcpy(dst, buf, len);
    ogg_sync_wrote(&oy, (long)len);

    ogg_stream_state os;
    ogg_stream_init(&os, (int)expected_serial);

    bool begun = false;
    bool ending = false;
    bool prev_incomplete = false;
    uint32_t expect_seq = 0;

    while ((size_t)oy.returned < (size_t)oy.fill) {
        size_t rem = (size_t)(oy.fill - oy.returned);
        const uint8_t *cur = oy.data + oy.returned;
        if (rem < 27) {
            ogg_stream_clear(&os);
            ogg_sync_clear(&oy);
            return "truncated";
        }
        if (memcmp(cur, "OggS", 4) != 0) {
            ogg_stream_clear(&os);
            ogg_sync_clear(&oy);
            return "capture";
        }
        uint8_t ver = cur[4];
        uint8_t flags = cur[5];
        uint8_t nseg = cur[26];
        if (ver != 0) {
            ogg_stream_clear(&os);
            ogg_sync_clear(&oy);
            return "version";
        }
        if (flags > 7 || (flags & 3) == 3) {
            ogg_stream_clear(&os);
            ogg_sync_clear(&oy);
            return "flags";
        }
        if (rem < 27u + (size_t)nseg) {
            ogg_stream_clear(&os);
            ogg_sync_clear(&oy);
            return "truncated";
        }
        size_t body_len = 0;
        for (size_t i = 0; i < nseg; i++) body_len += cur[27 + i];
        if (rem < 27u + (size_t)nseg + body_len) {
            ogg_stream_clear(&os);
            ogg_sync_clear(&oy);
            return "truncated";
        }

        ogg_page og;
        long ret = ogg_sync_pageseek(&oy, &og);
        if (ret == 0) {
            ogg_stream_clear(&os);
            ogg_sync_clear(&oy);
            return "truncated";
        }
        if (ret < 0) {
            ogg_stream_clear(&os);
            ogg_sync_clear(&oy);
            return "checksum";
        }
        if (ogg_page_version(&og) != 0) {
            ogg_stream_clear(&os);
            ogg_sync_clear(&oy);
            return "version";
        }
        bool is_cont = ogg_page_continued(&og) != 0;
        bool is_bos = ogg_page_bos(&og) != 0;
        bool is_eos = ogg_page_eos(&og) != 0;
        uint32_t serial = (uint32_t)ogg_page_serialno(&og);
        uint32_t seq = (uint32_t)ogg_page_pageno(&og);
        bool incomplete = (nseg == 0) ? prev_incomplete : (og.header[27 + nseg - 1] == 255);

        if (ending || serial != expected_serial || seq != expect_seq || is_cont != prev_incomplete
            || (is_bos == begun) || (is_eos && incomplete)) {
            ogg_stream_clear(&os);
            ogg_sync_clear(&oy);
            return "discontinuity";
        }
        if (ogg_stream_pagein(&os, &og) != 0) {
            ogg_stream_clear(&os);
            ogg_sync_clear(&oy);
            return "discontinuity";
        }
        ogg_packet op;
        for (;;) {
            int pr = ogg_stream_packetout(&os, &op);
            if (pr == 0) break;
            if (pr < 0) {
                ogg_stream_clear(&os);
                ogg_sync_clear(&oy);
                return "discontinuity";
            }
        }
        expect_seq += 1u;
        prev_incomplete = incomplete;
        begun = true;
        ending = is_eos;
    }
    ogg_stream_clear(&os);
    ogg_sync_clear(&oy);
    return "ok";
}

static const char *kind_name(uint32_t k) {
    switch (k) {
        case 1: return "truncated";
        case 2: return "capture";
        case 3: return "version";
        case 4: return "flags";
        case 5: return "checksum";
        case 6: return "discontinuity";
        default: return "other";
    }
}

static void prepare_sync(ogg_sync_state *oy, const uint8_t *buf, size_t len) {
    ogg_sync_init(oy);
    char *dst = ogg_sync_buffer(oy, (long)len);
    if (!dst) {
        fprintf(stderr, "ogg_sync_buffer oom\n");
        exit(1);
    }
    memcpy(dst, buf, len);
    ogg_sync_wrote(oy, (long)len);
}

static void rewind_sync(ogg_sync_state *oy, size_t len) {
    oy->fill = (int)len;
    oy->returned = 0;
    oy->unsynced = 0;
    oy->headerbytes = 0;
    oy->bodybytes = 0;
}

static void run_verify(const char *dir) {
    static const char *names[3] = {"small", "continued", "muxed"};
    FILE *vf = fopen("peer.verdicts", "wb");
    if (!vf) {
        perror("peer.verdicts");
        exit(1);
    }

    for (int i = 0; i < 3; i++) {
        char ogg_name[64], pkts_name[64];
        snprintf(ogg_name, sizeof(ogg_name), "%s.ogg", names[i]);
        snprintf(pkts_name, sizeof(pkts_name), "%s.pkts", names[i]);

        size_t ogg_len = 0;
        uint8_t *ogg_buf = read_file(dir, ogg_name, &ogg_len);
        PktFile pf = load_pkts(dir, pkts_name);

        ogg_sync_state oy;
        prepare_sync(&oy, ogg_buf, ogg_len);
        ParsedHeader *hdrs = (ParsedHeader *)malloc(20000 * sizeof(ParsedHeader));
        size_t pages = scan_stream_into(&oy, hdrs, 20000, ogg_len);
        char hdr_sha[65];
        hash_headers(hdrs, pages, hdr_sha);
        free(hdrs);

        rewind_sync(&oy, ogg_len);
        ogg_stream_state streams[8];
        for (uint32_t s = 0; s < pf.stream_count; s++) {
            ogg_stream_init(&streams[s], (int)pf.serials[s]);
        }
        DemuxOut dout;
        demux_out_init(&dout, pf.payload_len + pf.pkt_count * 8u + 64u);
        size_t demux_pages = demux_stream_into(&oy, ogg_len, pf.stream_count, pf.serials, streams, &dout);
        if (demux_pages != pages) {
            fprintf(stderr, "%s: page count mismatch\n", names[i]);
            exit(1);
        }
        verify_demux_matches_pkts(names[i], &pf, &dout);
        Sha256 ds;
        sha256_init(&ds);
        sha256_update(&ds, dout.data, dout.len);
        char demux_sha[65];
        sha256_hex(&ds, demux_sha);
        free(dout.data);
        for (uint32_t s = 0; s < pf.stream_count; s++) ogg_stream_clear(&streams[s]);
        ogg_sync_clear(&oy);

        for (uint32_t s = 0; s < pf.stream_count; s++) {
            ogg_stream_init(&streams[s], (int)pf.serials[s]);
        }
        uint8_t *mux_buf = (uint8_t *)malloc(ogg_len + 65536u);
        size_t mux_len = 0;
        size_t mux_pages = mux_pkts_into(&pf, streams, mux_buf, ogg_len + 65536u, &mux_len);
        if (mux_pages != pages || mux_len != ogg_len || memcmp(mux_buf, ogg_buf, ogg_len) != 0) {
            fprintf(
                stderr,
                "%s: muxed output differs from corpus (pages %zu vs %zu, bytes %zu vs %zu)\n",
                names[i], mux_pages, pages, mux_len, ogg_len
            );
            exit(1);
        }
        Sha256 ms;
        sha256_init(&ms);
        sha256_update(&ms, mux_buf, mux_len);
        char mux_sha[65];
        sha256_hex(&ms, mux_sha);
        free(mux_buf);
        for (uint32_t s = 0; s < pf.stream_count; s++) ogg_stream_clear(&streams[s]);

        fprintf(
            vf,
            "stream %s pages=%zu bytes=%zu pkts=%zu hdr=%s demux=%s mux=%s\n",
            names[i], pages, ogg_len, pf.pkt_count, hdr_sha, demux_sha, mux_sha
        );
        free_pkts(&pf);
        free(ogg_buf);
    }

    size_t base_len = 0;
    uint8_t *base_buf = read_file(dir, "base.bin", &base_len);
    if (base_len < 8 || get_u32_le(base_buf) != UINT32_C(0x5341424f)) {
        fprintf(stderr, "bad base.bin\n");
        exit(1);
    }
    uint32_t base_count = get_u32_le(base_buf + 4);
    size_t off = 8;
    for (uint32_t i = 0; i < base_count; i++) {
        uint32_t serial = get_u32_le(base_buf + off);
        uint32_t blen = get_u32_le(base_buf + off + 4);
        off += 8;
        const char *verdict = classify_stream(base_buf + off, blen, serial);
        if (strcmp(verdict, "ok") != 0) {
            fprintf(stderr, "base %u refused as %s\n", i, verdict);
            exit(1);
        }
        fprintf(vf, "base %u %s\n", i, verdict);
        off += blen;
    }
    free(base_buf);

    size_t bad_len = 0;
    uint8_t *bad_buf = read_file(dir, "bad.bin", &bad_len);
    if (bad_len < 8 || get_u32_le(bad_buf) != UINT32_C(0x4441424f)) {
        fprintf(stderr, "bad bad.bin\n");
        exit(1);
    }
    uint32_t bad_count = get_u32_le(bad_buf + 4);
    off = 8;
    for (uint32_t i = 0; i < bad_count; i++) {
        uint32_t cid = get_u32_le(bad_buf + off);
        uint32_t serial = get_u32_le(bad_buf + off + 4);
        uint32_t expected_kind = get_u32_le(bad_buf + off + 8);
        uint32_t clen = get_u32_le(bad_buf + off + 12);
        off += 16;
        const char *verdict = classify_stream(bad_buf + off, clen, serial);
        const char *want = kind_name(expected_kind);
        if (strcmp(verdict, want) != 0) {
            fprintf(stderr, "bad %u: expected %s got %s\n", cid, want, verdict);
            exit(1);
        }
        fprintf(vf, "bad %u %s\n", cid, verdict);
        off += clen;
    }
    free(bad_buf);
    if (fclose(vf) != 0) {
        perror("peer.verdicts");
        exit(1);
    }
}

int main(int argc, char **argv) {
    if (argc < 3) {
        fprintf(stderr, "usage: peer DIR (verify|scan|demux-small|demux-large|mux) [fifo_dir|profile]\n");
        return 2;
    }
    const char *dir = argv[1];
    const char *op = argv[2];
    const char *arg3 = (argc >= 4) ? argv[3] : NULL;

    if (strcmp(op, "verify") == 0) {
        run_verify(dir);
        return 0;
    }

    const char *fifo_dir = detect_fifo_dir(arg3);
    bool is_profile = (arg3 && strcmp(arg3, "profile") == 0);

    if (strcmp(op, "scan") == 0) {
        size_t l0 = 0, l1 = 0, l2 = 0;
        uint8_t *b0 = read_file(dir, "small.ogg", &l0);
        uint8_t *b1 = read_file(dir, "continued.ogg", &l1);
        uint8_t *b2 = read_file(dir, "muxed.ogg", &l2);
        ogg_sync_state oy0, oy1, oy2;
        prepare_sync(&oy0, b0, l0);
        prepare_sync(&oy1, b1, l1);
        prepare_sync(&oy2, b2, l2);
        free(b0); free(b1); free(b2);

        ParsedHeader *hdrs = (ParsedHeader *)malloc(20000 * sizeof(ParsedHeader));
        uint64_t passes = is_profile ? 64u : 1u;
        uint64_t ns = 0;
        size_t total_pages = 0;
        for (uint64_t p = 0; p < passes; p++) {
            rewind_sync(&oy0, l0);
            rewind_sync(&oy1, l1);
            rewind_sync(&oy2, l2);
            perf_ctl(fifo_dir, "enable\n");
            uint64_t t0 = mono_ns();
            size_t n0 = scan_stream_into(&oy0, hdrs, 20000, l0);
            size_t n1 = scan_stream_into(&oy1, hdrs + n0, 20000 - n0, l1);
            size_t n2 = scan_stream_into(&oy2, hdrs + n0 + n1, 20000 - n0 - n1, l2);
            ns += mono_ns() - t0;
            perf_ctl(fifo_dir, "disable\n");
            total_pages = n0 + n1 + n2;
        }
        char sha[65];
        hash_headers(hdrs, total_pages, sha);
        printf(
            "{\"op\":\"scan\",\"pages\":%" PRIu64 ",\"bytes\":%" PRIu64 ",\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
            (uint64_t)total_pages * passes,
            (uint64_t)(l0 + l1 + l2) * passes,
            sha,
            ns
        );
        free(hdrs);
        ogg_sync_clear(&oy0); ogg_sync_clear(&oy1); ogg_sync_clear(&oy2);
        return 0;
    }

    if (strcmp(op, "demux-small") == 0) {
        size_t l0 = 0;
        uint8_t *b0 = read_file(dir, "small.ogg", &l0);
        PktFile pf = load_pkts(dir, "small.pkts");
        ogg_sync_state oy0;
        prepare_sync(&oy0, b0, l0);
        free(b0);

        DemuxOut dout;
        demux_out_init(&dout, pf.payload_len + pf.pkt_count * 8u + 64u);
        uint64_t passes = is_profile ? 128u : 4u;
        uint64_t ns = 0;
        size_t pages = 0;
        for (uint64_t p = 0; p < passes; p++) {
            rewind_sync(&oy0, l0);
            ogg_stream_state os;
            ogg_stream_init(&os, (int)pf.serials[0]);
            dout.len = 0;
            dout.pkt_count = 0;
            perf_ctl(fifo_dir, "enable\n");
            uint64_t t0 = mono_ns();
            pages = demux_stream_into(&oy0, l0, 1, pf.serials, &os, &dout);
            ns += mono_ns() - t0;
            perf_ctl(fifo_dir, "disable\n");
            ogg_stream_clear(&os);
        }
        verify_demux_matches_pkts("demux-small", &pf, &dout);
        Sha256 ds;
        sha256_init(&ds);
        sha256_update(&ds, dout.data, dout.len);
        char sha[65];
        sha256_hex(&ds, sha);
        printf(
            "{\"op\":\"demux-small\",\"pages\":%" PRIu64 ",\"bytes\":%" PRIu64 ",\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
            (uint64_t)pages * passes,
            (uint64_t)l0 * passes,
            sha,
            ns
        );
        free(dout.data);
        free_pkts(&pf);
        ogg_sync_clear(&oy0);
        return 0;
    }

    if (strcmp(op, "demux-large") == 0) {
        size_t l1 = 0, l2 = 0;
        uint8_t *b1 = read_file(dir, "continued.ogg", &l1);
        uint8_t *b2 = read_file(dir, "muxed.ogg", &l2);
        PktFile pf1 = load_pkts(dir, "continued.pkts");
        PktFile pf2 = load_pkts(dir, "muxed.pkts");
        ogg_sync_state oy1, oy2;
        prepare_sync(&oy1, b1, l1);
        prepare_sync(&oy2, b2, l2);
        free(b1); free(b2);

        DemuxOut d1, d2;
        demux_out_init(&d1, pf1.payload_len + pf1.pkt_count * 8u + 64u);
        demux_out_init(&d2, pf2.payload_len + pf2.pkt_count * 8u + 64u);
        uint64_t passes = is_profile ? 48u : 1u;
        uint64_t ns = 0;
        size_t pages = 0;
        for (uint64_t p = 0; p < passes; p++) {
            rewind_sync(&oy1, l1);
            rewind_sync(&oy2, l2);
            ogg_stream_state os1;
            ogg_stream_init(&os1, (int)pf1.serials[0]);
            ogg_stream_state os2[4];
            for (int s = 0; s < 4; s++) ogg_stream_init(&os2[s], (int)pf2.serials[s]);
            d1.len = 0; d1.pkt_count = 0;
            d2.len = 0; d2.pkt_count = 0;
            perf_ctl(fifo_dir, "enable\n");
            uint64_t t0 = mono_ns();
            size_t p1 = demux_stream_into(&oy1, l1, 1, pf1.serials, &os1, &d1);
            size_t p2 = demux_stream_into(&oy2, l2, 4, pf2.serials, os2, &d2);
            ns += mono_ns() - t0;
            perf_ctl(fifo_dir, "disable\n");
            pages = p1 + p2;
            ogg_stream_clear(&os1);
            for (int s = 0; s < 4; s++) ogg_stream_clear(&os2[s]);
        }
        verify_demux_matches_pkts("continued", &pf1, &d1);
        verify_demux_matches_pkts("muxed", &pf2, &d2);
        Sha256 ds;
        sha256_init(&ds);
        sha256_update(&ds, d1.data, d1.len);
        sha256_update(&ds, d2.data, d2.len);
        char sha[65];
        sha256_hex(&ds, sha);
        printf(
            "{\"op\":\"demux-large\",\"pages\":%" PRIu64 ",\"bytes\":%" PRIu64 ",\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
            (uint64_t)pages * passes,
            (uint64_t)(l1 + l2) * passes,
            sha,
            ns
        );
        free(d1.data); free(d2.data);
        free_pkts(&pf1); free_pkts(&pf2);
        ogg_sync_clear(&oy1); ogg_sync_clear(&oy2);
        return 0;
    }

    if (strcmp(op, "mux") == 0) {
        size_t e0 = 0, e1 = 0, e2 = 0;
        uint8_t *exp0 = read_file(dir, "small.ogg", &e0);
        uint8_t *exp1 = read_file(dir, "continued.ogg", &e1);
        uint8_t *exp2 = read_file(dir, "muxed.ogg", &e2);
        PktFile pf0 = load_pkts(dir, "small.pkts");
        PktFile pf1 = load_pkts(dir, "continued.pkts");
        PktFile pf2 = load_pkts(dir, "muxed.pkts");

        uint8_t *out0 = (uint8_t *)malloc(e0 + 65536u);
        uint8_t *out1 = (uint8_t *)malloc(e1 + 65536u);
        uint8_t *out2 = (uint8_t *)malloc(e2 + 65536u);
        uint64_t passes = is_profile ? 32u : 1u;
        uint64_t ns = 0;
        size_t pages = 0;
        size_t len0 = 0, len1 = 0, len2 = 0;
        for (uint64_t p = 0; p < passes; p++) {
            ogg_stream_state os0, os1, os2[4];
            ogg_stream_init(&os0, (int)pf0.serials[0]);
            ogg_stream_init(&os1, (int)pf1.serials[0]);
            for (int s = 0; s < 4; s++) ogg_stream_init(&os2[s], (int)pf2.serials[s]);
            perf_ctl(fifo_dir, "enable\n");
            uint64_t t0 = mono_ns();
            size_t p0 = mux_pkts_into(&pf0, &os0, out0, e0 + 65536u, &len0);
            size_t p1 = mux_pkts_into(&pf1, &os1, out1, e1 + 65536u, &len1);
            size_t p2 = mux_pkts_into(&pf2, os2, out2, e2 + 65536u, &len2);
            ns += mono_ns() - t0;
            perf_ctl(fifo_dir, "disable\n");
            pages = p0 + p1 + p2;
            ogg_stream_clear(&os0);
            ogg_stream_clear(&os1);
            for (int s = 0; s < 4; s++) ogg_stream_clear(&os2[s]);
        }
        if (len0 != e0 || memcmp(out0, exp0, e0) != 0
            || len1 != e1 || memcmp(out1, exp1, e1) != 0
            || len2 != e2 || memcmp(out2, exp2, e2) != 0) {
            fprintf(stderr, "mux output mismatch\n");
            exit(1);
        }
        Sha256 ms;
        sha256_init(&ms);
        sha256_update(&ms, out0, len0);
        sha256_update(&ms, out1, len1);
        sha256_update(&ms, out2, len2);
        char sha[65];
        sha256_hex(&ms, sha);
        printf(
            "{\"op\":\"mux\",\"pages\":%" PRIu64 ",\"bytes\":%" PRIu64 ",\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
            (uint64_t)pages * passes,
            (uint64_t)(len0 + len1 + len2) * passes,
            sha,
            ns
        );
        free(out0); free(out1); free(out2);
        free(exp0); free(exp1); free(exp2);
        free_pkts(&pf0); free_pkts(&pf1); free_pkts(&pf2);
        return 0;
    }

    fprintf(stderr, "unknown op: %s\n", op);
    return 2;
}
