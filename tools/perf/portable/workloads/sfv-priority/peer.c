#define _POSIX_C_SOURCE 200809L
#include "sfparse.h"

#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

typedef struct {
  uint8_t *data;
  size_t len;
  uint8_t base_u;
  uint8_t base_i;
} Entry;

typedef struct {
  Entry *items;
  size_t count;
} RowCorpus;

static const char *const ROW_NAMES[9] = {
    "browser-mix",      "compact-i-false", "unknown-params",
    "long-keys-tokens", "long-strings",    "inner-lists",
    "byte-sequences",   "dates-dispstrings", "malformed",
};

static uint64_t row_passes(const char *name) {
  if (strcmp(name, "browser-mix") == 0) return 256;
  if (strcmp(name, "compact-i-false") == 0) return 256;
  if (strcmp(name, "malformed") == 0) return 128;
  if (strcmp(name, "unknown-params") == 0) return 64;
  if (strcmp(name, "inner-lists") == 0) return 64;
  if (strcmp(name, "dates-dispstrings") == 0) return 64;
  if (strcmp(name, "long-keys-tokens") == 0) return 32;
  if (strcmp(name, "long-strings") == 0) return 32;
  if (strcmp(name, "byte-sequences") == 0) return 32;
  return 0;
}

static uint64_t mono_ns(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

static void perf_toggle(const char *dir, const char *cmd) {
  if (!dir) return;
  char ctl_path[4096], ack_path[4096];
  snprintf(ctl_path, sizeof(ctl_path), "%s/perf.ctl", dir);
  snprintf(ack_path, sizeof(ack_path), "%s/perf.ack", dir);
  struct stat st;
  if (stat(ctl_path, &st) != 0) return;

  int fd = open(ctl_path, O_WRONLY);
  if (fd < 0) {
    perror("open perf.ctl");
    exit(1);
  }
  size_t len = strlen(cmd);
  if (write(fd, cmd, len) != (ssize_t)len) {
    perror("write perf.ctl");
    exit(1);
  }
  close(fd);

  int afd = open(ack_path, O_RDONLY);
  if (afd < 0) {
    perror("open perf.ack");
    exit(1);
  }
  char buf[8];
  size_t got = 0;
  while (got < 5) {
    ssize_t n = read(afd, buf + got, 5 - got);
    if (n <= 0) {
      fprintf(stderr, "perf.ack closed\n");
      exit(1);
    }
    got += (size_t)n;
  }
  close(afd);
  if (memcmp(buf, "ack\n\0", 5) != 0) {
    fprintf(stderr, "perf did not acknowledge\n");
    exit(1);
  }
}

static RowCorpus load_row(const char *dir, const char *row) {
  char path[4096];
  snprintf(path, sizeof(path), "%s/sfv-%s.bin", dir, row);
  FILE *fp = fopen(path, "rb");
  if (!fp) {
    fprintf(stderr, "cannot open %s: %s\n", path, strerror(errno));
    exit(1);
  }
  uint32_t count = 0;
  if (fread(&count, sizeof(count), 1, fp) != 1) {
    fprintf(stderr, "truncated count in %s\n", path);
    exit(1);
  }
  Entry *items = (Entry *)calloc(count, sizeof(Entry));
  if (!items) exit(1);
  for (uint32_t i = 0; i < count; ++i) {
    uint8_t hdr[3];
    if (fread(hdr, 1, 3, fp) != 3) {
      fprintf(stderr, "truncated header in %s\n", path);
      exit(1);
    }
    uint8_t bcode = hdr[0];
    uint16_t n = (uint16_t)hdr[1] | ((uint16_t)hdr[2] << 8);
    uint8_t *buf = (uint8_t *)malloc(n ? n : 1);
    if (!buf) exit(1);
    if (n > 0 && fread(buf, 1, n, fp) != n) {
      fprintf(stderr, "truncated payload in %s\n", path);
      exit(1);
    }
    items[i].data = buf;
    items[i].len = n;
    items[i].base_u = bcode >> 1;
    items[i].base_i = bcode & 1U;
  }
  if (fgetc(fp) != EOF) {
    fprintf(stderr, "trailing bytes in %s\n", path);
    exit(1);
  }
  fclose(fp);
  RowCorpus c = {items, count};
  return c;
}

static void free_row(RowCorpus *c) {
  for (size_t i = 0; i < c->count; ++i) {
    free(c->items[i].data);
  }
  free(c->items);
  c->items = NULL;
  c->count = 0;
}

static inline void parse_priority_sfparse(const uint8_t *data, size_t len,
                                          uint8_t base_u, uint8_t base_i,
                                          uint8_t *out_u, uint8_t *out_i) {
  sfparse_parser sfp;
  sfparse_vec key;
  sfparse_value val;
  uint8_t u = base_u;
  uint8_t inc = base_i;

  sfparse_parser_init(&sfp, data, len);
  for (;;) {
    int rv = sfparse_parser_dict(&sfp, &key, &val);
    if (rv != 0) {
      if (rv == SFPARSE_ERR_EOF) {
        *out_u = u;
        *out_i = inc;
      } else {
        *out_u = base_u;
        *out_i = base_i;
      }
      return;
    }
    if (key.len == 1) {
      if (key.base[0] == 'u') {
        if (val.type == SFPARSE_TYPE_INTEGER && val.integer >= 0 &&
            val.integer <= 7) {
          u = (uint8_t)val.integer;
        } else {
          u = base_u;
        }
      } else if (key.base[0] == 'i') {
        if (val.type == SFPARSE_TYPE_BOOLEAN) {
          inc = (uint8_t)val.boolean;
        } else {
          inc = base_i;
        }
      }
    }
  }
}

static void run_verify(const char *dir) {
  char out_path[4096];
  snprintf(out_path, sizeof(out_path), "%s/peer.out", dir);
  FILE *fp = fopen(out_path, "wb");
  if (!fp) {
    perror("fopen peer.out");
    exit(1);
  }
  for (size_t r = 0; r < 9; ++r) {
    RowCorpus c = load_row(dir, ROW_NAMES[r]);
    for (size_t i = 0; i < c.count; ++i) {
      uint8_t u = 0, inc = 0;
      parse_priority_sfparse(c.items[i].data, c.items[i].len, c.items[i].base_u,
                             c.items[i].base_i, &u, &inc);
      uint8_t code = (uint8_t)((u << 1) | inc);
      if (fwrite(&code, 1, 1, fp) != 1) {
        perror("fwrite peer.out");
        exit(1);
      }
    }
    free_row(&c);
  }
  fclose(fp);
}

int main(int argc, char **argv) {
  if (argc < 2) {
    fprintf(stderr, "usage: peer <verify|row> <dir> [sample_dir|profile]\n");
    return 1;
  }
  const char *op = argv[1];
  const char *dir = argc >= 3 ? argv[2] : ".";
  if (strcmp(op, "verify") == 0) {
    run_verify(dir);
    return 0;
  }
  uint64_t passes = row_passes(op);
  if (passes == 0) {
    fprintf(stderr, "unknown row: %s\n", op);
    return 1;
  }
  const char *sample_dir = NULL;
  if (argc >= 4) {
    if (strcmp(argv[3], "profile") == 0) {
      passes *= 8;
    } else {
      sample_dir = argv[3];
    }
  }
  RowCorpus c = load_row(dir, op);
  uint64_t acc = 0;
  perf_toggle(sample_dir, "enable\n");
  uint64_t start = mono_ns();
  for (uint64_t p = 0; p < passes; ++p) {
    for (size_t i = 0; i < c.count; ++i) {
      uint8_t u = 0, inc = 0;
      parse_priority_sfparse(c.items[i].data, c.items[i].len, c.items[i].base_u,
                             c.items[i].base_i, &u, &inc);
      uint64_t code = ((uint64_t)u << 1) | (uint64_t)inc;
      acc = acc * 31ULL + code + 1ULL;
    }
  }
  uint64_t elapsed = mono_ns() - start;
  perf_toggle(sample_dir, "disable\n");
  uint64_t total = (uint64_t)c.count * passes;
  printf("{\"row\":\"%s\",\"values\":%" PRIu64 ",\"checksum\":\"%016" PRIx64
         "\",\"kernel_ns\":%" PRIu64 "}\n",
         op, total, acc, elapsed);
  free_row(&c);
  return 0;
}
