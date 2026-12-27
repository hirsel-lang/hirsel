#define _POSIX_C_SOURCE 199309L

#include <fcntl.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#include "tree_sitter/api.h"

const TSLanguage *tree_sitter_exprcfg(void);

typedef struct {
  char *data;
  uint32_t size;
} Text;

typedef struct {
  uint32_t document;
  TSInputEdit input;
  Text inserted, after;
} Edit;

typedef struct {
  uint32_t count;
  TSRange items[32];
} Ranges;

typedef struct {
  Text text;
  Ranges first, second;
  Edit edit;
} Region;

typedef struct {
  char *data;
  size_t at, size;
} Reader;

static void die(const char *message) {
  fprintf(stderr, "peer: %s\n", message);
  exit(2);
}

static Reader open_file(const char *directory, const char *name) {
  char path[1024];
  snprintf(path, sizeof(path), "%s/%s", directory, name);
  FILE *file = fopen(path, "rb");
  if (!file) die(path);
  fseek(file, 0, SEEK_END);
  Reader r = {.size = (size_t)ftell(file)};
  rewind(file);
  r.data = malloc(r.size + 1);
  if (!r.data || fread(r.data, 1, r.size, file) != r.size) die("cannot read input");
  r.data[r.size] = 0;
  fclose(file);
  return r;
}

static uint32_t number(Reader *r) {
  char *end;
  unsigned long value = strtoul(r->data + r->at, &end, 10);
  r->at = (size_t)(end - r->data) + 1;
  return (uint32_t)value;
}

static void keyword(Reader *r, const char *word) {
  size_t n = strlen(word);
  if (strncmp(r->data + r->at, word, n)) die("malformed input file");
  r->at += n + 1;
}

static Text payload(Reader *r, uint32_t size) {
  Text t = {r->data + r->at, size};
  r->at += size + 1;
  return t;
}

static TSPoint point_at(Text t, uint32_t at) {
  TSPoint p = {0, 0};
  for (uint32_t i = 0; i < at; i++) {
    if (t.data[i] == '\n') {
      p.row++;
      p.column = 0;
    } else {
      p.column++;
    }
  }
  return p;
}

static Edit read_edit(Reader *r, Text before) {
  Edit e = {0};
  keyword(r, "edit");
  e.document = number(r);
  uint32_t at = number(r), drop = number(r), size = number(r);
  e.inserted = payload(r, size);
  e.after = (Text){malloc(before.size - drop + size + 1), before.size - drop + size};
  memcpy(e.after.data, before.data, at);
  memcpy(e.after.data + at, e.inserted.data, size);
  memcpy(e.after.data + at + size, before.data + at + drop, before.size - at - drop);
  e.input = (TSInputEdit){
    .start_byte = at,
    .old_end_byte = at + drop,
    .new_end_byte = at + size,
    .start_point = point_at(before, at),
    .old_end_point = point_at(before, at + drop),
    .new_end_point = point_at(e.after, at + size),
  };
  return e;
}

static Ranges read_ranges(Reader *r, Text text) {
  Ranges ranges = {0};
  keyword(r, "ranges");
  ranges.count = number(r);
  if (ranges.count > 32) die("too many ranges");
  for (uint32_t i = 0; i < ranges.count; i++) {
    uint32_t start = number(r), end = number(r);
    ranges.items[i] = (TSRange){point_at(text, start), point_at(text, end), start, end};
  }
  return ranges;
}

static uint8_t pending[64];
static uint64_t hashed;
static uint32_t state[8] = {
  0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
};

static uint32_t turn(uint32_t x, int n) { return x >> n | x << (32 - n); }

static void compress(void) {
  static const uint32_t k[64] = {
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
  };
  uint32_t w[64], s[8];
  memcpy(s, state, sizeof(s));
  for (int i = 0; i < 16; i++) {
    const uint8_t *p = pending + 4 * i;
    w[i] = (uint32_t)p[0] << 24 | (uint32_t)p[1] << 16 | (uint32_t)p[2] << 8 | p[3];
  }
  for (int i = 16; i < 64; i++) {
    uint32_t a = w[i - 15], b = w[i - 2];
    w[i] = w[i - 16] + (turn(a, 7) ^ turn(a, 18) ^ a >> 3) + w[i - 7] + (turn(b, 17) ^ turn(b, 19) ^ b >> 10);
  }
  for (int i = 0; i < 64; i++) {
    uint32_t a = s[0], e = s[4];
    uint32_t t = s[7] + (turn(e, 6) ^ turn(e, 11) ^ turn(e, 25)) + ((e & s[5]) ^ (~e & s[6])) + k[i] + w[i];
    uint32_t u = (turn(a, 2) ^ turn(a, 13) ^ turn(a, 22)) + ((a & s[1]) ^ (a & s[2]) ^ (s[1] & s[2]));
    memmove(s + 1, s, 7 * sizeof(*s));
    s[4] += t;
    s[0] = t + u;
  }
  for (int i = 0; i < 8; i++) state[i] += s[i];
}

static void hash(const char *data, size_t size) {
  for (size_t i = 0; i < size; i++) {
    pending[hashed++ % 64] = (uint8_t)data[i];
    if (hashed % 64 == 0) compress();
  }
}

static void print_digest(void) {
  uint64_t bits = hashed * 8;
  hash("\x80", 1);
  while (hashed % 64 != 56) hash("", 1);
  for (int i = 56; i >= 0; i -= 8) hash(&(char){(char)(bits >> i)}, 1);
  for (int i = 0; i < 8; i++) printf("%08x", state[i]);
}

static void emit(const char *format, ...) {
  char line[256];
  va_list rest;
  va_start(rest, format);
  int n = vsnprintf(line, sizeof(line), format, rest);
  va_end(rest);
  if (n < 0 || (size_t)n >= sizeof(line)) die("long line");
  hash(line, (size_t)n);
}

static uint64_t node_count, tree_count;

static void dump_node(TSNode node, uint32_t depth) {
  TSPoint start = ts_node_start_point(node), end = ts_node_end_point(node);
  uint32_t count = ts_node_child_count(node);
  node_count++;
  emit(
    "%u %s %u%u%u%u%u %u %u %u:%u %u:%u %u\n",
    depth, ts_node_type(node), ts_node_is_named(node), ts_node_is_extra(node), ts_node_is_missing(node),
    ts_node_is_error(node), ts_node_has_error(node), ts_node_start_byte(node), ts_node_end_byte(node),
    start.row, start.column, end.row, end.column, count
  );
  for (uint32_t i = 0; i < count; i++) dump_node(ts_node_child(node, i), depth + 1);
}

static void dump(TSTree *tree) {
  tree_count++;
  dump_node(ts_tree_root_node(tree), 0);
}

static void dump_changes(const TSRange *ranges, uint32_t count) {
  emit("changes %u\n", count);
  for (uint32_t i = 0; i < count; i++) {
    TSRange r = ranges[i];
    emit(
      "change %u %u %u:%u %u:%u\n",
      r.start_byte, r.end_byte, r.start_point.row, r.start_point.column, r.end_point.row, r.end_point.column
    );
  }
}

static TSTree *reparse(TSParser *parser, TSTree *old, const Edit *e, TSRange **changes, uint32_t *count) {
  ts_tree_edit(old, &e->input);
  TSTree *tree = ts_parser_parse_string(parser, old, e->after.data, e->after.size);
  *changes = ts_tree_get_changed_ranges(old, tree, count);
  ts_tree_delete(old);
  return tree;
}

// Asks `perf stat`, which waits on two FIFOs, to start or stop counting.
static const char *ctl, *ack;

static void count(const char *command) {
  if (!ctl) return;
  char got[5];
  int out = open(ctl, O_WRONLY), in = open(ack, O_RDONLY);
  ssize_t n = (ssize_t)strlen(command);
  if (out < 0 || in < 0 || write(out, command, (size_t)n) != n) die("perf.ctl");
  for (size_t at = 0; at < 5; at += (size_t)n) {
    if ((n = read(in, got + at, 5 - at)) <= 0) die("perf.ack");
  }
  if (memcmp(got, "ack\n", 5)) die("perf.ack");
  close(out);
  close(in);
}

static uint64_t now(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return (uint64_t)t.tv_sec * 1000000000 + (uint64_t)t.tv_nsec;
}

int main(int argc, char **argv) {
  if (argc < 3) die("usage: peer full|reparse|all DIRECTORY [ROUNDS [CTL ACK]]");
  const char *mode = argv[1];
  uint32_t rounds = argc > 3 ? (uint32_t)atoi(argv[3]) : 0;
  if (argc > 5 && !access(argv[4], F_OK)) {
    ctl = argv[4];
    ack = argv[5];
  }
  Reader corpus = open_file(argv[2], "corpus.txt");
  Reader edit_file = open_file(argv[2], "edits.txt");
  Reader region_file = open_file(argv[2], "regions.txt");

  uint32_t documents = 0, edits = 0, regions = 0;
  Text *texts = NULL;
  Edit *changes = NULL;
  Region *cases = NULL;
  while (corpus.at < corpus.size) {
    keyword(&corpus, "text");
    number(&corpus);
    uint32_t size = number(&corpus);
    texts = realloc(texts, sizeof(Text) * (documents + 1));
    texts[documents++] = payload(&corpus, size);
  }
  while (edit_file.at < edit_file.size) {
    changes = realloc(changes, sizeof(Edit) * (edits + 1));
    size_t mark = edit_file.at;
    keyword(&edit_file, "edit");
    uint32_t document = number(&edit_file);
    edit_file.at = mark;
    bool same = edits > 0 && changes[edits - 1].document == document;
    changes[edits] = read_edit(&edit_file, same ? changes[edits - 1].after : texts[document]);
    edits++;
  }
  while (region_file.at < region_file.size) {
    Region c = {0};
    keyword(&region_file, "text");
    number(&region_file);
    c.text = payload(&region_file, number(&region_file));
    c.first = read_ranges(&region_file, c.text);
    c.edit = read_edit(&region_file, c.text);
    c.second = read_ranges(&region_file, c.edit.after);
    cases = realloc(cases, sizeof(Region) * (regions + 1));
    cases[regions++] = c;
  }

  TSParser *parser = ts_parser_new();
  if (!ts_parser_set_language(parser, tree_sitter_exprcfg())) die("incompatible grammar");

  bool full = !strcmp(mode, "full"), edit = !strcmp(mode, "reparse"), all = !strcmp(mode, "all");
  if (!full && !edit && !all) die("unknown mode");
  uint64_t parses = 0, spent = 0;
  if (full) {
    count("enable\n");
    uint64_t start = now();
    for (uint32_t round = 0; round < rounds; round++) {
      for (uint32_t i = 0; i < documents; i++) {
        ts_tree_delete(ts_parser_parse_string(parser, NULL, texts[i].data, texts[i].size));
      }
    }
    spent = now() - start;
    count("disable\n");
    parses = (uint64_t)rounds * documents;
  } else if (edit) {
    for (uint32_t round = 0; round < rounds; round++) {
      uint32_t at = 0;
      for (uint32_t i = 0; i < documents; i++) {
        TSTree *tree = ts_parser_parse_string(parser, NULL, texts[i].data, texts[i].size);
        count("enable\n");
        uint64_t start = now();
        for (; at < edits && changes[at].document == i; at++) {
          TSRange *ranges;
          uint32_t count;
          tree = reparse(parser, tree, &changes[at], &ranges, &count);
          free(ranges);
        }
        spent += now() - start;
        count("disable\n");
        ts_tree_delete(tree);
      }
    }
    parses = (uint64_t)rounds * edits;
  }

  uint32_t at = 0;
  for (uint32_t i = 0; i < documents; i++) {
    TSTree *tree = ts_parser_parse_string(parser, NULL, texts[i].data, texts[i].size);
    if (!edit) {
      emit("document %u\n", i);
      dump(tree);
    }
    for (; !full && at < edits && changes[at].document == i; at++) {
      TSRange *ranges;
      uint32_t count;
      emit("reparse %u\n", at);
      tree = reparse(parser, tree, &changes[at], &ranges, &count);
      dump_changes(ranges, count);
      free(ranges);
      dump(tree);
    }
    ts_tree_delete(tree);
  }
  for (uint32_t i = 0; all && i < regions; i++) {
    Region *c = &cases[i];
    TSRange *ranges;
    uint32_t count;
    emit("region %u\n", i);
    if (!ts_parser_set_included_ranges(parser, c->first.items, c->first.count)) die("bad ranges");
    TSTree *tree = ts_parser_parse_string(parser, NULL, c->text.data, c->text.size);
    dump(tree);
    if (!ts_parser_set_included_ranges(parser, c->second.items, c->second.count)) die("bad ranges");
    emit("reparse region %u\n", i);
    tree = reparse(parser, tree, &c->edit, &ranges, &count);
    dump_changes(ranges, count);
    free(ranges);
    dump(tree);
    ts_tree_delete(tree);
  }
  ts_parser_delete(parser);
  printf(
    "{\"parses\":%llu,\"parse_ns\":%llu,\"trees\":%llu,\"nodes\":%llu,\"digest\":\"",
    (unsigned long long)parses, (unsigned long long)spent, (unsigned long long)tree_count,
    (unsigned long long)node_count
  );
  print_digest();
  printf("\"}\n");
  return 0;
}
