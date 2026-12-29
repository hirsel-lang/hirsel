/* Deterministic 4 x 8 MiB corpus generator for brotli-codec (SplitMix64 seed 0x42524f54).
 *
 * Profiles:
 *   web.bin    - HTML + CSS + JS web bundle (8 MiB)
 *   json.bin   - Structured JSON API payloads (8 MiB)
 *   source.bin - Multi-language C/Hirsel/Python source archive (8 MiB)
 *   binary.bin - High-entropy binary payload frames with repeating headers (8 MiB)
 *
 * Every profile is byte-identical across platforms (explicit LE serialization,
 * no libc locale or PRNG calls, no host-dependent paths in output).
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define PROFILE_BYTES (8u * 1024u * 1024u)
#define CORPUS_SEED 0x42524f54ULL

typedef struct {
  uint64_t state;
} Rng;

static inline uint64_t rng_next(Rng* r) {
  uint64_t z = (r->state += 0x9e3779b97f4a7c15ULL);
  z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
  z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
  return z ^ (z >> 31);
}

static inline uint32_t rng_u32(Rng* r, uint32_t bound) {
  return (uint32_t)(rng_next(r) % bound);
}

typedef struct {
  uint8_t* data;
  size_t len;
  size_t cap;
} Buf;

static void buf_init(Buf* b, size_t cap) {
  b->data = (uint8_t*)malloc(cap);
  if (!b->data) {
    fprintf(stderr, "out of memory\n");
    exit(1);
  }
  b->len = 0;
  b->cap = cap;
}

static inline void buf_putc(Buf* b, uint8_t c) {
  if (b->len < b->cap) {
    b->data[b->len++] = c;
  }
}

static void buf_puts(Buf* b, const char* s) {
  size_t n = strlen(s);
  size_t rem = b->cap - b->len;
  if (n > rem) n = rem;
  memcpy(b->data + b->len, s, n);
  b->len += n;
}

static void buf_put_u64(Buf* b, uint64_t v) {
  char tmp[24];
  int i = 0;
  if (v == 0) {
    buf_putc(b, '0');
    return;
  }
  while (v > 0) {
    tmp[i++] = (char)('0' + (v % 10));
    v /= 10;
  }
  while (i > 0) {
    buf_putc(b, (uint8_t)tmp[--i]);
  }
}

static void buf_put_hex(Buf* b, uint64_t v, int digits) {
  static const char HEX[] = "0123456789abcdef";
  for (int i = digits - 1; i >= 0; --i) {
    buf_putc(b, (uint8_t)HEX[(v >> (i * 4)) & 0xf]);
  }
}

static void buf_put_b64(Buf* b, Rng* r, int len) {
  static const char B64[] =
      "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
  uint64_t bits = 0;
  int have = 0;
  for (int i = 0; i < len; ++i) {
    if (have < 6) {
      bits = rng_next(r);
      have = 60;
    }
    buf_putc(b, (uint8_t)B64[bits & 63]);
    bits >>= 6;
    have -= 6;
  }
}

/* Zipf-like English / technical word generator using large stem + syllable pools
 * so a 4 MiB LZ77 window sees realistic token diversity (3.3x-5.0x q6 ratio). */
static const char* const COMMON_WORDS[] = {
    "the", "of", "and", "to", "in", "a", "is", "for", "that", "on",
    "with", "as", "by", "from", "at", "this", "an", "be", "or", "are",
    "not", "it", "was", "have", "can", "all", "one", "new", "more", "when",
    "data", "user", "state", "value", "index", "count", "size", "buffer",
    "stream", "block", "frame", "cache", "table", "query", "event", "node",
    "item", "list", "record", "field", "header", "status", "result", "error",
    "token", "route", "client", "server", "region", "metric", "window", "limit",
    "batch", "queue", "worker", "thread", "signal", "packet", "socket", "layer",
    "model", "render", "layout", "style", "panel", "button", "dialog", "input",
    "label", "title", "image", "chart", "graph", "section", "footer", "banner",
    "search", "filter", "sorted", "active", "hidden", "locked", "signed", "valid",
    "update", "create", "delete", "select", "insert", "remove", "append", "parse",
    "encode", "decode", "verify", "commit", "replay", "flush", "drain", "merge",
    "split", "shift", "clamp", "align", "check", "build", "fetch", "store",
    "load", "read", "write", "open", "close", "start", "stop", "reset",
    "first", "second", "third", "final", "total", "local", "remote", "public",
    "shared", "stable", "direct", "nested", "sparse", "dense", "packed", "framed",
    "primary", "backup", "legacy", "modern", "custom", "default", "global", "scoped",
    "channel", "session", "context", "profile", "account", "service", "cluster", "storage",
    "network", "gateway", "adapter", "handler", "manager", "factory", "builder", "scanner",
    "planner", "matcher", "encoder", "decoder", "emitter", "visitor", "tracker", "monitor",
    "request", "response", "payload", "message", "summary", "details", "history", "version",
    "release", "archive", "package", "library", "runtime", "compile", "execute", "measure",
    "latency", "bitrate", "through", "percent", "average", "minimum", "maximum", "balance",
    "timeout", "backoff", "retries", "circuit", "breaker", "replica", "journal", "segment",
    "catalog", "schema", "mapping", "binding", "resolve", "publish", "consume", "deliver",
};
#define NUM_COMMON (sizeof(COMMON_WORDS) / sizeof(COMMON_WORDS[0]))

static const char* const SYL_A[] = {
    "al", "ar", "an", "be", "br", "ca", "ch", "co", "cr", "da", "de", "di",
    "do", "dr", "el", "en", "ex", "fa", "fi", "fl", "fo", "fr", "ga", "ge",
    "gl", "gr", "ha", "he", "hi", "ho", "in", "ir", "ka", "ke", "la", "le",
    "li", "lo", "ma", "me", "mi", "mo", "na", "ne", "no", "ob", "op", "or",
    "pa", "pe", "pl", "po", "pr", "qu", "ra", "re", "ri", "ro", "sa", "sc",
    "se", "sh", "si", "sk", "sl", "so", "sp", "st", "su", "ta", "te", "th",
    "ti", "to", "tr", "un", "up", "va", "ve", "vi", "wa", "we", "wi", "ze",
};
#define NUM_SYL_A (sizeof(SYL_A) / sizeof(SYL_A[0]))

static const char* const SYL_B[] = {
    "ba", "bi", "bo", "ca", "ce", "ci", "da", "de", "di", "fa", "fe", "ga",
    "ge", "la", "le", "li", "lo", "ma", "me", "mi", "na", "ne", "ni", "no",
    "pa", "pe", "pi", "ra", "re", "ri", "ro", "sa", "se", "si", "ta", "te",
    "ti", "to", "va", "ve", "vi", "za", "ze", "or", "er", "ar", "en", "in",
};
#define NUM_SYL_B (sizeof(SYL_B) / sizeof(SYL_B[0]))

static const char* const SYL_C[] = {
    "n", "r", "s", "t", "l", "m", "d", "k", "x", "nt", "nd", "st", "rd",
    "ng", "ck", "rt", "ld", "th", "ch", "sh", "er", "or", "al", "el", "il",
    "ic", "id", "ed", "en", "on", "an", "in", "us", "is", "as", "os", "ly",
    "ty", "ry", "fy", "ze", "ve", "te", "le", "re", "ne", "me", "se", "ce",
};
#define NUM_SYL_C (sizeof(SYL_C) / sizeof(SYL_C[0]))

static void emit_word(Buf* b, Rng* r) {
  uint32_t roll = rng_u32(r, 100);
  if (roll < 38) {
    /* Power-law pick from common English/tech vocabulary. */
    uint32_t u = rng_u32(r, (uint32_t)NUM_COMMON);
    uint32_t v = rng_u32(r, (uint32_t)NUM_COMMON);
    uint32_t idx = (u < v) ? u : v;
    buf_puts(b, COMMON_WORDS[idx]);
  } else if (roll < 78) {
    /* 2-syllable pseudo-English word (~4000 combinations). */
    buf_puts(b, SYL_A[rng_u32(r, (uint32_t)NUM_SYL_A)]);
    buf_puts(b, SYL_C[rng_u32(r, (uint32_t)NUM_SYL_C)]);
  } else {
    /* 3-syllable pseudo-English word (~190k combinations). */
    buf_puts(b, SYL_A[rng_u32(r, (uint32_t)NUM_SYL_A)]);
    buf_puts(b, SYL_B[rng_u32(r, (uint32_t)NUM_SYL_B)]);
    buf_puts(b, SYL_C[rng_u32(r, (uint32_t)NUM_SYL_C)]);
  }
}

static void emit_ident(Buf* b, Rng* r, char sep) {
  emit_word(b, r);
  if (rng_u32(r, 10) < 7) {
    buf_putc(b, (uint8_t)sep);
    emit_word(b, r);
  }
  if (rng_u32(r, 10) < 3) {
    buf_put_u64(b, rng_u32(r, 997));
  }
}

static void emit_prose(Buf* b, Rng* r, uint32_t words) {
  for (uint32_t i = 0; i < words; ++i) {
    if (i > 0) buf_putc(b, ' ');
    emit_word(b, r);
    if (i + 1 < words && rng_u32(r, 9) == 0) {
      buf_putc(b, ',');
    }
  }
  buf_putc(b, '.');
}

/* Profile 1: HTML + CSS + JS web bundle (8 MiB). */
static void gen_web(Buf* b, Rng* r) {
  static const char* const TAGS[] = {
      "div", "section", "article", "aside", "header", "footer", "nav", "main",
      "span", "p", "ul", "li", "figure", "button", "label", "form",
  };
  static const char* const CSS_PROPS[] = {
      "display", "margin", "padding", "color", "background", "border-radius",
      "font-size", "line-height", "gap", "grid-template-columns", "opacity",
      "z-index", "box-shadow", "transform", "transition", "max-width",
  };
  uint64_t doc_id = 1;
  while (b->len < b->cap) {
    uint32_t kind = rng_u32(r, 10);
    if (kind < 4) {
      /* HTML fragment with attributes, links, data-* tokens, and prose. */
      const char* tag = TAGS[rng_u32(r, 16)];
      buf_putc(b, '<');
      buf_puts(b, tag);
      buf_puts(b, " id=\"el-");
      buf_put_hex(b, rng_next(r), 6);
      buf_puts(b, "\" class=\"");
      emit_ident(b, r, '-');
      buf_putc(b, ' ');
      emit_ident(b, r, '-');
      buf_puts(b, "\" data-ref=\"");
      buf_put_b64(b, r, 10);
      buf_puts(b, "\">\n  <h3>");
      emit_prose(b, r, 4 + rng_u32(r, 5));
      buf_puts(b, "</h3>\n  <p>");
      emit_prose(b, r, 10 + rng_u32(r, 14));
      buf_puts(b, " <a href=\"/docs/");
      emit_ident(b, r, '-');
      buf_putc(b, '/');
      buf_put_u64(b, doc_id++);
      buf_puts(b, "?v=");
      buf_put_hex(b, rng_next(r), 8);
      buf_puts(b, "\">");
      emit_word(b, r);
      buf_puts(b, "</a></p>\n</");
      buf_puts(b, tag);
      buf_puts(b, ">\n");
    } else if (kind < 7) {
      /* CSS ruleset. */
      buf_putc(b, '.');
      emit_ident(b, r, '-');
      if (rng_u32(r, 3) == 0) {
        buf_puts(b, " > .");
        emit_ident(b, r, '-');
      }
      buf_puts(b, " {\n");
      uint32_t decls = 3 + rng_u32(r, 5);
      for (uint32_t i = 0; i < decls; ++i) {
        buf_puts(b, "  ");
        buf_puts(b, CSS_PROPS[rng_u32(r, 16)]);
        buf_puts(b, ": ");
        uint32_t vt = rng_u32(r, 4);
        if (vt == 0) {
          buf_put_u64(b, 2 + rng_u32(r, 480));
          buf_puts(b, "px");
        } else if (vt == 1) {
          buf_putc(b, '#');
          buf_put_hex(b, rng_next(r), 6);
        } else if (vt == 2) {
          buf_puts(b, "var(--");
          emit_ident(b, r, '-');
          buf_putc(b, ')');
        } else {
          buf_put_u64(b, rng_u32(r, 100));
          buf_putc(b, '.');
          buf_put_u64(b, rng_u32(r, 100));
          buf_puts(b, "rem");
        }
        buf_puts(b, ";\n");
      }
      buf_puts(b, "}\n");
    } else {
      /* JS module snippet. */
      buf_puts(b, "export function ");
      emit_ident(b, r, '_');
      buf_putc(b, '(');
      emit_ident(b, r, '_');
      buf_puts(b, ", ");
      emit_ident(b, r, '_');
      buf_puts(b, ") {\n  const ");
      emit_ident(b, r, '_');
      buf_puts(b, " = { key: \"");
      buf_put_b64(b, r, 12);
      buf_puts(b, "\", score: ");
      buf_put_u64(b, rng_u32(r, 100000));
      buf_puts(b, ", note: \"");
      emit_prose(b, r, 5 + rng_u32(r, 7));
      buf_puts(b, "\" };\n  if (");
      emit_ident(b, r, '_');
      buf_puts(b, " > ");
      buf_put_u64(b, rng_u32(r, 4096));
      buf_puts(b, ") return ");
      emit_ident(b, r, '_');
      buf_puts(b, " + ");
      buf_put_u64(b, rng_u32(r, 99999));
      buf_puts(b, ";\n  return ");
      emit_ident(b, r, '_');
      buf_puts(b, ";\n}\n");
    }
  }
}

/* Profile 2: Structured JSON API payloads (8 MiB). */
static void gen_json(Buf* b, Rng* r) {
  static const char* const REGIONS[] = {
      "us-east-1", "us-west-2", "eu-central-1", "eu-west-1", "ap-northeast-1",
      "ap-south-1", "sa-east-1", "ca-central-1",
  };
  static const char* const METHODS[] = {"GET", "POST", "PUT", "PATCH", "DELETE"};
  uint64_t seq = 100000;
  uint64_t ts = 1735400000ULL;
  while (b->len < b->cap) {
    ts += 1 + rng_u32(r, 17);
    buf_puts(b, "{\"id\":\"");
    buf_put_hex(b, rng_next(r), 8);
    buf_putc(b, '-');
    buf_put_hex(b, rng_next(r), 4);
    buf_putc(b, '-');
    buf_put_hex(b, rng_next(r), 4);
    buf_putc(b, '-');
    buf_put_hex(b, rng_next(r), 12);
    buf_puts(b, "\",\"seq\":");
    buf_put_u64(b, seq++);
    buf_puts(b, ",\"ts\":");
    buf_put_u64(b, ts);
    buf_puts(b, ",\"region\":\"");
    buf_puts(b, REGIONS[rng_u32(r, 8)]);
    buf_puts(b, "\",\"method\":\"");
    buf_puts(b, METHODS[rng_u32(r, 5)]);
    buf_puts(b, "\",\"path\":\"/api/v2/");
    emit_ident(b, r, '/');
    buf_putc(b, '/');
    buf_put_u64(b, rng_u32(r, 999999));
    buf_puts(b, "\",\"actor\":\"");
    emit_word(b, r);
    buf_putc(b, '.');
    emit_word(b, r);
    buf_putc(b, '@');
    emit_word(b, r);
    buf_puts(b, ".example\",\"status\":");
    buf_put_u64(b, 200 + (rng_u32(r, 5) == 0 ? (200 + rng_u32(r, 105)) : rng_u32(r, 5)));
    buf_puts(b, ",\"latency_ms\":");
    buf_put_u64(b, rng_u32(r, 2500));
    buf_putc(b, '.');
    buf_put_u64(b, rng_u32(r, 1000));
    buf_puts(b, ",\"signature\":\"");
    buf_put_b64(b, r, 22);
    buf_puts(b, "\",\"tags\":[\"");
    emit_ident(b, r, ':');
    buf_puts(b, "\",\"");
    emit_ident(b, r, ':');
    buf_puts(b, "\"],\"summary\":\"");
    emit_prose(b, r, 6 + rng_u32(r, 10));
    buf_puts(b, "\",\"metrics\":{\"");
    emit_ident(b, r, '_');
    buf_puts(b, "\":");
    buf_put_u64(b, rng_u32(r, 1000000));
    buf_puts(b, ",\"");
    emit_ident(b, r, '_');
    buf_puts(b, "\":");
    buf_put_u64(b, rng_u32(r, 1000000));
    buf_puts(b, ",\"ok\":");
    buf_puts(b, (rng_u32(r, 8) == 0) ? "false" : "true");
    buf_puts(b, "}}\n");
  }
}

/* Profile 3: Multi-language source archive (C / Hirsel / Python, 8 MiB). */
static void gen_source(Buf* b, Rng* r) {
  static const char* const TYPES_C[] = {
      "uint64_t", "uint32_t", "int64_t", "size_t", "double", "uint16_t",
  };
  static const char* const TYPES_H[] = {"u64", "u32", "i64", "f64", "u16", "bool"};
  static const char* const OPS[] = {"+", "-", "^", "|", "&"};
  uint64_t file_no = 1;
  while (b->len < b->cap) {
    uint32_t lang = rng_u32(r, 3);
    buf_puts(b, "// === file ");
    emit_ident(b, r, '/');
    buf_putc(b, '_');
    buf_put_u64(b, file_no++);
    buf_puts(b, lang == 0 ? ".c ===\n" : (lang == 1 ? ".hirsel ===\n" : ".py ===\n"));

    uint32_t fns = 2 + rng_u32(r, 4);
    for (uint32_t f = 0; f < fns && b->len < b->cap; ++f) {
      if (lang == 0) {
        buf_puts(b, "/* ");
        emit_prose(b, r, 7 + rng_u32(r, 9));
        buf_puts(b, " */\nstatic ");
        const char* ty = TYPES_C[rng_u32(r, 6)];
        buf_puts(b, ty);
        buf_putc(b, ' ');
        emit_ident(b, r, '_');
        buf_puts(b, "(const uint8_t* ");
        emit_ident(b, r, '_');
        buf_puts(b, ", size_t ");
        emit_ident(b, r, '_');
        buf_puts(b, ") {\n  uint64_t acc = 0x");
        buf_put_hex(b, rng_next(r), 8);
        buf_puts(b, "ULL;\n");
        uint32_t stmts = 4 + rng_u32(r, 6);
        for (uint32_t s = 0; s < stmts; ++s) {
          buf_puts(b, "  uint64_t ");
          emit_ident(b, r, '_');
          buf_puts(b, " = (acc ");
          buf_puts(b, OPS[rng_u32(r, 5)]);
          buf_puts(b, " 0x");
          buf_put_hex(b, rng_next(r), 4);
          buf_puts(b, "ULL) >> ");
          buf_put_u64(b, 1 + rng_u32(r, 15));
          buf_puts(b, ";\n  acc ^= ");
          emit_ident(b, r, '_');
          buf_puts(b, " + ");
          buf_put_u64(b, rng_u32(r, 65536));
          buf_puts(b, ";\n");
        }
        buf_puts(b, "  return (");
        buf_puts(b, ty);
        buf_puts(b, ")acc;\n}\n\n");
      } else if (lang == 1) {
        buf_puts(b, "// ");
        emit_prose(b, r, 7 + rng_u32(r, 9));
        buf_puts(b, "\npub fn ");
        emit_ident(b, r, '_');
        buf_putc(b, '(');
        emit_ident(b, r, '_');
        buf_puts(b, ": ");
        buf_puts(b, TYPES_H[rng_u32(r, 5)]);
        buf_puts(b, ", ");
        emit_ident(b, r, '_');
        buf_puts(b, ": ");
        buf_puts(b, TYPES_H[rng_u32(r, 5)]);
        buf_puts(b, ") -> u64 noalloc {\n    let mut total = ");
        buf_put_u64(b, rng_u32(r, 100000));
        buf_puts(b, "u64\n");
        uint32_t stmts = 4 + rng_u32(r, 6);
        for (uint32_t s = 0; s < stmts; ++s) {
          buf_puts(b, "    let ");
          emit_ident(b, r, '_');
          buf_puts(b, " = (total ");
          buf_puts(b, OPS[rng_u32(r, 5)]);
          buf_putc(b, ' ');
          buf_put_u64(b, rng_u32(r, 65536));
          buf_puts(b, ") & 0x");
          buf_put_hex(b, rng_next(r), 4);
          buf_puts(b, "\n    total = int.wrapping_add(total, ");
          emit_ident(b, r, '_');
          buf_puts(b, ")\n");
        }
        buf_puts(b, "    total\n}\n\n");
      } else {
        buf_puts(b, "def ");
        emit_ident(b, r, '_');
        buf_putc(b, '(');
        emit_ident(b, r, '_');
        buf_puts(b, ", ");
        emit_ident(b, r, '_');
        buf_puts(b, "):\n    \"\"\"");
        emit_prose(b, r, 7 + rng_u32(r, 9));
        buf_puts(b, "\"\"\"\n    acc = ");
        buf_put_u64(b, rng_u32(r, 100000));
        buf_putc(b, '\n');
        uint32_t stmts = 4 + rng_u32(r, 6);
        for (uint32_t s = 0; s < stmts; ++s) {
          buf_puts(b, "    ");
          emit_ident(b, r, '_');
          buf_puts(b, " = (acc ");
          buf_puts(b, OPS[rng_u32(r, 5)]);
          buf_putc(b, ' ');
          buf_put_u64(b, rng_u32(r, 65536));
          buf_puts(b, ") & 0x");
          buf_put_hex(b, rng_next(r), 4);
          buf_puts(b, "\n    acc = (acc + ");
          emit_ident(b, r, '_');
          buf_puts(b, ") % ");
          buf_put_u64(b, 1000 + rng_u32(r, 90000));
          buf_putc(b, '\n');
        }
        buf_puts(b, "    return acc\n\n");
      }
    }
  }
}

/* Profile 4: High-entropy binary payload frames with repeating structured headers (8 MiB). */
static void gen_binary(Buf* b, Rng* r) {
  static const char* const TOPICS[16] = {
      "telemetry/cpu/v2", "telemetry/mem/v2", "metrics/http/v1 ", "metrics/rpc/v1  ",
      "blob/chunk/raw  ", "blob/chunk/enc  ", "media/opus/48k  ", "media/av1/key   ",
      "log/audit/bin   ", "log/trace/span  ", "wal/segment/00  ", "wal/segment/01  ",
      "sync/delta/blk  ", "sync/snap/hdr   ", "net/quic/dgram  ", "net/tls/record  ",
  };
  uint64_t seq = 1;
  uint64_t ts = 1735400000000ULL;
  while (b->len < b->cap) {
    uint32_t payload_len = 160 + rng_u32(r, 256);
    uint32_t topic = rng_u32(r, 16);
    uint8_t hdr[64];
    memset(hdr, 0, sizeof(hdr));
    /* Magic + version + flags + topic tag + seq + ts + length + repeated header signature. */
    hdr[0] = 'B'; hdr[1] = 'R'; hdr[2] = 'F'; hdr[3] = '1';
    hdr[4] = 0x02;
    hdr[5] = (uint8_t)(topic & 0x0f);
    hdr[6] = (uint8_t)(payload_len & 0xff);
    hdr[7] = (uint8_t)((payload_len >> 8) & 0xff);
    memcpy(hdr + 8, TOPICS[topic], 16);
    for (int i = 0; i < 8; ++i) {
      hdr[24 + i] = (uint8_t)((seq >> (i * 8)) & 0xff);
      hdr[32 + i] = (uint8_t)((ts >> (i * 8)) & 0xff);
    }
    /* Repeating routing/schema footer inside header so LZ77 finds header matches. */
    memcpy(hdr + 40, "HDR-SCHEMA-V2::ROUTE-", 21);
    hdr[61] = (uint8_t)('A' + (topic & 7));
    hdr[62] = 0x0d;
    hdr[63] = 0x0a;
    seq += 1;
    ts += 100 + rng_u32(r, 900);

    size_t h_copy = sizeof(hdr);
    if (b->len + h_copy > b->cap) h_copy = b->cap - b->len;
    memcpy(b->data + b->len, hdr, h_copy);
    b->len += h_copy;

    /* High-entropy payload bytes. */
    size_t p_rem = payload_len;
    if (b->len + p_rem > b->cap) p_rem = b->cap - b->len;
    while (p_rem >= 8) {
      uint64_t w = rng_next(r);
      for (int i = 0; i < 8; ++i) {
        b->data[b->len++] = (uint8_t)((w >> (i * 8)) & 0xff);
      }
      p_rem -= 8;
    }
    if (p_rem > 0) {
      uint64_t w = rng_next(r);
      for (size_t i = 0; i < p_rem; ++i) {
        b->data[b->len++] = (uint8_t)((w >> (i * 8)) & 0xff);
      }
    }
  }
}

static void write_file(const char* dir, const char* name, const Buf* b) {
  char path[1024];
  snprintf(path, sizeof(path), "%s/%s", dir, name);
  FILE* f = fopen(path, "wb");
  if (!f) {
    perror(path);
    exit(1);
  }
  if (fwrite(b->data, 1, b->len, f) != b->len) {
    perror("fwrite");
    exit(1);
  }
  fclose(f);
}

int main(int argc, char** argv) {
  const char* out_dir = (argc >= 2) ? argv[1] : ".";
  Rng r = {CORPUS_SEED};
  Buf buf;
  buf_init(&buf, PROFILE_BYTES);

  buf.len = 0;
  gen_web(&buf, &r);
  write_file(out_dir, "web.bin", &buf);

  buf.len = 0;
  gen_json(&buf, &r);
  write_file(out_dir, "json.bin", &buf);

  buf.len = 0;
  gen_source(&buf, &r);
  write_file(out_dir, "source.bin", &buf);

  buf.len = 0;
  gen_binary(&buf, &r);
  write_file(out_dir, "binary.bin", &buf);

  free(buf.data);
  return 0;
}
