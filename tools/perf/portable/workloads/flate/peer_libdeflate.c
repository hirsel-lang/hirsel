#include "libdeflate.h"
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

static int perf_fifo_ready(const char *ctl, const char *ack) {
    struct stat st;
    return ctl && ack && stat(ctl, &st) == 0 && stat(ack, &st) == 0;
}

static int perf_toggle(const char *ctl, const char *ack, const char *cmd) {
    int wfd = open(ctl, O_WRONLY);
    if (wfd < 0) return -1;
    size_t len = strlen(cmd);
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(wfd, cmd + off, len - off);
        if (n <= 0) { close(wfd); return -1; }
        off += (size_t)n;
    }
    if (close(wfd) != 0) return -1;

    int rfd = open(ack, O_RDONLY);
    if (rfd < 0) return -1;
    unsigned char buf[5];
    size_t got = 0;
    while (got < 5) {
        ssize_t n = read(rfd, buf + got, 5 - got);
        if (n <= 0) { close(rfd); return -1; }
        got += (size_t)n;
    }
    if (close(rfd) != 0) return -1;
    if (memcmp(buf, "ack\n\0", 5) != 0) return -1;
    return 0;
}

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
                      unsigned long rounds, const char *out_path,
                      const char *perf_ctl, const char *perf_ack) {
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

    int use_fifo = perf_fifo_ready(perf_ctl, perf_ack);
    uint64_t total_bytes = 0, total_members = 0;
    if (use_fifo && perf_toggle(perf_ctl, perf_ack, "enable\n") != 0) {
        free(body);
        libdeflate_free_decompressor(dec);
        return 1;
    }
    uint64_t t0 = mono_ns();

    for (unsigned long r = 0; r < rounds; r++) {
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
                if (use_fifo) perf_toggle(perf_ctl, perf_ack, "disable\n");
                free(body);
                libdeflate_free_decompressor(dec);
                return 1;
            }
            pos += n;
            total_bytes += sz;
            total_members += 1;
        }
    }
    uint64_t ns = mono_ns() - t0;
    if (use_fifo && perf_toggle(perf_ctl, perf_ack, "disable\n") != 0) {
        free(body);
        libdeflate_free_decompressor(dec);
        return 1;
    }

    // Untimed verification & optional dump pass (strictly outside kernel_ns and perf FIFO).
    FILE *dump = out_path ? fopen(out_path, "wb") : NULL;
    if (out_path && !dump) { free(body); libdeflate_free_decompressor(dec); return 1; }
    uint32_t crc = 0, adler = 1;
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
        pos += n;
    }

    if (dump && fclose(dump) != 0) { free(body); libdeflate_free_decompressor(dec); return 1; }
    free(body);
    libdeflate_free_decompressor(dec);
    printf("{\"bytes\":%llu,\"members\":%llu,\"kernel_ns\":%llu,\"crc32\":\"%08x\",\"adler32\":\"%08x\"}\n",
           (unsigned long long)total_bytes, (unsigned long long)total_members,
           (unsigned long long)ns, crc, adler);
    return 0;
}

static int run_encode(enum fmt_kind fmt, const unsigned char *data, size_t data_len,
                      unsigned long rounds, int level, const char *out_path,
                      const char *perf_ctl, const char *perf_ack) {
    size_t max_size = 0;
    for (size_t at = 0; at < data_len;) {
        if (at + 4 > data_len) return 1;
        uint32_t n = read_u32_le(data + at);
        at += 4;
        if (at + n > data_len) return 1;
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

    int use_fifo = perf_fifo_ready(perf_ctl, perf_ack);
    uint64_t total_in = 0, total_comp = 0, total_members = 0;
    if (use_fifo && perf_toggle(perf_ctl, perf_ack, "enable\n") != 0) {
        free(body);
        libdeflate_free_compressor(enc);
        return 1;
    }
    uint64_t t0 = mono_ns();

    for (unsigned long r = 0; r < rounds; r++) {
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
                if (use_fifo) perf_toggle(perf_ctl, perf_ack, "disable\n");
                free(body);
                libdeflate_free_compressor(enc);
                return 1;
            }
            pos += n;
            total_in += n;
            total_comp += got;
            total_members += 1;
        }
    }
    uint64_t ns = mono_ns() - t0;
    if (use_fifo && perf_toggle(perf_ctl, perf_ack, "disable\n") != 0) {
        free(body);
        libdeflate_free_compressor(enc);
        return 1;
    }

    // Untimed checksum & optional dump pass (strictly outside kernel_ns and perf FIFO).
    FILE *dump = out_path ? fopen(out_path, "wb") : NULL;
    if (out_path && !dump) { free(body); libdeflate_free_compressor(enc); return 1; }
    uint32_t crc = 0, adler = 1;
    for (size_t pos = 0; pos < data_len;) {
        uint32_t n = read_u32_le(data + pos);
        pos += 4;
        crc = libdeflate_crc32(crc, data + pos, n);
        adler = libdeflate_adler32(adler, data + pos, n);
        if (dump) {
            size_t got;
            if (fmt == FMT_RAW) {
                got = libdeflate_deflate_compress(enc, data + pos, n, body, bound);
            } else if (fmt == FMT_ZLIB) {
                got = libdeflate_zlib_compress(enc, data + pos, n, body, bound);
            } else {
                got = libdeflate_gzip_compress(enc, data + pos, n, body, bound);
            }
            if (got == 0) {
                fclose(dump);
                free(body);
                libdeflate_free_compressor(enc);
                return 1;
            }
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
    }

    if (dump && fclose(dump) != 0) { free(body); libdeflate_free_compressor(enc); return 1; }
    free(body);
    libdeflate_free_compressor(enc);
    printf("{\"bytes\":%llu,\"compressed_bytes\":%llu,\"members\":%llu,\"kernel_ns\":%llu,\"crc32\":\"%08x\",\"adler32\":\"%08x\"}\n",
           (unsigned long long)total_in, (unsigned long long)total_comp,
           (unsigned long long)total_members, (unsigned long long)ns, crc, adler);
    return 0;
}

int main(int argc, char **argv) {
    const char *pos[8];
    int npos = 0;
    const char *perf_ctl = NULL;
    const char *perf_ack = NULL;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--perf-fifo")) {
            if (i + 2 >= argc) return 2;
            perf_ctl = argv[i + 1];
            perf_ack = argv[i + 2];
            i += 2;
        } else if (npos < 8) {
            pos[npos++] = argv[i];
        } else {
            return 2;
        }
    }
    if (npos < 4) return 2;
    enum fmt_kind fmt;
    if (parse_format(pos[1], &fmt) != 0) return 2;
    unsigned long rounds = strtoul(pos[3], NULL, 10);
    if (rounds == 0) return 2;
    size_t data_len = 0;
    unsigned char *data = read_all(pos[2], &data_len);
    if (!data) return 1;

    int rc;
    if (!strcmp(pos[0], "decode")) {
        const char *out_path = npos >= 5 ? pos[4] : NULL;
        rc = run_decode(fmt, data, data_len, rounds, out_path, perf_ctl, perf_ack);
    } else if (!strcmp(pos[0], "encode")) {
        if (npos < 5) { free(data); return 2; }
        int level = atoi(pos[4]);
        if (level < 0 || level > 12) { free(data); return 2; }
        const char *out_path = npos >= 6 ? pos[5] : NULL;
        rc = run_encode(fmt, data, data_len, rounds, level, out_path, perf_ctl, perf_ack);
    } else {
        rc = 2;
    }
    free(data);
    return rc;
}
