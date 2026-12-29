#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>

#include "xls.h"

#define NUM_VALID 12
#define NUM_BAD   64
#define OLE2_REPS 8
#define OPEN_REPS 8

/* ==================== Minimal Self-Contained SHA-256 ==================== */

typedef struct {
    uint32_t state[8];
    uint64_t bits;
    uint8_t buf[64];
    size_t len;
} Sha256;

static const uint32_t SHA256_K[64] = {
    0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u,
    0x3956c25bu, 0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u,
    0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u,
    0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u, 0xc19bf174u,
    0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu,
    0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau,
    0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u,
    0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u,
    0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu, 0x53380d13u,
    0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
    0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u,
    0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u,
    0x19a4c116u, 0x1e376c08u, 0x2748774cu, 0x34b0bcb5u,
    0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
    0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u,
    0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u
};

static inline uint32_t rotr32(uint32_t x, unsigned n) {
    return (x >> n) | (x << (32 - n));
}

static void sha256_block(Sha256 *s, const uint8_t blk[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; ++i) {
        w[i] = ((uint32_t)blk[i * 4] << 24) | ((uint32_t)blk[i * 4 + 1] << 16)
             | ((uint32_t)blk[i * 4 + 2] << 8) | (uint32_t)blk[i * 4 + 3];
    }
    for (int i = 16; i < 64; ++i) {
        uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = s->state[0], b = s->state[1], c = s->state[2], d = s->state[3];
    uint32_t e = s->state[4], f = s->state[5], g = s->state[6], h = s->state[7];
    for (int i = 0; i < 64; ++i) {
        uint32_t S1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t t1 = h + S1 + ch + SHA256_K[i] + w[i];
        uint32_t S0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t t2 = S0 + maj;
        h = g; g = f; f = e; e = d + t1;
        d = c; c = b; b = a; a = t1 + t2;
    }
    s->state[0] += a; s->state[1] += b; s->state[2] += c; s->state[3] += d;
    s->state[4] += e; s->state[5] += f; s->state[6] += g; s->state[7] += h;
}

static void sha256_init(Sha256 *s) {
    s->state[0] = 0x6a09e667u; s->state[1] = 0xbb67ae85u;
    s->state[2] = 0x3c6ef372u; s->state[3] = 0xa54ff53au;
    s->state[4] = 0x510e527fu; s->state[5] = 0x9b05688cu;
    s->state[6] = 0x1f83d9abu; s->state[7] = 0x5be0cd19u;
    s->bits = 0;
    s->len = 0;
}

static void sha256_update(Sha256 *s, const void *data, size_t n) {
    const uint8_t *p = (const uint8_t *)data;
    s->bits += (uint64_t)n * 8u;
    if (s->len > 0) {
        size_t take = 64 - s->len;
        if (take > n) take = n;
        memcpy(s->buf + s->len, p, take);
        s->len += take; p += take; n -= take;
        if (s->len == 64) { sha256_block(s, s->buf); s->len = 0; }
    }
    while (n >= 64) { sha256_block(s, p); p += 64; n -= 64; }
    if (n > 0) { memcpy(s->buf, p, n); s->len = n; }
}

static void sha256_hex(Sha256 *s, char out[65]) {
    uint64_t bits = s->bits;
    uint8_t pad = 0x80;
    sha256_update(s, &pad, 1);
    uint8_t zero[64] = {0};
    if (s->len > 56) {
        sha256_update(s, zero, 64 - s->len);
    }
    sha256_update(s, zero, 56 - s->len);
    uint8_t lenbe[8];
    for (int i = 0; i < 8; ++i) lenbe[i] = (uint8_t)(bits >> (56 - i * 8));
    sha256_update(s, lenbe, 8);
    static const char HEX[] = "0123456789abcdef";
    for (int i = 0; i < 8; ++i) {
        uint32_t v = s->state[i];
        for (int j = 0; j < 8; ++j) {
            out[i * 8 + j] = HEX[(v >> (28 - j * 4)) & 0xf];
        }
    }
    out[64] = '\0';
}

/* ==================== Helpers ==================== */

typedef struct {
    uint8_t *data;
    size_t len;
} FileBuf;

static FileBuf load_file(const char *dir, const char *name) {
    char path[512];
    snprintf(path, sizeof(path), "%s/%s", dir, name);
    FILE *f = fopen(path, "rb");
    if (!f) { perror(path); exit(1); }
    if (fseek(f, 0, SEEK_END) != 0) { perror("fseek"); exit(1); }
    long sz = ftell(f);
    if (sz < 0) { perror("ftell"); exit(1); }
    rewind(f);
    uint8_t *buf = malloc((size_t)(sz > 0 ? sz : 1));
    if (!buf) { perror("malloc"); exit(1); }
    if (sz > 0 && fread(buf, 1, (size_t)sz, f) != (size_t)sz) { perror("fread"); exit(1); }
    fclose(f);
    return (FileBuf){ buf, (size_t)sz };
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) { perror("clock_gettime"); exit(1); }
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

static void perf_ctl(const char *ctl_dir, const char *cmd) {
    if (!ctl_dir) return;
    char p_ctl[512], p_ack[512];
    snprintf(p_ctl, sizeof(p_ctl), "%s/perf.ctl", ctl_dir);
    snprintf(p_ack, sizeof(p_ack), "%s/perf.ack", ctl_dir);
    FILE *fc = fopen(p_ctl, "wb");
    if (!fc) return; /* no perf fifo present */
    size_t n = strlen(cmd);
    if (fwrite(cmd, 1, n, fc) != n || fclose(fc) != 0) { perror("perf.ctl"); exit(1); }
    FILE *fa = fopen(p_ack, "rb");
    if (!fa) { perror("perf.ack"); exit(1); }
    char ack[5] = {0};
    if (fread(ack, 1, 5, fa) != 5 || memcmp(ack, "ack\n\0", 5) != 0) {
        fprintf(stderr, "perf did not acknowledge\n");
        exit(1);
    }
    fclose(fa);
}

static const char *detect_perf_dir(const char *dir) {
    if (!dir) return NULL;
    char p[512];
    snprintf(p, sizeof(p), "%s/perf.ctl", dir);
    struct stat st;
    if (stat(p, &st) == 0) return dir;
    return NULL;
}

typedef struct {
    FILE *fp;
    Sha256 *sha;
} Sink;

static void sink_bytes(Sink *s, const void *p, size_t n) {
    if (s->fp && n) {
        if (fwrite(p, 1, n, s->fp) != n) { perror("fwrite"); exit(1); }
    }
    if (s->sha && n) sha256_update(s->sha, p, n);
}

static void sink_u8(Sink *s, uint8_t v) { sink_bytes(s, &v, 1); }

static void sink_u32(Sink *s, uint32_t v) {
    uint8_t b[4] = {
        (uint8_t)(v & 0xff), (uint8_t)((v >> 8) & 0xff),
        (uint8_t)((v >> 16) & 0xff), (uint8_t)(v >> 24)
    };
    sink_bytes(s, b, 4);
}

static void sink_u64(Sink *s, uint64_t v) {
    sink_u32(s, (uint32_t)(v & 0xffffffffu));
    sink_u32(s, (uint32_t)(v >> 32));
}

static void sink_str(Sink *s, const char *str) {
    size_t n = str ? strlen(str) : 0;
    sink_u32(s, (uint32_t)n);
    if (n) sink_bytes(s, str, n);
}

static const char *biff_error_name(uint8_t code) {
    switch (code) {
        case 0x00: return "#NULL!";
        case 0x07: return "#DIV/0!";
        case 0x0F: return "#VALUE!";
        case 0x17: return "#REF!";
        case 0x1D: return "#NAME?";
        case 0x24: return "#NUM!";
        case 0x2A: return "#N/A";
        case 0x2B: return "#GETTING_DATA";
        default: return "#ERR";
    }
}

static void emit_catalog(Sink *s, const xlsWorkBook *wb) {
    sink_u8(s, wb->is1904 ? 1 : 0);
    sink_u32(s, wb->sheets.count);
    for (DWORD i = 0; i < wb->sheets.count; ++i) {
        sink_u32(s, i);
        sink_u32(s, wb->sheets.sheet[i].filepos);
        sink_str(s, wb->sheets.sheet[i].name);
    }
}

static uint64_t emit_sheet_grid(Sink *s, xlsWorkSheet *ws, uint32_t sheet_idx, const char *name) {
    uint32_t rows = (uint32_t)ws->rows.lastrow + 1;
    uint32_t cols = (uint32_t)ws->rows.lastcol + 1;
    sink_u32(s, sheet_idx);
    sink_str(s, name);
    sink_u32(s, rows);
    sink_u32(s, cols);
    uint64_t count = 0;
    for (uint32_t r = 0; r < rows; ++r) {
        for (uint32_t c = 0; c < cols; ++c) {
            xlsCell *cell = xls_cell(ws, (WORD)r, (WORD)c);
            sink_u32(s, r + 1);
            sink_u32(s, c + 1);
            count++;
            if (!cell || cell->id == XLS_RECORD_BLANK || (cell->isHidden && cell->colspan == 0)) {
                sink_u8(s, '_');
            } else if (cell->id == XLS_RECORD_RK || cell->id == XLS_RECORD_NUMBER) {
                uint64_t bits;
                memcpy(&bits, &cell->d, 8);
                sink_u8(s, 'N');
                sink_u64(s, bits);
            } else if (cell->id == XLS_RECORD_LABELSST || cell->id == XLS_RECORD_LABEL || cell->id == XLS_RECORD_RSTRING) {
                if (!cell->str) {
                    fprintf(stderr, "unexpected missing string at (%u,%u)\n", r, c);
                    exit(1);
                }
                sink_u8(s, 'S');
                sink_str(s, cell->str);
            } else if (cell->id == XLS_RECORD_BOOLERR) {
                if (cell->str && strcmp(cell->str, "bool") == 0) {
                    sink_u8(s, cell->d != 0.0 ? 'T' : 'F');
                } else {
                    sink_u8(s, 'E');
                    sink_str(s, biff_error_name((uint8_t)cell->d));
                }
            } else {
                fprintf(stderr, "unexpected cell id 0x%x at (%u,%u)\n", cell->id, r, c);
                exit(1);
            }
        }
    }
    return count;
}

/* 6-class refusal taxonomy matching hirsel/main.hirsel exactly:
 * 1 = E_CONTAINER_OPEN  (bad OLE2 signature/header/truncation/dir or DIFAT cycle)
 * 2 = E_STREAM_CHAIN    (Workbook FAT/MiniFAT cycle or out-of-range chain)
 * 3 = E_ENCRYPTED       (FILEPASS)
 * 4 = E_OLD_BIFF        (BIFF5 / non-BIFF8 version)
 * 5 = E_BIFF_PARSE      (truncated / short / invalid BIFF record)
 * 6 = E_SST_INDEX       (out-of-range LABELSST index)
 */
static uint8_t classify_negative(const uint8_t *buf, size_t len) {
    OLE2 *ole = ole2_open_buffer(buf, len);
    if (!ole) return 1;
    OLE2Stream *st = ole2_fopen(ole, "Workbook");
    if (!st) st = ole2_fopen(ole, "Book");
    if (!st) {
        ole2_close(ole);
        return 2;
    }
    ole2_fclose(st);
    ole2_close(ole);

    xls_error_t err = LIBXLS_OK;
    xlsWorkBook *wb = xls_open_buffer(buf, len, "UTF-8", &err);
    if (!wb) {
        if (err == LIBXLS_ERROR_UNSUPPORTED_ENCRYPTION) return 3;
        return 5;
    }
    if (wb->is5ver) {
        xls_close_WB(wb);
        return 4;
    }
    for (DWORD s = 0; s < wb->sheets.count; ++s) {
        xlsWorkSheet *ws = xls_getWorkSheet(wb, (int)s);
        if (!ws) { xls_close_WB(wb); return 5; }
        if (xls_parseWorkSheet(ws) != LIBXLS_OK) {
            xls_close_WS(ws);
            xls_close_WB(wb);
            return 5;
        }
        uint32_t rows = (uint32_t)ws->rows.lastrow + 1;
        uint32_t cols = (uint32_t)ws->rows.lastcol + 1;
        for (uint32_t r = 0; r < rows; ++r) {
            for (uint32_t c = 0; c < cols; ++c) {
                xlsCell *cell = xls_cell(ws, (WORD)r, (WORD)c);
                if (cell && cell->id == XLS_RECORD_LABELSST && cell->str == NULL) {
                    xls_close_WS(ws);
                    xls_close_WB(wb);
                    return 6;
                }
            }
        }
        xls_close_WS(ws);
    }
    xls_close_WB(wb);
    return 0; /* accepted unexpectedly */
}

static int run_verify(const char *dir) {
    uint8_t verdicts[NUM_BAD];
    for (int i = 0; i < NUM_BAD; ++i) {
        char name[64];
        snprintf(name, sizeof(name), "bad-%d.xls", i);
        FileBuf fb = load_file(dir, name);
        uint8_t cls = classify_negative(fb.data, fb.len);
        free(fb.data);
        if (cls == 0) {
            fprintf(stderr, "peer accepted negative file bad-%d.xls\n", i);
            return 1;
        }
        verdicts[i] = cls;
    }
    char outpath[512];
    snprintf(outpath, sizeof(outpath), "%s/rejected.bin", dir);
    FILE *fr = fopen(outpath, "wb");
    if (!fr || fwrite(verdicts, 1, NUM_BAD, fr) != NUM_BAD || fclose(fr) != 0) {
        perror("rejected.bin");
        return 1;
    }

    for (int i = 0; i < NUM_VALID; ++i) {
        char name[64];
        snprintf(name, sizeof(name), "book-%d.xls", i);
        FileBuf fb = load_file(dir, name);
        xls_error_t err = LIBXLS_OK;
        xlsWorkBook *wb = xls_open_buffer(fb.data, fb.len, "UTF-8", &err);
        if (!wb || wb->is5ver) {
            fprintf(stderr, "peer failed to open valid book-%d.xls (err=%d)\n", i, (int)err);
            return 1;
        }
        snprintf(outpath, sizeof(outpath), "%s/grid-%d.bin", dir, i);
        FILE *fg = fopen(outpath, "wb");
        if (!fg) { perror(outpath); return 1; }
        Sink sink = { fg, NULL };
        emit_catalog(&sink, wb);
        for (DWORD s = 0; s < wb->sheets.count; ++s) {
            xlsWorkSheet *ws = xls_getWorkSheet(wb, (int)s);
            if (!ws || xls_parseWorkSheet(ws) != LIBXLS_OK) {
                fprintf(stderr, "peer failed to parse book-%d sheet %u\n", i, s);
                return 1;
            }
            emit_sheet_grid(&sink, ws, s, wb->sheets.sheet[s].name);
            xls_close_WS(ws);
        }
        if (fclose(fg) != 0) { perror("fclose"); return 1; }
        xls_close_WB(wb);
        free(fb.data);
    }
    return 0;
}

static volatile uint64_t g_cell_sink = 0;

int main(int argc, char **argv) {
    if (argc < 3) {
        fprintf(stderr, "usage: peer <dir> <verify|ole2|open|cells> [perf_dir]\n");
        return 2;
    }
    const char *dir = argv[1];
    const char *op = argv[2];
    const char *perf_dir = (argc >= 4) ? detect_perf_dir(argv[3]) : NULL;

    if (strcmp(op, "verify") == 0) {
        return run_verify(dir);
    }

    FileBuf inputs[NUM_VALID];
    for (int i = 0; i < NUM_VALID; ++i) {
        char name[64];
        snprintf(name, sizeof(name), "book-%d.xls", i);
        inputs[i] = load_file(dir, name);
    }

    Sha256 sha;
    sha256_init(&sha);
    Sink sink = { NULL, &sha };
    uint64_t units = 0;
    uint64_t ns = 0;

    if (strcmp(op, "ole2") == 0) {
        OLE2 *oles[OLE2_REPS * NUM_VALID];
        OLE2Stream *streams[OLE2_REPS * NUM_VALID];
        uint8_t *assembled[OLE2_REPS * NUM_VALID];
        size_t sizes[OLE2_REPS * NUM_VALID];

        perf_ctl(perf_dir, "enable\n");
        uint64_t t0 = mono_ns();
        for (int rep = 0; rep < OLE2_REPS; ++rep) {
            for (int i = 0; i < NUM_VALID; ++i) {
                int idx = rep * NUM_VALID + i;
                OLE2 *ole = ole2_open_buffer(inputs[i].data, inputs[i].len);
                if (!ole) { fprintf(stderr, "ole2_open_buffer failed on %d\n", i); return 1; }
                OLE2Stream *st = ole2_fopen(ole, "Workbook");
                if (!st) { fprintf(stderr, "ole2_fopen failed on %d\n", i); return 1; }
                uint8_t *buf = malloc(st->size);
                if (!buf) { perror("malloc"); return 1; }
                ssize_t got = ole2_read(buf, 1, st->size, st);
                if (got != (ssize_t)st->size) {
                    fprintf(stderr, "ole2_read short on %d (%zd vs %zu)\n", i, got, st->size);
                    return 1;
                }
                oles[idx] = ole;
                streams[idx] = st;
                assembled[idx] = buf;
                sizes[idx] = st->size;
            }
        }
        ns = mono_ns() - t0;
        perf_ctl(perf_dir, "disable\n");

        units = (uint64_t)OLE2_REPS * NUM_VALID;
        for (int i = 0; i < NUM_VALID; ++i) {
            sink_u32(&sink, (uint32_t)sizes[i]);
            sink_bytes(&sink, assembled[i], sizes[i]);
        }
        for (int idx = 0; idx < OLE2_REPS * NUM_VALID; ++idx) {
            free(assembled[idx]);
            ole2_fclose(streams[idx]);
            ole2_close(oles[idx]);
        }
    } else if (strcmp(op, "open") == 0) {
        xlsWorkBook *books[OPEN_REPS * NUM_VALID];
        perf_ctl(perf_dir, "enable\n");
        uint64_t t0 = mono_ns();
        for (int rep = 0; rep < OPEN_REPS; ++rep) {
            for (int i = 0; i < NUM_VALID; ++i) {
                xls_error_t err = LIBXLS_OK;
                int idx = rep * NUM_VALID + i;
                books[idx] = xls_open_buffer(inputs[i].data, inputs[i].len, "UTF-8", &err);
                if (!books[idx] || books[idx]->is5ver) {
                    fprintf(stderr, "xls_open_buffer failed on %d (err=%d)\n", i, (int)err);
                    return 1;
                }
            }
        }
        ns = mono_ns() - t0;
        perf_ctl(perf_dir, "disable\n");

        units = (uint64_t)OPEN_REPS * NUM_VALID;
        for (int i = 0; i < NUM_VALID; ++i) {
            emit_catalog(&sink, books[i]);
        }
        for (int idx = 0; idx < OPEN_REPS * NUM_VALID; ++idx) {
            xls_close_WB(books[idx]);
        }
    } else if (strcmp(op, "cells") == 0) {
        xlsWorkBook *books[NUM_VALID];
        DWORD total_sheets = 0;
        for (int i = 0; i < NUM_VALID; ++i) {
            xls_error_t err = LIBXLS_OK;
            books[i] = xls_open_buffer(inputs[i].data, inputs[i].len, "UTF-8", &err);
            if (!books[i] || books[i]->is5ver) {
                fprintf(stderr, "xls_open_buffer failed on %d\n", i);
                return 1;
            }
            total_sheets += books[i]->sheets.count;
        }
        xlsWorkSheet **sheets = calloc(total_sheets, sizeof(xlsWorkSheet *));
        if (!sheets) { perror("calloc"); return 1; }
        uint64_t acc = 0;

        perf_ctl(perf_dir, "enable\n");
        uint64_t t0 = mono_ns();
        DWORD si = 0;
        for (int i = 0; i < NUM_VALID; ++i) {
            for (DWORD s = 0; s < books[i]->sheets.count; ++s) {
                xlsWorkSheet *ws = xls_getWorkSheet(books[i], (int)s);
                if (!ws || xls_parseWorkSheet(ws) != LIBXLS_OK) {
                    fprintf(stderr, "xls_parseWorkSheet failed on %d:%u\n", i, s);
                    return 1;
                }
                uint32_t rows = (uint32_t)ws->rows.lastrow + 1;
                uint32_t cols = (uint32_t)ws->rows.lastcol + 1;
                for (uint32_t r = 0; r < rows; ++r) {
                    for (uint32_t c = 0; c < cols; ++c) {
                        xlsCell *cell = xls_cell(ws, (WORD)r, (WORD)c);
                        if (cell) {
                            acc ^= (uint64_t)cell->id;
                            if (cell->id == XLS_RECORD_RK || cell->id == XLS_RECORD_NUMBER) {
                                uint64_t bits;
                                memcpy(&bits, &cell->d, 8);
                                acc += bits;
                            } else if (cell->str) {
                                acc += (uint8_t)cell->str[0];
                            }
                        }
                    }
                }
                sheets[si++] = ws;
            }
        }
        ns = mono_ns() - t0;
        perf_ctl(perf_dir, "disable\n");
        g_cell_sink = acc;

        si = 0;
        for (int i = 0; i < NUM_VALID; ++i) {
            emit_catalog(&sink, books[i]);
            for (DWORD s = 0; s < books[i]->sheets.count; ++s) {
                units += emit_sheet_grid(&sink, sheets[si], s, books[i]->sheets.sheet[s].name);
                xls_close_WS(sheets[si]);
                si++;
            }
            xls_close_WB(books[i]);
        }
        free(sheets);
    } else {
        fprintf(stderr, "unknown op: %s\n", op);
        return 2;
    }

    for (int i = 0; i < NUM_VALID; ++i) free(inputs[i].data);
    char hex[65];
    sha256_hex(&sha, hex);
    printf("{\"op\":\"%s\",\"units\":%llu,\"digest\":\"%s\",\"kernel_ns\":%llu}\n",
           op, (unsigned long long)units, hex, (unsigned long long)ns);
    return 0;
}
