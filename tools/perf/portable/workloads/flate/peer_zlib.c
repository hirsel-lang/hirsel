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

typedef unsigned char Bytef;
typedef unsigned int uInt;
typedef unsigned long uLong;
typedef void *(*alloc_func)(void *opaque, uInt items, uInt size);
typedef void (*free_func)(void *opaque, void *address);

typedef struct z_stream_s {
    const Bytef *next_in;
    uInt avail_in;
    uLong total_in;
    Bytef *next_out;
    uInt avail_out;
    uLong total_out;
    const char *msg;
    void *state;
    alloc_func zalloc;
    free_func zfree;
    void *opaque;
    int data_type;
    uLong adler;
    uLong reserved;
} z_stream;

#define Z_OK 0
#define Z_STREAM_END 1
#define Z_FINISH 4
#define Z_DEFLATED 8
#define Z_DEFAULT_STRATEGY 0
#define Z_NULL NULL

extern const char *zlibVersion(void);
extern int inflateInit2_(z_stream *strm, int windowBits, const char *version, int stream_size);
extern int inflateReset(z_stream *strm);
extern int inflate(z_stream *strm, int flush);
extern int inflateEnd(z_stream *strm);
extern int deflateInit2_(z_stream *strm, int level, int method, int windowBits,
                         int memLevel, int strategy, const char *version, int stream_size);
extern int deflateReset(z_stream *strm);
extern int deflate(z_stream *strm, int flush);
extern int deflateEnd(z_stream *strm);
extern uLong deflateBound(z_stream *strm, uLong sourceLen);
extern uLong crc32(uLong crc, const Bytef *buf, uInt len);
extern uLong adler32(uLong adler, const Bytef *buf, uInt len);

#define inflateInit2(strm, wb) inflateInit2_((strm), (wb), zlibVersion(), (int)sizeof(z_stream))
#define deflateInit2(strm, lvl, m, wb, ml, st) \
    deflateInit2_((strm), (lvl), (m), (wb), (ml), (st), zlibVersion(), (int)sizeof(z_stream))

enum fmt_kind { FMT_RAW = 0, FMT_ZLIB = 1, FMT_GZIP = 2 };

static int parse_format(const char *s, enum fmt_kind *out) {
    if (!strcmp(s, "raw")) { *out = FMT_RAW; return 0; }
    if (!strcmp(s, "zlib")) { *out = FMT_ZLIB; return 0; }
    if (!strcmp(s, "gzip")) { *out = FMT_GZIP; return 0; }
    return -1;
}

static int window_bits(enum fmt_kind fmt) {
    if (fmt == FMT_RAW) return -15;
    if (fmt == FMT_ZLIB) return 15;
    return 15 + 16;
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

    z_stream strm;
    memset(&strm, 0, sizeof strm);
    if (inflateInit2(&strm, window_bits(fmt)) != Z_OK) return 1;

    unsigned char *body = malloc(max_size + 1024);
    if (!body) { inflateEnd(&strm); return 1; }

    int use_fifo = perf_fifo_ready(perf_ctl, perf_ack);
    uint64_t total_bytes = 0, total_members = 0;
    if (use_fifo && perf_toggle(perf_ctl, perf_ack, "enable\n") != 0) {
        free(body);
        inflateEnd(&strm);
        return 1;
    }
    uint64_t t0 = mono_ns();

    for (unsigned long r = 0; r < rounds; r++) {
        for (size_t pos = 0; pos < data_len;) {
            uint32_t n = read_u32_le(data + pos);
            uint32_t sz = read_u32_le(data + pos + 4);
            pos += 8;
            if (inflateReset(&strm) != Z_OK) {
                if (use_fifo) perf_toggle(perf_ctl, perf_ack, "disable\n");
                free(body);
                inflateEnd(&strm);
                return 1;
            }
            strm.next_in = (Bytef *)(data + pos);
            strm.avail_in = n;
            strm.next_out = body;
            strm.avail_out = sz + 1;
            int res = inflate(&strm, Z_FINISH);
            if (res != Z_STREAM_END || strm.avail_in != 0 || strm.total_out != sz) {
                if (use_fifo) perf_toggle(perf_ctl, perf_ack, "disable\n");
                free(body);
                inflateEnd(&strm);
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
        inflateEnd(&strm);
        return 1;
    }

    // Untimed verification & optional dump pass (strictly outside kernel_ns and perf FIFO).
    FILE *dump = out_path ? fopen(out_path, "wb") : NULL;
    if (out_path && !dump) { free(body); inflateEnd(&strm); return 1; }
    uLong crc = crc32(0L, Z_NULL, 0);
    uLong adler = adler32(0L, Z_NULL, 0);
    for (size_t pos = 0; pos < data_len;) {
        uint32_t n = read_u32_le(data + pos);
        uint32_t sz = read_u32_le(data + pos + 4);
        pos += 8;
        if (inflateReset(&strm) != Z_OK) {
            if (dump) fclose(dump);
            free(body);
            inflateEnd(&strm);
            return 1;
        }
        strm.next_in = (Bytef *)(data + pos);
        strm.avail_in = n;
        strm.next_out = body;
        strm.avail_out = sz + 1;
        int res = inflate(&strm, Z_FINISH);
        if (res != Z_STREAM_END || strm.avail_in != 0 || strm.total_out != sz) {
            if (dump) fclose(dump);
            free(body);
            inflateEnd(&strm);
            return 1;
        }
        crc = crc32(crc, body, sz);
        adler = adler32(adler, body, sz);
        if (dump) {
            write_u32_le(dump, sz);
            if (sz > 0 && fwrite(body, 1, sz, dump) != sz) {
                fclose(dump);
                free(body);
                inflateEnd(&strm);
                return 1;
            }
        }
        pos += n;
    }

    if (dump && fclose(dump) != 0) { free(body); inflateEnd(&strm); return 1; }
    free(body);
    inflateEnd(&strm);
    printf("{\"bytes\":%llu,\"members\":%llu,\"kernel_ns\":%llu,\"crc32\":\"%08lx\",\"adler32\":\"%08lx\"}\n",
           (unsigned long long)total_bytes, (unsigned long long)total_members,
           (unsigned long long)ns, crc & 0xfffffffful, adler & 0xfffffffful);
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

    z_stream strm;
    memset(&strm, 0, sizeof strm);
    if (deflateInit2(&strm, level, Z_DEFLATED, window_bits(fmt), 8, Z_DEFAULT_STRATEGY) != Z_OK) {
        return 1;
    }
    size_t bound = (size_t)deflateBound(&strm, (uLong)max_size) + 64;
    unsigned char *body = malloc(bound);
    if (!body) { deflateEnd(&strm); return 1; }

    int use_fifo = perf_fifo_ready(perf_ctl, perf_ack);
    uint64_t total_in = 0, total_comp = 0, total_members = 0;
    if (use_fifo && perf_toggle(perf_ctl, perf_ack, "enable\n") != 0) {
        free(body);
        deflateEnd(&strm);
        return 1;
    }
    uint64_t t0 = mono_ns();

    for (unsigned long r = 0; r < rounds; r++) {
        for (size_t pos = 0; pos < data_len;) {
            uint32_t n = read_u32_le(data + pos);
            pos += 4;
            if (deflateReset(&strm) != Z_OK) {
                if (use_fifo) perf_toggle(perf_ctl, perf_ack, "disable\n");
                free(body);
                deflateEnd(&strm);
                return 1;
            }
            strm.next_in = (Bytef *)(data + pos);
            strm.avail_in = n;
            strm.next_out = body;
            strm.avail_out = (uInt)bound;
            int res = deflate(&strm, Z_FINISH);
            if (res != Z_STREAM_END || strm.avail_in != 0) {
                if (use_fifo) perf_toggle(perf_ctl, perf_ack, "disable\n");
                free(body);
                deflateEnd(&strm);
                return 1;
            }
            size_t got = (size_t)strm.total_out;
            pos += n;
            total_in += n;
            total_comp += got;
            total_members += 1;
        }
    }
    uint64_t ns = mono_ns() - t0;
    if (use_fifo && perf_toggle(perf_ctl, perf_ack, "disable\n") != 0) {
        free(body);
        deflateEnd(&strm);
        return 1;
    }

    // Untimed checksum & optional dump pass (strictly outside kernel_ns and perf FIFO).
    FILE *dump = out_path ? fopen(out_path, "wb") : NULL;
    if (out_path && !dump) { free(body); deflateEnd(&strm); return 1; }
    uLong crc = crc32(0L, Z_NULL, 0);
    uLong adler = adler32(0L, Z_NULL, 0);
    for (size_t pos = 0; pos < data_len;) {
        uint32_t n = read_u32_le(data + pos);
        pos += 4;
        crc = crc32(crc, data + pos, n);
        adler = adler32(adler, data + pos, n);
        if (dump) {
            if (deflateReset(&strm) != Z_OK) {
                fclose(dump);
                free(body);
                deflateEnd(&strm);
                return 1;
            }
            strm.next_in = (Bytef *)(data + pos);
            strm.avail_in = n;
            strm.next_out = body;
            strm.avail_out = (uInt)bound;
            int res = deflate(&strm, Z_FINISH);
            if (res != Z_STREAM_END || strm.avail_in != 0) {
                fclose(dump);
                free(body);
                deflateEnd(&strm);
                return 1;
            }
            size_t got = (size_t)strm.total_out;
            write_u32_le(dump, (uint32_t)got);
            write_u32_le(dump, n);
            if (fwrite(body, 1, got, dump) != got) {
                fclose(dump);
                free(body);
                deflateEnd(&strm);
                return 1;
            }
        }
        pos += n;
    }

    if (dump && fclose(dump) != 0) { free(body); deflateEnd(&strm); return 1; }
    free(body);
    deflateEnd(&strm);
    printf("{\"bytes\":%llu,\"compressed_bytes\":%llu,\"members\":%llu,\"kernel_ns\":%llu,\"crc32\":\"%08lx\",\"adler32\":\"%08lx\"}\n",
           (unsigned long long)total_in, (unsigned long long)total_comp,
           (unsigned long long)total_members, (unsigned long long)ns,
           crc & 0xfffffffful, adler & 0xfffffffful);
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
        if (level < 0 || level > 9) { free(data); return 2; }
        const char *out_path = npos >= 6 ? pos[5] : NULL;
        rc = run_encode(fmt, data, data_len, rounds, level, out_path, perf_ctl, perf_ack);
    } else {
        rc = 2;
    }
    free(data);
    return rc;
}
