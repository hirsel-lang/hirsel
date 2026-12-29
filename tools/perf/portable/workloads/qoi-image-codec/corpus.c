#define QOI_IMPLEMENTATION
#include "qoi.h"
#include "corpus.h"

#include <errno.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t splitmix64(uint64_t *state) {
    uint64_t z = (*state += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
}

static void fail(const char *what) {
    fprintf(stderr, "qoi corpus: %s: %s\n", what, strerror(errno));
    exit(1);
}

static void *checked_malloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (!p) {
        fprintf(stderr, "qoi corpus: out of memory allocating %zu bytes\n", n);
        exit(1);
    }
    return p;
}

static void write_exact(FILE *f, const void *p, size_t n) {
    if (n && fwrite(p, 1, n, f) != n)
        fail("write");
}

static void write_u32le(FILE *f, uint32_t v) {
    uint8_t b[4] = {(uint8_t)v, (uint8_t)(v >> 8), (uint8_t)(v >> 16), (uint8_t)(v >> 24)};
    write_exact(f, b, sizeof(b));
}

static uint32_t read_u32le(FILE *f) {
    uint8_t b[4];
    if (fread(b, 1, sizeof(b), f) != sizeof(b)) {
        fprintf(stderr, "qoi corpus: truncated u32\n");
        exit(1);
    }
    return (uint32_t)b[0] | ((uint32_t)b[1] << 8) | ((uint32_t)b[2] << 16) | ((uint32_t)b[3] << 24);
}

static void make_pixels(struct qoi_case *c, unsigned index) {
    static const uint32_t dims[QOI_IMAGE_COUNT][2] = {
        {1024, 1024}, {1024, 768}, {768, 1024}, {512, 1024},
        {1024, 1024}, {1024, 768}, {768, 1024}, {512, 1024},
        {768, 768}, {768, 768}, {1024, 512}, {512, 1024},
        {64, 64}, {128, 128}, {192, 192}, {256, 256},
    };
    static const uint8_t channels[QOI_IMAGE_COUNT] = {
        4, 4, 4, 4, 4, 4, 3, 4, 4, 3, 4, 3, 4, 4, 4, 3,
    };
    c->width = dims[index][0];
    c->height = dims[index][1];
    c->source_channels = channels[index];
    c->tier = (uint8_t)(index / 4);
    size_t count = (size_t)c->width * c->height;
    c->raw_len = (uint32_t)(count * c->source_channels);
    c->rgba_len = (uint32_t)(count * 4U);
    c->raw = checked_malloc(c->raw_len);
    c->rgba = checked_malloc(c->rgba_len);

    uint64_t state = 0x514f4931ULL ^ ((uint64_t)index * 0xd1b54a32d192ed03ULL);
    uint8_t palette[16][4];
    for (unsigned p = 0; p < 16; p++) {
        uint64_t r = splitmix64(&state);
        palette[p][0] = (uint8_t)(r >> 8);
        palette[p][1] = (uint8_t)(r >> 24);
        palette[p][2] = (uint8_t)(r >> 40);
        palette[p][3] = (uint8_t)(160 + (r & 95));
    }

    size_t raw_at = 0;
    size_t rgba_at = 0;
    for (uint32_t y = 0; y < c->height; y++) {
        for (uint32_t x = 0; x < c->width; x++) {
            uint8_t px[4];
            uint64_t r = splitmix64(&state);
            if (c->tier == QOI_UI) {
                unsigned block = ((x / 32U) + 3U * (y / 24U) + (unsigned)(index * 5U)) & 15U;
                if ((x / 128U + y / 96U) & 1U)
                    block = (block + 3U) & 15U;
                px[0] = palette[block][0];
                px[1] = palette[block][1];
                px[2] = palette[block][2];
                px[3] = ((x + y + index) % 29U == 0) ? palette[block][3] : 255;
            } else if (c->tier == QOI_GRADIENT) {
                uint32_t xr = c->width > 1 ? (x * 255U) / (c->width - 1U) : 0;
                uint32_t yg = c->height > 1 ? (y * 255U) / (c->height - 1U) : 0;
                uint8_t wobble = (uint8_t)(r >> 56);
                px[0] = (uint8_t)((xr + (y >> 3) + wobble / 32U) & 255U);
                px[1] = (uint8_t)((yg + (x >> 2) + wobble / 48U) & 255U);
                px[2] = (uint8_t)(((xr + yg) / 2U + (r & 31U)) & 255U);
                px[3] = (uint8_t)(220U + ((x ^ y ^ index) & 31U));
                if (((x / 17U) ^ (y / 13U)) == 3U)
                    px[3] = 128;
            } else if (c->tier == QOI_NOISY) {
                px[0] = (uint8_t)r;
                px[1] = (uint8_t)(r >> 16);
                px[2] = (uint8_t)(r >> 32);
                px[3] = (uint8_t)(r >> 48);
            } else {
                unsigned cx = c->width / 2U;
                unsigned cy = c->height / 2U;
                unsigned dx = x > cx ? x - cx : cx - x;
                unsigned dy = y > cy ? y - cy : cy - y;
                unsigned ring = (dx + dy) / (c->width / 16U + 1U);
                unsigned p = (ring + x / 11U + y / 7U + index) & 15U;
                bool mark = (dx < c->width / 3U && dy < c->height / 8U) ||
                            (dy < c->height / 3U && dx < c->width / 8U) ||
                            ((x + y + index) % 23U == 0 && dx < c->width / 2U);
                if (mark) {
                    memcpy(px, palette[p], sizeof(px));
                } else {
                    px[0] = 16;
                    px[1] = 24;
                    px[2] = 32;
                    px[3] = 0;
                }
            }
            if (c->source_channels == 3)
                px[3] = 255;
            memcpy(c->rgba + rgba_at, px, 4);
            rgba_at += 4;
            memcpy(c->raw + raw_at, px, c->source_channels);
            raw_at += c->source_channels;
        }
    }

    qoi_desc desc = {c->width, c->height, 4, (uint8_t)(index & 1U)};
    int qoi_len = 0;
    c->qoi = qoi_encode(c->rgba, &desc, &qoi_len);
    if (!c->qoi || qoi_len <= 0 || (uint64_t)qoi_len > UINT32_MAX) {
        fprintf(stderr, "qoi corpus: qoi_encode failed for image %u\n", index);
        exit(1);
    }
    c->qoi_len = (uint32_t)qoi_len;
}

static void write_negative(FILE *f, uint8_t class_id, const uint8_t *bytes, uint32_t len) {
    fputc(class_id, f);
    write_u32le(f, len);
    write_exact(f, bytes, len);
}

static void make_negative_file(const char *path) {
    FILE *f = fopen(path, "wb");
    if (!f)
        fail(path);
    write_u32le(f, QOI_NEGATIVE_MAGIC);
    write_u32le(f, QOI_NEGATIVE_COUNT);
    for (unsigned i = 0; i < QOI_NEGATIVE_COUNT; i++) {
        unsigned kind = i / 16U;
        uint8_t bytes[22] = {0};
        uint32_t len = 22;
        bytes[0] = 'q'; bytes[1] = 'o'; bytes[2] = 'i'; bytes[3] = 'f';
        bytes[4] = 0; bytes[5] = 0; bytes[6] = 0; bytes[7] = 1;
        bytes[8] = 0; bytes[9] = 0; bytes[10] = 0; bytes[11] = 1;
        bytes[12] = 4;
        bytes[13] = 0;
        memset(bytes + 14, 0, 7);
        bytes[21] = 1;
        if (kind == QOI_BAD_MAGIC) {
            bytes[i & 3U] = (uint8_t)('x' + (i & 3U));
        } else if (kind == QOI_ZERO_DIMENSION) {
            if (i & 1U)
                bytes[11] = 0;
            else
                bytes[7] = 0;
        } else if (kind == QOI_TRUNCATED) {
            len = 6U + (i & 15U);
            if (len > 21U)
                len = 21U;
        } else {
            uint32_t w = 400000000U + (i & 15U) * 1000000U;
            bytes[4] = (uint8_t)(w >> 24);
            bytes[5] = (uint8_t)(w >> 16);
            bytes[6] = (uint8_t)(w >> 8);
            bytes[7] = (uint8_t)w;
            bytes[8] = 0; bytes[9] = 0; bytes[10] = 0; bytes[11] = 2;
        }
        write_negative(f, (uint8_t)kind, bytes, len);
    }
    if (fclose(f) != 0)
        fail("close negative.bin");
}

void qoi_generate_corpus(const char *dir) {
    char path[1024];
    snprintf(path, sizeof(path), "%s/corpus.bin", dir);
    FILE *f = fopen(path, "wb");
    if (!f)
        fail(path);
    write_u32le(f, QOI_CORPUS_MAGIC);
    write_u32le(f, QOI_IMAGE_COUNT);

    FILE *raw = NULL, *encoded = NULL, *decoded = NULL;
    char raw_path[1024], encoded_path[1024], decoded_path[1024];
    snprintf(raw_path, sizeof(raw_path), "%s/raw.pixels", dir);
    snprintf(encoded_path, sizeof(encoded_path), "%s/encoded.qoi", dir);
    snprintf(decoded_path, sizeof(decoded_path), "%s/decoded.rgba", dir);
    raw = fopen(raw_path, "wb");
    encoded = fopen(encoded_path, "wb");
    decoded = fopen(decoded_path, "wb");
    if (!raw || !encoded || !decoded)
        fail("canonical digest files");

    for (unsigned i = 0; i < QOI_IMAGE_COUNT; i++) {
        struct qoi_case c = {0};
        make_pixels(&c, i);
        write_u32le(f, c.width);
        write_u32le(f, c.height);
        fputc(c.source_channels, f);
        fputc(c.tier, f);
        write_u32le(f, c.raw_len);
        write_u32le(f, c.rgba_len);
        write_u32le(f, c.qoi_len);
        write_exact(f, c.raw, c.raw_len);
        write_exact(f, c.rgba, c.rgba_len);
        write_exact(f, c.qoi, c.qoi_len);
        write_exact(raw, c.raw, c.raw_len);
        write_exact(encoded, c.qoi, c.qoi_len);
        write_exact(decoded, c.rgba, c.rgba_len);
        free(c.raw);
        free(c.rgba);
        free(c.qoi);
    }
    if (fclose(f) != 0 || fclose(raw) != 0 || fclose(encoded) != 0 || fclose(decoded) != 0)
        fail("close corpus files");
    snprintf(path, sizeof(path), "%s/negative.bin", dir);
    make_negative_file(path);
}

struct qoi_corpus qoi_load_corpus(const char *dir) {
    struct qoi_corpus corpus = {0};
    char path[1024];
    snprintf(path, sizeof(path), "%s/corpus.bin", dir);
    FILE *f = fopen(path, "rb");
    if (!f)
        fail(path);
    if (read_u32le(f) != QOI_CORPUS_MAGIC || read_u32le(f) != QOI_IMAGE_COUNT) {
        fprintf(stderr, "qoi corpus: invalid corpus header\n");
        exit(1);
    }
    for (unsigned i = 0; i < QOI_IMAGE_COUNT; i++) {
        struct qoi_case *c = &corpus.cases[i];
        c->width = read_u32le(f);
        c->height = read_u32le(f);
        int source_channels = fgetc(f);
        int tier = fgetc(f);
        if (source_channels < 0 || tier < 0) {
            fprintf(stderr, "qoi corpus: truncated image metadata\n");
            exit(1);
        }
        c->source_channels = (uint8_t)source_channels;
        c->tier = (uint8_t)tier;
        c->raw_len = read_u32le(f);
        c->rgba_len = read_u32le(f);
        c->qoi_len = read_u32le(f);
        c->raw = checked_malloc(c->raw_len);
        c->rgba = checked_malloc(c->rgba_len);
        c->qoi = checked_malloc(c->qoi_len);
        if (fread(c->raw, 1, c->raw_len, f) != c->raw_len ||
            fread(c->rgba, 1, c->rgba_len, f) != c->rgba_len ||
            fread(c->qoi, 1, c->qoi_len, f) != c->qoi_len) {
            fprintf(stderr, "qoi corpus: truncated image %u\n", i);
            exit(1);
        }
    }
    if (fclose(f) != 0)
        fail("close corpus.bin");
    return corpus;
}

struct qoi_negative *qoi_load_negative(const char *dir) {
    char path[1024];
    snprintf(path, sizeof(path), "%s/negative.bin", dir);
    FILE *f = fopen(path, "rb");
    if (!f)
        fail(path);
    if (read_u32le(f) != QOI_NEGATIVE_MAGIC || read_u32le(f) != QOI_NEGATIVE_COUNT) {
        fprintf(stderr, "qoi corpus: invalid negative header\n");
        exit(1);
    }
    struct qoi_negative *out = checked_malloc(sizeof(*out) * QOI_NEGATIVE_COUNT);
    for (unsigned i = 0; i < QOI_NEGATIVE_COUNT; i++) {
        int class_id = fgetc(f);
        if (class_id < 0) {
            fprintf(stderr, "qoi corpus: truncated negative class\n");
            exit(1);
        }
        out[i].class_id = (uint8_t)class_id;
        out[i].len = read_u32le(f);
        out[i].bytes = checked_malloc(out[i].len);
        if (fread(out[i].bytes, 1, out[i].len, f) != out[i].len) {
            fprintf(stderr, "qoi corpus: truncated negative %u\n", i);
            exit(1);
        }
    }
    if (fclose(f) != 0)
        fail("close negative.bin");
    return out;
}

void qoi_free_corpus(struct qoi_corpus *corpus) {
    for (unsigned i = 0; i < QOI_IMAGE_COUNT; i++) {
        free(corpus->cases[i].raw);
        free(corpus->cases[i].rgba);
        free(corpus->cases[i].qoi);
    }
}

void qoi_free_negative(struct qoi_negative *negative) {
    if (!negative)
        return;
    for (unsigned i = 0; i < QOI_NEGATIVE_COUNT; i++)
        free(negative[i].bytes);
    free(negative);
}
