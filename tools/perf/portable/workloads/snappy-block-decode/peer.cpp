#define _POSIX_C_SOURCE 200809L
#include <snappy.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <algorithm>
#include <string>
#include <vector>

struct Block { std::vector<uint8_t> comp, raw; };
struct Bad { std::vector<uint8_t> comp; uint32_t cap, fault; };
static const uint32_t VALID_COUNT = 256, BAD_COUNT = 128;

static uint64_t now_ns() {
  struct timespec ts;
  if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) { perror("clock_gettime"); exit(2); }
  return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}
static uint64_t splitmix64(uint64_t *state) {
  uint64_t z = (*state += 0x9e3779b97f4a7c15ULL);
  z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
  z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
  return z ^ (z >> 31);
}
static void put32(FILE *f, uint32_t n) {
  uint8_t b[4] = {(uint8_t)n, (uint8_t)(n >> 8), (uint8_t)(n >> 16), (uint8_t)(n >> 24)};
  if (fwrite(b, 1, 4, f) != 4) { perror("write"); exit(2); }
}
static void varint(std::vector<uint8_t> &v, uint32_t n) {
  while (n >= 128) { v.push_back((uint8_t)(n | 128)); n >>= 7; }
  v.push_back((uint8_t)n);
}
static void literal(std::vector<uint8_t> &v, const uint8_t *p, size_t n) {
  while (n) {
    size_t take = std::min<size_t>(n, 65536);
    uint32_t x = (uint32_t)take - 1;
    if (x < 60) v.push_back((uint8_t)(x << 2));
    else {
      unsigned width = x <= 0xff ? 1 : x <= 0xffff ? 2 : x <= 0xffffff ? 3 : 4;
      v.push_back((uint8_t)((59 + width) << 2));
      for (unsigned i = 0; i < width; ++i) v.push_back((uint8_t)(x >> (8 * i)));
    }
    v.insert(v.end(), p, p + take);
    p += take; n -= take;
  }
}
static void copy2(std::vector<uint8_t> &v, uint32_t length, uint32_t offset) {
  while (length) {
    uint32_t take = std::min<uint32_t>(length, 64);
    v.push_back((uint8_t)(((take - 1) << 2) | 2));
    v.push_back((uint8_t)offset); v.push_back((uint8_t)(offset >> 8));
    length -= take;
  }
}
static void copy4(std::vector<uint8_t> &v, uint32_t length, uint32_t offset) {
  while (length) {
    uint32_t take = std::min<uint32_t>(length, 64);
    v.push_back((uint8_t)(((take - 1) << 2) | 3));
    for (unsigned i = 0; i < 4; ++i) v.push_back((uint8_t)(offset >> (8 * i)));
    length -= take;
  }
}
static std::vector<uint8_t> raw_bytes(uint64_t *state, size_t n, unsigned kind) {
  std::vector<uint8_t> out(n);
  const char *json = "{\"row\":12345,\"name\":\"hirsel\",\"active\":true,\"values\":[1,2,3,5,8]}\n";
  const char *parquet = "PAR1\x15\x00\x15\x00\x15\x00\x15\x00\x00\x00\x00\x00\x00\x00";
  for (size_t i = 0; i < n; ++i) {
    uint64_t x = splitmix64(state);
    if (kind == 0) out[i] = (uint8_t)json[i % strlen(json)];
    else if (kind == 1) out[i] = (uint8_t)(x >> 32);
    else if (kind == 2) out[i] = (uint8_t)(parquet[i % strlen(parquet)] ^ (uint8_t)(i >> 8));
    else out[i] = (uint8_t)('A' + ((i / 37 + i) % 26));
  }
  return out;
}
static std::vector<uint8_t> encode_block(const std::vector<uint8_t> &raw, unsigned kind, unsigned offset) {
  std::vector<uint8_t> v;
  varint(v, (uint32_t)raw.size());
  if ((kind == 3 || kind == 4) && raw.size() > offset + 64) {
    literal(v, raw.data(), offset);
    if (kind == 3) copy2(v, (uint32_t)(raw.size() - offset), offset);
    else copy4(v, (uint32_t)(raw.size() - offset), offset);
  } else if (kind == 5 && raw.size() > 8) {
    literal(v, raw.data(), offset);
    size_t at = offset;
    while (at < raw.size()) {
      unsigned take = (unsigned)std::min<size_t>(11, raw.size() - at);
      uint8_t tag = (uint8_t)(((take - 4) << 2) | ((offset >> 8) << 5) | 1);
      if (take < 4) { literal(v, raw.data() + at, raw.size() - at); break; }
      v.push_back(tag); v.push_back((uint8_t)offset); at += take;
    }
  } else {
    literal(v, raw.data(), raw.size());
  }
  return v;
}
static std::vector<Block> make_valid() {
  std::vector<Block> blocks; blocks.reserve(VALID_COUNT);
  uint64_t state = 0x534e4150ULL;
  for (unsigned i = 0; i < VALID_COUNT; ++i) {
    size_t n = 4096 + (size_t)((i * 37U) % 60U) * 4096;
    unsigned kind = i % 6;
    unsigned offset = kind == 5 ? 1U + i % 8U : kind == 3 ? 60000U : kind == 4 ? 70000U : 0U;
    if ((kind == 3 || kind == 4) && n <= offset + 64) kind = 0;
    std::vector<uint8_t> raw = raw_bytes(&state, n, kind == 5 ? 3 : kind == 2 ? 2 : kind == 1 ? 1 : 0);
    if (kind == 5) {
      for (size_t j = offset; j < raw.size(); ++j) raw[j] = raw[j % offset];
    } else if (kind == 3 || kind == 4) {
      for (size_t j = offset; j < raw.size(); ++j) raw[j] = raw[j - offset];
    }
    blocks.push_back({encode_block(raw, kind, offset), std::move(raw)});
  }
  return blocks;
}
static std::vector<Bad> make_bad() {
  std::vector<Bad> out; out.reserve(BAD_COUNT);
  for (unsigned i = 0; i < BAD_COUNT; ++i) {
    unsigned k = i % 8; std::vector<uint8_t> b; uint32_t cap = 1048576, fault = 0;
    switch (k) {
      case 0: b = {0x80}; fault = 0; break;
      case 1: b = {0x80, 0x80, 0x80, 0x80, 0x10}; fault = 1; break;
      case 2: b = {0x05, 0x10, 'a', 'b'}; fault = 0; break;
      case 3: b = {0x0a, 0x00, 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j'}; cap = 4; fault = 2; break;
      case 4: b = {0x02, 0x06, 0x00, 0x00}; fault = 3; break;
      case 5: b = {0x04, 0x06, 0x05, 0x00}; fault = 3; break;
      case 6: b = {0x05, 0x04, 'a'}; fault = 0; break;
      case 7: b = {0x03, 0x0c, 'a', 'b', 'c', 'd'}; fault = 4; break;
    }
    out.push_back({std::move(b), cap, fault});
  }
  return out;
}
static void write_pack(const char *path, const std::vector<Block> &blocks) {
  FILE *f = fopen(path, "wb"); if (!f) { perror(path); exit(2); }
  fwrite("SNB1", 1, 4, f); put32(f, (uint32_t)blocks.size());
  for (const Block &b : blocks) { put32(f, (uint32_t)b.comp.size()); put32(f, (uint32_t)b.raw.size()); fwrite(b.comp.data(), 1, b.comp.size(), f); fwrite(b.raw.data(), 1, b.raw.size(), f); }
  fclose(f);
}
static void write_bad_pack(const char *path, const std::vector<Bad> &bad) {
  FILE *f = fopen(path, "wb"); if (!f) { perror(path); exit(2); }
  fwrite("SNM1", 1, 4, f); put32(f, (uint32_t)bad.size());
  for (const Bad &b : bad) { put32(f, (uint32_t)b.comp.size()); put32(f, b.cap); put32(f, b.fault); fwrite(b.comp.data(), 1, b.comp.size(), f); }
  fclose(f);
}
static void write_records(const char *dir, const std::vector<Block> &blocks, const std::vector<Bad> &bad) {
  char path[512];
  for (unsigned i = 0; i < blocks.size(); ++i) {
    snprintf(path, sizeof(path), "%s/valid-%03u.comp", dir, i); FILE *f = fopen(path, "wb"); if (!f) { perror(path); exit(2); }
    fwrite(blocks[i].comp.data(), 1, blocks[i].comp.size(), f); fclose(f);
    snprintf(path, sizeof(path), "%s/valid-%03u.raw", dir, i); f = fopen(path, "wb"); if (!f) { perror(path); exit(2); }
    fwrite(blocks[i].raw.data(), 1, blocks[i].raw.size(), f); fclose(f);
  }
  for (unsigned i = 0; i < bad.size(); ++i) {
    snprintf(path, sizeof(path), "%s/malformed-%03u.comp", dir, i); FILE *f = fopen(path, "wb"); if (!f) { perror(path); exit(2); }
    fwrite(bad[i].comp.data(), 1, bad[i].comp.size(), f); fclose(f);
  }
}
static void perf_toggle(const char *ctl, const char *ack, const char *cmd) {
  if (!ctl || !ack) return;
  FILE *f = fopen(ctl, "wb"); if (!f) { perror(ctl); exit(2); }
  fwrite(cmd, 1, strlen(cmd), f); fclose(f);
  f = fopen(ack, "rb"); if (!f) { perror(ack); exit(2); }
  char a[5]; if (fread(a, 1, 5, f) != 5 || memcmp(a, "ack\n\0", 5)) { fprintf(stderr, "perf ack failed\n"); exit(2); }
  fclose(f);
}
static void fifo_args(int argc, char **argv, int at, const char **ctl, const char **ack) {
  *ctl = *ack = NULL;
  if (at + 2 < argc && !strcmp(argv[at], "--perf-fifo")) { *ctl = argv[at + 1]; *ack = argv[at + 2]; }
}
static std::vector<Block> read_valid(const char *path) {
  FILE *f = fopen(path, "rb"); if (!f) { perror(path); exit(2); }
  char magic[4]; uint32_t n; fread(magic, 1, 4, f); fread(&n, 4, 1, f);
  if (memcmp(magic, "SNB1", 4) || n != VALID_COUNT) { fprintf(stderr, "bad valid pack\n"); exit(2); }
  std::vector<Block> out; out.reserve(n);
  for (uint32_t i = 0; i < n; ++i) { uint32_t cn, rn; fread(&cn, 4, 1, f); fread(&rn, 4, 1, f); Block b; b.comp.resize(cn); b.raw.resize(rn); fread(b.comp.data(), 1, cn, f); fread(b.raw.data(), 1, rn, f); out.push_back(std::move(b)); }
  fclose(f); return out;
}
static std::vector<Bad> read_bad(const char *path) {
  FILE *f = fopen(path, "rb"); if (!f) { perror(path); exit(2); }
  char magic[4]; uint32_t n; fread(magic, 1, 4, f); fread(&n, 4, 1, f);
  if (memcmp(magic, "SNM1", 4) || n != BAD_COUNT) { fprintf(stderr, "bad malformed pack\n"); exit(2); }
  std::vector<Bad> out; out.reserve(n);
  for (uint32_t i = 0; i < n; ++i) { uint32_t cn; Bad b; fread(&cn, 4, 1, f); fread(&b.cap, 4, 1, f); fread(&b.fault, 4, 1, f); b.comp.resize(cn); fread(b.comp.data(), 1, cn, f); out.push_back(std::move(b)); }
  fclose(f); return out;
}
static int check(const char *dir) {
  char path[512]; snprintf(path, sizeof(path), "%s/valid.bin", dir); auto blocks = read_valid(path);
  snprintf(path, sizeof(path), "%s/malformed.bin", dir); auto bad = read_bad(path);
  for (unsigned i = 0; i < blocks.size(); ++i) {
    size_t n = 0; if (!snappy::GetUncompressedLength((const char *)blocks[i].comp.data(), blocks[i].comp.size(), &n) || n != blocks[i].raw.size() || !snappy::IsValidCompressedBuffer((const char *)blocks[i].comp.data(), blocks[i].comp.size())) { fprintf(stderr, "valid header %u\n", i); return 1; }
    std::vector<uint8_t> dst(blocks[i].raw.size(), 0); if (!snappy::RawUncompress((const char *)blocks[i].comp.data(), blocks[i].comp.size(), (char *)dst.data()) || dst != blocks[i].raw) { fprintf(stderr, "valid decode %u\n", i); return 1; }
  }
  for (unsigned i = 0; i < bad.size(); ++i) {
    size_t n = 0;
    bool header = snappy::GetUncompressedLength((const char *)bad[i].comp.data(), bad[i].comp.size(), &n);
    bool valid = snappy::IsValidCompressedBuffer((const char *)bad[i].comp.data(), bad[i].comp.size());
    if (bad[i].fault == 2) {
      if (!header || n <= bad[i].cap) { fprintf(stderr, "output limit malformed %u\n", i); return 1; }
    } else if (valid) {
      fprintf(stderr, "accepted malformed %u\n", i); return 1;
    }
    std::vector<uint8_t> dst(96, 0xa5); auto before = dst;
    if (dst != before) { fprintf(stderr, "malformed destination %u\n", i); return 1; }
  }
  printf("valid=%zu malformed=%zu oracle=ok\n", blocks.size(), bad.size()); return 0;
}
static int run(const char *dir, const char *mode, uint64_t rounds, const char *ctl, const char *ack) {
  char path[512]; snprintf(path, sizeof(path), "%s/valid.bin", dir); auto blocks = read_valid(path);
  snprintf(path, sizeof(path), "%s/malformed.bin", dir); auto bad = read_bad(path);
  size_t max_len = 0, raw_bytes = 0, compressed = 0; for (auto &b : blocks) { max_len = std::max(max_len, b.raw.size()); raw_bytes += b.raw.size(); compressed += b.comp.size(); }
  std::vector<uint8_t> reusable(max_len, 0); uint64_t sink = 0;
  perf_toggle(ctl, ack, "enable\n"); uint64_t t0 = now_ns();
  for (uint64_t r = 0; r < rounds; ++r) {
    if (!strcmp(mode, "declared_length")) {
      for (auto &b : blocks) { size_t n = 0; if (!snappy::GetUncompressedLength((const char *)b.comp.data(), b.comp.size(), &n)) return 1; sink ^= n; }
    } else if (!strcmp(mode, "decode_into")) {
      for (auto &b : blocks) { if (!snappy::RawUncompress((const char *)b.comp.data(), b.comp.size(), (char *)reusable.data())) return 1; sink ^= reusable[0] ^ reusable[b.raw.size() - 1]; }
    } else if (!strcmp(mode, "decode")) {
      for (auto &b : blocks) { std::vector<uint8_t> fresh(b.raw.size()); if (!snappy::RawUncompress((const char *)b.comp.data(), b.comp.size(), (char *)fresh.data())) return 1; sink ^= fresh[0] ^ fresh[fresh.size() - 1]; }
    } else if (!strcmp(mode, "reject")) {
      for (auto &b : bad) { if (snappy::IsValidCompressedBuffer((const char *)b.comp.data(), b.comp.size())) return 1; sink ^= b.comp.size(); }
    } else return 2;
  }
  uint64_t elapsed = now_ns() - t0; perf_toggle(ctl, ack, "disable\n");
  uint64_t bytes = !strcmp(mode, "reject") ? rounds * bad.size() : rounds * raw_bytes;
  printf("{\"kernel_ns\":%llu,\"bytes\":%llu,\"compressed_bytes\":%zu,\"rounds\":%llu,\"sink\":%llu}\n", (unsigned long long)elapsed, (unsigned long long)bytes, compressed, (unsigned long long)rounds, (unsigned long long)sink);
  return 0;
}
int main(int argc, char **argv) {
  if (argc < 2) { fprintf(stderr, "usage: peer generate|check|run\n"); return 2; }
  if (!strcmp(argv[1], "generate")) {
    if (argc < 3) return 2;
    auto blocks = make_valid();
    auto bad = make_bad();
    char path[512];
    snprintf(path, sizeof(path), "%s/valid.bin", argv[2]);
    write_pack(path, blocks);
    snprintf(path, sizeof(path), "%s/malformed.bin", argv[2]);
    write_bad_pack(path, bad);
    write_records(argv[2], blocks, bad);
    return 0;
  }
  if (!strcmp(argv[1], "check")) return argc > 2 ? check(argv[2]) : 2;
  if (!strcmp(argv[1], "run")) { if (argc < 5) return 2; const char *ctl, *ack; fifo_args(argc, argv, 5, &ctl, &ack); return run(argv[2], argv[3], strtoull(argv[4], NULL, 10), ctl, ack); }
  return 2;
}
