#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Deterministic corpus generator for aws-sigv4-sign (SplitMix64 seed 0x53494734).
 * Uses only the public AWS SigV4 test-suite example credentials:
 *   AKIDEXAMPLE / wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY
 */

static uint64_t rng_state = 0x53494734ULL;

static uint64_t next_u64(void) {
    uint64_t z = (rng_state += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
}

static uint32_t next_range(uint32_t lo, uint32_t hi) {
    return lo + (uint32_t)(next_u64() % (uint64_t)(hi - lo + 1));
}

typedef struct {
    uint8_t *data;
    size_t len;
    size_t cap;
} Buf;

static void buf_reserve(Buf *b, size_t extra) {
    if (b->len + extra <= b->cap) return;
    size_t ncap = b->cap ? b->cap : 4096;
    while (ncap < b->len + extra) ncap *= 2;
    uint8_t *p = (uint8_t *)realloc(b->data, ncap);
    if (!p) {
        fprintf(stderr, "oom\n");
        exit(1);
    }
    b->data = p;
    b->cap = ncap;
}

static void put_u8(Buf *b, uint8_t v) {
    buf_reserve(b, 1);
    b->data[b->len++] = v;
}

static void put_u16(Buf *b, uint16_t v) {
    buf_reserve(b, 2);
    b->data[b->len++] = (uint8_t)(v & 0xff);
    b->data[b->len++] = (uint8_t)((v >> 8) & 0xff);
}

static void put_u32(Buf *b, uint32_t v) {
    buf_reserve(b, 4);
    b->data[b->len++] = (uint8_t)(v & 0xff);
    b->data[b->len++] = (uint8_t)((v >> 8) & 0xff);
    b->data[b->len++] = (uint8_t)((v >> 16) & 0xff);
    b->data[b->len++] = (uint8_t)((v >> 24) & 0xff);
}

static void put_u64(Buf *b, uint64_t v) {
    put_u32(b, (uint32_t)(v & 0xffffffffULL));
    put_u32(b, (uint32_t)(v >> 32));
}

static void put_bytes(Buf *b, const void *src, size_t n) {
    buf_reserve(b, n);
    if (n) memcpy(b->data + b->len, src, n);
    b->len += n;
}

static void put_str(Buf *b, const char *s) {
    size_t n = strlen(s);
    if (n > 65535) {
        fprintf(stderr, "string too long\n");
        exit(1);
    }
    put_u16(b, (uint16_t)n);
    put_bytes(b, s, n);
}

typedef struct {
    char name[64];
    char value[768];
} Header;

typedef struct {
    uint64_t timestamp_ms;
    uint64_t expires;
    uint8_t payload_mode; /* 0=Sha256, 1=Tls(UNSIGNED-PAYLOAD), 2=Plaintext(UNSIGNED-PAYLOAD+checksum) */
    uint8_t flags;        /* bit0=unsorted, bit1=expect_valid(verify), bit2=add_content_sha256_header */
    uint8_t payload_sha256[32];
    char method[16];
    char origin[128];
    char uri[1200];
    char query[2400];
    char region[32];
    char service[32];
    char access_key[32];
    char secret_key[64];
    char token[192];
    uint16_t header_count;
    Header headers[28];
} Req;

static const uint8_t EMPTY_SHA256[32] = {
    0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14,
    0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f, 0xb9, 0x24,
    0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c,
    0xa4, 0x95, 0x99, 0x1b, 0x78, 0x52, 0xb8, 0x55
};

static const char *ACCESS_KEY = "AKIDEXAMPLE";
static const char *SECRET_KEY = "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY";
static const char *REGIONS[] = {"us-east-1", "us-west-2", "eu-west-1", "ap-northeast-1"};
static const char *HOSTS[] = {
    "media-archive.s3.us-east-1.amazonaws.com",
    "logs-prod-01.s3.us-west-2.amazonaws.com",
    "eu-data-lake.s3.eu-west-1.amazonaws.com",
    "ap-backup-77.s3.ap-northeast-1.amazonaws.com"
};

/* Base timestamp: 2026-12-29T04:15:30Z (well outside the 15-min UTC midnight grace window) */
static const uint64_t BASE_TS_MS = 1798517730000ULL;
static const uint64_t DAY_MS = 86400000ULL;

static void fill_sha256(uint8_t out[32], int empty) {
    if (empty) {
        memcpy(out, EMPTY_SHA256, 32);
        return;
    }
    for (int i = 0; i < 4; i++) {
        uint64_t v = next_u64();
        memcpy(out + i * 8, &v, 8);
    }
}

static void mix_case(char *dst, const char *src, uint32_t mask) {
    size_t n = strlen(src);
    for (size_t i = 0; i < n; i++) {
        char c = src[i];
        if (c >= 'a' && c <= 'z' && ((mask >> (i & 31)) & 1u)) {
            c = (char)(c - 'a' + 'A');
        }
        dst[i] = c;
    }
    dst[n] = '\0';
}

static void make_untidy_value(char *dst, size_t cap, uint32_t idx, int long_val) {
    static const char *TOKENS[] = {
        "application/octet-stream", "gzip", "max-age=3600", "public-read",
        "AES256", "STANDARD_IA", "bytes=0-65535", "attachment",
        "en-US", "no-cache", "bucket-owner-full-control", "sha256-digest",
        "chunk-42", "region-primary", "tenant-alpha", "etag-v3"
    };
    size_t pos = 0;
    uint32_t lead = next_range(0, 3);
    for (uint32_t i = 0; i < lead && pos + 1 < cap; i++) {
        dst[pos++] = (i & 1) ? '\t' : ' ';
    }
    int words = long_val ? (int)next_range(12, 28) : (int)next_range(2, 5);
    for (int w = 0; w < words; w++) {
        if (w > 0) {
            uint32_t sp = next_range(1, 4);
            for (uint32_t s = 0; s < sp && pos + 1 < cap; s++) {
                dst[pos++] = (s == 1 && (next_u64() & 1)) ? '\t' : ' ';
            }
        }
        const char *tok = TOKENS[(idx + (uint32_t)w + (uint32_t)(next_u64() & 15)) & 15];
        char piece[64];
        snprintf(piece, sizeof(piece), "%s-%u", tok, (unsigned)(next_u64() % 1000));
        size_t plen = strlen(piece);
        if (pos + plen + 8 >= cap) break;
        memcpy(dst + pos, piece, plen);
        pos += plen;
    }
    uint32_t trail = next_range(0, 3);
    for (uint32_t i = 0; i < trail && pos + 1 < cap; i++) {
        dst[pos++] = (i & 1) ? ' ' : '\t';
    }
    dst[pos] = '\0';
}

/* Strictly sorted candidate header pool (excluding x-amz-date, x-amz-content-sha256,
 * x-amz-security-token, authorization, and aws-c-auth skipped headers). */
static const char *HEADER_POOL[] = {
    "accept",
    "accept-encoding",
    "accept-language",
    "cache-control",
    "content-disposition",
    "content-encoding",
    "content-language",
    "content-length",
    "content-md5",
    "content-type",
    "host",
    "if-match",
    "if-modified-since",
    "if-none-match",
    "range",
    "x-amz-acl",
    "x-amz-checksum-crc32c",
    "x-amz-copy-source",
    "x-amz-grant-read",
    "x-amz-meta-author",
    "x-amz-meta-build",
    "x-amz-meta-digest",
    "x-amz-meta-env",
    "x-amz-meta-trace",
    "x-amz-request-payer",
    "x-amz-server-side-encryption",
    "x-amz-storage-class",
    "x-amz-tagging"
};
static const size_t HEADER_POOL_LEN = sizeof(HEADER_POOL) / sizeof(HEADER_POOL[0]);

static void write_req(Buf *b, const Req *r) {
    put_u64(b, r->timestamp_ms);
    put_u64(b, r->expires);
    put_u8(b, r->payload_mode);
    put_u8(b, r->flags);
    put_bytes(b, r->payload_sha256, 32);
    put_str(b, r->method);
    put_str(b, r->origin);
    put_str(b, r->uri);
    put_str(b, r->query);
    put_str(b, r->region);
    put_str(b, r->service);
    put_str(b, r->access_key);
    put_str(b, r->secret_key);
    put_str(b, r->token);
    put_u16(b, r->header_count);
    for (uint16_t i = 0; i < r->header_count; i++) {
        put_str(b, r->headers[i].name);
        put_str(b, r->headers[i].value);
    }
}

static void write_pack(const char *dir, const char *name, uint32_t kind, const Req *reqs, uint32_t count) {
    Buf b = {0};
    put_bytes(&b, "SIG4PACK", 8);
    put_u32(&b, 1);
    put_u32(&b, kind);
    put_u32(&b, count);
    for (uint32_t i = 0; i < count; i++) {
        write_req(&b, &reqs[i]);
    }
    char path[512];
    snprintf(path, sizeof(path), "%s/%s", dir, name);
    FILE *f = fopen(path, "wb");
    if (!f) {
        perror(path);
        exit(1);
    }
    if (fwrite(b.data, 1, b.len, f) != b.len) {
        perror("fwrite");
        exit(1);
    }
    fclose(f);
    free(b.data);
}

static void init_base_req(Req *r, uint32_t idx, int rotate_day) {
    memset(r, 0, sizeof(*r));
    uint32_t reg_i = rotate_day ? (idx & 3) : 0;
    r->timestamp_ms = BASE_TS_MS + (rotate_day ? (uint64_t)(idx % 30) * DAY_MS : 0) + (uint64_t)idx * 1000ULL;
    r->expires = 900;
    r->payload_mode = 0;
    r->flags = 4; /* add x-amz-content-sha256 */
    fill_sha256(r->payload_sha256, 1);
    strcpy(r->method, "GET");
    snprintf(r->origin, sizeof(r->origin), "https://%s", HOSTS[reg_i]);
    strcpy(r->region, REGIONS[reg_i]);
    strcpy(r->service, "s3");
    strcpy(r->access_key, ACCESS_KEY);
    strcpy(r->secret_key, SECRET_KEY);
}

/* 1. Small S3 GET: 5 total signed headers (3 in pack + x-amz-content-sha256 + x-amz-date). */
static void gen_s3_get(const char *dir) {
    const uint32_t N = 256;
    Req *reqs = (Req *)calloc(N, sizeof(Req));
    for (uint32_t i = 0; i < N; i++) {
        Req *r = &reqs[i];
        init_base_req(r, i, 0);
        snprintf(r->uri, sizeof(r->uri), "/bucket-%02u/objects/2026/12/item-%05u.bin", i & 15, i);
        r->header_count = 3;
        strcpy(r->headers[0].name, "accept");
        strcpy(r->headers[0].value, "application/octet-stream");
        strcpy(r->headers[1].name, "host");
        strcpy(r->headers[1].value, HOSTS[0]);
        strcpy(r->headers[2].name, "range");
        snprintf(r->headers[2].value, sizeof(r->headers[2].value), "bytes=%u-%u", i * 4096, i * 4096 + 4095);
    }
    write_pack(dir, "s3-get.pack", 0, reqs, N);
    free(reqs);
}

/* 2 & 3. PUT with 8..24 mixed-case headers with untidy spaces, sorted vs unsorted. */
static void gen_put_headers(const char *dir, int unsorted) {
    const uint32_t N = 256;
    Req *reqs = (Req *)calloc(N, sizeof(Req));
    for (uint32_t i = 0; i < N; i++) {
        Req *r = &reqs[i];
        init_base_req(r, i, 0);
        strcpy(r->method, "PUT");
        if (unsorted) r->flags |= 1;
        /* Pick 6..22 headers from pool (including host) so total with x-amz-content-sha256 + x-amz-date is 8..24 */
        uint32_t total = next_range(6, 22);
        int chosen[32] = {0};
        chosen[10] = 1; /* host */
        uint32_t picked = 1;
        if ((i & 3) == 0) {
            r->payload_mode = 2; /* Plaintext -> UNSIGNED-PAYLOAD + crc32c */
            chosen[16] = 1; /* x-amz-checksum-crc32c */
            picked++;
        } else {
            r->payload_mode = 0;
            fill_sha256(r->payload_sha256, 0);
        }
        while (picked < total) {
            uint32_t k = next_range(0, (uint32_t)(HEADER_POOL_LEN - 1));
            if (!chosen[k]) {
                chosen[k] = 1;
                picked++;
            }
        }
        snprintf(r->uri, sizeof(r->uri), "/uploads/tenant-%02u/part-%05u.parquet", i & 31, i);
        uint16_t hc = 0;
        for (size_t k = 0; k < HEADER_POOL_LEN; k++) {
            if (!chosen[k]) continue;
            uint32_t cmask = (uint32_t)next_u64();
            mix_case(r->headers[hc].name, HEADER_POOL[k], cmask);
            if (k == 10) {
                snprintf(r->headers[hc].value, sizeof(r->headers[hc].value), "  %s  ", HOSTS[0]);
            } else if (k == 16) {
                snprintf(r->headers[hc].value, sizeof(r->headers[hc].value), " AAAA%02u== ", i & 63);
            } else {
                make_untidy_value(r->headers[hc].value, sizeof(r->headers[hc].value), i + (uint32_t)k, 0);
            }
            hc++;
        }
        if (unsorted) {
            for (int a = (int)hc - 1; a > 0; a--) {
                int b = (int)(next_u64() % (uint64_t)(a + 1));
                Header tmp = r->headers[a];
                r->headers[a] = r->headers[b];
                r->headers[b] = tmp;
            }
        }
        r->header_count = hc;
    }
    write_pack(dir, unsorted ? "put-unsorted.pack" : "put-sorted.pack", 0, reqs, N);
    free(reqs);
}

typedef struct {
    char key[48];
    char val[80];
} QPair;

static int cmp_qpair(const void *pa, const void *pb) {
    const QPair *a = (const QPair *)pa;
    const QPair *b = (const QPair *)pb;
    int c = strcmp(a->key, b->key);
    if (c != 0) return c;
    return strcmp(a->val, b->val);
}

/* 4 & 5. ListObjectsV2 with 10..32 query parameters, sorted vs unsorted + duplicate keys. */
static void gen_list_query(const char *dir, int unsorted) {
    static const char *QKEYS[] = {
        "continuation-token", "delimiter", "encoding-type", "fetch-owner",
        "filter", "list-type", "max-keys", "prefix",
        "start-after", "tag", "version-id-marker", "x-id"
    };
    const uint32_t N = 256;
    Req *reqs = (Req *)calloc(N, sizeof(Req));
    for (uint32_t i = 0; i < N; i++) {
        Req *r = &reqs[i];
        init_base_req(r, i, 0);
        snprintf(r->uri, sizeof(r->uri), "/bucket-%02u/", i & 15);
        uint32_t nq = next_range(10, 32);
        QPair pairs[36];
        for (uint32_t j = 0; j < nq; j++) {
            if (j < 6) {
                /* Deliberate duplicate keys ("filter" and "tag") to stress secondary value sort */
                strcpy(pairs[j].key, (j & 1) ? "tag" : "filter");
                snprintf(pairs[j].val, sizeof(pairs[j].val), "v%02u%%2F%03u%%20caf%%C3%%A9",
                         (unsigned)(next_u64() % 20), (unsigned)((i + j * 7) % 1000));
            } else {
                const char *base = QKEYS[j % (sizeof(QKEYS) / sizeof(QKEYS[0]))];
                if (j >= 12) {
                    snprintf(pairs[j].key, sizeof(pairs[j].key), "%s-%02u", base, j);
                } else {
                    strcpy(pairs[j].key, base);
                }
                if ((j & 3) == 0) {
                    snprintf(pairs[j].val, sizeof(pairs[j].val), "dir%%2Fsub-%02u%%2Fobj-%04u", j, i);
                } else if ((j & 3) == 1) {
                    pairs[j].val[0] = '\0'; /* empty value */
                } else {
                    snprintf(pairs[j].val, sizeof(pairs[j].val), "val_%u_%u", i, j);
                }
            }
        }
        if (!unsorted) {
            qsort(pairs, nq, sizeof(QPair), cmp_qpair);
        } else {
            for (int a = (int)nq - 1; a > 0; a--) {
                int b = (int)(next_u64() % (uint64_t)(a + 1));
                QPair tmp = pairs[a];
                pairs[a] = pairs[b];
                pairs[b] = tmp;
            }
        }
        size_t qpos = 0;
        for (uint32_t j = 0; j < nq; j++) {
            int n = snprintf(r->query + qpos, sizeof(r->query) - qpos, "%s%s=%s",
                             j ? "&" : "", pairs[j].key, pairs[j].val);
            qpos += (size_t)n;
        }
        r->header_count = 3;
        strcpy(r->headers[0].name, "accept");
        strcpy(r->headers[0].value, "application/xml");
        strcpy(r->headers[1].name, "host");
        strcpy(r->headers[1].value, HOSTS[0]);
        strcpy(r->headers[2].name, "x-amz-request-payer");
        strcpy(r->headers[2].value, "requester");
    }
    write_pack(dir, unsorted ? "list-query-unsorted.pack" : "list-query-sorted.pack", 0, reqs, N);
    free(reqs);
}

/* 6. Long already-encoded path and long header values. */
static void gen_long_path_headers(const char *dir) {
    const uint32_t N = 128;
    Req *reqs = (Req *)calloc(N, sizeof(Req));
    for (uint32_t i = 0; i < N; i++) {
        Req *r = &reqs[i];
        init_base_req(r, i, 0);
        strcpy(r->method, (i & 1) ? "PUT" : "GET");
        fill_sha256(r->payload_sha256, !(i & 1));
        size_t pos = 0;
        pos += (size_t)snprintf(r->uri + pos, sizeof(r->uri) - pos, "/archive-%02u", i & 15);
        int segs = (int)next_range(12, 26);
        for (int s = 0; s < segs && pos + 64 < sizeof(r->uri); s++) {
            pos += (size_t)snprintf(r->uri + pos, sizeof(r->uri) - pos,
                                    "/seg-%02d-caf%%C3%%A9-item%%20%04u", s, (i * 13 + (uint32_t)s) % 10000);
        }
        /* 10 sorted headers from pool (+ x-amz-content-sha256 + x-amz-date = 12) with long values */
        static const size_t IDX[] = {0, 3, 4, 9, 10, 15, 19, 20, 21, 27};
        r->header_count = 10;
        for (size_t k = 0; k < 10; k++) {
            strcpy(r->headers[k].name, HEADER_POOL[IDX[k]]);
            if (IDX[k] == 10) {
                strcpy(r->headers[k].value, HOSTS[0]);
            } else if ((k & 1) == 0) {
                /* Clean long value (no double spaces) */
                size_t vp = 0;
                for (int w = 0; w < 18 && vp + 24 < sizeof(r->headers[k].value); w++) {
                    vp += (size_t)snprintf(r->headers[k].value + vp, sizeof(r->headers[k].value) - vp,
                                           "%sseg%02d-val%04u", w ? " " : "", w, (i + (uint32_t)k + (uint32_t)w) % 9999);
                }
            } else {
                /* Untidy long value */
                make_untidy_value(r->headers[k].value, sizeof(r->headers[k].value), i + (uint32_t)k, 1);
            }
        }
    }
    write_pack(dir, "long-path-headers.pack", 0, reqs, N);
    free(reqs);
}

/* 7. Cold key derivation + full Authorization signing (rotating days & regions, mix of GET/PUT + session token). */
static void gen_sign_cold(const char *dir) {
    const uint32_t N = 256;
    Req *reqs = (Req *)calloc(N, sizeof(Req));
    for (uint32_t i = 0; i < N; i++) {
        Req *r = &reqs[i];
        init_base_req(r, i, 1);
        uint32_t reg_i = i & 3;
        strcpy(r->method, (i & 1) ? "PUT" : "GET");
        fill_sha256(r->payload_sha256, !(i & 1));
        snprintf(r->uri, sizeof(r->uri), "/cold-bucket-%02u/data/obj-%05u.dat", i & 15, i);
        if ((i & 3) == 1) {
            snprintf(r->query, sizeof(r->query), "partNumber=%u&uploadId=up-%05u", (i % 10) + 1, i);
        }
        if (i & 1) {
            snprintf(r->token, sizeof(r->token),
                     "IQoJb3JpZ2luX2VjEC0aCXVzLWVhc3QtMSJHMEUCIQD%06u/Example+Token==", i);
        }
        r->header_count = 4;
        strcpy(r->headers[0].name, "content-type");
        strcpy(r->headers[0].value, (i & 1) ? "application/octet-stream" : "text/plain");
        strcpy(r->headers[1].name, "host");
        strcpy(r->headers[1].value, HOSTS[reg_i]);
        strcpy(r->headers[2].name, "x-amz-meta-id");
        snprintf(r->headers[2].value, sizeof(r->headers[2].value), "req-%05u", i);
        strcpy(r->headers[3].name, "x-amz-storage-class");
        strcpy(r->headers[3].value, "STANDARD");
    }
    write_pack(dir, "sign-cold.pack", 0, reqs, N);
    free(reqs);
}

/* 8. Presigned GET and PUT with session token (cold key derivation on both sides). */
static void gen_presign_cold(const char *dir) {
    const uint32_t N = 256;
    Req *reqs = (Req *)calloc(N, sizeof(Req));
    for (uint32_t i = 0; i < N; i++) {
        Req *r = &reqs[i];
        init_base_req(r, i, 1);
        r->payload_mode = 1; /* Tls -> UNSIGNED-PAYLOAD */
        r->flags = 0;        /* no x-amz-content-sha256 header in presign */
        strcpy(r->method, (i & 1) ? "PUT" : "GET");
        r->expires = (i & 1) ? 3600 : 900;
        snprintf(r->uri, sizeof(r->uri), "/shared-%02u/reports/2026/file-%05u.csv", i & 15, i);
        if ((i & 3) == 1) {
            snprintf(r->query, sizeof(r->query), "partNumber=%u&uploadId=mp-%05u", (i % 8) + 1, i);
        } else if ((i & 3) == 2) {
            snprintf(r->query, sizeof(r->query), "response-content-type=text%%2Fcsv&versionId=v%05u", i);
        }
        snprintf(r->token, sizeof(r->token),
                 "FwoGZXIvYXdzEBYaDExampleToken%05u+Plus/Slash=Eq", i);
        /* Additional lowercase strictly sorted headers (WITHOUT host: presign adds host from origin) */
        if (i & 1) {
            r->header_count = 2;
            strcpy(r->headers[0].name, "content-type");
            strcpy(r->headers[0].value, "text/csv");
            strcpy(r->headers[1].name, "x-amz-checksum-crc32c");
            snprintf(r->headers[1].value, sizeof(r->headers[1].value), "AAAA%02u==", i & 63);
        } else {
            r->header_count = 1;
            strcpy(r->headers[0].name, "x-amz-meta-owner");
            snprintf(r->headers[0].value, sizeof(r->headers[0].value), "user-%03u", i & 255);
        }
    }
    write_pack(dir, "presign-cold.pack", 1, reqs, N);
    free(reqs);
}

/* 9. Cached-key signing pack (same UTC day, mix of header GET/PUT and presigned GET/PUT). */
static void gen_sign_cached(const char *dir) {
    const uint32_t N = 256;
    Req *reqs = (Req *)calloc(N, sizeof(Req));
    for (uint32_t i = 0; i < N; i++) {
        Req *r = &reqs[i];
        init_base_req(r, i, 0); /* same UTC day & region us-east-1 */
        strcpy(r->method, (i & 1) ? "PUT" : "GET");
        fill_sha256(r->payload_sha256, !(i & 1));
        snprintf(r->uri, sizeof(r->uri), "/cached-%02u/items/k-%05u.bin", i & 15, i);
        r->header_count = 3;
        strcpy(r->headers[0].name, "content-type");
        strcpy(r->headers[0].value, "application/octet-stream");
        strcpy(r->headers[1].name, "host");
        strcpy(r->headers[1].value, HOSTS[0]);
        strcpy(r->headers[2].name, "x-amz-meta-seq");
        snprintf(r->headers[2].value, sizeof(r->headers[2].value), "%05u", i);
    }
    write_pack(dir, "sign-cached.pack", 0, reqs, N);
    free(reqs);
}

/* 10. Verify pack (256 cases: half valid, half tampered: sig, scope, date, missing signed header). */
static void gen_verify(const char *dir) {
    const uint32_t N = 256;
    Req *reqs = (Req *)calloc(N, sizeof(Req));
    for (uint32_t i = 0; i < N; i++) {
        Req *r = &reqs[i];
        init_base_req(r, i, 0);
        strcpy(r->method, (i & 1) ? "PUT" : "GET");
        /* bit 1 = expect_valid (even indices valid, odd indices tampered by driver according to i%8) */
        r->flags = (uint8_t)(4 | (((i & 1) == 0) ? 2 : 0));
        snprintf(r->uri, sizeof(r->uri), "/verify-%02u/doc-%05u.txt", i & 15, i);
        if ((i & 3) == 2) {
            snprintf(r->query, sizeof(r->query), "b=2&a=1&k=%u", i);
        }
        r->header_count = 3;
        strcpy(r->headers[0].name, "content-type");
        strcpy(r->headers[0].value, "text/plain");
        strcpy(r->headers[1].name, "host");
        strcpy(r->headers[1].value, HOSTS[0]);
        strcpy(r->headers[2].name, "x-amz-meta-v");
        snprintf(r->headers[2].value, sizeof(r->headers[2].value), "val-%05u", i);
    }
    write_pack(dir, "verify.pack", 2, reqs, N);
    free(reqs);
}

int main(int argc, char **argv) {
    if (argc != 2) {
        fprintf(stderr, "usage: corpus <out-dir>\n");
        return 2;
    }
    const char *dir = argv[1];
    gen_s3_get(dir);
    gen_put_headers(dir, 0);
    gen_put_headers(dir, 1);
    gen_list_query(dir, 0);
    gen_list_query(dir, 1);
    gen_long_path_headers(dir);
    gen_sign_cold(dir);
    gen_presign_cold(dir);
    gen_sign_cached(dir);
    gen_verify(dir);
    return 0;
}
