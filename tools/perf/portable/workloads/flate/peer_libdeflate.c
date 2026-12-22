#include "libdeflate.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

enum fmt_kind { FMT_RAW = 0, FMT_ZLIB = 1, FMT_GZIP = 2 };

static int parse_format(const char *s, enum fmt_kind *out) {
    if (!strcmp(s, "raw")) { *out = FMT_RAW; return 0; }
    if (!strcmp(s, "zlib")) { *out = FMT_ZLIB; return 0; }
    if (!strcmp(s, "gzip")) { *out = FMT_GZIP; return 0; }
    return -1;
}

static unsigned char *read_all(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    if (fseek(f, 0, SEEK_END) != 0) { fclose(f); return NULL; }
    long sz = ftell(f);
    if (sz < 0) { fclose(f); return NULL; }
    rewind(f);
    unsigned char *buf = malloc((size_t)sz + 1);
    if (!buf) { fclose(f); return NULL; }
    if (sz > 0 && fread(buf, 1, (size_t)sz, f) != (size_t)sz) {
        free(buf);
        fclose(f);
        return NULL;
    }
    fclose(f);
    *out_len = (size_t)sz;
    return buf;
}

static uint32_t read_u32_le(const unsigned char *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static void write_u32_le(FILE *f, uint32_t v) {
    unsigned char b[4] = {
        (unsigned char)(v & 0xffu),
        (unsigned char)((v >> 8) & 0xffu),
        (unsigned char)((v >> 16) & 0xffu),
        (unsigned char)((v >> 24) & 0xffu)
    };
    fwrite(b, 1, 4, f);
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static int run_decode(enum fmt_kind fmt, const unsigned char *data, size_t data_len,
                      unsigned long rounds, const char *out_path) {
    size_t max_size = 0;
    for (size_t at = 0; at < data_len;) {
        if (at + 8 > data_len) return 1;
        uint32_t n = read_u32_le(data + at);
        uint32_t sz = read_u32_le(data + at + 4);
        at += 8;
        if (at + n > data_len) return 1;
        if (sz > max_size) max_size = sz;
        at += n;
    }

    struct libdeflate_decompressor *dec = libdeflate_alloc_decompressor();
    if (!dec) return 1;
    unsigned char *body = malloc(max_size + 1024);
    if (!body) { libdeflate_free_decompressor(dec); return 1; }
    FILE *dump = out_path ? fopen(out_path, "wb") : NULL;
    if (out_path && !dump) { free(body); libdeflate_free_decompressor(dec); return 1; }

    uint64_t total_bytes = 0, total_members = 0;
    uint32_t crc = 0, adler = 1;
    uint64_t t0 = mono_ns();

    for (unsigned long r = 0; r < rounds; r++) {
        int last_round = (r + 1 == rounds);
        for (size_t pos = 0; pos < data_len;) {
            uint32_t n = read_u32_le(data + pos);
            uint32_t sz = read_u32_le(data + pos + 4);
            pos += 8;
            size_t got = 0;
            enum libdeflate_result res;
            if (fmt == FMT_RAW) {
                res = libdeflate_deflate_decompress(dec, data + pos, n, body, sz, &got);
            } else if (fmt == FMT_ZLIB) {
                res = libdeflate_zlib_decompress(dec, data + pos, n, body, sz, &got);
            } else {
                res = libdeflate_gzip_decompress(dec, data + pos, n, body, sz, &got);
            }
            if (res != LIBDEFLATE_SUCCESS || got != sz) {
                if (dump) fclose(dump);
                free(body);
                libdeflate_free_decompressor(dec);
                return 1;
            }
            if (last_round) {
                crc = libdeflate_crc32(crc, body, sz);
                adler = libdeflate_adler32(adler, body, sz);
                if (dump) {
                    write_u32_le(dump, sz);
                    if (sz > 0 && fwrite(body, 1, sz, dump) != sz) {
                        fclose(dump);
                        free(body);
                        libdeflate_free_decompressor(dec);
                        return 1;
                    }
                }
            }
            pos += n;
            total_bytes += sz;
            total_members += 1;
        }
    }
    uint64_t ns = mono_ns() - t0;

    if (dump && fclose(dump) != 0) { free(body); libdeflate_free_decompressor(dec); return 1; }
    free(body);
    libdeflate_free_decompressor(dec);
    printf("{\"bytes\":%llu,\"members\":%llu,\"kernel_ns\":%llu,\"crc32\":\"%08x\",\"adler32\":\"%08x\"}\n",
           (unsigned long long)total_bytes, (unsigned long long)total_members,
           (unsigned long long)ns, crc, adler);
    return 0;
}

static int run_encode(enum fmt_kind fmt, const unsigned char *data, size_t data_len,
                      unsigned long rounds, int level, const char *out_path) {
    size_t max_size = 0;
    uint32_t crc = 0, adler = 1;
    for (size_t at = 0; at < data_len;) {
        if (at + 4 > data_len) return 1;
        uint32_t n = read_u32_le(data + at);
        at += 4;
        if (at + n > data_len) return 1;
        crc = libdeflate_crc32(crc, data + at, n);
        adler = libdeflate_adler32(adler, data + at, n);
        if (n > max_size) max_size = n;
        at += n;
    }

    struct libdeflate_compressor *enc = libdeflate_alloc_compressor(level);
    if (!enc) return 1;
    size_t bound;
    if (fmt == FMT_RAW) bound = libdeflate_deflate_compress_bound(enc, max_size);
    else if (fmt == FMT_ZLIB) bound = libdeflate_zlib_compress_bound(enc, max_size);
    else bound = libdeflate_gzip_compress_bound(enc, max_size);

    unsigned char *body = malloc(bound + 1024);
    if (!body) { libdeflate_free_compressor(enc); return 1; }
    FILE *dump = out_path ? fopen(out_path, "wb") : NULL;
    if (out_path && !dump) { free(body); libdeflate_free_compressor(enc); return 1; }

    uint64_t total_in = 0, total_comp = 0, total_members = 0;
    uint64_t t0 = mono_ns();

    for (unsigned long r = 0; r < rounds; r++) {
        int record_out = (dump != NULL && r == 0);
        for (size_t pos = 0; pos < data_len;) {
            uint32_t n = read_u32_le(data + pos);
            pos += 4;
            size_t got;
            if (fmt == FMT_RAW) {
                got = libdeflate_deflate_compress(enc, data + pos, n, body, bound);
            } else if (fmt == FMT_ZLIB) {
                got = libdeflate_zlib_compress(enc, data + pos, n, body, bound);
            } else {
                got = libdeflate_gzip_compress(enc, data + pos, n, body, bound);
            }
            if (got == 0) {
                if (dump) fclose(dump);
                free(body);
                libdeflate_free_compressor(enc);
                return 1;
            }
            if (record_out) {
                write_u32_le(dump, (uint32_t)got);
                write_u32_le(dump, n);
                if (fwrite(body, 1, got, dump) != got) {
                    fclose(dump);
                    free(body);
                    libdeflate_free_compressor(enc);
                    return 1;
                }
            }
            pos += n;
            total_in += n;
            total_comp += got;
            total_members += 1;
        }
    }
    uint64_t ns = mono_ns() - t0;

    if (dump && fclose(dump) != 0) { free(body); libdeflate_free_compressor(enc); return 1; }
    free(body);
    libdeflate_free_compressor(enc);
    printf("{\"bytes\":%llu,\"compressed_bytes\":%llu,\"members\":%llu,\"kernel_ns\":%llu,\"crc32\":\"%08x\",\"adler32\":\"%08x\"}\n",
           (unsigned long long)total_in, (unsigned long long)total_comp,
           (unsigned long long)total_members, (unsigned long long)ns, crc, adler);
    return 0;
}

int main(int argc, char **argv) {
    if (argc < 5) return 2;
    enum fmt_kind fmt;
    if (parse_format(argv[2], &fmt) != 0) return 2;
    unsigned long rounds = strtoul(argv[4], NULL, 10);
    if (rounds == 0) return 2;
    size_t data_len = 0;
    unsigned char *data = read_all(argv[3], &data_len);
    if (!data) return 1;

    int rc;
    if (!strcmp(argv[1], "decode")) {
        const char *out_path = argc >= 6 ? argv[5] : NULL;
        rc = run_decode(fmt, data, data_len, rounds, out_path);
    } else if (!strcmp(argv[1], "encode")) {
        if (argc < 6) { free(data); return 2; }
        int level = atoi(argv[5]);
        if (level < 0 || level > 12) { free(data); return 2; }
        const char *out_path = argc >= 7 ? argv[6] : NULL;
        rc = run_encode(fmt, data, data_len, rounds, level, out_path);
    } else {
        rc = 2;
    }
    free(data);
    return rc;
}
