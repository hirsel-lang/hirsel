#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Deterministic BIFF8 OLE2 (.xls) corpus generator.
 * Seed: SplitMix64 0x42494646 ("BIFF").
 * Produces 12 valid workbooks (~24 MiB total) and 64 malformed negative files. */

static uint64_t rng_state = 0x42494646ULL;

static uint64_t splitmix64(void) {
    uint64_t z = (rng_state += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
}

typedef struct {
    uint8_t *data;
    size_t len;
    size_t cap;
} Buf;

static void buf_reserve(Buf *b, size_t extra) {
    if (b->len + extra <= b->cap) return;
    size_t ncap = b->cap ? b->cap : 256;
    while (ncap < b->len + extra) ncap *= 2;
    uint8_t *p = realloc(b->data, ncap);
    if (!p) { perror("realloc"); exit(1); }
    b->data = p;
    b->cap = ncap;
}

static void buf_push(Buf *b, const void *src, size_t n) {
    buf_reserve(b, n);
    if (n) memcpy(b->data + b->len, src, n);
    b->len += n;
}

static void buf_u8(Buf *b, uint8_t v) { buf_push(b, &v, 1); }

static void buf_u16(Buf *b, uint16_t v) {
    uint8_t tmp[2] = { (uint8_t)(v & 0xff), (uint8_t)(v >> 8) };
    buf_push(b, tmp, 2);
}

static void buf_u32(Buf *b, uint32_t v) {
    uint8_t tmp[4] = {
        (uint8_t)(v & 0xff), (uint8_t)((v >> 8) & 0xff),
        (uint8_t)((v >> 16) & 0xff), (uint8_t)(v >> 24)
    };
    buf_push(b, tmp, 4);
}

static void buf_u64(Buf *b, uint64_t v) {
    buf_u32(b, (uint32_t)(v & 0xffffffffu));
    buf_u32(b, (uint32_t)(v >> 32));
}

static void buf_f64(Buf *b, double d) {
    uint64_t bits;
    memcpy(&bits, &d, 8);
    buf_u64(b, bits);
}

static void buf_put_u32_at(Buf *b, size_t at, uint32_t v) {
    b->data[at + 0] = (uint8_t)(v & 0xff);
    b->data[at + 1] = (uint8_t)((v >> 8) & 0xff);
    b->data[at + 2] = (uint8_t)((v >> 16) & 0xff);
    b->data[at + 3] = (uint8_t)(v >> 24);
}

static void buf_put_u16_at(Buf *b, size_t at, uint16_t v) {
    b->data[at + 0] = (uint8_t)(v & 0xff);
    b->data[at + 1] = (uint8_t)(v >> 8);
}

static void buf_free(Buf *b) {
    free(b->data);
    b->data = NULL;
    b->len = b->cap = 0;
}

static void write_file(const char *path, const uint8_t *data, size_t len) {
    FILE *f = fopen(path, "wb");
    if (!f) { perror(path); exit(1); }
    if (len && fwrite(data, 1, len, f) != len) { perror(path); exit(1); }
    if (fclose(f) != 0) { perror(path); exit(1); }
}

/* ==================== OLE2 Compound File Builder ==================== */

#define OLE_DIFSECT    0xFFFFFFFCu
#define OLE_FATSECT    0xFFFFFFFDu
#define OLE_ENDOFCHAIN 0xFFFFFFFEu
#define OLE_FREESECT   0xFFFFFFFFu
#define OLE_NO_ENTRY   0xFFFFFFFFu
#define OLE_SECTOR     512u
#define OLE_MINI       64u
#define OLE_CUTOFF     4096u

typedef struct {
    const char *name;
    const uint8_t *data;
    size_t len;
} OleStreamSpec;

typedef struct {
    uint32_t dir_start;
    uint32_t dif_start;
    uint32_t sfat_start;
    uint32_t wb_start;
    int wb_is_mini;
    uint32_t fat_sectors[256];
    uint32_t num_fat;
    uint32_t minifat_sectors[16];
    uint32_t num_minifat;
    uint32_t wb_sectors[16];
    uint32_t wb_sector_count;
} OleLayout;

static void put_le16(uint8_t *p, uint16_t v) {
    p[0] = (uint8_t)(v & 0xff);
    p[1] = (uint8_t)(v >> 8);
}

static void put_le32(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)(v & 0xff);
    p[1] = (uint8_t)((v >> 8) & 0xff);
    p[2] = (uint8_t)((v >> 16) & 0xff);
    p[3] = (uint8_t)(v >> 24);
}

static void shuffle_u32(uint32_t *a, size_t n) {
    for (size_t i = n; i > 1; --i) {
        size_t j = (size_t)(splitmix64() % i);
        uint32_t t = a[i - 1];
        a[i - 1] = a[j];
        a[j] = t;
    }
}

static void write_dir_entry(uint8_t *slot, const char *name, uint8_t type,
                            uint32_t left, uint32_t right, uint32_t child,
                            uint32_t start, uint32_t size) {
    memset(slot, 0, 128);
    size_t nlen = strlen(name);
    if (nlen > 31) nlen = 31;
    for (size_t i = 0; i < nlen; ++i) {
        put_le16(slot + i * 2, (uint8_t)name[i]);
    }
    put_le16(slot + nlen * 2, 0);
    put_le16(slot + 64, (uint16_t)((nlen + 1) * 2));
    slot[66] = type;
    slot[67] = 1; /* black */
    put_le32(slot + 68, left);
    put_le32(slot + 72, right);
    put_le32(slot + 76, child);
    put_le32(slot + 116, start);
    put_le32(slot + 120, size);
}

static Buf build_ole2(const OleStreamSpec *streams, size_t nstreams,
                      int fragment, OleLayout *info) {
    if (info) memset(info, 0, sizeof(*info));

    /* 1. Partition streams into mini (<4096) and regular (>=4096) */
    uint32_t total_mini_sectors = 0;
    uint32_t total_reg_stream_sectors = 0;
    for (size_t i = 0; i < nstreams; ++i) {
        if (streams[i].len == 0) continue;
        if (streams[i].len < OLE_CUTOFF) {
            total_mini_sectors += (uint32_t)((streams[i].len + OLE_MINI - 1) / OLE_MINI);
        } else {
            total_reg_stream_sectors += (uint32_t)((streams[i].len + OLE_SECTOR - 1) / OLE_SECTOR);
        }
    }

    uint32_t minifat_sectors = (total_mini_sectors + 127) / 128;
    uint32_t root_mini_bytes = total_mini_sectors * OLE_MINI;
    uint32_t root_mini_sectors = (root_mini_bytes + OLE_SECTOR - 1) / OLE_SECTOR;
    uint32_t dir_entries = (uint32_t)(nstreams + 1);
    uint32_t dir_sectors = (dir_entries + 3) / 4;

    uint32_t data_sectors = total_reg_stream_sectors + root_mini_sectors + minifat_sectors + dir_sectors;
    uint32_t fat_sectors = 1, difat_sectors = 0;
    for (int it = 0; it < 8; ++it) {
        uint32_t tot = data_sectors + fat_sectors + difat_sectors;
        uint32_t nf = (tot + 127) / 128;
        uint32_t nd = (nf > 109) ? ((nf - 109 + 126) / 127) : 0;
        fat_sectors = nf;
        difat_sectors = nd;
    }
    uint32_t total_sectors = data_sectors + fat_sectors + difat_sectors;

    /* Allocate sector IDs, fragmented via SplitMix64 Fisher-Yates if requested */
    uint32_t *pool = malloc(total_sectors * sizeof(uint32_t));
    if (!pool) { perror("malloc"); exit(1); }
    for (uint32_t i = 0; i < total_sectors; ++i) pool[i] = i;
    if (fragment && total_sectors > 2) shuffle_u32(pool, total_sectors);

    size_t cursor = 0;
    uint32_t *fat_sids = pool + cursor; cursor += fat_sectors;
    uint32_t *difat_sids = pool + cursor; cursor += difat_sectors;
    uint32_t *dir_sids = pool + cursor; cursor += dir_sectors;
    uint32_t *minifat_sids = pool + cursor; cursor += minifat_sectors;
    uint32_t *root_mini_sids = pool + cursor; cursor += root_mini_sectors;

    /* Build FAT array */
    uint32_t fat_entries = fat_sectors * 128;
    uint32_t *fat = malloc(fat_entries * sizeof(uint32_t));
    if (!fat) { perror("malloc"); exit(1); }
    for (uint32_t i = 0; i < fat_entries; ++i) fat[i] = OLE_FREESECT;

    for (uint32_t i = 0; i < fat_sectors; ++i) fat[fat_sids[i]] = OLE_FATSECT;
    for (uint32_t i = 0; i < difat_sectors; ++i) fat[difat_sids[i]] = OLE_DIFSECT;

    for (uint32_t i = 0; i < dir_sectors; ++i) {
        fat[dir_sids[i]] = (i + 1 < dir_sectors) ? dir_sids[i + 1] : OLE_ENDOFCHAIN;
    }
    for (uint32_t i = 0; i < minifat_sectors; ++i) {
        fat[minifat_sids[i]] = (i + 1 < minifat_sectors) ? minifat_sids[i + 1] : OLE_ENDOFCHAIN;
    }
    for (uint32_t i = 0; i < root_mini_sectors; ++i) {
        fat[root_mini_sids[i]] = (i + 1 < root_mini_sectors) ? root_mini_sids[i + 1] : OLE_ENDOFCHAIN;
    }

    /* MiniFAT & MiniStream */
    uint32_t *minifat = NULL;
    uint8_t *ministream = NULL;
    uint32_t *mini_pool = NULL;
    size_t mini_cursor = 0;
    if (total_mini_sectors > 0) {
        minifat = malloc(minifat_sectors * 128 * sizeof(uint32_t));
        ministream = calloc(root_mini_sectors * OLE_SECTOR, 1);
        mini_pool = malloc(total_mini_sectors * sizeof(uint32_t));
        if (!minifat || !ministream || !mini_pool) { perror("malloc"); exit(1); }
        for (uint32_t i = 0; i < minifat_sectors * 128; ++i) minifat[i] = OLE_FREESECT;
        for (uint32_t i = 0; i < total_mini_sectors; ++i) mini_pool[i] = i;
        if (fragment && total_mini_sectors > 2) shuffle_u32(mini_pool, total_mini_sectors);
    }

    /* Output file buffer */
    Buf out = {0};
    size_t file_bytes = OLE_SECTOR + (size_t)total_sectors * OLE_SECTOR;
    out.data = calloc(file_bytes, 1);
    if (!out.data) { perror("calloc"); exit(1); }
    out.len = out.cap = file_bytes;

    /* Populate streams */
    uint32_t *stream_starts = malloc((nstreams + 1) * sizeof(uint32_t));
    if (!stream_starts) { perror("malloc"); exit(1); }

    for (size_t i = 0; i < nstreams; ++i) {
        if (streams[i].len == 0) {
            stream_starts[i] = OLE_ENDOFCHAIN;
            continue;
        }
        if (streams[i].len < OLE_CUTOFF) {
            uint32_t cnt = (uint32_t)((streams[i].len + OLE_MINI - 1) / OLE_MINI);
            uint32_t *msids = mini_pool + mini_cursor;
            mini_cursor += cnt;
            stream_starts[i] = msids[0];
            for (uint32_t k = 0; k < cnt; ++k) {
                minifat[msids[k]] = (k + 1 < cnt) ? msids[k + 1] : OLE_ENDOFCHAIN;
                size_t off = (size_t)k * OLE_MINI;
                size_t chunk = streams[i].len - off;
                if (chunk > OLE_MINI) chunk = OLE_MINI;
                memcpy(ministream + (size_t)msids[k] * OLE_MINI, streams[i].data + off, chunk);
            }
            if (info && (strcmp(streams[i].name, "Workbook") == 0 || strcmp(streams[i].name, "Book") == 0)) {
                info->wb_start = msids[0];
                info->wb_is_mini = 1;
                info->wb_sector_count = cnt < 16 ? cnt : 16;
                for (uint32_t k = 0; k < info->wb_sector_count; ++k) info->wb_sectors[k] = msids[k];
            }
        } else {
            uint32_t cnt = (uint32_t)((streams[i].len + OLE_SECTOR - 1) / OLE_SECTOR);
            uint32_t *sids = pool + cursor;
            cursor += cnt;
            stream_starts[i] = sids[0];
            for (uint32_t k = 0; k < cnt; ++k) {
                fat[sids[k]] = (k + 1 < cnt) ? sids[k + 1] : OLE_ENDOFCHAIN;
                size_t off = (size_t)k * OLE_SECTOR;
                size_t chunk = streams[i].len - off;
                if (chunk > OLE_SECTOR) chunk = OLE_SECTOR;
                memcpy(out.data + OLE_SECTOR + (size_t)sids[k] * OLE_SECTOR, streams[i].data + off, chunk);
            }
            if (info && (strcmp(streams[i].name, "Workbook") == 0 || strcmp(streams[i].name, "Book") == 0)) {
                info->wb_start = sids[0];
                info->wb_is_mini = 0;
                info->wb_sector_count = cnt < 16 ? cnt : 16;
                for (uint32_t k = 0; k < info->wb_sector_count; ++k) info->wb_sectors[k] = sids[k];
            }
        }
    }

    /* Write Root MiniStream sectors */
    for (uint32_t i = 0; i < root_mini_sectors; ++i) {
        memcpy(out.data + OLE_SECTOR + (size_t)root_mini_sids[i] * OLE_SECTOR,
               ministream + (size_t)i * OLE_SECTOR, OLE_SECTOR);
    }

    /* Write MiniFAT sectors */
    for (uint32_t i = 0; i < minifat_sectors; ++i) {
        uint8_t *dst = out.data + OLE_SECTOR + (size_t)minifat_sids[i] * OLE_SECTOR;
        for (uint32_t j = 0; j < 128; ++j) {
            put_le32(dst + j * 4, minifat[i * 128 + j]);
        }
    }

    /* Write Directory sectors (slot 0 = Root Entry, slots 1..nstreams = binary tree) */
    uint8_t *dir_buf = calloc((size_t)dir_sectors * OLE_SECTOR, 1);
    if (!dir_buf) { perror("calloc"); exit(1); }
    write_dir_entry(dir_buf, "Root Entry", 5,
                    OLE_NO_ENTRY, OLE_NO_ENTRY, nstreams > 0 ? 1u : OLE_NO_ENTRY,
                    root_mini_sectors > 0 ? root_mini_sids[0] : OLE_ENDOFCHAIN,
                    root_mini_bytes);
    for (size_t i = 0; i < nstreams; ++i) {
        uint32_t idx = (uint32_t)(i + 1);
        uint32_t left = (idx * 2 <= nstreams) ? (idx * 2) : OLE_NO_ENTRY;
        uint32_t right = (idx * 2 + 1 <= nstreams) ? (idx * 2 + 1) : OLE_NO_ENTRY;
        write_dir_entry(dir_buf + (size_t)idx * 128, streams[i].name, 2,
                        left, right, OLE_NO_ENTRY,
                        stream_starts[i], (uint32_t)streams[i].len);
    }
    for (uint32_t i = 0; i < dir_sectors; ++i) {
        memcpy(out.data + OLE_SECTOR + (size_t)dir_sids[i] * OLE_SECTOR,
               dir_buf + (size_t)i * OLE_SECTOR, OLE_SECTOR);
    }
    free(dir_buf);

    /* Write FAT sectors */
    for (uint32_t i = 0; i < fat_sectors; ++i) {
        uint8_t *dst = out.data + OLE_SECTOR + (size_t)fat_sids[i] * OLE_SECTOR;
        for (uint32_t j = 0; j < 128; ++j) {
            put_le32(dst + j * 4, fat[i * 128 + j]);
        }
    }

    /* Write DIFAT sectors */
    for (uint32_t i = 0; i < difat_sectors; ++i) {
        uint8_t *dst = out.data + OLE_SECTOR + (size_t)difat_sids[i] * OLE_SECTOR;
        for (uint32_t j = 0; j < 127; ++j) {
            uint32_t fi = 109 + i * 127 + j;
            put_le32(dst + j * 4, (fi < fat_sectors) ? fat_sids[fi] : OLE_FREESECT);
        }
        put_le32(dst + 127 * 4, (i + 1 < difat_sectors) ? difat_sids[i + 1] : OLE_ENDOFCHAIN);
    }

    /* Write 512-byte OLE2 Header */
    static const uint8_t sig[8] = { 0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1 };
    memcpy(out.data, sig, 8);
    put_le16(out.data + 24, 0x003E);
    put_le16(out.data + 26, 0x0003);
    put_le16(out.data + 28, 0xFFFE);
    put_le16(out.data + 30, 9);
    put_le16(out.data + 32, 6);
    put_le32(out.data + 44, fat_sectors);
    put_le32(out.data + 48, dir_sids[0]);
    put_le32(out.data + 56, OLE_CUTOFF);
    put_le32(out.data + 60, minifat_sectors > 0 ? minifat_sids[0] : OLE_ENDOFCHAIN);
    put_le32(out.data + 64, minifat_sectors);
    put_le32(out.data + 68, difat_sectors > 0 ? difat_sids[0] : OLE_ENDOFCHAIN);
    put_le32(out.data + 72, difat_sectors);
    for (uint32_t i = 0; i < 109; ++i) {
        put_le32(out.data + 76 + i * 4, (i < fat_sectors) ? fat_sids[i] : OLE_FREESECT);
    }

    if (info) {
        info->dir_start = dir_sids[0];
        info->dif_start = difat_sectors > 0 ? difat_sids[0] : OLE_ENDOFCHAIN;
        info->sfat_start = minifat_sectors > 0 ? minifat_sids[0] : OLE_ENDOFCHAIN;
        info->num_fat = fat_sectors < 256 ? fat_sectors : 256;
        for (uint32_t i = 0; i < info->num_fat; ++i) info->fat_sectors[i] = fat_sids[i];
        info->num_minifat = minifat_sectors < 16 ? minifat_sectors : 16;
        for (uint32_t i = 0; i < info->num_minifat; ++i) info->minifat_sectors[i] = minifat_sids[i];
    }

    free(stream_starts);
    free(mini_pool);
    free(ministream);
    free(minifat);
    free(fat);
    free(pool);
    return out;
}

/* ==================== BIFF8 Record Helpers ==================== */

static void rec_begin(Buf *b, uint16_t kind, size_t *len_pos) {
    buf_u16(b, kind);
    *len_pos = b->len;
    buf_u16(b, 0);
}

static void rec_end(Buf *b, size_t len_pos) {
    size_t body = b->len - (len_pos + 2);
    if (body > 8224) {
        fprintf(stderr, "BIFF8 record too large: %zu\n", body);
        exit(1);
    }
    buf_put_u16_at(b, len_pos, (uint16_t)body);
}

static void emit_bof(Buf *b, uint16_t version, uint16_t substream_type) {
    size_t lp;
    rec_begin(b, 0x0809, &lp);
    buf_u16(b, version);
    buf_u16(b, substream_type);
    buf_u16(b, 0x0DBB);
    buf_u16(b, 0x07CC);
    buf_u32(b, 0);
    buf_u32(b, 0x00000006u);
    rec_end(b, lp);
}

static void emit_eof(Buf *b) {
    buf_u16(b, 0x000A);
    buf_u16(b, 0);
}

static void emit_codepage(Buf *b, uint16_t cp) {
    buf_u16(b, 0x0042);
    buf_u16(b, 2);
    buf_u16(b, cp);
}

static void emit_date1904(Buf *b, uint16_t flag) {
    buf_u16(b, 0x0022);
    buf_u16(b, 2);
    buf_u16(b, flag);
}

static void emit_format(Buf *b, uint16_t id, const char *ascii) {
    size_t lp;
    size_t n = strlen(ascii);
    rec_begin(b, 0x041E, &lp);
    buf_u16(b, id);
    buf_u16(b, (uint16_t)n);
    buf_u8(b, 0); /* compressed 8-bit */
    buf_push(b, ascii, n);
    rec_end(b, lp);
}

static void emit_xf8(Buf *b, uint16_t fmt_id) {
    size_t lp;
    rec_begin(b, 0x00E0, &lp);
    buf_u16(b, 0);       /* font */
    buf_u16(b, fmt_id);  /* format */
    buf_u16(b, 0x0001);  /* type */
    buf_u8(b, 0x20);     /* align */
    buf_u8(b, 0);        /* rotation */
    buf_u8(b, 0);        /* indent */
    buf_u8(b, 0);        /* usedattr */
    buf_u32(b, 0);       /* linestyle */
    buf_u32(b, 0);       /* linecolor */
    buf_u16(b, 0x20C0);  /* groundcolor */
    rec_end(b, lp);
}

static size_t emit_boundsheet_ascii(Buf *b, const char *name) {
    size_t lp;
    size_t n = strlen(name);
    rec_begin(b, 0x0085, &lp);
    size_t pos_off = b->len;
    buf_u32(b, 0); /* patched later */
    buf_u8(b, 0);  /* Visible */
    buf_u8(b, 0);  /* Worksheet */
    buf_u8(b, (uint8_t)n);
    buf_u8(b, 0);  /* compressed 8-bit */
    buf_push(b, name, n);
    rec_end(b, lp);
    return pos_off;
}

static size_t emit_boundsheet_utf16(Buf *b, const uint16_t *u16, size_t units) {
    size_t lp;
    rec_begin(b, 0x0085, &lp);
    size_t pos_off = b->len;
    buf_u32(b, 0);
    buf_u8(b, 0);
    buf_u8(b, 0);
    buf_u8(b, (uint8_t)units);
    buf_u8(b, 1); /* UTF-16LE */
    for (size_t i = 0; i < units; ++i) buf_u16(b, u16[i]);
    rec_end(b, lp);
    return pos_off;
}

static void emit_row(Buf *b, uint16_t row, uint16_t fcol, uint16_t lcol_excl, uint16_t flags) {
    size_t lp;
    rec_begin(b, 0x0208, &lp);
    buf_u16(b, row);
    buf_u16(b, fcol);
    buf_u16(b, lcol_excl);
    buf_u16(b, 0x00FF);
    buf_u16(b, 0);
    buf_u16(b, 0);
    buf_u16(b, flags);
    buf_u16(b, 0x000F);
    rec_end(b, lp);
}

static void emit_colinfo(Buf *b, uint16_t first, uint16_t last, uint16_t flags) {
    size_t lp;
    rec_begin(b, 0x007D, &lp);
    buf_u16(b, first);
    buf_u16(b, last);
    buf_u16(b, 2560);
    buf_u16(b, 0);
    buf_u16(b, flags);
    buf_u16(b, 0);
    rec_end(b, lp);
}

static void emit_rk(Buf *b, uint16_t row, uint16_t col, uint16_t xf, uint32_t rk) {
    buf_u16(b, 0x027E);
    buf_u16(b, 10);
    buf_u16(b, row);
    buf_u16(b, col);
    buf_u16(b, xf);
    buf_u32(b, rk);
}

static void emit_mulrk(Buf *b, uint16_t row, uint16_t first_col, uint16_t count,
                       const uint16_t *xfs, const uint32_t *rks) {
    size_t lp;
    rec_begin(b, 0x00BD, &lp);
    buf_u16(b, row);
    buf_u16(b, first_col);
    for (uint16_t i = 0; i < count; ++i) {
        buf_u16(b, xfs[i]);
        buf_u32(b, rks[i]);
    }
    buf_u16(b, (uint16_t)(first_col + count - 1));
    rec_end(b, lp);
}

static void emit_number(Buf *b, uint16_t row, uint16_t col, uint16_t xf, double val) {
    buf_u16(b, 0x0203);
    buf_u16(b, 14);
    buf_u16(b, row);
    buf_u16(b, col);
    buf_u16(b, xf);
    buf_f64(b, val);
}

static void emit_boolerr(Buf *b, uint16_t row, uint16_t col, uint16_t xf,
                         uint8_t val, uint8_t is_err) {
    buf_u16(b, 0x0205);
    buf_u16(b, 8);
    buf_u16(b, row);
    buf_u16(b, col);
    buf_u16(b, xf);
    buf_u8(b, val);
    buf_u8(b, is_err);
}

static void emit_labelsst(Buf *b, uint16_t row, uint16_t col, uint16_t xf, uint32_t idx) {
    buf_u16(b, 0x00FD);
    buf_u16(b, 10);
    buf_u16(b, row);
    buf_u16(b, col);
    buf_u16(b, xf);
    buf_u32(b, idx);
}

static void emit_label_narrow(Buf *b, uint16_t row, uint16_t col, uint16_t xf,
                              const uint8_t *bytes, uint16_t len) {
    size_t lp;
    rec_begin(b, 0x0204, &lp);
    buf_u16(b, row);
    buf_u16(b, col);
    buf_u16(b, xf);
    buf_u16(b, len);
    buf_u8(b, 0);
    buf_push(b, bytes, len);
    rec_end(b, lp);
}

static void emit_label_wide(Buf *b, uint16_t row, uint16_t col, uint16_t xf,
                            const uint16_t *u16, uint16_t units) {
    size_t lp;
    rec_begin(b, 0x0204, &lp);
    buf_u16(b, row);
    buf_u16(b, col);
    buf_u16(b, xf);
    buf_u16(b, units);
    buf_u8(b, 1);
    for (uint16_t i = 0; i < units; ++i) buf_u16(b, u16[i]);
    rec_end(b, lp);
}

static void emit_blank(Buf *b, uint16_t row, uint16_t col, uint16_t xf) {
    buf_u16(b, 0x0201);
    buf_u16(b, 6);
    buf_u16(b, row);
    buf_u16(b, col);
    buf_u16(b, xf);
}

static void emit_mulblank(Buf *b, uint16_t row, uint16_t first_col, uint16_t count, uint16_t xf) {
    size_t lp;
    rec_begin(b, 0x00BE, &lp);
    buf_u16(b, row);
    buf_u16(b, first_col);
    for (uint16_t i = 0; i < count; ++i) buf_u16(b, xf);
    buf_u16(b, (uint16_t)(first_col + count - 1));
    rec_end(b, lp);
}

static void emit_mergedcells(Buf *b, uint16_t r0, uint16_t r1, uint16_t c0, uint16_t c1) {
    size_t lp;
    rec_begin(b, 0x00E5, &lp);
    buf_u16(b, 1);
    buf_u16(b, r0);
    buf_u16(b, r1);
    buf_u16(b, c0);
    buf_u16(b, c1);
    rec_end(b, lp);
}

/* ==================== Seeded Value & SST Generators ==================== */

static const uint8_t BIFF_ERRORS[8] = {
    0x00, 0x07, 0x0F, 0x17, 0x1D, 0x24, 0x2A, 0x2B
};

static uint32_t next_rk(void) {
    uint64_t r = splitmix64();
    uint32_t mode = (uint32_t)(r & 3u);
    r >>= 2;
    if (mode == 0) {
        /* signed 30-bit integer */
        int32_t v = (int32_t)((r % 2000001ULL)) - 1000000;
        return (((uint32_t)v) << 2) | 0x02u;
    } else if (mode == 1) {
        /* signed 30-bit integer / 100 */
        int32_t v = (int32_t)((r % 4000001ULL)) - 2000000;
        return (((uint32_t)v) << 2) | 0x03u;
    } else if (mode == 2) {
        /* IEEE-754 float RK */
        double d = (double)((int32_t)(r % 65536ULL) - 32768) * 0.25;
        uint64_t bits;
        memcpy(&bits, &d, 8);
        return (uint32_t)(bits >> 32) & 0xFFFFFFFCu;
    } else {
        /* IEEE-754 float RK / 100 */
        double d = (double)((int32_t)(r % 65536ULL) - 32768) * 1.5;
        uint64_t bits;
        memcpy(&bits, &d, 8);
        return ((uint32_t)(bits >> 32) & 0xFFFFFFFCu) | 0x01u;
    }
}

static double next_number(void) {
    uint64_t r = splitmix64();
    int64_t mant = (int64_t)(r % 2000000001ULL) - 1000000000LL;
    double scale = 1.0;
    switch ((r >> 32) & 3u) {
        case 0: scale = 1e-4; break;
        case 1: scale = 1e-2; break;
        case 2: scale = 1.0; break;
        default: scale = 1e-6; break;
    }
    return (double)mant * scale;
}

typedef struct {
    Buf *out;
    size_t rec_len_pos;
    size_t rec_body;
    size_t max_body;
    uint32_t continue_count;
} SstWriter;

static void sst_begin(SstWriter *w, Buf *out, uint32_t cst_total, uint32_t cst_unique, size_t max_body) {
    w->out = out;
    w->max_body = max_body;
    w->continue_count = 0;
    rec_begin(out, 0x00FC, &w->rec_len_pos);
    buf_u32(out, cst_total);
    buf_u32(out, cst_unique);
    w->rec_body = 8;
}

static void sst_new_continue(SstWriter *w) {
    rec_end(w->out, w->rec_len_pos);
    rec_begin(w->out, 0x003C, &w->rec_len_pos);
    w->rec_body = 0;
    w->continue_count++;
}

static void sst_finish(SstWriter *w) {
    rec_end(w->out, w->rec_len_pos);
}

/* Write one SST string, cleanly splitting across CONTINUE boundaries when needed.
 * Never splits a UTF-16 surrogate pair across a CONTINUE boundary. */
static void sst_add_string(SstWriter *w, int wide, const uint8_t *narrow,
                           const uint16_t *u16, uint16_t units,
                           uint16_t rich_runs, uint32_t phonetic_bytes) {
    uint8_t flags = (uint8_t)(wide ? 1 : 0);
    size_t hdr = 3;
    if (rich_runs > 0) { flags |= 0x08; hdr += 2; }
    if (phonetic_bytes > 0) { flags |= 0x04; hdr += 4; }
    size_t min_first = hdr + (units > 0 ? (wide ? 4u : 1u) : 0u);
    if (w->rec_body + min_first > w->max_body) {
        sst_new_continue(w);
    }
    buf_u16(w->out, units);
    buf_u8(w->out, flags);
    if (rich_runs > 0) buf_u16(w->out, rich_runs);
    if (phonetic_bytes > 0) buf_u32(w->out, phonetic_bytes);
    w->rec_body += hdr;

    uint16_t pos = 0;
    while (pos < units) {
        size_t avail = w->max_body - w->rec_body;
        size_t step = wide ? (avail / 2) : avail;
        if (step == 0 || (wide && step == 1 && pos + 1 < units &&
                          u16[pos] >= 0xD800 && u16[pos] <= 0xDBFF)) {
            sst_new_continue(w);
            buf_u8(w->out, (uint8_t)(wide ? 1 : 0));
            w->rec_body += 1;
            continue;
        }
        if (step > (size_t)(units - pos)) step = (size_t)(units - pos);
        /* Avoid splitting a surrogate pair at the end of the chunk */
        if (wide && pos + step < units &&
            u16[pos + step - 1] >= 0xD800 && u16[pos + step - 1] <= 0xDBFF) {
            step--;
        }
        if (wide) {
            for (size_t k = 0; k < step; ++k) buf_u16(w->out, u16[pos + k]);
            w->rec_body += step * 2;
        } else {
            buf_push(w->out, narrow + pos, step);
            w->rec_body += step;
        }
        pos += (uint16_t)step;
    }

    /* Rich-text runs: 4 bytes each, no flag byte on CONTINUE */
    uint32_t rt_rem = rich_runs;
    while (rt_rem > 0) {
        size_t avail = (w->max_body - w->rec_body) / 4;
        if (avail == 0) {
            sst_new_continue(w);
            continue;
        }
        uint32_t take = (rt_rem < avail) ? rt_rem : (uint32_t)avail;
        for (uint32_t k = 0; k < take; ++k) {
            buf_u16(w->out, (uint16_t)(k & 7));
            buf_u16(w->out, 0);
        }
        w->rec_body += (size_t)take * 4;
        rt_rem -= take;
    }

    /* Phonetic bytes: no flag byte on CONTINUE */
    uint32_t ph_rem = phonetic_bytes;
    while (ph_rem > 0) {
        size_t avail = w->max_body - w->rec_body;
        if (avail == 0) {
            sst_new_continue(w);
            continue;
        }
        uint32_t take = (ph_rem < avail) ? ph_rem : (uint32_t)avail;
        for (uint32_t k = 0; k < take; ++k) buf_u8(w->out, (uint8_t)(0x41 + (k % 26)));
        w->rec_body += take;
        ph_rem -= take;
    }
}

static void emit_seeded_sst(Buf *b, uint32_t unique_count, uint32_t total_refs,
                            int utf16_pct, size_t max_body) {
    static const uint16_t WIDE_POOL[] = {
        0x0394, 0x03A9, 0x03B1, 0x03B2, 0x0416, 0x042F, 0x20AC, 0x00A5,
        0x2713, 0x6771, 0x4EAC, 0x4F1A, 0x8A08, 0x00E9, 0x00FC, 0x00F1
    };
    static const uint8_t LATIN1_POOL[] = {
        0xE9, 0xFC, 0xF1, 0xA3, 0xA7, 0xDF, 0xA9, 0xC4, 0xD6, 0xDC
    };
    SstWriter sw;
    sst_begin(&sw, b, total_refs >= unique_count ? total_refs : unique_count, unique_count, max_body);
    uint8_t nbuf[96];
    uint16_t wbuf[96];
    for (uint32_t i = 0; i < unique_count; ++i) {
        uint64_t r = splitmix64();
        int is_wide = ((int)(r % 100) < utf16_pct);
        uint16_t rich = ((r >> 8) % 29 == 0) ? (uint16_t)(1 + ((r >> 16) & 3)) : 0;
        uint32_t phon = ((r >> 12) % 37 == 0) ? (uint32_t)(8 + ((r >> 20) & 15)) : 0;
        uint16_t len = (uint16_t)(8 + ((r >> 24) % 40));
        if (!is_wide) {
            int latin1 = ((r >> 32) % 3 == 0);
            for (uint16_t k = 0; k < len; ++k) {
                uint64_t c = splitmix64();
                if (latin1 && (k % 5 == 0)) {
                    nbuf[k] = LATIN1_POOL[c % sizeof(LATIN1_POOL)];
                } else {
                    nbuf[k] = (uint8_t)(0x21 + (c % 94));
                }
            }
            sst_add_string(&sw, 0, nbuf, NULL, len, rich, phon);
        } else {
            uint16_t out_u = 0;
            int add_surr = ((r >> 40) % 7 == 0);
            for (uint16_t k = 0; k < len && out_u + 2 < 90; ++k) {
                uint64_t c = splitmix64();
                if (add_surr && k == 3) {
                    /* U+10437 DESERET SMALL LETTER YEE -> D801 DC37 */
                    wbuf[out_u++] = 0xD801;
                    wbuf[out_u++] = 0xDC37;
                } else if (k % 3 == 0) {
                    wbuf[out_u++] = WIDE_POOL[c % (sizeof(WIDE_POOL) / sizeof(WIDE_POOL[0]))];
                } else {
                    wbuf[out_u++] = (uint16_t)(0x30 + (c % 75));
                }
            }
            sst_add_string(&sw, 1, NULL, wbuf, out_u, rich, phon);
        }
    }
    sst_finish(&sw);
}

static void emit_standard_styles(Buf *b) {
    emit_format(b, 164, "0.00");
    emit_format(b, 165, "#,##0.00");
    emit_format(b, 166, "0.0000");
    static const uint16_t FMTS[8] = { 0, 1, 2, 3, 4, 164, 165, 166 };
    for (int i = 0; i < 8; ++i) emit_xf8(b, FMTS[i]);
}

/* ==================== 12 Valid Workbooks (~24 MiB) ==================== */

/* book-0: Dense 65,536 x 32 numeric + bool/err sheet (~14.5 MiB -> DIFAT + fragmented FAT) */
static Buf make_book_0(void) {
    Buf wb = {0};
    emit_bof(&wb, 0x0600, 0x0005);
    emit_codepage(&wb, 1200);
    emit_date1904(&wb, 0);
    emit_standard_styles(&wb);
    size_t bs = emit_boundsheet_ascii(&wb, "Dense65536");
    emit_eof(&wb);

    buf_put_u32_at(&wb, bs, (uint32_t)wb.len);
    emit_bof(&wb, 0x0600, 0x0010);
    uint16_t xfs[30];
    uint32_t rks[30];
    for (uint32_t r = 0; r < 65536; ++r) {
        for (uint16_t c = 0; c < 30; ++c) {
            xfs[c] = (uint16_t)((r + c) & 7);
            rks[c] = next_rk();
        }
        emit_mulrk(&wb, (uint16_t)r, 0, 30, xfs, rks);
        if ((r & 1u) == 0) {
            emit_number(&wb, (uint16_t)r, 30, 0, next_number());
            uint64_t q = splitmix64();
            if (q & 1u) {
                emit_boolerr(&wb, (uint16_t)r, 31, 0, (uint8_t)((q >> 1) & 1u), 0);
            } else {
                emit_boolerr(&wb, (uint16_t)r, 31, 0, BIFF_ERRORS[(q >> 1) & 7u], 1);
            }
        } else {
            emit_rk(&wb, (uint16_t)r, 30, 1, next_rk());
            emit_number(&wb, (uint16_t)r, 31, 2, next_number());
        }
    }
    emit_eof(&wb);

    uint8_t meta[320];
    for (size_t i = 0; i < sizeof(meta); ++i) meta[i] = (uint8_t)(splitmix64() & 0xff);
    OleStreamSpec specs[2] = {
        { "Workbook", wb.data, wb.len },
        { "MiniMeta", meta, sizeof(meta) }
    };
    Buf ole = build_ole2(specs, 2, 1, NULL);
    buf_free(&wb);
    return ole;
}

/* book-1: Large SST (55,000 unique strings, ~40 CONTINUE records, mixed 8-bit/UTF-16LE) + 2 sheets */
static Buf make_book_1(void) {
    Buf wb = {0};
    const uint32_t NSTR = 55000;
    const uint16_t ROWS = 2048;
    const uint16_t COLS = 16;
    emit_bof(&wb, 0x0600, 0x0005);
    emit_codepage(&wb, 1200);
    emit_date1904(&wb, 0);
    emit_standard_styles(&wb);
    size_t bs0 = emit_boundsheet_ascii(&wb, "StringsA");
    size_t bs1 = emit_boundsheet_ascii(&wb, "StringsB");
    emit_seeded_sst(&wb, NSTR, (uint32_t)ROWS * COLS * 2, 45, 7600);
    emit_eof(&wb);

    size_t bss[2] = { bs0, bs1 };
    for (int s = 0; s < 2; ++s) {
        buf_put_u32_at(&wb, bss[s], (uint32_t)wb.len);
        emit_bof(&wb, 0x0600, 0x0010);
        for (uint16_t r = 0; r < ROWS; ++r) {
            for (uint16_t c = 0; c < COLS; ++c) {
                uint64_t q = splitmix64();
                if (c == 15 && (r & 7) == 0) {
                    uint8_t tmp[16];
                    for (int k = 0; k < 16; ++k) tmp[k] = (uint8_t)(0x41 + ((q >> (k * 3)) % 26));
                    emit_label_narrow(&wb, r, c, 0, tmp, 16);
                } else {
                    uint32_t idx = (uint32_t)(q % NSTR);
                    emit_labelsst(&wb, r, c, (uint16_t)(c & 7), idx);
                }
            }
        }
        emit_eof(&wb);
    }

    uint8_t meta[512];
    for (size_t i = 0; i < sizeof(meta); ++i) meta[i] = (uint8_t)(splitmix64() & 0xff);
    OleStreamSpec specs[2] = {
        { "Workbook", wb.data, wb.len },
        { "MiniMeta", meta, sizeof(meta) }
    };
    Buf ole = build_ole2(specs, 2, 1, NULL);
    buf_free(&wb);
    return ole;
}

/* book-2: UTF-16LE-heavy SST (40,000 strings across ~35 CONTINUE) + UTF-16LE sheet names + Date1904 */
static Buf make_book_2(void) {
    Buf wb = {0};
    const uint32_t NSTR = 40000;
    const uint16_t ROWS = 1024;
    const uint16_t COLS = 16;
    emit_bof(&wb, 0x0600, 0x0005);
    emit_codepage(&wb, 1200);
    emit_date1904(&wb, 1);
    emit_standard_styles(&wb);
    static const uint16_t name0[] = { 'C','a','t','a','l','o','g','_',0x0394 };
    static const uint16_t name1[] = { 'L','e','d','g','e','r','_',0x20AC };
    static const uint16_t name2[] = { 'N','o','t','e','s','_',0x6771,0x4EAC };
    size_t bss[3];
    bss[0] = emit_boundsheet_utf16(&wb, name0, sizeof(name0) / 2);
    bss[1] = emit_boundsheet_utf16(&wb, name1, sizeof(name1) / 2);
    bss[2] = emit_boundsheet_utf16(&wb, name2, sizeof(name2) / 2);
    emit_seeded_sst(&wb, NSTR, (uint32_t)ROWS * COLS * 3, 75, 7200);
    emit_eof(&wb);

    for (int s = 0; s < 3; ++s) {
        buf_put_u32_at(&wb, bss[s], (uint32_t)wb.len);
        emit_bof(&wb, 0x0600, 0x0010);
        for (uint16_t r = 0; r < ROWS; ++r) {
            for (uint16_t c = 0; c < COLS; ++c) {
                uint64_t q = splitmix64();
                if (c < 10) {
                    emit_labelsst(&wb, r, c, 0, (uint32_t)(q % NSTR));
                } else if (c == 10) {
                    uint16_t w[8] = { 0x6771, 0x4EAC, 0x0394, 0x20AC,
                                      (uint16_t)('A' + (r % 26)), (uint16_t)('0' + (s % 10)),
                                      0x00E9, 0x2713 };
                    emit_label_wide(&wb, r, c, 0, w, 8);
                } else if (c < 14) {
                    emit_rk(&wb, r, c, 1, next_rk());
                } else if (c == 14) {
                    emit_number(&wb, r, c, 2, next_number());
                } else {
                    emit_boolerr(&wb, r, c, 0, (uint8_t)(q & 1u), 0);
                }
            }
        }
        emit_eof(&wb);
    }

    OleStreamSpec specs[1] = { { "Workbook", wb.data, wb.len } };
    Buf ole = build_ole2(specs, 1, 1, NULL);
    buf_free(&wb);
    return ole;
}

/* book-3..5: Multi-sheet financial ledgers (6 sheets each, mixed records + ROW/COLINFO/MERGEDCELLS) */
static Buf make_ledger_book(uint16_t rows_per_sheet, uint32_t sst_count) {
    Buf wb = {0};
    static const char *NAMES[6] = {
        "Summary", "Q1_Revenue", "Q2_Revenue", "Q3_Revenue", "Q4_Revenue", "Adjustments"
    };
    emit_bof(&wb, 0x0600, 0x0005);
    emit_codepage(&wb, 1200);
    emit_date1904(&wb, 0);
    emit_standard_styles(&wb);
    size_t bss[6];
    for (int s = 0; s < 6; ++s) bss[s] = emit_boundsheet_ascii(&wb, NAMES[s]);
    emit_seeded_sst(&wb, sst_count, (uint32_t)rows_per_sheet * 24, 30, 7400);
    emit_eof(&wb);

    for (int s = 0; s < 6; ++s) {
        buf_put_u32_at(&wb, bss[s], (uint32_t)wb.len);
        emit_bof(&wb, 0x0600, 0x0010);
        emit_colinfo(&wb, 0, 3, 0);
        emit_colinfo(&wb, 4, 15, 0);
        uint16_t xfs[8];
        uint32_t rks[8];
        for (uint16_t r = 0; r < rows_per_sheet; ++r) {
            emit_row(&wb, r, 0, 16, 0);
            if (r == 0) {
                /* Header row with merged title A1:B1 (follower B1 left blank) */
                emit_labelsst(&wb, 0, 0, 0, (uint32_t)(splitmix64() % sst_count));
                emit_blank(&wb, 0, 1, 0);
                for (uint16_t c = 2; c < 16; ++c) {
                    emit_labelsst(&wb, 0, c, 0, (uint32_t)(splitmix64() % sst_count));
                }
                continue;
            }
            emit_labelsst(&wb, r, 0, 0, (uint32_t)(splitmix64() % sst_count));
            emit_labelsst(&wb, r, 1, 0, (uint32_t)(splitmix64() % sst_count));
            for (uint16_t k = 0; k < 8; ++k) {
                xfs[k] = (uint16_t)(k & 7);
                rks[k] = next_rk();
            }
            emit_mulrk(&wb, r, 2, 8, xfs, rks);
            emit_number(&wb, r, 10, 5, next_number());
            emit_number(&wb, r, 11, 6, next_number());
            emit_rk(&wb, r, 12, 3, next_rk());
            if ((r & 3) == 0) {
                emit_mulblank(&wb, r, 13, 2, 0);
            } else {
                emit_number(&wb, r, 13, 4, next_number());
                emit_labelsst(&wb, r, 14, 0, (uint32_t)(splitmix64() % sst_count));
            }
            uint64_t q = splitmix64();
            if ((q & 3u) == 0) {
                emit_boolerr(&wb, r, 15, 0, BIFF_ERRORS[(q >> 2) & 7u], 1);
            } else {
                emit_boolerr(&wb, r, 15, 0, (uint8_t)((q >> 2) & 1u), 0);
            }
        }
        emit_mergedcells(&wb, 0, 0, 0, 1);
        emit_eof(&wb);
    }

    uint8_t meta[192];
    for (size_t i = 0; i < sizeof(meta); ++i) meta[i] = (uint8_t)(splitmix64() & 0xff);
    OleStreamSpec specs[2] = {
        { "Workbook", wb.data, wb.len },
        { "MiniMeta", meta, sizeof(meta) }
    };
    Buf ole = build_ole2(specs, 2, 1, NULL);
    buf_free(&wb);
    return ole;
}

/* book-6..8: Mixed sparse/edge-case numeric & error workbooks (4 sheets each) */
static Buf make_edge_book(uint16_t rows_per_sheet, uint32_t sst_count) {
    Buf wb = {0};
    static const char *NAMES[4] = { "Edges", "Overwrites", "Sparse", "Errors" };
    emit_bof(&wb, 0x0600, 0x0005);
    emit_codepage(&wb, 1200);
    emit_date1904(&wb, 0);
    emit_standard_styles(&wb);
    size_t bss[4];
    for (int s = 0; s < 4; ++s) bss[s] = emit_boundsheet_ascii(&wb, NAMES[s]);
    emit_seeded_sst(&wb, sst_count, (uint32_t)rows_per_sheet * 16, 50, 5000);
    emit_eof(&wb);

    static const uint32_t EDGE_RKS[8] = {
        0x00000002u, /* 0 */
        0x7FFFFFFEu, /* +536870911 */
        0x80000002u, /* -536870912 */
        0xFFFFFFFEu, /* -1 */
        0xFFFFFFFFu, /* -1 / 100 = -0.01 */
        0x3FF00000u, /* 1.0 */
        0xBFF00001u, /* -1.0 / 100 = -0.01 */
        0x40590001u  /* 100.0 / 100 = 1.0 */
    };
    static const double EDGE_DOUBLES[8] = {
        0.0, -0.0, 1e-100, -1e100, 3.141592653589793, -2.718281828459045,
        9007199254740991.0, -9007199254740991.0
    };

    for (int s = 0; s < 4; ++s) {
        buf_put_u32_at(&wb, bss[s], (uint32_t)wb.len);
        emit_bof(&wb, 0x0600, 0x0010);
        for (uint16_t r = 0; r < rows_per_sheet; ++r) {
            if (s == 0) {
                for (uint16_t c = 0; c < 8; ++c) emit_rk(&wb, r, c, 0, EDGE_RKS[(r + c) & 7]);
                for (uint16_t c = 0; c < 8; ++c) emit_number(&wb, r, (uint16_t)(8 + c), 0, EDGE_DOUBLES[(r + c) & 7]);
            } else if (s == 1) {
                for (uint16_t c = 0; c < 12; ++c) {
                    emit_rk(&wb, r, c, 0, next_rk());
                    if ((r + c) % 3 == 0) emit_number(&wb, r, c, 1, next_number());
                }
            } else if (s == 2) {
                emit_labelsst(&wb, r, 0, 0, (uint32_t)(splitmix64() % sst_count));
                if ((r & 1) == 0) emit_mulblank(&wb, r, 1, 10, 0);
                emit_rk(&wb, r, 11, 0, next_rk());
            } else {
                for (uint16_t c = 0; c < 8; ++c) {
                    emit_boolerr(&wb, r, c, 0, BIFF_ERRORS[(r + c) & 7], 1);
                }
                for (uint16_t c = 8; c < 12; ++c) {
                    emit_boolerr(&wb, r, c, 0, (uint8_t)((r + c) & 1), 0);
                }
            }
        }
        emit_eof(&wb);
    }

    OleStreamSpec specs[1] = { { "Workbook", wb.data, wb.len } };
    Buf ole = build_ole2(specs, 1, 1, NULL);
    buf_free(&wb);
    return ole;
}

/* book-9: Wide 256-column x 256-row grid (max BIFF8 column IV) */
static Buf make_wide_book(void) {
    Buf wb = {0};
    emit_bof(&wb, 0x0600, 0x0005);
    emit_codepage(&wb, 1200);
    emit_date1904(&wb, 0);
    emit_standard_styles(&wb);
    size_t bs = emit_boundsheet_ascii(&wb, "Wide256");
    emit_seeded_sst(&wb, 1024, 8192, 40, 4096);
    emit_eof(&wb);

    buf_put_u32_at(&wb, bs, (uint32_t)wb.len);
    emit_bof(&wb, 0x0600, 0x0010);
    uint16_t xfs[64];
    uint32_t rks[64];
    for (uint16_t r = 0; r < 256; ++r) {
        for (uint16_t blk = 0; blk < 3; ++blk) {
            for (uint16_t k = 0; k < 64; ++k) {
                xfs[k] = (uint16_t)(k & 7);
                rks[k] = next_rk();
            }
            emit_mulrk(&wb, r, (uint16_t)(blk * 64), 64, xfs, rks);
        }
        for (uint16_t c = 192; c < 256; ++c) {
            if ((c & 3) == 0) emit_labelsst(&wb, r, c, 0, (uint32_t)(splitmix64() % 1024));
            else if ((c & 3) == 1) emit_number(&wb, r, c, 1, next_number());
            else if ((c & 3) == 2) emit_rk(&wb, r, c, 2, next_rk());
            else emit_boolerr(&wb, r, c, 0, (uint8_t)((r + c) & 1), 0);
        }
    }
    emit_eof(&wb);

    OleStreamSpec specs[1] = { { "Workbook", wb.data, wb.len } };
    Buf ole = build_ole2(specs, 1, 1, NULL);
    buf_free(&wb);
    return ole;
}

/* book-10 & book-11: Small workbooks whose Workbook stream (<4096 B) lives inside MiniFAT! */
static Buf make_minifat_book(int variant) {
    Buf wb = {0};
    emit_bof(&wb, 0x0600, 0x0005);
    emit_codepage(&wb, 1200);
    emit_date1904(&wb, (uint16_t)(variant & 1));
    emit_standard_styles(&wb);
    size_t bs0 = emit_boundsheet_ascii(&wb, variant == 0 ? "MiniNum" : "MiniAlpha");
    size_t bs1 = emit_boundsheet_ascii(&wb, variant == 0 ? "MiniStr" : "MiniBeta");
    emit_seeded_sst(&wb, 24, 64, 50, 2048);
    emit_eof(&wb);

    buf_put_u32_at(&wb, bs0, (uint32_t)wb.len);
    emit_bof(&wb, 0x0600, 0x0010);
    uint16_t xfs[6];
    uint32_t rks[6];
    for (uint16_t r = 0; r < 12; ++r) {
        for (uint16_t k = 0; k < 6; ++k) { xfs[k] = 0; rks[k] = next_rk(); }
        emit_mulrk(&wb, r, 0, 6, xfs, rks);
        emit_number(&wb, r, 6, 1, next_number());
        emit_boolerr(&wb, r, 7, 0, (r & 1) ? BIFF_ERRORS[r & 7] : (uint8_t)(r & 1), (uint8_t)(r & 1));
    }
    emit_eof(&wb);

    buf_put_u32_at(&wb, bs1, (uint32_t)wb.len);
    emit_bof(&wb, 0x0600, 0x0010);
    for (uint16_t r = 0; r < 10; ++r) {
        for (uint16_t c = 0; c < 4; ++c) {
            emit_labelsst(&wb, r, c, 0, (uint32_t)((r * 4 + c) % 24));
        }
    }
    emit_eof(&wb);

    if (wb.len >= OLE_CUTOFF) {
        fprintf(stderr, "MiniFAT book exceeded 4096 bytes: %zu\n", wb.len);
        exit(1);
    }
    uint8_t pad[384];
    for (size_t i = 0; i < sizeof(pad); ++i) pad[i] = (uint8_t)(splitmix64() & 0xff);
    OleStreamSpec specs[2] = {
        { "Workbook", wb.data, wb.len },
        { "AuxMini", pad, sizeof(pad) }
    };
    Buf ole = build_ole2(specs, 2, 1, NULL);
    buf_free(&wb);
    return ole;
}

/* ==================== 64 Malformed Negative Files ==================== */

static Buf make_tiny_valid_wb(int biff5, int encrypted, int out_of_range_sst, uint32_t bad_sst_idx) {
    Buf wb = {0};
    emit_bof(&wb, biff5 ? 0x0500 : 0x0600, 0x0005);
    emit_codepage(&wb, 1200);
    if (encrypted) {
        size_t lp;
        rec_begin(&wb, 0x002F, &lp);
        buf_u16(&wb, 0x0001); /* RC4 encryption type */
        buf_u32(&wb, 0x00010001u);
        buf_u32(&wb, 0xDEADBEEFu);
        rec_end(&wb, lp);
    }
    emit_standard_styles(&wb);
    size_t bs = 0;
    if (biff5) {
        size_t lp;
        rec_begin(&wb, 0x0085, &lp);
        bs = wb.len;
        buf_u32(&wb, 0);
        buf_u8(&wb, 0);
        buf_u8(&wb, 0);
        buf_u8(&wb, 5);
        buf_push(&wb, "Sheet", 5);
        rec_end(&wb, lp);
    } else {
        bs = emit_boundsheet_ascii(&wb, "Sheet1");
    }
    if (!biff5) {
        emit_seeded_sst(&wb, 4, 8, 25, 1024);
    }
    emit_eof(&wb);

    buf_put_u32_at(&wb, bs, (uint32_t)wb.len);
    emit_bof(&wb, biff5 ? 0x0500 : 0x0600, 0x0010);
    if (out_of_range_sst) {
        emit_labelsst(&wb, 0, 0, 0, bad_sst_idx);
    } else {
        emit_rk(&wb, 0, 0, 0, 0x0000000Au);
    }
    emit_eof(&wb);
    return wb;
}

static void pad_globals_regular(Buf *wb) {
    /* Pad globals substream past 4096 bytes with valid FORMAT records so stream uses regular FAT */
    uint16_t fid = 200;
    while (wb->len < 4200) {
        emit_format(wb, fid++, "0.000000000000000000000000000000");
    }
}

/* Ensure stream >= 4096 bytes when testing regular FAT chains */
static Buf pad_wb_regular(Buf wb) {
    if (wb.len < 5120) {
        wb.len -= 4; /* strip EOF */
        uint16_t r = 1;
        while (wb.len + 20 < 6144) {
            emit_rk(&wb, r++, 0, 0, 0x0000000Au);
        }
        emit_eof(&wb);
    }
    return wb;
}

static void generate_negatives(const char *dir) {
    char path[512];
    int id = 0;

    /* Group 1 (0..11): 12 bad OLE2 signature / header / truncation -> E_CONTAINER_OPEN */
    for (int i = 0; i < 12; ++i) {
        Buf b = {0};
        if (i == 0) {
            /* empty file */
        } else if (i == 1) {
            const char *s = "NOT_AN_OLE2_FILE";
            buf_push(&b, s, strlen(s));
        } else if (i == 2) {
            /* truncated header (256 bytes with valid signature) */
            Buf wb = make_tiny_valid_wb(0, 0, 0, 0);
            OleStreamSpec sp[1] = { { "Workbook", wb.data, wb.len } };
            b = build_ole2(sp, 1, 0, NULL);
            b.len = 256;
            buf_free(&wb);
        } else {
            Buf wb = make_tiny_valid_wb(0, 0, 0, 0);
            OleStreamSpec sp[1] = { { "Workbook", wb.data, wb.len } };
            b = build_ole2(sp, 1, 0, NULL);
            buf_free(&wb);
            if (i == 3) b.data[0] ^= 0xFF; /* corrupt magic byte 0 */
            else if (i == 4) b.data[7] ^= 0x55; /* corrupt magic byte 7 */
            else if (i == 5) put_le16(b.data + 28, 0xFEFF); /* bad byte order */
            else if (i == 6) put_le16(b.data + 30, 10); /* invalid sector shift */
            else if (i == 7) put_le16(b.data + 32, 5); /* invalid mini shift */
            else if (i == 8) { put_le32(b.data + 44, 0); put_le32(b.data + 76, OLE_FREESECT); } /* cfat = 0, no FAT */
            else if (i == 9) put_le32(b.data + 48, 9999); /* bad dirstart */
            else if (i == 10) b.len = 512; /* header only, no sectors */
            else {
                /* corrupt Root Entry name byte length (100 > 64) */
                uint32_t dirstart = (uint32_t)b.data[48] | ((uint32_t)b.data[49] << 8)
                                  | ((uint32_t)b.data[50] << 16) | ((uint32_t)b.data[51] << 24);
                put_le16(b.data + OLE_SECTOR + (size_t)dirstart * OLE_SECTOR + 64, 100);
            }
        }
        snprintf(path, sizeof(path), "%s/bad-%d.xls", dir, id++);
        write_file(path, b.data, b.len);
        buf_free(&b);
    }

    /* Group 2 (12..23): 12 cyclic FAT / DIFAT / MiniFAT chains */
    /* 12..17: directory FAT cycles & DIFAT self-loop -> E_CONTAINER_OPEN */
    for (int i = 0; i < 6; ++i) {
        Buf wb = pad_wb_regular(make_tiny_valid_wb(0, 0, 0, 0));
        OleLayout info;
        /* Add 8 streams so directory spans 3 sectors (9 entries -> 3 sectors) */
        uint8_t d1[64] = {1}, d2[64] = {2}, d3[64] = {3}, d4[64] = {4};
        uint8_t d5[64] = {5}, d6[64] = {6}, d7[64] = {7}, d8[64] = {8};
        OleStreamSpec sp[9] = {
            { "Workbook", wb.data, wb.len },
            { "S1", d1, sizeof(d1) },
            { "S2", d2, sizeof(d2) },
            { "S3", d3, sizeof(d3) },
            { "S4", d4, sizeof(d4) },
            { "S5", d5, sizeof(d5) },
            { "S6", d6, sizeof(d6) },
            { "S7", d7, sizeof(d7) },
            { "S8", d8, sizeof(d8) }
        };
        Buf b = build_ole2(sp, 9, 0, &info);
        uint32_t fat0_off = OLE_SECTOR + info.fat_sectors[0] * OLE_SECTOR;
        if (i == 0) {
            /* directory sector self-loop */
            put_le32(b.data + fat0_off + info.dir_start * 4, info.dir_start);
        } else if (i == 1) {
            /* directory 2-cycle: dir_start -> next -> dir_start */
            uint32_t d1s = (uint32_t)b.data[fat0_off + info.dir_start * 4]
                         | ((uint32_t)b.data[fat0_off + info.dir_start * 4 + 1] << 8)
                         | ((uint32_t)b.data[fat0_off + info.dir_start * 4 + 2] << 16)
                         | ((uint32_t)b.data[fat0_off + info.dir_start * 4 + 3] << 24);
            put_le32(b.data + fat0_off + d1s * 4, info.dir_start);
        } else if (i == 2) {
            /* directory points to out-of-range sector */
            put_le32(b.data + fat0_off + info.dir_start * 4, 0x00010000u);
        } else if (i == 3) {
            /* directory chain points into FAT sector */
            put_le32(b.data + fat0_off + info.dir_start * 4, info.fat_sectors[0]);
        } else if (i == 4) {
            /* DIFAT self-loop: point difstart to sector and put itself in next link */
            uint32_t s = info.wb_sectors[0];
            put_le32(b.data + 68, s);
            put_le32(b.data + 72, 1);
            for (int k = 0; k < 127; ++k) put_le32(b.data + OLE_SECTOR + s * OLE_SECTOR + k * 4, OLE_FREESECT);
            put_le32(b.data + OLE_SECTOR + s * OLE_SECTOR + 127 * 4, s);
        } else {
            /* directory 3-cycle: dir0 -> dir1 -> dir2 -> dir0 */
            uint32_t d1s = (uint32_t)b.data[fat0_off + info.dir_start * 4]
                         | ((uint32_t)b.data[fat0_off + info.dir_start * 4 + 1] << 8)
                         | ((uint32_t)b.data[fat0_off + info.dir_start * 4 + 2] << 16)
                         | ((uint32_t)b.data[fat0_off + info.dir_start * 4 + 3] << 24);
            uint32_t d2s = (uint32_t)b.data[fat0_off + d1s * 4]
                         | ((uint32_t)b.data[fat0_off + d1s * 4 + 1] << 8)
                         | ((uint32_t)b.data[fat0_off + d1s * 4 + 2] << 16)
                         | ((uint32_t)b.data[fat0_off + d1s * 4 + 3] << 24);
            put_le32(b.data + fat0_off + d2s * 4, info.dir_start);
        }
        snprintf(path, sizeof(path), "%s/bad-%d.xls", dir, id++);
        write_file(path, b.data, b.len);
        buf_free(&b);
        buf_free(&wb);
    }
    /* 18..23: Workbook FAT & MiniFAT chain cycles -> E_STREAM_CHAIN */
    for (int i = 0; i < 6; ++i) {
        OleLayout info;
        Buf wb = (i < 4) ? pad_wb_regular(make_tiny_valid_wb(0, 0, 0, 0))
                         : make_tiny_valid_wb(0, 0, 0, 0);
        OleStreamSpec sp[1] = { { "Workbook", wb.data, wb.len } };
        Buf b = build_ole2(sp, 1, 0, &info);
        if (i < 4) {
            uint32_t fat0_off = OLE_SECTOR + info.fat_sectors[0] * OLE_SECTOR;
            if (i == 0) {
                /* Workbook FAT self-loop */
                put_le32(b.data + fat0_off + info.wb_sectors[0] * 4, info.wb_sectors[0]);
            } else if (i == 1) {
                /* Workbook FAT 2-cycle */
                put_le32(b.data + fat0_off + info.wb_sectors[1] * 4, info.wb_sectors[0]);
            } else if (i == 2) {
                /* Workbook FAT 4-cycle */
                put_le32(b.data + fat0_off + info.wb_sectors[3] * 4, info.wb_sectors[0]);
            } else {
                /* Workbook FAT points out-of-range */
                put_le32(b.data + fat0_off + info.wb_sectors[1] * 4, 0x00020000u);
            }
        } else {
            uint32_t mfat_off = OLE_SECTOR + info.minifat_sectors[0] * OLE_SECTOR;
            if (i == 4) {
                /* MiniFAT Workbook self-loop */
                put_le32(b.data + mfat_off + info.wb_sectors[0] * 4, info.wb_sectors[0]);
            } else {
                /* MiniFAT Workbook 2-cycle */
                put_le32(b.data + mfat_off + info.wb_sectors[1] * 4, info.wb_sectors[0]);
            }
        }
        snprintf(path, sizeof(path), "%s/bad-%d.xls", dir, id++);
        write_file(path, b.data, b.len);
        buf_free(&b);
        buf_free(&wb);
    }

    /* Group 3 (24..37): 14 truncated / malformed BIFF records -> E_BIFF_PARSE */
    for (int i = 0; i < 14; ++i) {
        Buf wb = {0};
        if (i == 0) {
            /* 2-byte truncated BOF header */
            buf_u16(&wb, 0x0809);
        } else if (i == 1) {
            /* BOF claims 80 bytes, only 6 present (exceeds 64-byte mini-sector) */
            buf_u16(&wb, 0x0809);
            buf_u16(&wb, 80);
            buf_u16(&wb, 0x0600);
            buf_u16(&wb, 0x0005);
            buf_u16(&wb, 0);
        } else if (i == 2) {
            /* Truncated record header after BOF (3 bytes) in regular stream */
            emit_bof(&wb, 0x0600, 0x0005);
            pad_globals_regular(&wb);
            buf_u8(&wb, 0x42); buf_u8(&wb, 0x00); buf_u8(&wb, 0x02);
        } else if (i == 3) {
            /* Truncated BOUNDSHEET body in regular stream */
            emit_bof(&wb, 0x0600, 0x0005);
            pad_globals_regular(&wb);
            buf_u16(&wb, 0x0085);
            buf_u16(&wb, 20);
            buf_u32(&wb, 100);
        } else if (i == 4) {
            /* Short BOUNDSHEET (len 4 < 8) */
            emit_bof(&wb, 0x0600, 0x0005);
            buf_u16(&wb, 0x0085);
            buf_u16(&wb, 4);
            buf_u32(&wb, 0);
            emit_eof(&wb);
        } else if (i == 5) {
            /* Truncated SST body in regular stream */
            emit_bof(&wb, 0x0600, 0x0005);
            pad_globals_regular(&wb);
            buf_u16(&wb, 0x00FC);
            buf_u16(&wb, 100);
            buf_u32(&wb, 2);
            buf_u32(&wb, 2);
        } else if (i == 6) {
            /* Truncated CONTINUE after SST in regular stream */
            emit_bof(&wb, 0x0600, 0x0005);
            pad_globals_regular(&wb);
            emit_seeded_sst(&wb, 2, 2, 0, 512);
            buf_u16(&wb, 0x003C);
            buf_u16(&wb, 40);
            buf_u32(&wb, 0);
        } else if (i == 7) {
            /* Short XF8 record (len 3 < 4) */
            emit_bof(&wb, 0x0600, 0x0005);
            buf_u16(&wb, 0x00E0);
            buf_u16(&wb, 3);
            buf_u8(&wb, 0);
            buf_u8(&wb, 0);
            buf_u8(&wb, 0);
            emit_eof(&wb);
        } else if (i == 8) {
            /* Sheet BOF truncated in regular stream */
            emit_bof(&wb, 0x0600, 0x0005);
            pad_globals_regular(&wb);
            size_t bs = emit_boundsheet_ascii(&wb, "Trunc");
            emit_eof(&wb);
            buf_put_u32_at(&wb, bs, (uint32_t)wb.len);
            buf_u16(&wb, 0x0809);
            buf_u16(&wb, 16);
            buf_u32(&wb, 0x00100600u);
        } else if (i == 9) {
            /* Short RK record in sheet (len 8 < 10) */
            emit_bof(&wb, 0x0600, 0x0005);
            size_t bs = emit_boundsheet_ascii(&wb, "ShortRK");
            emit_eof(&wb);
            buf_put_u32_at(&wb, bs, (uint32_t)wb.len);
            emit_bof(&wb, 0x0600, 0x0010);
            buf_u16(&wb, 0x027E);
            buf_u16(&wb, 8);
            buf_u64(&wb, 0);
            emit_eof(&wb);
        } else if (i == 10) {
            /* Short NUMBER record in sheet (len 10 < 14) */
            emit_bof(&wb, 0x0600, 0x0005);
            size_t bs = emit_boundsheet_ascii(&wb, "ShortNum");
            emit_eof(&wb);
            buf_put_u32_at(&wb, bs, (uint32_t)wb.len);
            emit_bof(&wb, 0x0600, 0x0010);
            buf_u16(&wb, 0x0203);
            buf_u16(&wb, 10);
            buf_u64(&wb, 0);
            buf_u16(&wb, 0);
            emit_eof(&wb);
        } else if (i == 11) {
            /* Truncated cell record mid-body in regular stream */
            emit_bof(&wb, 0x0600, 0x0005);
            pad_globals_regular(&wb);
            size_t bs = emit_boundsheet_ascii(&wb, "CutCell");
            emit_eof(&wb);
            buf_put_u32_at(&wb, bs, (uint32_t)wb.len);
            emit_bof(&wb, 0x0600, 0x0010);
            buf_u16(&wb, 0x0203);
            buf_u16(&wb, 14);
            buf_u64(&wb, 0);
        } else if (i == 12) {
            /* Short LABEL record (stated cch exceeds record size) */
            emit_bof(&wb, 0x0600, 0x0005);
            size_t bs = emit_boundsheet_ascii(&wb, "BadLbl");
            emit_eof(&wb);
            buf_put_u32_at(&wb, bs, (uint32_t)wb.len);
            emit_bof(&wb, 0x0600, 0x0010);
            buf_u16(&wb, 0x0204);
            buf_u16(&wb, 11);
            buf_u16(&wb, 0); buf_u16(&wb, 0); buf_u16(&wb, 0);
            buf_u16(&wb, 50); buf_u8(&wb, 0); buf_u16(&wb, 0x4142);
            emit_eof(&wb);
        } else {
            /* Column > 255 in RK record */
            emit_bof(&wb, 0x0600, 0x0005);
            size_t bs = emit_boundsheet_ascii(&wb, "BadCol");
            emit_eof(&wb);
            buf_put_u32_at(&wb, bs, (uint32_t)wb.len);
            emit_bof(&wb, 0x0600, 0x0010);
            emit_rk(&wb, 0, 300, 0, 0x0000000Au);
            emit_eof(&wb);
        }
        OleStreamSpec sp[1] = { { "Workbook", wb.data, wb.len } };
        Buf b = build_ole2(sp, 1, 0, NULL);
        snprintf(path, sizeof(path), "%s/bad-%d.xls", dir, id++);
        write_file(path, b.data, b.len);
        buf_free(&b);
        buf_free(&wb);
    }

    /* Group 4 (38..49): 12 out-of-range SST index files -> E_SST_INDEX */
    static const uint32_t BAD_SST_IDXS[12] = {
        4, 5, 6, 10, 64, 255, 1000, 65535, 65536, 1000000, 0x7FFFFFFFu, 0xFFFFFFFFu
    };
    for (int i = 0; i < 12; ++i) {
        Buf wb = make_tiny_valid_wb(0, 0, 1, BAD_SST_IDXS[i]);
        if (i >= 6) wb = pad_wb_regular(wb);
        OleStreamSpec sp[1] = { { "Workbook", wb.data, wb.len } };
        Buf b = build_ole2(sp, 1, (i & 1), NULL);
        snprintf(path, sizeof(path), "%s/bad-%d.xls", dir, id++);
        write_file(path, b.data, b.len);
        buf_free(&b);
        buf_free(&wb);
    }

    /* Group 5 (50..63): 7 encrypted (FILEPASS) + 7 BIFF5 -> E_ENCRYPTED & E_OLD_BIFF */
    for (int i = 0; i < 7; ++i) {
        Buf wb = make_tiny_valid_wb(0, 1, 0, 0);
        if (i >= 3) wb = pad_wb_regular(wb);
        OleStreamSpec sp[1] = { { "Workbook", wb.data, wb.len } };
        Buf b = build_ole2(sp, 1, (i & 1), NULL);
        snprintf(path, sizeof(path), "%s/bad-%d.xls", dir, id++);
        write_file(path, b.data, b.len);
        buf_free(&b);
        buf_free(&wb);
    }
    for (int i = 0; i < 7; ++i) {
        Buf wb = make_tiny_valid_wb(1, 0, 0, 0);
        if (i >= 4) wb = pad_wb_regular(wb);
        const char *sname = (i < 4) ? "Book" : "Workbook";
        OleStreamSpec sp[1] = { { sname, wb.data, wb.len } };
        Buf b = build_ole2(sp, 1, (i & 1), NULL);
        snprintf(path, sizeof(path), "%s/bad-%d.xls", dir, id++);
        write_file(path, b.data, b.len);
        buf_free(&b);
        buf_free(&wb);
    }
    if (id != 64) {
        fprintf(stderr, "Expected 64 negatives, got %d\n", id);
        exit(1);
    }
}

int main(int argc, char **argv) {
    const char *dir = (argc > 1) ? argv[1] : ".";
    char path[512];
    size_t total_valid = 0;

    for (int i = 0; i < 12; ++i) {
        Buf b = {0};
        switch (i) {
            case 0: b = make_book_0(); break;
            case 1: b = make_book_1(); break;
            case 2: b = make_book_2(); break;
            case 3: b = make_ledger_book(1024, 4096); break;
            case 4: b = make_ledger_book(896, 3072); break;
            case 5: b = make_ledger_book(768, 2560); break;
            case 6: b = make_edge_book(512, 1024); break;
            case 7: b = make_edge_book(384, 768); break;
            case 8: b = make_edge_book(256, 512); break;
            case 9: b = make_wide_book(); break;
            case 10: b = make_minifat_book(0); break;
            case 11: b = make_minifat_book(1); break;
        }
        snprintf(path, sizeof(path), "%s/book-%d.xls", dir, i);
        write_file(path, b.data, b.len);
        total_valid += b.len;
        buf_free(&b);
    }

    generate_negatives(dir);
    fprintf(stderr, "generated 12 valid workbooks (%zu bytes) + 64 negative files\n", total_valid);
    return 0;
}
