#ifndef QR_CORPUS_H
#define QR_CORPUS_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define QR_CORPUS_SEED 0x51524344ULL
#define QR_CORPUS_MAGIC 0x51524344U
#define QR_NEGATIVE_MAGIC 0x51524E47U

#define QR_SMALL_COUNT 2048U
#define QR_MEDIUM_COUNT 1536U
#define QR_LARGE_COUNT 512U
#define QR_TOTAL_COUNT (QR_SMALL_COUNT + QR_MEDIUM_COUNT + QR_LARGE_COUNT)
#define QR_NEGATIVE_COUNT 64U

#define QR_API_TEXT 0U
#define QR_API_BINARY 1U

#define QR_ERR_TOO_LONG 1U
#define QR_ERR_BAD_VERSIONS 2U
#define QR_ERR_BAD_MASK 3U

struct qr_case {
    uint8_t api;
    uint8_t level;
    uint8_t min_version;
    uint8_t max_version;
    uint8_t fixed_mask;
    uint8_t raise_level;
    uint16_t len;
    uint32_t offset;
};

struct qr_corpus {
    struct qr_case *cases;
    uint8_t *payloads;
    size_t count;
    size_t n_small;
    size_t n_medium;
    size_t n_large;
};

void qr_generate_corpus(const char *dir);
struct qr_corpus qr_load_corpus(const char *dir);
struct qr_corpus qr_load_negative(const char *dir);
void qr_free_corpus(struct qr_corpus *c);

#endif
