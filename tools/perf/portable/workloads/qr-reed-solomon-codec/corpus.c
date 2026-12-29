#include "corpus.h"
#include "qrcodegen.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t splitmix64(uint64_t *state) {
    uint64_t z = (*state += 0x9E3779B97F4A7C15ULL);
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ULL;
    z = (z ^ (z >> 27)) * 0x94D049BB133111EBULL;
    return z ^ (z >> 31);
}

static const uint8_t ECC_PER_BLOCK[4][40] = {
    { 7,10,15,20,26,18,20,24,30,18,20,24,26,30,22,24,28,30,28,28,
     28,28,30,30,26,28,30,30,30,30,30,30,30,30,30,30,30,30,30,30},
    {10,16,26,18,24,16,18,22,22,26,30,22,22,24,24,28,28,26,26,26,
     26,28,28,28,28,28,28,28,28,28,28,28,28,28,28,28,28,28,28,28},
    {13,22,18,26,18,24,18,22,20,24,28,26,24,20,30,24,28,28,26,30,
     28,30,30,30,30,28,30,30,30,30,30,30,30,30,30,30,30,30,30,30},
    {17,28,22,16,22,28,26,26,24,28,24,28,22,24,24,30,28,28,26,28,
     30,24,30,30,30,30,30,30,30,30,30,30,30,30,30,30,30,30,30,30},
};

static const uint8_t BLOCK_COUNT[4][40] = {
    { 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8,
      8, 9, 9,10,12,12,12,13,14,15,16,17,18,19,19,20,21,22,24,25},
    { 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9,10,10,11,13,14,16,
     17,17,18,20,21,23,25,26,28,29,31,33,35,37,38,40,43,45,47,49},
    { 1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8,10,12,16,12,17,16,18,21,20,
     23,23,25,27,29,34,34,35,38,40,43,45,48,51,53,56,59,62,65,68},
    { 1, 1, 2, 4, 4, 4, 5, 6, 8, 8,11,11,16,16,18,16,19,21,25,25,
     25,34,30,32,35,37,40,42,45,48,51,54,57,60,63,66,70,74,77,81},
};

static int data_codewords_for(int version, int level) {
    int v = version;
    int modules = (16 * v + 128) * v + 64;
    if (v >= 2) {
        int marks = v / 7 + 2;
        modules -= (25 * marks - 10) * marks - 55;
        if (v >= 7)
            modules -= 36;
    }
    return modules / 8 - (int)ECC_PER_BLOCK[level][v - 1] * (int)BLOCK_COUNT[level][v - 1];
}

static int header_bits_for(int mode, int version) {
    int band = (version + 7) / 17;
    static const int tbl[3][3] = {
        {12, 20, 20}, /* Byte */
        {13, 15, 17}, /* Alphanumeric */
        {14, 16, 18}, /* Numeric */
    };
    return tbl[mode][band];
}

static int max_chars_for(int mode, int version, int level) {
    int avail = data_codewords_for(version, level) * 8 - header_bits_for(mode, version);
    if (avail < 0)
        return 0;
    if (mode == 0)
        return avail / 8;
    if (mode == 1)
        return (avail / 11) * 2 + ((avail % 11) >= 6 ? 1 : 0);
    int rem = avail % 10;
    return (avail / 10) * 3 + (rem >= 7 ? 2 : (rem >= 4 ? 1 : 0));
}

static bool is_digit_byte(uint8_t c) {
    return c >= '0' && c <= '9';
}

static bool is_alnum_byte(uint8_t c) {
    if (is_digit_byte(c) || (c >= 'A' && c <= 'Z'))
        return true;
    switch (c) {
        case ' ': case '$': case '%': case '*': case '+':
        case '-': case '.': case '/': case ':':
            return true;
        default:
            return false;
    }
}

/* Exact port of hirsel.ai/qr segments.hirsel split() to guarantee single-segment parity
 * between qr.encode_text/encode_bytes and qrcodegen_encodeText/qrcodegen_encodeBinary. */
static int dp_segment_mode_if_single(const uint8_t *buf, size_t n, int version) {
    if (n == 0)
        return 0;
    uint64_t heads[3];
    for (int m = 0; m < 3; m++)
        heads[m] = (uint64_t)header_bits_for(m, version) * 6ULL;
    uint64_t costs[3] = {heads[0], heads[1], heads[2]};
    uint8_t *chosen = (uint8_t *)malloc(n * 3);
    if (!chosen) {
        fprintf(stderr, "oom in dp_segment_mode_if_single\n");
        exit(1);
    }
    for (size_t back = 0; back < n; back++) {
        size_t i = n - 1 - back;
        uint8_t c = buf[i];
        uint64_t left[3] = {0, 0, 0};
        for (int m = 0; m < 3; m++) {
            uint64_t own;
            if (m == 0) {
                own = 48;
            } else if (m == 1) {
                if (!is_alnum_byte(c))
                    continue;
                own = 33;
            } else {
                if (!is_digit_byte(c))
                    continue;
                own = 20;
            }
            uint64_t whole = costs[m] + own;
            for (int before = 0; before < 3; before++) {
                uint64_t cost = (before == m) ? whole : ((whole + 5ULL) / 6ULL * 6ULL + heads[before]);
                if (m == 0 || cost < left[before]) {
                    left[before] = cost;
                    chosen[i * 3 + (size_t)before] = (uint8_t)m;
                }
            }
        }
        costs[0] = left[0];
        costs[1] = left[1];
        costs[2] = left[2];
    }
    int mode = 0;
    for (int m = 1; m < 3; m++) {
        if (costs[m] < costs[mode])
            mode = m;
    }
    bool single = true;
    for (size_t i = 1; i < n; i++) {
        int next = (int)chosen[i * 3 + (size_t)mode];
        if (next != mode) {
            single = false;
            break;
        }
    }
    free(chosen);
    return single ? mode : -1;
}

static bool fits_single_mode_all_bands(const uint8_t *buf, size_t n, int expected_mode) {
    return dp_segment_mode_if_single(buf, n, 1) == expected_mode &&
           dp_segment_mode_if_single(buf, n, 10) == expected_mode &&
           dp_segment_mode_if_single(buf, n, 27) == expected_mode;
}

static void fill_numeric(uint8_t *dst, size_t len, uint64_t *rng) {
    for (size_t i = 0; i < len; i++)
        dst[i] = (uint8_t)('0' + (splitmix64(rng) % 10ULL));
}

static void fill_alphanumeric(uint8_t *dst, size_t len, uint64_t *rng) {
    static const char ALNUM[] = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
    static const char NON_DIGIT[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
    size_t digit_run = 0;
    bool has_nondigit = false;
    for (size_t i = 0; i < len; i++) {
        char ch;
        if (digit_run >= 4) {
            ch = NON_DIGIT[splitmix64(rng) % (sizeof(NON_DIGIT) - 1)];
        } else {
            ch = ALNUM[splitmix64(rng) % (sizeof(ALNUM) - 1)];
        }
        if (is_digit_byte((uint8_t)ch)) {
            digit_run++;
        } else {
            digit_run = 0;
            has_nondigit = true;
        }
        dst[i] = (uint8_t)ch;
    }
    if (len > 0 && !has_nondigit)
        dst[len / 2] = 'Q';
}

/* Break any >= 3 byte alphanumeric run in UTF-8 text by substituting a lowercase letter,
 * keeping text valid UTF-8 without NULs and strictly single-segment Byte mode. */
static void enforce_byte_text(uint8_t *buf, size_t len, uint64_t *rng) {
    static const char LOWER[] = "abcdefghjkmnpqrstuvwxyz";
    size_t alnum_run = 0;
    bool has_non_alnum = false;
    for (size_t i = 0; i < len; i++) {
        if (is_alnum_byte(buf[i])) {
            alnum_run++;
            if (alnum_run >= 3) {
                buf[i] = (uint8_t)LOWER[splitmix64(rng) % (sizeof(LOWER) - 1)];
                alnum_run = 0;
                has_non_alnum = true;
            }
        } else {
            alnum_run = 0;
            has_non_alnum = true;
        }
    }
    if (len > 0 && !has_non_alnum)
        buf[0] = 'x';
}

static size_t append_str(uint8_t *dst, size_t pos, size_t cap, const char *s) {
    while (*s && pos < cap)
        dst[pos++] = (uint8_t)(*s++);
    return pos;
}

static void fill_short_url(uint8_t *dst, size_t len, uint64_t *rng) {
    static const char *HOSTS[] = {"hirsel.ai", "scan.dev", "qr.io", "pay.me", "docs.rs"};
    static const char *PATHS[] = {"/go/", "/id/", "/pay/", "/t/", "/v/"};
    static const char BODY[] = "abcdefghjkmnpqrstuvwxyz0123456789-_~";
    size_t pos = 0;
    pos = append_str(dst, pos, len, "https://");
    pos = append_str(dst, pos, len, HOSTS[splitmix64(rng) % 5]);
    pos = append_str(dst, pos, len, PATHS[splitmix64(rng) % 5]);
    while (pos < len)
        dst[pos++] = (uint8_t)BODY[splitmix64(rng) % (sizeof(BODY) - 1)];
    enforce_byte_text(dst, len, rng);
}

static void fill_utf8_json(uint8_t *dst, size_t len, uint64_t *rng) {
    static const char *UTF8_TOK[] = {
        "caf\xc3\xa9", "na\xc3\xafve", "z\xc3\xbcrich", "\xe2\x82\xac", "\xce\xa9", "r\xc3\xa9sum\xc3\xa9"
    };
    static const char CHARS[] = "abcdefghjkmnpqrstuvwxyz_,;~0123456789";
    size_t pos = 0;
    pos = append_str(dst, pos, len, "{\"id\":\"");
    while (pos + 2 < len) {
        uint64_t r = splitmix64(rng);
        if ((r & 15ULL) == 0 && pos + 14 < len) {
            pos = append_str(dst, pos, len - 2, "\",\"tag\":\"");
        } else if ((r & 7ULL) == 1 && pos + 8 < len) {
            const char *tok = UTF8_TOK[(r >> 3) % 6];
            size_t tlen = strlen(tok);
            if (pos + tlen + 2 <= len) {
                memcpy(dst + pos, tok, tlen);
                pos += tlen;
            } else {
                dst[pos++] = 'a';
            }
        } else {
            dst[pos++] = (uint8_t)CHARS[(r >> 4) % (sizeof(CHARS) - 1)];
        }
    }
    if (pos + 2 == len) {
        dst[pos++] = '"';
        dst[pos++] = '}';
    } else if (pos + 1 == len) {
        dst[pos++] = '}';
    }
    enforce_byte_text(dst, len, rng);
}

static void fill_uri_otp(uint8_t *dst, size_t len, uint64_t *rng) {
    static const char *PREFIX[] = {
        "otpauth://totp/hirsel:alice@example.org?secret=",
        "https://auth.hirsel.ai/verify?nonce=",
        "mailto:ops@hirsel.ai?subject=alert&body=",
    };
    static const char CHARS[] = "abcdefghjkmnpqrstuvwxyz234567=&_~";
    size_t pos = 0;
    pos = append_str(dst, pos, len, PREFIX[splitmix64(rng) % 3]);
    while (pos < len)
        dst[pos++] = (uint8_t)CHARS[splitmix64(rng) % (sizeof(CHARS) - 1)];
    enforce_byte_text(dst, len, rng);
}

static void fill_binary(uint8_t *dst, size_t len, uint64_t *rng) {
    size_t alnum_run = 0;
    bool has_non_alnum = false;
    for (size_t i = 0; i < len; i++) {
        uint8_t b = (uint8_t)(splitmix64(rng) & 0xFFU);
        if (is_alnum_byte(b)) {
            alnum_run++;
            if (alnum_run >= 3) {
                b |= 0x80U;
                alnum_run = 0;
                has_non_alnum = true;
            }
        } else {
            alnum_run = 0;
            has_non_alnum = true;
        }
        dst[i] = b;
    }
    if (len > 0 && !has_non_alnum)
        dst[0] = 0x00U;
}

static void write_u16_le(FILE *f, uint16_t v) {
    uint8_t b[2] = {(uint8_t)(v & 0xFFU), (uint8_t)((v >> 8) & 0xFFU)};
    if (fwrite(b, 1, 2, f) != 2) {
        perror("fwrite");
        exit(1);
    }
}

static void write_u32_le(FILE *f, uint32_t v) {
    uint8_t b[4] = {
        (uint8_t)(v & 0xFFU),
        (uint8_t)((v >> 8) & 0xFFU),
        (uint8_t)((v >> 16) & 0xFFU),
        (uint8_t)((v >> 24) & 0xFFU),
    };
    if (fwrite(b, 1, 4, f) != 4) {
        perror("fwrite");
        exit(1);
    }
}

static uint16_t read_u16_le(const uint8_t *p) {
    return (uint16_t)p[0] | ((uint16_t)p[1] << 8);
}

static uint32_t read_u32_le(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static void write_record(FILE *f, uint8_t api, uint8_t level, uint8_t min_v, uint8_t max_v,
                         uint8_t mask, uint8_t raise_level, const uint8_t *data, uint16_t len) {
    uint8_t hdr[6] = {api, level, min_v, max_v, mask, raise_level};
    if (fwrite(hdr, 1, 6, f) != 6) {
        perror("fwrite hdr");
        exit(1);
    }
    write_u16_le(f, len);
    if (len > 0 && fwrite(data, 1, len, f) != len) {
        perror("fwrite payload");
        exit(1);
    }
}

static void generate_bucket(FILE *f, uint64_t *rng, uint32_t count, int v_lo, int v_hi, int bucket_kind,
                            uint32_t *global_idx) {
    uint8_t buf[7200];
    uint8_t tmp[qrcodegen_BUFFER_LEN_MAX];
    uint8_t qr[qrcodegen_BUFFER_LEN_MAX];
    int v_span = v_hi - v_lo + 1;

    for (uint32_t i = 0; i < count; i++) {
        uint32_t idx = (*global_idx)++;
        int target_v = v_lo + (int)(i % (uint32_t)v_span);
        int level = (int)((i / (uint32_t)v_span) % 4U);
        uint8_t fixed_mask = (uint8_t)(idx & 7U);
        uint8_t raise_level = (uint8_t)((i >> 2) & 1U);

        /* Choose flavor & mode */
        int flavor;
        int mode; /* 0=Byte, 1=Alnum, 2=Numeric */
        uint8_t api;
        bool force_max = false;

        if (bucket_kind == 2 && i < 4) {
            /* Pin exact V40-L maximum capacity boundary cases! */
            target_v = 40;
            level = 0;
            raise_level = 0;
            force_max = true;
            if (i == 0) { flavor = 5; mode = 0; api = QR_API_BINARY; }       /* 2953 binary bytes */
            else if (i == 1) { flavor = 3; mode = 0; api = QR_API_TEXT; }    /* 2953 UTF-8 JSON bytes */
            else if (i == 2) { flavor = 1; mode = 1; api = QR_API_TEXT; }    /* 4296 alphanumeric chars */
            else { flavor = 0; mode = 2; api = QR_API_TEXT; }                /* 7089 numeric digits */
        } else if (bucket_kind == 0) {
            /* Small V1-V6: short URLs, numeric, alphanumeric, small binary */
            int k = (int)((i / ((uint32_t)v_span * 4U)) % 4U);
            if (k == 0) { flavor = 2; mode = 0; api = QR_API_TEXT; }         /* short URL */
            else if (k == 1) { flavor = 0; mode = 2; api = QR_API_TEXT; }    /* numeric */
            else if (k == 2) { flavor = 1; mode = 1; api = QR_API_TEXT; }    /* alphanumeric */
            else { flavor = 5; mode = 0; api = QR_API_BINARY; }              /* binary */
        } else if (bucket_kind == 1) {
            /* Medium V7-V20: UTF-8 JSON, URI/OTP, numeric/alnum, binary */
            int k = (int)(i % 5U);
            if (k == 0) { flavor = 3; mode = 0; api = QR_API_TEXT; }         /* UTF-8 JSON */
            else if (k == 1) { flavor = 4; mode = 0; api = QR_API_TEXT; }    /* URI/OTP */
            else if (k == 2) { flavor = 5; mode = 0; api = QR_API_BINARY; }  /* binary */
            else if (k == 3) { flavor = 1; mode = 1; api = QR_API_TEXT; }    /* alphanumeric */
            else { flavor = 0; mode = 2; api = QR_API_TEXT; }                /* numeric */
        } else {
            /* Large V21-V40: high-capacity binary, UTF-8 JSON/text, alnum, numeric */
            int k = (int)(i % 4U);
            if (k == 0) { flavor = 5; mode = 0; api = QR_API_BINARY; }       /* binary */
            else if (k == 1) { flavor = 3; mode = 0; api = QR_API_TEXT; }    /* UTF-8 JSON */
            else if (k == 2) { flavor = 1; mode = 1; api = QR_API_TEXT; }    /* alphanumeric */
            else { flavor = 0; mode = 2; api = QR_API_TEXT; }                /* numeric */
        }

        int hi_len = max_chars_for(mode, target_v, level);
        int lo_len = (target_v == 1) ? 1 : (max_chars_for(mode, target_v - 1, level) + 1);
        if (lo_len > hi_len)
            lo_len = hi_len;
        size_t len;
        if (force_max) {
            len = (size_t)hi_len;
        } else if (bucket_kind == 0 && i == 0) {
            /* Include one empty payload in V1! */
            len = 0;
            mode = 0;
            api = QR_API_TEXT;
        } else {
            len = (size_t)(lo_len + (int)(splitmix64(rng) % (uint64_t)(hi_len - lo_len + 1)));
        }

        if (len > 0) {
            switch (flavor) {
                case 0: fill_numeric(buf, len, rng); break;
                case 1: fill_alphanumeric(buf, len, rng); break;
                case 2: fill_short_url(buf, len, rng); break;
                case 3: fill_utf8_json(buf, len, rng); break;
                case 4: fill_uri_otp(buf, len, rng); break;
                default: fill_binary(buf, len, rng); break;
            }
        }
        buf[len] = '\0';

        /* Verify single-segment parity across all count-bit bands */
        if (len > 0 && !fits_single_mode_all_bands(buf, len, mode)) {
            fprintf(stderr, "corpus generator violated single-segment parity at idx=%u mode=%d len=%zu\n",
                    idx, mode, len);
            exit(1);
        }

        /* Sanity-verify with qrcodegen (fast fixed mask) that version lands in [v_lo, v_hi] */
        bool ok;
        if (api == QR_API_TEXT) {
            ok = qrcodegen_encodeText((const char *)buf, tmp, qr, (enum qrcodegen_Ecc)level,
                                      1, 40, qrcodegen_Mask_0, raise_level != 0);
        } else {
            memcpy(tmp, buf, len);
            ok = qrcodegen_encodeBinary(tmp, len, qr, (enum qrcodegen_Ecc)level,
                                        1, 40, qrcodegen_Mask_0, raise_level != 0);
        }
        if (!ok) {
            fprintf(stderr, "qrcodegen failed on generated case idx=%u v=%d l=%d len=%zu\n",
                    idx, target_v, level, len);
            exit(1);
        }
        int got_v = (qrcodegen_getSize(qr) - 17) / 4;
        if (got_v < v_lo || got_v > v_hi) {
            fprintf(stderr, "version out of bucket at idx=%u: got=%d want=[%d,%d]\n",
                    idx, got_v, v_lo, v_hi);
            exit(1);
        }

        write_record(f, api, (uint8_t)level, 1, 40, fixed_mask, raise_level, buf, (uint16_t)len);
    }
}

void qr_generate_corpus(const char *dir) {
    char path[1024];
    uint64_t rng = QR_CORPUS_SEED;

    snprintf(path, sizeof(path), "%s/corpus.bin", dir);
    FILE *f = fopen(path, "wb");
    if (!f) {
        perror("fopen corpus.bin");
        exit(1);
    }
    write_u32_le(f, QR_CORPUS_MAGIC);
    write_u32_le(f, QR_SMALL_COUNT);
    write_u32_le(f, QR_MEDIUM_COUNT);
    write_u32_le(f, QR_LARGE_COUNT);

    uint32_t global_idx = 0;
    generate_bucket(f, &rng, QR_SMALL_COUNT, 1, 6, 0, &global_idx);
    generate_bucket(f, &rng, QR_MEDIUM_COUNT, 7, 20, 1, &global_idx);
    generate_bucket(f, &rng, QR_LARGE_COUNT, 21, 40, 2, &global_idx);
    if (fclose(f) != 0) {
        perror("fclose corpus.bin");
        exit(1);
    }

    /* Generate 64 deterministic negative cases */
    snprintf(path, sizeof(path), "%s/negative.bin", dir);
    FILE *nf = fopen(path, "wb");
    if (!nf) {
        perror("fopen negative.bin");
        exit(1);
    }
    write_u32_le(nf, QR_NEGATIVE_MAGIC);
    write_u32_le(nf, QR_NEGATIVE_COUNT);

    uint8_t buf[7300];
    uint32_t neg_count = 0;

    /* 16 oversized numeric payloads (> 7,089 digits) -> TooLong */
    for (int i = 0; i < 16; i++) {
        size_t len = 7090U + (size_t)i * 7U;
        fill_numeric(buf, len, &rng);
        write_record(nf, QR_API_TEXT, (uint8_t)(i & 3), 1, 40, 255, 0, buf, (uint16_t)len);
        neg_count++;
    }
    /* 4 oversized alphanumeric payloads (> 4,296 chars) -> TooLong */
    for (int i = 0; i < 4; i++) {
        size_t len = 4297U + (size_t)i * 11U;
        fill_alphanumeric(buf, len, &rng);
        write_record(nf, QR_API_TEXT, 0, 1, 40, 255, 0, buf, (uint16_t)len);
        neg_count++;
    }
    /* 4 oversized binary/text payloads (> 2,953 bytes) -> TooLong */
    for (int i = 0; i < 4; i++) {
        size_t len = 2954U + (size_t)i * 13U;
        if (i < 2) {
            fill_binary(buf, len, &rng);
            write_record(nf, QR_API_BINARY, 0, 1, 40, 255, 0, buf, (uint16_t)len);
        } else {
            fill_utf8_json(buf, len, &rng);
            write_record(nf, QR_API_TEXT, 0, 1, 40, 255, 0, buf, (uint16_t)len);
        }
        neg_count++;
    }
    /* 4 tight max_version overflow cases -> TooLong */
    static const struct { uint8_t max_v; uint8_t level; uint16_t len; } TIGHT[4] = {
        {1, 0, 18},
        {1, 3, 8},
        {5, 1, 85},
        {17, 2, 365},
    };
    for (int i = 0; i < 4; i++) {
        fill_binary(buf, TIGHT[i].len, &rng);
        write_record(nf, QR_API_BINARY, TIGHT[i].level, 1, TIGHT[i].max_v, 0, 0, buf, TIGHT[i].len);
        neg_count++;
    }
    /* 20 invalid version bounds -> BadVersions */
    static const uint8_t BAD_VERSIONS[20][2] = {
        {0, 40}, {0, 1}, {0, 0}, {1, 41}, {1, 255},
        {40, 41}, {41, 41}, {41, 50}, {2, 1}, {5, 4},
        {10, 9}, {20, 10}, {40, 1}, {40, 39}, {3, 2},
        {7, 6}, {27, 26}, {0, 41}, {100, 100}, {255, 255},
    };
    for (int i = 0; i < 20; i++) {
        fill_short_url(buf, 12, &rng);
        write_record(nf, QR_API_TEXT, (uint8_t)(i & 3), BAD_VERSIONS[i][0], BAD_VERSIONS[i][1],
                     255, 1, buf, 12);
        neg_count++;
    }
    /* 16 invalid mask > 7 -> BadMask */
    static const uint8_t BAD_MASKS[16] = {
        8, 9, 10, 11, 12, 15, 16, 24, 31, 32, 64, 100, 127, 128, 200, 254
    };
    for (int i = 0; i < 16; i++) {
        fill_short_url(buf, 12, &rng);
        write_record(nf, (uint8_t)(i & 1), (uint8_t)(i & 3), 1, 40, BAD_MASKS[i], 0, buf, 12);
        neg_count++;
    }
    if (neg_count != QR_NEGATIVE_COUNT) {
        fprintf(stderr, "bad negative count %u\n", neg_count);
        exit(1);
    }
    if (fclose(nf) != 0) {
        perror("fclose negative.bin");
        exit(1);
    }
}

static uint8_t *read_all_file(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    if (!f) {
        perror(path);
        exit(1);
    }
    if (fseek(f, 0, SEEK_END) != 0) {
        perror("fseek");
        exit(1);
    }
    long sz = ftell(f);
    if (sz < 0) {
        perror("ftell");
        exit(1);
    }
    rewind(f);
    uint8_t *raw = (uint8_t *)malloc((size_t)sz);
    if (!raw) {
        fprintf(stderr, "oom reading %s\n", path);
        exit(1);
    }
    if (sz > 0 && fread(raw, 1, (size_t)sz, f) != (size_t)sz) {
        perror("fread");
        exit(1);
    }
    fclose(f);
    *out_len = (size_t)sz;
    return raw;
}

static struct qr_corpus parse_records(const uint8_t *raw, size_t raw_len, size_t start_off,
                                      size_t count, size_t n_small, size_t n_medium, size_t n_large) {
    struct qr_corpus c;
    c.cases = (struct qr_case *)malloc(count * sizeof(struct qr_case));
    /* Reserve room for NUL terminator after each payload so encodeText gets a C string directly. */
    c.payloads = (uint8_t *)malloc(raw_len + count + 1);
    if (!c.cases || !c.payloads) {
        fprintf(stderr, "oom parsing corpus\n");
        exit(1);
    }
    c.count = count;
    c.n_small = n_small;
    c.n_medium = n_medium;
    c.n_large = n_large;

    size_t pos = start_off;
    size_t dst = 0;
    for (size_t i = 0; i < count; i++) {
        if (pos + 8 > raw_len) {
            fprintf(stderr, "truncated corpus header at %zu\n", i);
            exit(1);
        }
        struct qr_case *rec = &c.cases[i];
        rec->api = raw[pos + 0];
        rec->level = raw[pos + 1];
        rec->min_version = raw[pos + 2];
        rec->max_version = raw[pos + 3];
        rec->fixed_mask = raw[pos + 4];
        rec->raise_level = raw[pos + 5];
        rec->len = read_u16_le(raw + pos + 6);
        pos += 8;
        if (pos + rec->len > raw_len) {
            fprintf(stderr, "truncated corpus payload at %zu\n", i);
            exit(1);
        }
        rec->offset = (uint32_t)dst;
        if (rec->len > 0)
            memcpy(c.payloads + dst, raw + pos, rec->len);
        c.payloads[dst + rec->len] = '\0';
        dst += (size_t)rec->len + 1;
        pos += rec->len;
    }
    if (pos != raw_len) {
        fprintf(stderr, "trailing bytes in corpus: %zu != %zu\n", pos, raw_len);
        exit(1);
    }
    return c;
}

struct qr_corpus qr_load_corpus(const char *dir) {
    char path[1024];
    snprintf(path, sizeof(path), "%s/corpus.bin", dir);
    size_t raw_len = 0;
    uint8_t *raw = read_all_file(path, &raw_len);
    if (raw_len < 16 || read_u32_le(raw) != QR_CORPUS_MAGIC) {
        fprintf(stderr, "invalid corpus.bin header\n");
        exit(1);
    }
    size_t ns = read_u32_le(raw + 4);
    size_t nm = read_u32_le(raw + 8);
    size_t nl = read_u32_le(raw + 12);
    struct qr_corpus c = parse_records(raw, raw_len, 16, ns + nm + nl, ns, nm, nl);
    free(raw);
    return c;
}

struct qr_corpus qr_load_negative(const char *dir) {
    char path[1024];
    snprintf(path, sizeof(path), "%s/negative.bin", dir);
    size_t raw_len = 0;
    uint8_t *raw = read_all_file(path, &raw_len);
    if (raw_len < 8 || read_u32_le(raw) != QR_NEGATIVE_MAGIC) {
        fprintf(stderr, "invalid negative.bin header\n");
        exit(1);
    }
    size_t n = read_u32_le(raw + 4);
    struct qr_corpus c = parse_records(raw, raw_len, 8, n, n, 0, 0);
    free(raw);
    return c;
}

void qr_free_corpus(struct qr_corpus *c) {
    free(c->cases);
    free(c->payloads);
    c->cases = NULL;
    c->payloads = NULL;
    c->count = 0;
}
