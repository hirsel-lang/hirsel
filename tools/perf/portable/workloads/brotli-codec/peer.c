/* C peer driver for brotli-codec against google/brotli (libbrotlidec + libbrotlienc).
 *
 * Subcommands:
 *   decode <comp.br> <expected_raw_bytes> <rounds> [--perf-fifo <ctl> <ack>]
 *   encode <raw.bin> <quality> <rounds> [--perf-fifo <ctl> <ack>]
 *   encode-file <raw.bin> <quality> <out.br>
 *   decode-check <comp.br> <expected_raw.bin>
 *   check-refuse <bad.br>
 */
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>

#include "brotli/decode.h"
#include "brotli/encode.h"

static uint64_t now_ns(void) {
  struct timespec ts;
  if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) {
    perror("clock_gettime");
    exit(1);
  }
  return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

static uint64_t fnv64(const uint8_t* data, size_t len) {
  uint64_t h = 0xcbf29ce484222325ULL;
  for (size_t i = 0; i < len; ++i) {
    h ^= (uint64_t)data[i];
    h *= 0x100000001b3ULL;
  }
  return h;
}

static uint8_t* read_all(const char* path, size_t* out_len) {
  FILE* f = fopen(path, "rb");
  if (!f) {
    perror(path);
    exit(2);
  }
  if (fseek(f, 0, SEEK_END) != 0) {
    perror("fseek");
    exit(2);
  }
  long n = ftell(f);
  if (n < 0) {
    perror("ftell");
    exit(2);
  }
  if (fseek(f, 0, SEEK_SET) != 0) {
    perror("fseek");
    exit(2);
  }
  size_t sz = (size_t)n;
  uint8_t* buf = (uint8_t*)malloc(sz > 0 ? sz : 1);
  if (!buf) {
    fprintf(stderr, "out of memory\n");
    exit(2);
  }
  if (sz > 0 && fread(buf, 1, sz, f) != sz) {
    perror("fread");
    exit(2);
  }
  fclose(f);
  *out_len = sz;
  return buf;
}

static int file_exists(const char* path) {
  struct stat st;
  return stat(path, &st) == 0;
}

static void perf_toggle(const char* ctl_path, const char* ack_path, const char* cmd) {
  if (!ctl_path || !ack_path) return;
  FILE* ctl = fopen(ctl_path, "wb");
  if (!ctl) {
    perror(ctl_path);
    exit(3);
  }
  size_t clen = strlen(cmd);
  if (fwrite(cmd, 1, clen, ctl) != clen || fclose(ctl) != 0) {
    perror("perf.ctl write");
    exit(3);
  }
  FILE* ack = fopen(ack_path, "rb");
  if (!ack) {
    perror(ack_path);
    exit(3);
  }
  char buf[5];
  if (fread(buf, 1, 5, ack) != 5 || memcmp(buf, "ack\n\0", 5) != 0) {
    fprintf(stderr, "perf did not acknowledge\n");
    exit(3);
  }
  fclose(ack);
}

static int parse_fifo(int argc, char** argv, int idx, const char** ctl, const char** ack) {
  *ctl = NULL;
  *ack = NULL;
  if (idx < argc && strcmp(argv[idx], "--perf-fifo") == 0) {
    if (idx + 2 >= argc) {
      fprintf(stderr, "--perf-fifo requires ctl and ack paths\n");
      exit(2);
    }
    if (file_exists(argv[idx + 1]) && file_exists(argv[idx + 2])) {
      *ctl = argv[idx + 1];
      *ack = argv[idx + 2];
    }
    return idx + 3;
  }
  return idx;
}

static int cmd_decode(int argc, char** argv) {
  if (argc < 5) {
    fprintf(stderr, "usage: peer decode <comp.br> <raw_bytes> <rounds> [--perf-fifo ctl ack]\n");
    return 2;
  }
  const char* comp_path = argv[2];
  size_t raw_bytes = (size_t)strtoull(argv[3], NULL, 10);
  uint64_t rounds = strtoull(argv[4], NULL, 10);
  const char* ctl = NULL;
  const char* ack = NULL;
  parse_fifo(argc, argv, 5, &ctl, &ack);

  size_t comp_len = 0;
  uint8_t* comp = read_all(comp_path, &comp_len);
  uint8_t* out = (uint8_t*)malloc(raw_bytes > 0 ? raw_bytes : 1);
  if (!out) {
    fprintf(stderr, "out of memory\n");
    return 2;
  }

  volatile uint64_t sink_acc = 0;
  int all_ok = 1;
  size_t decoded_len = 0;

  perf_toggle(ctl, ack, "enable\n");
  uint64_t t0 = now_ns();
  for (uint64_t r = 0; r < rounds; ++r) {
    size_t out_n = raw_bytes;
    BrotliDecoderResult res = BrotliDecoderDecompress(comp_len, comp, &out_n, out);
    if (res != BROTLI_DECODER_RESULT_SUCCESS || out_n != raw_bytes) {
      all_ok = 0;
      break;
    }
    decoded_len = out_n;
    sink_acc ^= (uint64_t)out_n ^ (uint64_t)out[0] ^ (uint64_t)out[out_n - 1];
  }
  uint64_t t1 = now_ns();
  perf_toggle(ctl, ack, "disable\n");

  if (!all_ok) {
    fprintf(stderr, "BrotliDecoderDecompress failed\n");
    free(comp);
    free(out);
    return 1;
  }

  uint64_t digest = fnv64(out, decoded_len);
  uint64_t total_bytes = rounds * (uint64_t)decoded_len;
  int sink = (sink_acc == 0xdeadbeefcafebabeULL && decoded_len == 0) ? 0 : 1;

  printf(
      "{\"rounds\":%" PRIu64 ",\"bytes\":%" PRIu64 ",\"raw_bytes\":%zu,"
      "\"compressed_bytes\":%zu,\"digest\":\"%016" PRIx64 "\","
      "\"kernel_ns\":%" PRIu64 ",\"sink\":%d}\n",
      rounds, total_bytes, decoded_len, comp_len, digest, (t1 - t0), sink);

  free(comp);
  free(out);
  return 0;
}

static int cmd_encode(int argc, char** argv) {
  if (argc < 5) {
    fprintf(stderr, "usage: peer encode <raw.bin> <quality> <rounds> [--perf-fifo ctl ack]\n");
    return 2;
  }
  const char* raw_path = argv[2];
  int quality = atoi(argv[3]);
  uint64_t rounds = strtoull(argv[4], NULL, 10);
  const char* ctl = NULL;
  const char* ack = NULL;
  parse_fifo(argc, argv, 5, &ctl, &ack);

  size_t raw_len = 0;
  uint8_t* raw = read_all(raw_path, &raw_len);
  size_t max_out = BrotliEncoderMaxCompressedSize(raw_len) + 1024;
  uint8_t* comp = (uint8_t*)malloc(max_out);
  if (!comp) {
    fprintf(stderr, "out of memory\n");
    return 2;
  }

  volatile uint64_t sink_acc = 0;
  int all_ok = 1;
  size_t comp_len = 0;

  perf_toggle(ctl, ack, "enable\n");
  uint64_t t0 = now_ns();
  for (uint64_t r = 0; r < rounds; ++r) {
    size_t out_n = max_out;
    BROTLI_BOOL ok = BrotliEncoderCompress(
        quality, 22, BROTLI_MODE_GENERIC, raw_len, raw, &out_n, comp);
    if (!ok) {
      all_ok = 0;
      break;
    }
    comp_len = out_n;
    sink_acc ^= (uint64_t)out_n ^ (uint64_t)comp[0] ^ (uint64_t)comp[out_n - 1];
  }
  uint64_t t1 = now_ns();
  perf_toggle(ctl, ack, "disable\n");

  if (!all_ok) {
    fprintf(stderr, "BrotliEncoderCompress failed\n");
    free(raw);
    free(comp);
    return 1;
  }

  /* Verify exact round-trip outside the timed window. */
  uint8_t* check_buf = (uint8_t*)malloc(raw_len > 0 ? raw_len : 1);
  if (!check_buf) {
    fprintf(stderr, "out of memory\n");
    free(raw);
    free(comp);
    return 2;
  }
  size_t check_n = raw_len;
  BrotliDecoderResult dr = BrotliDecoderDecompress(comp_len, comp, &check_n, check_buf);
  if (dr != BROTLI_DECODER_RESULT_SUCCESS || check_n != raw_len ||
      memcmp(check_buf, raw, raw_len) != 0) {
    fprintf(stderr, "peer self-roundtrip check failed\n");
    free(check_buf);
    free(raw);
    free(comp);
    return 1;
  }
  uint64_t raw_digest = fnv64(check_buf, check_n);
  uint64_t total_bytes = rounds * (uint64_t)raw_len;
  int sink = (sink_acc == 0xdeadbeefcafebabeULL && comp_len == 0) ? 0 : 1;

  printf(
      "{\"rounds\":%" PRIu64 ",\"bytes\":%" PRIu64 ",\"raw_bytes\":%zu,"
      "\"compressed_bytes\":%zu,\"raw_digest\":\"%016" PRIx64 "\","
      "\"kernel_ns\":%" PRIu64 ",\"sink\":%d}\n",
      rounds, total_bytes, raw_len, comp_len, raw_digest, (t1 - t0), sink);

  free(check_buf);
  free(raw);
  free(comp);
  return 0;
}

static int cmd_encode_file(int argc, char** argv) {
  if (argc < 5) return 2;
  size_t raw_len = 0;
  uint8_t* raw = read_all(argv[2], &raw_len);
  int quality = atoi(argv[3]);
  size_t max_out = BrotliEncoderMaxCompressedSize(raw_len) + 1024;
  uint8_t* comp = (uint8_t*)malloc(max_out);
  size_t out_n = max_out;
  BROTLI_BOOL ok = BrotliEncoderCompress(
      quality, 22, BROTLI_MODE_GENERIC, raw_len, raw, &out_n, comp);
  free(raw);
  if (!ok) {
    free(comp);
    fprintf(stderr, "encode-file failed\n");
    return 1;
  }
  FILE* f = fopen(argv[4], "wb");
  if (!f) {
    perror(argv[4]);
    free(comp);
    return 2;
  }
  if (out_n > 0 && fwrite(comp, 1, out_n, f) != out_n) {
    perror("fwrite");
    fclose(f);
    free(comp);
    return 2;
  }
  fclose(f);
  free(comp);
  return 0;
}

static int cmd_decode_check(int argc, char** argv) {
  if (argc < 4) return 2;
  size_t comp_len = 0;
  uint8_t* comp = read_all(argv[2], &comp_len);
  size_t exp_len = 0;
  uint8_t* exp = read_all(argv[3], &exp_len);
  uint8_t* out = (uint8_t*)malloc(exp_len > 0 ? exp_len : 1);
  size_t out_n = exp_len;
  BrotliDecoderResult r = BrotliDecoderDecompress(comp_len, comp, &out_n, out);
  int ok = (r == BROTLI_DECODER_RESULT_SUCCESS && out_n == exp_len &&
            (exp_len == 0 || memcmp(out, exp, exp_len) == 0));
  free(comp);
  free(exp);
  free(out);
  if (!ok) {
    fprintf(stderr, "decode-check failed for %s\n", argv[2]);
    return 1;
  }
  return 0;
}

static int cmd_check_refuse(int argc, char** argv) {
  if (argc < 3) return 2;
  size_t comp_len = 0;
  uint8_t* comp = read_all(argv[2], &comp_len);
  BrotliDecoderState* s = BrotliDecoderCreateInstance(NULL, NULL, NULL);
  size_t cap = 65536;
  uint8_t* buf = (uint8_t*)malloc(cap);
  size_t avail_in = comp_len;
  const uint8_t* next_in = comp;
  int accepted = 0;
  for (;;) {
    size_t avail_out = cap;
    uint8_t* next_out = buf;
    BrotliDecoderResult r = BrotliDecoderDecompressStream(
        s, &avail_in, &next_in, &avail_out, &next_out, NULL);
    if (r == BROTLI_DECODER_RESULT_SUCCESS) {
      accepted = (avail_in == 0);
      break;
    }
    if (r == BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT) {
      continue;
    }
    accepted = 0;
    break;
  }
  BrotliDecoderDestroyInstance(s);
  free(buf);
  free(comp);
  if (accepted) {
    fprintf(stderr, "peer unexpectedly accepted invalid stream %s\n", argv[2]);
    return 1;
  }
  return 0;
}

int main(int argc, char** argv) {
  if (argc < 2) return 2;
  if (strcmp(argv[1], "decode") == 0) return cmd_decode(argc, argv);
  if (strcmp(argv[1], "encode") == 0) return cmd_encode(argc, argv);
  if (strcmp(argv[1], "encode-file") == 0) return cmd_encode_file(argc, argv);
  if (strcmp(argv[1], "decode-check") == 0) return cmd_decode_check(argc, argv);
  if (strcmp(argv[1], "check-refuse") == 0) return cmd_check_refuse(argc, argv);
  fprintf(stderr, "unknown subcommand: %s\n", argv[1]);
  return 2;
}
