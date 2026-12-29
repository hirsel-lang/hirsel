#include "ngtcp2_conv.h"
#include "ngtcp2_pkt.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { PACKETS = 32768, GROUPS = PACKETS / 4, CONTROLS = 512, CID = 8, MAX_BODY = 1200 };
static size_t record;
#define CHECK(x) do { if (!(x)) { \
  fprintf(stderr, "%s:%d record %zu: %s\n", __FILE__, __LINE__, record, #x); \
  exit(1); } } while (0)

static inline void bytes(FILE *f, const void *p, size_t n) {
  if (n) CHECK(fwrite(p, 1, n, f) == n);
}

static inline void put32(FILE *f, uint32_t n) {
  uint8_t b[] = {n, n >> 8, n >> 16, n >> 24};
  bytes(f, b, 4);
}

static inline void block(FILE *f, const uint8_t *p, size_t n) {
  CHECK(n <= UINT32_MAX);
  put32(f, (uint32_t)n);
  bytes(f, p, n);
}
