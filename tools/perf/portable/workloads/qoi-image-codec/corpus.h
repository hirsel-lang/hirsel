#ifndef QOI_CORPUS_H
#define QOI_CORPUS_H

#include <stddef.h>
#include <stdint.h>

#define QOI_CORPUS_MAGIC 0x514f4943U
#define QOI_NEGATIVE_MAGIC 0x514f494EU
#define QOI_IMAGE_COUNT 16U
#define QOI_NEGATIVE_COUNT 64U

enum qoi_tier {
    QOI_UI = 0,
    QOI_GRADIENT = 1,
    QOI_NOISY = 2,
    QOI_SPRITES = 3,
};

enum qoi_negative_class {
    QOI_BAD_MAGIC = 0,
    QOI_ZERO_DIMENSION = 1,
    QOI_TRUNCATED = 2,
    QOI_DIMENSION_LIMIT = 3,
};

struct qoi_case {
    uint32_t width;
    uint32_t height;
    uint8_t source_channels;
    uint8_t tier;
    uint32_t raw_len;
    uint32_t rgba_len;
    uint32_t qoi_len;
    uint8_t *raw;
    uint8_t *rgba;
    uint8_t *qoi;
};

struct qoi_corpus {
    struct qoi_case cases[QOI_IMAGE_COUNT];
};

struct qoi_negative {
    uint8_t class_id;
    uint32_t len;
    uint8_t *bytes;
};

void qoi_generate_corpus(const char *dir);
struct qoi_corpus qoi_load_corpus(const char *dir);
struct qoi_negative *qoi_load_negative(const char *dir);
void qoi_free_corpus(struct qoi_corpus *corpus);
void qoi_free_negative(struct qoi_negative *negative);

#endif
