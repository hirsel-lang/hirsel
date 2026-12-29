#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <fcntl.h>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <limits>
#include <memory>
#include <sstream>
#include <string>
#include <sys/stat.h>
#include <unistd.h>
#include <vector>

#include "common/webmids.h"
#include "mkvmuxer/mkvmuxer.h"
#include "mkvparser/mkvparser.h"

namespace {

// ---------- Minimal SHA-256 ----------
struct Sha256 {
  uint32_t h[8];
  uint8_t buf[64];
  size_t buflen = 0;
  uint64_t total = 0;

  Sha256() { reset(); }

  void reset() {
    h[0] = 0x6a09e667u;
    h[1] = 0xbb67ae85u;
    h[2] = 0x3c6ef372u;
    h[3] = 0xa54ff53au;
    h[4] = 0x510e527fu;
    h[5] = 0x9b05688cu;
    h[6] = 0x1f83d9abu;
    h[7] = 0x5be0cd19u;
    buflen = 0;
    total = 0;
  }

  static inline uint32_t rotr(uint32_t x, int n) {
    return (x >> n) | (x << (32 - n));
  }

  void compress(const uint8_t block[64]) {
    static const uint32_t K[64] = {
        0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u, 0x3956c25bu,
        0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u, 0xd807aa98u, 0x12835b01u,
        0x243185beu, 0x550c7dc3u, 0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u,
        0xc19bf174u, 0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu,
        0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau, 0x983e5152u,
        0xa831c66du, 0xb00327c8u, 0xbf597fc7u, 0xc6e00bf3u, 0xd5a79147u,
        0x06ca6351u, 0x14292967u, 0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu,
        0x53380d13u, 0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
        0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u, 0xd192e819u,
        0xd6990624u, 0xf40e3585u, 0x106aa070u, 0x19a4c116u, 0x1e376c08u,
        0x2748774cu, 0x34b0bcb5u, 0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu,
        0x682e6ff3u, 0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u,
        0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u};
    uint32_t w[64];
    for (int i = 0; i < 16; ++i) {
      w[i] = (uint32_t(block[i * 4]) << 24) |
             (uint32_t(block[i * 4 + 1]) << 16) |
             (uint32_t(block[i * 4 + 2]) << 8) | uint32_t(block[i * 4 + 3]);
    }
    for (int i = 16; i < 64; ++i) {
      uint32_t s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >> 3);
      uint32_t s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >> 10);
      w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = h[0], b = h[1], c = h[2], d = h[3];
    uint32_t e = h[4], f = h[5], g = h[6], hh = h[7];
    for (int i = 0; i < 64; ++i) {
      uint32_t S1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
      uint32_t ch = (e & f) ^ ((~e) & g);
      uint32_t temp1 = hh + S1 + ch + K[i] + w[i];
      uint32_t S0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
      uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
      uint32_t temp2 = S0 + maj;
      hh = g;
      g = f;
      f = e;
      e = d + temp1;
      d = c;
      c = b;
      b = a;
      a = temp1 + temp2;
    }
    h[0] += a;
    h[1] += b;
    h[2] += c;
    h[3] += d;
    h[4] += e;
    h[5] += f;
    h[6] += g;
    h[7] += hh;
  }

  void update(const uint8_t* data, size_t len) {
    total += len;
    size_t i = 0;
    if (buflen > 0) {
      while (buflen < 64 && i < len) buf[buflen++] = data[i++];
      if (buflen == 64) {
        compress(buf);
        buflen = 0;
      }
    }
    while (i + 64 <= len) {
      compress(data + i);
      i += 64;
    }
    while (i < len) buf[buflen++] = data[i++];
  }

  void add_byte(uint8_t b) { update(&b, 1); }

  void add_u64_le(uint64_t v) {
    uint8_t b[8];
    for (int i = 0; i < 8; ++i) b[i] = uint8_t((v >> (8 * i)) & 0xffu);
    update(b, 8);
  }

  std::string hex() const {
    Sha256 copy = *this;
    uint64_t bits = copy.total * 8;
    uint8_t pad = 0x80;
    copy.update(&pad, 1);
    uint8_t zero = 0;
    while (copy.buflen != 56) copy.update(&zero, 1);
    uint8_t len_be[8];
    for (int i = 0; i < 8; ++i) len_be[i] = uint8_t((bits >> (56 - 8 * i)) & 0xffu);
    copy.update(len_be, 8);
    static const char* lut = "0123456789abcdef";
    std::string out(64, '0');
    for (int i = 0; i < 8; ++i) {
      for (int j = 0; j < 8; ++j) {
        out[i * 8 + j] = lut[(copy.h[i] >> (28 - 4 * j)) & 0xfu];
      }
    }
    return out;
  }
};

std::string sha256_hex(const uint8_t* data, size_t len) {
  Sha256 s;
  s.update(data, len);
  return s.hex();
}

// ---------- IEEE CRC-32 ----------
uint32_t crc32_table[256];
bool crc32_ready = false;

void init_crc32() {
  if (crc32_ready) return;
  for (uint32_t i = 0; i < 256; ++i) {
    uint32_t c = i;
    for (int k = 0; k < 8; ++k) {
      c = (c & 1u) ? (0xedb88320u ^ (c >> 1)) : (c >> 1);
    }
    crc32_table[i] = c;
  }
  crc32_ready = true;
}

uint32_t crc32_update(uint32_t crc, const uint8_t* data, size_t len) {
  init_crc32();
  uint32_t c = ~crc;
  for (size_t i = 0; i < len; ++i) {
    c = crc32_table[(c ^ data[i]) & 0xffu] ^ (c >> 8);
  }
  return ~c;
}

uint32_t crc32_u64(uint32_t crc, uint64_t v) {
  uint8_t b[8];
  for (int i = 0; i < 8; ++i) b[i] = uint8_t((v >> (8 * i)) & 0xffu);
  return crc32_update(crc, b, 8);
}

// ---------- SplitMix64 ----------
struct SplitMix64 {
  uint64_t state;
  explicit SplitMix64(uint64_t seed) : state(seed) {}
  uint64_t next() {
    uint64_t z = (state += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
  }
  uint64_t range(uint64_t lo, uint64_t hi_incl) {
    return lo + (next() % (hi_incl - lo + 1));
  }
  void fill(uint8_t* dst, size_t n) {
    size_t i = 0;
    while (i + 8 <= n) {
      uint64_t v = next();
      std::memcpy(dst + i, &v, 8);
      i += 8;
    }
    if (i < n) {
      uint64_t v = next();
      std::memcpy(dst + i, &v, n - i);
    }
  }
};

// ---------- File & perf FIFO helpers ----------
bool write_file(const std::string& path, const uint8_t* data, size_t len) {
  std::ofstream f(path, std::ios::binary | std::ios::trunc);
  if (!f) return false;
  f.write(reinterpret_cast<const char*>(data), static_cast<std::streamsize>(len));
  return f.good();
}

bool write_string(const std::string& path, const std::string& s) {
  return write_file(path, reinterpret_cast<const uint8_t*>(s.data()), s.size());
}

bool read_file(const std::string& path, std::vector<uint8_t>& out) {
  std::ifstream f(path, std::ios::binary | std::ios::ate);
  if (!f) return false;
  std::streamsize sz = f.tellg();
  if (sz < 0) return false;
  f.seekg(0, std::ios::beg);
  out.resize(static_cast<size_t>(sz));
  if (sz > 0) {
    f.read(reinterpret_cast<char*>(out.data()), sz);
    if (!f) return false;
  }
  return true;
}

uint64_t mono_ns() {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return uint64_t(ts.tv_sec) * 1000000000ULL + uint64_t(ts.tv_nsec);
}

bool file_exists(const std::string& path) {
  struct stat st;
  return stat(path.c_str(), &st) == 0;
}

void perf_ctl(const std::string& fifo_dir, const char* cmd) {
  if (fifo_dir.empty()) return;
  std::string ctl_path = fifo_dir + "/perf.ctl";
  std::string ack_path = fifo_dir + "/perf.ack";
  int wfd = open(ctl_path.c_str(), O_WRONLY);
  if (wfd < 0) {
    std::fprintf(stderr, "cannot open %s\n", ctl_path.c_str());
    std::exit(2);
  }
  size_t len = std::strlen(cmd);
  if (write(wfd, cmd, len) != static_cast<ssize_t>(len)) {
    std::fprintf(stderr, "cannot write %s\n", ctl_path.c_str());
    std::exit(2);
  }
  close(wfd);
  int rfd = open(ack_path.c_str(), O_RDONLY);
  if (rfd < 0) {
    std::fprintf(stderr, "cannot open %s\n", ack_path.c_str());
    std::exit(2);
  }
  char ack[5];
  size_t got = 0;
  while (got < 5) {
    ssize_t n = read(rfd, ack + got, 5 - got);
    if (n <= 0) {
      std::fprintf(stderr, "perf.ack closed\n");
      std::exit(2);
    }
    got += static_cast<size_t>(n);
  }
  close(rfd);
  if (std::memcmp(ack, "ack\n\0", 5) != 0) {
    std::fprintf(stderr, "perf did not acknowledge\n");
    std::exit(2);
  }
}

// ---------- Standalone EBML Builder (independent of mkvmuxer and Hirsel) ----------
struct EbmlBuf {
  std::vector<uint8_t> data;

  void put_u8(uint8_t b) { data.push_back(b); }
  void put_u16_be(uint16_t v) {
    data.push_back(uint8_t(v >> 8));
    data.push_back(uint8_t(v & 0xff));
  }
  void put_u32_be(uint32_t v) {
    data.push_back(uint8_t((v >> 24) & 0xff));
    data.push_back(uint8_t((v >> 16) & 0xff));
    data.push_back(uint8_t((v >> 8) & 0xff));
    data.push_back(uint8_t(v & 0xff));
  }
  void put_u64_be(uint64_t v) {
    for (int i = 7; i >= 0; --i) data.push_back(uint8_t((v >> (8 * i)) & 0xff));
  }
  void put_bytes(const uint8_t* p, size_t n) { data.insert(data.end(), p, p + n); }
  void put_bytes(const std::vector<uint8_t>& v) { put_bytes(v.data(), v.size()); }
  void put_str(const char* s) { put_bytes(reinterpret_cast<const uint8_t*>(s), std::strlen(s)); }

  void put_id(uint32_t id) {
    if (id <= 0xff) {
      put_u8(uint8_t(id));
    } else if (id <= 0xffff) {
      put_u16_be(uint16_t(id));
    } else if (id <= 0xffffff) {
      put_u8(uint8_t(id >> 16));
      put_u16_be(uint16_t(id & 0xffff));
    } else {
      put_u32_be(id);
    }
  }

  static int vint_width(uint64_t n) {
    int w = 1;
    while (w < 8 && n >= ((1ULL << (7 * w)) - 1)) ++w;
    return w;
  }

  void put_vint(uint64_t n) {
    int w = vint_width(n);
    uint64_t coded = n | (1ULL << (7 * w));
    for (int i = w - 1; i >= 0; --i) put_u8(uint8_t((coded >> (8 * i)) & 0xff));
  }

  void put_vint_fixed(uint64_t n, int w) {
    uint64_t coded = n | (1ULL << (7 * w));
    for (int i = w - 1; i >= 0; --i) put_u8(uint8_t((coded >> (8 * i)) & 0xff));
  }

  void put_ebml_signed_vint(int64_t delta) {
    int w = 1;
    while (w < 8) {
      int64_t bias = static_cast<int64_t>((1ULL << (7 * w - 1)) - 1);
      int64_t min_v = -bias;
      int64_t max_v = static_cast<int64_t>((1ULL << (7 * w)) - 2) - bias;
      if (delta >= min_v && delta <= max_v) {
        uint64_t encoded = static_cast<uint64_t>(delta + bias);
        put_vint_fixed(encoded, w);
        return;
      }
      ++w;
    }
    std::abort();
  }

  size_t start_elem(uint32_t id, int size_width = 4) {
    put_id(id);
    size_t pos = data.size();
    for (int i = 0; i < size_width; ++i) put_u8(0);
    return pos;
  }

  void finish_elem(size_t pos, int size_width = 4) {
    uint64_t sz = data.size() - pos - static_cast<size_t>(size_width);
    uint64_t coded = sz | (1ULL << (7 * size_width));
    for (int i = 0; i < size_width; ++i) {
      data[pos + i] = uint8_t((coded >> (8 * (size_width - 1 - i))) & 0xff);
    }
  }

  static int uint_width(uint64_t n) {
    int w = 1;
    while (w < 8 && (n >> (8 * w)) != 0) ++w;
    return w;
  }

  void put_uint_elem(uint32_t id, uint64_t n) {
    int w = uint_width(n);
    put_id(id);
    put_vint(static_cast<uint64_t>(w));
    for (int i = w - 1; i >= 0; --i) put_u8(uint8_t((n >> (8 * i)) & 0xff));
  }

  void put_sint_elem(uint32_t id, int64_t v) {
    int w = 1;
    while (w < 8) {
      int64_t lo = -(1LL << (8 * w - 1));
      int64_t hi = (1LL << (8 * w - 1)) - 1;
      if (v >= lo && v <= hi) break;
      ++w;
    }
    put_id(id);
    put_vint(static_cast<uint64_t>(w));
    uint64_t u = static_cast<uint64_t>(v);
    for (int i = w - 1; i >= 0; --i) put_u8(uint8_t((u >> (8 * i)) & 0xff));
  }

  void put_f64_elem(uint32_t id, double v) {
    uint64_t bits = 0;
    std::memcpy(&bits, &v, 8);
    put_id(id);
    put_vint(8);
    put_u64_be(bits);
  }

  void put_bin_elem(uint32_t id, const uint8_t* p, size_t n) {
    put_id(id);
    put_vint(n);
    put_bytes(p, n);
  }

  void put_bin_elem(uint32_t id, const std::vector<uint8_t>& v) {
    put_bin_elem(id, v.data(), v.size());
  }

  void put_str_elem(uint32_t id, const char* s) {
    put_bin_elem(id, reinterpret_cast<const uint8_t*>(s), std::strlen(s));
  }
};

std::vector<uint8_t> make_opus_head(uint8_t channels, uint16_t pre_skip, uint32_t input_rate) {
  std::vector<uint8_t> h(19, 0);
  std::memcpy(h.data(), "OpusHead", 8);
  h[8] = 1;
  h[9] = channels;
  h[10] = uint8_t(pre_skip & 0xff);
  h[11] = uint8_t(pre_skip >> 8);
  h[12] = uint8_t(input_rate & 0xff);
  h[13] = uint8_t((input_rate >> 8) & 0xff);
  h[14] = uint8_t((input_rate >> 16) & 0xff);
  h[15] = uint8_t((input_rate >> 24) & 0xff);
  h[16] = 0;
  h[17] = 0;
  h[18] = 0;
  return h;
}

std::vector<uint8_t> make_av1c() {
  // Minimal valid 4-byte AV1CodecConfigurationRecord (marker=1, version=1, profile=0, level=8).
  return {0x81, 0x08, 0x0c, 0x00};
}

struct GenTrack {
  uint64_t number;
  uint8_t codec_tag;  // 0=Opus, 1=VP8, 2=VP9, 3=AV1
  uint64_t kind;      // 1=Video, 2=Audio
  uint16_t width;
  uint16_t height;
  uint8_t channels;
  uint16_t pre_skip;
  double sample_rate;
  uint64_t default_duration;
  uint64_t codec_delay;
  uint64_t seek_preroll;
  std::string codec_id;
  std::vector<uint8_t> private_data;
};

struct GenFrame {
  uint64_t track;
  int64_t timestamp;
  bool key;
  bool invisible;
  bool discardable;
  bool has_duration;
  uint64_t duration;
  int64_t discard_padding;
  uint16_t lace_index;
  uint16_t lace_count;
  std::vector<uint8_t> payload;
};

struct GenCue {
  uint64_t time;
  uint64_t track;
  uint64_t cluster_start;
  bool has_rel;
  uint64_t rel_pos;
  std::vector<uint8_t> keyframe_payload;
};

void emit_ebml_header(EbmlBuf& b, const char* doctype = "webm") {
  size_t e = b.start_elem(0x1a45dfa3, 1);
  b.put_uint_elem(0x4286, 1);
  b.put_uint_elem(0x42f7, 1);
  b.put_uint_elem(0x42f2, 4);
  b.put_uint_elem(0x42f3, 8);
  b.put_str_elem(0x4282, doctype);
  b.put_uint_elem(0x4287, 4);
  b.put_uint_elem(0x4285, 2);
  b.finish_elem(e, 1);
}

void emit_tracks(EbmlBuf& b, const std::vector<GenTrack>& tracks) {
  size_t te_all = b.start_elem(0x1654ae6b, 4);
  for (const auto& t : tracks) {
    size_t entry = b.start_elem(0xae, 2);
    b.put_uint_elem(0xd7, t.number);
    b.put_uint_elem(0x73c5, t.number * 1009 + 7);
    b.put_uint_elem(0x83, t.kind);
    b.put_uint_elem(0x9c, 1);  // FlagLacing = 1
    if (t.default_duration > 0) b.put_uint_elem(0x23e383, t.default_duration);
    if (t.codec_delay > 0) b.put_uint_elem(0x56aa, t.codec_delay);
    if (t.seek_preroll > 0) b.put_uint_elem(0x56bb, t.seek_preroll);
    b.put_str_elem(0x86, t.codec_id.c_str());
    if (!t.private_data.empty()) b.put_bin_elem(0x63a2, t.private_data);
    if (t.kind == 1) {
      size_t vid = b.start_elem(0xe0, 1);
      b.put_uint_elem(0xb0, t.width);
      b.put_uint_elem(0xba, t.height);
      b.finish_elem(vid, 1);
    } else {
      size_t aud = b.start_elem(0xe1, 1);
      b.put_uint_elem(0x9f, t.channels);
      b.put_f64_elem(0xb5, t.sample_rate);
      b.finish_elem(aud, 1);
    }
    b.finish_elem(entry, 2);
  }
  b.finish_elem(te_all, 4);
}

void emit_info(EbmlBuf& b, uint64_t scale, bool has_duration, double duration_ticks) {
  size_t info = b.start_elem(0x1549a966, 2);
  b.put_uint_elem(0x2ad7b1, scale);
  if (has_duration) b.put_f64_elem(0x4489, duration_ticks);
  b.put_str_elem(0x4d80, "HirselCorpusGen");
  b.put_str_elem(0x5741, "HirselCorpusGen");
  b.finish_elem(info, 2);
}

void emit_block_payload(EbmlBuf& b, uint64_t track, int16_t rel_ts, uint8_t flags,
                        int lace_mode, const std::vector<std::vector<uint8_t>>& frames) {
  b.put_vint(track);
  b.put_u16_be(static_cast<uint16_t>(rel_ts));
  b.put_u8(flags);
  if (lace_mode == 0) {
    b.put_bytes(frames[0]);
    return;
  }
  size_t count = frames.size();
  b.put_u8(static_cast<uint8_t>(count - 1));
  if (lace_mode == 1) {
    // Xiph lacing
    for (size_t i = 0; i + 1 < count; ++i) {
      size_t rem = frames[i].size();
      while (rem >= 255) {
        b.put_u8(255);
        rem -= 255;
      }
      b.put_u8(static_cast<uint8_t>(rem));
    }
  } else if (lace_mode == 2) {
    // Fixed-size lacing: no per-frame sizes written
  } else if (lace_mode == 3) {
    // EBML lacing
    b.put_vint(frames[0].size());
    int64_t prev = static_cast<int64_t>(frames[0].size());
    for (size_t i = 1; i + 1 < count; ++i) {
      int64_t cur = static_cast<int64_t>(frames[i].size());
      b.put_ebml_signed_vint(cur - prev);
      prev = cur;
    }
  }
  for (const auto& fr : frames) b.put_bytes(fr);
}

void emit_cues(EbmlBuf& b, const std::vector<GenCue>& cues, uint64_t segment_body) {
  size_t ce = b.start_elem(0x1c53bb6b, 4);
  for (const auto& c : cues) {
    size_t cp = b.start_elem(0xbb, 2);
    b.put_uint_elem(0xb3, c.time);
    size_t tp = b.start_elem(0xb7, 1);
    b.put_uint_elem(0xf7, c.track);
    b.put_uint_elem(0xf1, c.cluster_start - segment_body);
    if (c.has_rel) b.put_uint_elem(0xf0, c.rel_pos);
    b.put_uint_elem(0x5378, 1);  // CueBlockNumber = 1
    b.finish_elem(tp, 1);
    b.finish_elem(cp, 2);
  }
  b.finish_elem(ce, 4);
}

void emit_seekhead(EbmlBuf& b, const std::vector<std::pair<uint32_t, uint64_t>>& entries) {
  size_t sh = b.start_elem(0x114d9b74, 2);
  for (const auto& kv : entries) {
    size_t se = b.start_elem(0x4dbb, 1);
    uint8_t id_bytes[4];
    int id_len = 0;
    uint32_t id = kv.first;
    if (id <= 0xff) {
      id_bytes[0] = uint8_t(id);
      id_len = 1;
    } else if (id <= 0xffff) {
      id_bytes[0] = uint8_t(id >> 8);
      id_bytes[1] = uint8_t(id & 0xff);
      id_len = 2;
    } else if (id <= 0xffffff) {
      id_bytes[0] = uint8_t(id >> 16);
      id_bytes[1] = uint8_t((id >> 8) & 0xff);
      id_bytes[2] = uint8_t(id & 0xff);
      id_len = 3;
    } else {
      id_bytes[0] = uint8_t(id >> 24);
      id_bytes[1] = uint8_t((id >> 16) & 0xff);
      id_bytes[2] = uint8_t((id >> 8) & 0xff);
      id_bytes[3] = uint8_t(id & 0xff);
      id_len = 4;
    }
    b.put_bin_elem(0x53ab, id_bytes, static_cast<size_t>(id_len));
    b.put_uint_elem(0x53ac, kv.second);
    b.finish_elem(se, 1);
  }
  b.finish_elem(sh, 2);
}

void hash_frame_record(Sha256& s, uint64_t track, int64_t ts, bool key, bool invisible,
                       bool discardable, bool has_dur, uint64_t dur, int64_t discard_pad,
                       const uint8_t* payload, size_t len) {
  s.add_u64_le(track);
  s.add_u64_le(static_cast<uint64_t>(ts));
  uint8_t flags = (key ? 1u : 0u) | (invisible ? 2u : 0u) | (discardable ? 4u : 0u) |
                  (has_dur ? 8u : 0u);
  s.add_byte(flags);
  s.add_u64_le(has_dur ? dur : 0ULL);
  s.add_u64_le(static_cast<uint64_t>(discard_pad));
  s.add_u64_le(static_cast<uint64_t>(len));
  s.update(payload, len);
}

uint32_t crc_frame_meta(uint32_t crc, uint64_t track, int64_t ts, bool key, bool invisible,
                        bool discardable, int64_t discard_pad, const uint8_t* payload,
                        size_t len) {
  crc = crc32_u64(crc, track);
  crc = crc32_u64(crc, static_cast<uint64_t>(ts));
  uint64_t f = (key ? 1ULL : 0ULL) | (invisible ? 2ULL : 0ULL) | (discardable ? 4ULL : 0ULL);
  crc = crc32_u64(crc, f);
  crc = crc32_u64(crc, static_cast<uint64_t>(discard_pad));
  crc = crc32_u64(crc, static_cast<uint64_t>(len));
  if (len > 0) {
    uint8_t ends[2] = {payload[0], payload[len - 1]};
    crc = crc32_update(crc, ends, 2);
  }
  return crc;
}

std::string format_clip_verdict(int clip_id, uint64_t scale, bool has_dur,
                                uint64_t dur_ns, const std::vector<GenTrack>& tracks,
                                const std::vector<GenCue>& cues, uint64_t frame_count,
                                const std::string& frames_sha, const std::string& cues_sha) {
  std::ostringstream os;
  os << "clip " << clip_id << " scale=" << scale << " dur=";
  if (has_dur) {
    os << dur_ns;
  } else {
    os << "none";
  }
  os << " tracks=" << tracks.size();
  for (const auto& t : tracks) {
    os << " [n=" << t.number << " k=" << t.kind << " c=" << t.codec_id;
    if (t.kind == 1) {
      os << " w=" << t.width << " h=" << t.height;
    } else {
      uint64_t sr_bits = 0;
      std::memcpy(&sr_bits, &t.sample_rate, 8);
      os << " ch=" << int(t.channels) << " sr=" << std::hex << sr_bits << std::dec;
    }
    os << " dd=" << t.default_duration << " cd=" << t.codec_delay
       << " sp=" << t.seek_preroll << " priv="
       << sha256_hex(t.private_data.data(), t.private_data.size()).substr(0, 16) << "]";
  }
  os << " cues=" << cues.size() << " cue_sha=" << cues_sha << " frames=" << frame_count
     << " frame_sha=" << frames_sha << "\n";
  return os.str();
}

std::vector<GenTrack> make_clip_tracks(int clip_id, bool allow_high_track_num) {
  std::vector<GenTrack> tracks;
  int vcodec = clip_id % 3;  // 0=VP8, 1=VP9, 2=AV1
  uint16_t w = (vcodec == 0) ? 640 : ((vcodec == 1) ? 1280 : 1920);
  uint16_t h = (vcodec == 0) ? 360 : ((vcodec == 1) ? 720 : 1080);

  GenTrack vt{};
  vt.number = 1;
  vt.codec_tag = static_cast<uint8_t>(vcodec + 1);
  vt.kind = 1;
  vt.width = w;
  vt.height = h;
  vt.default_duration = 33333333ULL;
  vt.codec_id = (vcodec == 0) ? "V_VP8" : ((vcodec == 1) ? "V_VP9" : "V_AV1");
  if (vcodec == 2) vt.private_data = make_av1c();
  tracks.push_back(vt);

  GenTrack at{};
  at.number = (allow_high_track_num && (clip_id % 4 == 3)) ? 125 : 2;
  at.codec_tag = 0;
  at.kind = 2;
  at.channels = (clip_id % 2 == 0) ? 2 : 1;
  at.pre_skip = 312;
  at.sample_rate = 48000.0;
  at.default_duration = 20000000ULL;
  at.codec_delay = 312ULL * 1000000000ULL / 48000ULL;
  at.seek_preroll = 80000000ULL;
  at.codec_id = "A_OPUS";
  at.private_data = make_opus_head(at.channels, at.pre_skip, 48000);
  tracks.push_back(at);

  if (clip_id % 3 == 2) {
    GenTrack at2 = at;
    at2.number = (at.number == 2) ? 3 : 126;
    at2.channels = 1;
    at2.pre_skip = 384;
    at2.codec_delay = 384ULL * 1000000000ULL / 48000ULL;
    at2.private_data = make_opus_head(1, 384, 48000);
    tracks.push_back(at2);
  }
  return tracks;
}

// Build a minimal valid small WebM clip used as base for malformed negative controls.
std::vector<uint8_t> build_tiny_valid_clip(SplitMix64& rng, bool unknown_cluster,
                                           bool with_cues, int lace_mode) {
  EbmlBuf b;
  emit_ebml_header(b);
  size_t seg = b.start_elem(0x18538067, 4);
  uint64_t seg_body = b.data.size();
  emit_info(b, 1000000, true, 100.0);
  auto tracks = make_clip_tracks(0, false);
  emit_tracks(b, tracks);

  uint64_t cluster_start = b.data.size();
  size_t cl = 0;
  if (unknown_cluster) {
    b.put_id(0x1f43b675);
    b.put_u8(0xff);
  } else {
    cl = b.start_elem(0x1f43b675, 4);
  }
  uint64_t cl_body = b.data.size();
  b.put_uint_elem(0xe7, 0);
  uint64_t rel = b.data.size() - cl_body;

  std::vector<std::vector<uint8_t>> frs;
  size_t cnt = (lace_mode == 0) ? 1 : 4;
  for (size_t i = 0; i < cnt; ++i) {
    size_t sz = (lace_mode == 2) ? 32 : (24 + i * 11);
    std::vector<uint8_t> p(sz);
    rng.fill(p.data(), sz);
    frs.push_back(std::move(p));
  }
  size_t sb = b.start_elem(0xa3, 2);
  uint8_t flags = static_cast<uint8_t>(0x80u | ((lace_mode & 3) << 1));
  emit_block_payload(b, 1, 0, flags, lace_mode, frs);
  b.finish_elem(sb, 2);
  if (!unknown_cluster) b.finish_elem(cl, 4);

  if (with_cues && !unknown_cluster) {
    std::vector<GenCue> cues = {{0, 1, cluster_start, true, rel, frs[0]}};
    emit_cues(b, cues, seg_body);
  }
  b.finish_elem(seg, 4);
  return b.data;
}

int cmd_generate(const std::string& dir) {
  SplitMix64 rng(0x5745424dULL);
  std::ostringstream gen_verdicts;
  uint64_t total_valid_bytes = 0;
  uint64_t total_valid_frames = 0;
  uint64_t total_vod_cues = 0;

  for (int clip_id = 0; clip_id < 64; ++clip_id) {
    bool is_dense = (clip_id < 24);
    bool is_laced = (clip_id >= 24 && clip_id < 44);
    bool is_vod = (clip_id >= 44);

    uint64_t scale = (is_dense && (clip_id % 5 == 4)) ? 500000ULL : 1000000ULL;
    uint64_t tick_ms = 1000000ULL / scale;  // 1 or 2 ticks per ms
    auto tracks = make_clip_tracks(clip_id, is_dense);

    // Build all clusters in a temporary buffer first so SeekHead/Cues offsets can be exact.
    struct BuiltCluster {
      std::vector<uint8_t> bytes;
      uint64_t base_time;
      uint64_t key_track;
      uint64_t key_rel;
      std::vector<uint8_t> key_payload;
    };
    std::vector<BuiltCluster> clusters;
    Sha256 frame_sha;
    uint64_t frame_count = 0;
    uint64_t max_ts = 0;

    // Target ~1 MiB per clip => ~64 MiB total across 64 clips.
    const size_t target_bytes = 1048576;
    size_t approx_bytes = 0;
    uint64_t cluster_idx = 0;
    int64_t cur_time = 0;

    while (approx_bytes < target_bytes) {
      EbmlBuf cb;
      size_t cl = cb.start_elem(0x1f43b675, 4);
      uint64_t cl_body = cb.data.size();
      cb.put_uint_elem(0xe7, static_cast<uint64_t>(cur_time));

      BuiltCluster bc;
      bc.base_time = static_cast<uint64_t>(cur_time);
      bc.key_track = tracks[0].number;
      bc.key_rel = cb.data.size() - cl_body;

      // Always start each cluster with a visible unlaced video keyframe (so VOD Cues/read_cue work cleanly).
      {
        size_t kf_len = static_cast<size_t>(rng.range(900, 2600));
        std::vector<uint8_t> kf(kf_len);
        rng.fill(kf.data(), kf_len);
        bc.key_payload = kf;
        size_t sb = cb.start_elem(0xa3, 2);
        emit_block_payload(cb, tracks[0].number, 0, 0x80, 0, {kf});
        cb.finish_elem(sb, 2);
        hash_frame_record(frame_sha, tracks[0].number, cur_time, true, false, false, false, 0, 0,
                          kf.data(), kf.size());
        ++frame_count;
      }

      if (is_dense) {
        // Dense 20 ms multi-track SimpleBlocks (~28..40 blocks per cluster)
        int steps = 28 + static_cast<int>(rng.range(0, 12));
        for (int s = 1; s <= steps; ++s) {
          int16_t rel_ts = static_cast<int16_t>(s * 20 * static_cast<int>(tick_ms));
          // Audio track(s) every 20 ms
          for (size_t ti = 1; ti < tracks.size(); ++ti) {
            size_t alen = static_cast<size_t>(rng.range(80, 320));
            std::vector<uint8_t> ap(alen);
            rng.fill(ap.data(), alen);
            bool disc = ((s + static_cast<int>(ti)) % 7 == 0);
            uint8_t flags = static_cast<uint8_t>(0x80u | (disc ? 0x01u : 0x00u));
            size_t sb = cb.start_elem(0xa3, 2);
            emit_block_payload(cb, tracks[ti].number, rel_ts, flags, 0, {ap});
            cb.finish_elem(sb, 2);
            hash_frame_record(frame_sha, tracks[ti].number, cur_time + rel_ts, true, false, disc,
                              false, 0, 0, ap.data(), ap.size());
            ++frame_count;
          }
          // Video frame every 40 ms
          if (s % 2 == 0) {
            size_t vlen = static_cast<size_t>(rng.range(450, 1800));
            std::vector<uint8_t> vp(vlen);
            rng.fill(vp.data(), vlen);
            bool inv = (s % 10 == 0);
            bool disc = (s % 6 == 0);
            uint8_t flags = static_cast<uint8_t>((inv ? 0x08u : 0x00u) | (disc ? 0x01u : 0x00u));
            size_t sb = cb.start_elem(0xa3, 2);
            emit_block_payload(cb, tracks[0].number, rel_ts, flags, 0, {vp});
            cb.finish_elem(sb, 2);
            hash_frame_record(frame_sha, tracks[0].number, cur_time + rel_ts, false, inv, disc,
                              false, 0, 0, vp.data(), vp.size());
            ++frame_count;
          }
          max_ts = static_cast<uint64_t>(cur_time + rel_ts);
        }
        cur_time += (steps + 1) * 20 * static_cast<int64_t>(tick_ms);
      } else if (is_laced) {
        // Laced SimpleBlock and BlockGroup clusters covering Xiph (1), Fixed (2), EBML (3), 4..16 frames/block
        int blocks = 10 + static_cast<int>(rng.range(0, 6));
        for (int bi = 1; bi <= blocks; ++bi) {
          int16_t rel_ts = static_cast<int16_t>(bi * 80);
          int lace_mode = ((bi + clip_id) % 3) + 1;  // 1=Xiph, 2=Fixed, 3=EBML
          size_t lcount = static_cast<size_t>(rng.range(4, 16));
          size_t track_idx = (bi % 3 == 0) ? 0 : (1 + (bi % (tracks.size() - 1)));
          uint64_t trk = tracks[track_idx].number;
          bool use_group = (bi % 3 == 1);

          std::vector<std::vector<uint8_t>> frs;
          frs.reserve(lcount);
          if (lace_mode == 2) {
            size_t fixed_sz = static_cast<size_t>(rng.range(96, 512));
            for (size_t fi = 0; fi < lcount; ++fi) {
              std::vector<uint8_t> p(fixed_sz);
              rng.fill(p.data(), fixed_sz);
              frs.push_back(std::move(p));
            }
          } else if (lace_mode == 1) {
            // Xiph: include sizes across 255/510 boundary
            for (size_t fi = 0; fi < lcount; ++fi) {
              size_t sz = (fi % 3 == 0) ? static_cast<size_t>(rng.range(255, 620))
                                        : static_cast<size_t>(rng.range(40, 254));
              std::vector<uint8_t> p(sz);
              rng.fill(p.data(), sz);
              frs.push_back(std::move(p));
            }
          } else {
            // EBML signed-delta: oscillate positive & negative, small & >63 deltas
            int64_t prev_sz = static_cast<int64_t>(rng.range(180, 420));
            for (size_t fi = 0; fi < lcount; ++fi) {
              if (fi > 0) {
                int64_t delta = static_cast<int64_t>(rng.range(0, 280)) - 140;
                int64_t next_sz = prev_sz + delta;
                if (next_sz < 24) next_sz = 24 + (fi * 17);
                if (next_sz > 900) next_sz = 500 - (fi * 13);
                prev_sz = next_sz;
              }
              std::vector<uint8_t> p(static_cast<size_t>(prev_sz));
              rng.fill(p.data(), p.size());
              frs.push_back(std::move(p));
            }
          }

          if (use_group) {
            bool is_ref = (bi % 2 == 0);
            bool has_dur = true;
            uint64_t dur = static_cast<uint64_t>(lcount * 20);
            int64_t disc_pad = (bi % 6 == 1) ? 13500000LL : ((bi % 6 == 4) ? -5000000LL : 0LL);
            size_t bg = cb.start_elem(0xa0, 3);
            size_t blk = cb.start_elem(0xa1, 3);
            uint8_t flags = static_cast<uint8_t>((lace_mode & 3) << 1);
            emit_block_payload(cb, trk, rel_ts, flags, lace_mode, frs);
            cb.finish_elem(blk, 3);
            if (is_ref) cb.put_sint_elem(0xfb, -40);
            cb.put_uint_elem(0x9b, dur);
            if (disc_pad != 0) cb.put_sint_elem(0x75a2, disc_pad);
            cb.finish_elem(bg, 3);
            for (const auto& p : frs) {
              hash_frame_record(frame_sha, trk, cur_time + rel_ts, !is_ref, false, false, has_dur,
                                dur, disc_pad, p.data(), p.size());
              ++frame_count;
            }
          } else {
            bool is_key = (track_idx != 0);
            bool disc = (bi % 5 == 0);
            uint8_t flags = static_cast<uint8_t>((is_key ? 0x80u : 0x00u) |
                                                 ((lace_mode & 3) << 1) | (disc ? 0x01u : 0x00u));
            size_t sb = cb.start_elem(0xa3, 3);
            emit_block_payload(cb, trk, rel_ts, flags, lace_mode, frs);
            cb.finish_elem(sb, 3);
            for (const auto& p : frs) {
              hash_frame_record(frame_sha, trk, cur_time + rel_ts, is_key, false, disc, false, 0,
                                0, p.data(), p.size());
              ++frame_count;
            }
          }
          max_ts = static_cast<uint64_t>(cur_time + rel_ts);
        }
        cur_time += (blocks + 1) * 80;
      } else {
        // VOD-indexed clips: ~40..60 clusters per 1 MiB clip so SeekHead/Cues are dense (~1000 cues across 20 clips)
        int steps = 12 + static_cast<int>(rng.range(0, 6));
        for (int s = 1; s <= steps; ++s) {
          int16_t rel_ts = static_cast<int16_t>(s * 33);
          size_t vlen = static_cast<size_t>(rng.range(600, 1400));
          std::vector<uint8_t> vp(vlen);
          rng.fill(vp.data(), vlen);
          size_t sbv = cb.start_elem(0xa3, 2);
          emit_block_payload(cb, tracks[0].number, rel_ts, 0x00, 0, {vp});
          cb.finish_elem(sbv, 2);
          hash_frame_record(frame_sha, tracks[0].number, cur_time + rel_ts, false, false, false,
                            false, 0, 0, vp.data(), vp.size());
          ++frame_count;

          for (size_t ti = 1; ti < tracks.size(); ++ti) {
            size_t alen = static_cast<size_t>(rng.range(100, 260));
            std::vector<uint8_t> ap(alen);
            rng.fill(ap.data(), alen);
            size_t sba = cb.start_elem(0xa3, 2);
            emit_block_payload(cb, tracks[ti].number, rel_ts, 0x80, 0, {ap});
            cb.finish_elem(sba, 2);
            hash_frame_record(frame_sha, tracks[ti].number, cur_time + rel_ts, true, false, false,
                              false, 0, 0, ap.data(), ap.size());
            ++frame_count;
          }
          max_ts = static_cast<uint64_t>(cur_time + rel_ts);
        }
        cur_time += (steps + 1) * 33;
      }

      cb.finish_elem(cl, 4);
      approx_bytes += cb.data.size();
      bc.bytes = std::move(cb.data);
      clusters.push_back(std::move(bc));
      ++cluster_idx;
    }

    double duration_ticks = static_cast<double>(max_ts + 20 * tick_ms);
    bool has_dur = true;
    uint64_t dur_ns = static_cast<uint64_t>(duration_ticks) * scale;

    EbmlBuf info_buf;
    emit_info(info_buf, scale, has_dur, duration_ticks);
    EbmlBuf tracks_buf;
    emit_tracks(tracks_buf, tracks);

    EbmlBuf final_clip;
    emit_ebml_header(final_clip);
    size_t seg = final_clip.start_elem(0x18538067, 4);
    uint64_t seg_body = final_clip.data.size();

    std::vector<GenCue> cues;
    if (is_vod) {
      bool cues_before = (clip_id < 54);
      if (cues_before) {
        // Compute exact cluster offsets with Cues before Clusters (converge in 2 iterations).
        uint64_t cues_size_est = 0;
        for (int iter = 0; iter < 3; ++iter) {
          cues.clear();
          uint64_t cur_off = seg_body + info_buf.data.size() + tracks_buf.data.size() + cues_size_est;
          for (size_t ci = 0; ci < clusters.size(); ++ci) {
            cues.push_back({clusters[ci].base_time, clusters[ci].key_track, cur_off, true,
                            clusters[ci].key_rel, clusters[ci].key_payload});
            cur_off += clusters[ci].bytes.size();
          }
          EbmlBuf tmp_cues;
          emit_cues(tmp_cues, cues, seg_body);
          if (tmp_cues.data.size() == cues_size_est) break;
          cues_size_est = tmp_cues.data.size();
        }
        final_clip.put_bytes(info_buf.data);
        final_clip.put_bytes(tracks_buf.data);
        emit_cues(final_clip, cues, seg_body);
        for (const auto& bc : clusters) final_clip.put_bytes(bc.bytes);
      } else {
        // SeekHead + Info + Tracks + Clusters + Cues (standard VOD layout)
        // Compute SeekHead size iteratively so all offsets inside Segment are exact.
        uint64_t sh_size_est = 0;
        EbmlBuf sh_buf;
        for (int iter = 0; iter < 3; ++iter) {
          uint64_t info_rel = sh_size_est;
          uint64_t tracks_rel = info_rel + info_buf.data.size();
          uint64_t clusters_start = tracks_rel + tracks_buf.data.size();
          uint64_t cues_rel = clusters_start;
          for (const auto& bc : clusters) cues_rel += bc.bytes.size();
          sh_buf.data.clear();
          emit_seekhead(sh_buf, {{0x1549a966, info_rel},
                                 {0x1654ae6b, tracks_rel},
                                 {0x1c53bb6b, cues_rel}});
          if (sh_buf.data.size() == sh_size_est) break;
          sh_size_est = sh_buf.data.size();
        }
        final_clip.put_bytes(sh_buf.data);
        final_clip.put_bytes(info_buf.data);
        final_clip.put_bytes(tracks_buf.data);
        for (size_t ci = 0; ci < clusters.size(); ++ci) {
          uint64_t cl_abs = final_clip.data.size();
          bool include_rel = ((ci % 2) == 0);
          cues.push_back({clusters[ci].base_time, clusters[ci].key_track, cl_abs, include_rel,
                          clusters[ci].key_rel, clusters[ci].key_payload});
          final_clip.put_bytes(clusters[ci].bytes);
        }
        emit_cues(final_clip, cues, seg_body);
      }
    } else {
      final_clip.put_bytes(info_buf.data);
      final_clip.put_bytes(tracks_buf.data);
      for (const auto& bc : clusters) final_clip.put_bytes(bc.bytes);
    }

    final_clip.finish_elem(seg, 4);

    std::string clip_path = dir + "/clip" + std::to_string(clip_id) + ".webm";
    if (!write_file(clip_path, final_clip.data.data(), final_clip.data.size())) return 1;
    total_valid_bytes += final_clip.data.size();
    total_valid_frames += frame_count;
    total_vod_cues += cues.size();

    Sha256 cue_sha;
    for (const auto& c : cues) {
      cue_sha.add_u64_le(c.time);
      cue_sha.add_u64_le(c.track);
      cue_sha.add_u64_le(c.cluster_start);
      cue_sha.add_u64_le(c.keyframe_payload.size());
      cue_sha.update(c.keyframe_payload.data(), c.keyframe_payload.size());
    }
    gen_verdicts << format_clip_verdict(clip_id, scale, has_dur, dur_ns, tracks, cues, frame_count,
                                        frame_sha.hex(), cue_sha.hex());
  }

  // ---------- Generate mux_queue.bin (20 multi-track clips, ~20 MiB raw frame payloads) ----------
  {
    std::vector<uint8_t> mq;
    auto push_u8 = [&](uint8_t v) { mq.push_back(v); };
    auto push_u16 = [&](uint16_t v) {
      mq.push_back(uint8_t(v & 0xff));
      mq.push_back(uint8_t(v >> 8));
    };
    auto push_u32 = [&](uint32_t v) {
      for (int i = 0; i < 4; ++i) mq.push_back(uint8_t((v >> (8 * i)) & 0xff));
    };
    auto push_u64 = [&](uint64_t v) {
      for (int i = 0; i < 8; ++i) mq.push_back(uint8_t((v >> (8 * i)) & 0xff));
    };

    const uint32_t num_mux_clips = 20;
    push_u32(num_mux_clips);
    std::ostringstream mux_expected;

    for (uint32_t mc = 0; mc < num_mux_clips; ++mc) {
      auto tracks = make_clip_tracks(static_cast<int>(mc), false);
      uint64_t scale = 1000000ULL;
      push_u64(scale);
      push_u32(static_cast<uint32_t>(tracks.size()));
      for (const auto& t : tracks) {
        push_u64(t.number);
        push_u8(t.codec_tag);
        push_u8(t.channels);
        push_u16(t.kind == 1 ? t.width : t.pre_skip);
        push_u16(t.kind == 1 ? t.height : 0);
        push_u16(static_cast<uint16_t>(t.private_data.size()));
        mq.insert(mq.end(), t.private_data.begin(), t.private_data.end());
      }

      // Build per-track frame lists (~1 MiB per clip) in monotonic timestamp order per track,
      // then serialize in per-track bursts of 4 frames so interleaver must reorder them.
      struct RawF {
        uint64_t track;
        uint64_t ts;
        uint8_t key;
        std::vector<uint8_t> data;
      };
      std::vector<std::vector<RawF>> per_track(tracks.size());
      const uint64_t total_ms = 24000;  // 24 seconds per clip
      // Track 0: Video every 40 ms (keyframe every 1000 ms)
      for (uint64_t ts = 0; ts < total_ms; ts += 40) {
        bool is_key = (ts % 1000 == 0);
        size_t sz = is_key ? static_cast<size_t>(rng.range(1600, 3200))
                           : static_cast<size_t>(rng.range(600, 1400));
        std::vector<uint8_t> p(sz);
        rng.fill(p.data(), sz);
        per_track[0].push_back({tracks[0].number, ts, uint8_t(is_key ? 1 : 0), std::move(p)});
      }
      // Audio track(s) every 20 ms (all keyframes)
      for (size_t ti = 1; ti < tracks.size(); ++ti) {
        for (uint64_t ts = 0; ts < total_ms; ts += 20) {
          size_t sz = static_cast<size_t>(rng.range(100, 220));
          std::vector<uint8_t> p(sz);
          rng.fill(p.data(), sz);
          per_track[ti].push_back({tracks[ti].number, ts, 1, std::move(p)});
        }
      }

      // Serialize in track-grouped bursts (4 frames from track 0, then 8 from track 1, etc.)
      std::vector<RawF> feed_order;
      std::vector<size_t> pos(tracks.size(), 0);
      for (;;) {
        bool any = false;
        for (size_t ti = 0; ti < tracks.size(); ++ti) {
          size_t burst = (ti == 0) ? 4 : 8;
          for (size_t k = 0; k < burst && pos[ti] < per_track[ti].size(); ++k) {
            feed_order.push_back(per_track[ti][pos[ti]++]);
            any = true;
          }
        }
        if (!any) break;
      }

      push_u32(static_cast<uint32_t>(feed_order.size()));
      for (const auto& f : feed_order) {
        push_u64(f.track);
        push_u64(f.ts);
        push_u8(f.key);
        push_u32(static_cast<uint32_t>(f.data.size()));
        mq.insert(mq.end(), f.data.begin(), f.data.end());
      }

      // Compute canonical expected timestamp-sorted frame sequence (ties broken by lower track number).
      std::vector<size_t> idx(tracks.size(), 0);
      Sha256 msha;
      uint64_t mcount = 0;
      for (;;) {
        size_t best = tracks.size();
        for (size_t ti = 0; ti < tracks.size(); ++ti) {
          if (idx[ti] < per_track[ti].size()) {
            if (best == tracks.size() ||
                per_track[ti][idx[ti]].ts < per_track[best][idx[best]].ts) {
              best = ti;
            }
          }
        }
        if (best == tracks.size()) break;
        const auto& f = per_track[best][idx[best]++];
        msha.add_u64_le(f.track);
        msha.add_u64_le(f.ts);
        msha.add_byte(f.key);
        msha.add_u64_le(f.data.size());
        msha.update(f.data.data(), f.data.size());
        ++mcount;
      }
      mux_expected << "mux " << mc << " tracks=" << tracks.size() << " frames=" << mcount
                   << " sha=" << msha.hex() << "\n";
    }

    if (!write_file(dir + "/mux_queue.bin", mq.data(), mq.size())) return 1;
    if (!write_string(dir + "/mux_expected.verdicts", mux_expected.str())) return 1;
  }

  // ---------- Generate 128 fixed malformed negative controls (bad0.webm .. bad127.webm) ----------
  for (int i = 0; i < 128; ++i) {
    std::vector<uint8_t> bad;
    std::string mode = "demux";  // "demux" or "probe"

    if (i < 24) {
      // Class 1: Invalid EBML magic / header / doctype
      int sub = i % 6;
      if (sub == 0) {
        bad = build_tiny_valid_clip(rng, false, false, 0);
        bad[0] ^= static_cast<uint8_t>(1 + (i % 7));
      } else if (sub == 1) {
        bad = {0x1a, 0x45, 0xdf};  // < 4 bytes
      } else if (sub == 2) {
        EbmlBuf b;
        const char* bad_dt[4] = {"avi", "mp42", "ogg", "bad!"};
        emit_ebml_header(b, bad_dt[(i / 6) % 4]);
        bad = b.data;
      } else if (sub == 3) {
        // EBML header missing DocType
        EbmlBuf b;
        size_t e = b.start_elem(0x1a45dfa3, 1);
        b.put_uint_elem(0x4286, 1);
        b.put_uint_elem(0x42f7, 1);
        b.finish_elem(e, 1);
        bad = b.data;
      } else if (sub == 4) {
        // Corrupt EBML header element size (declared much larger than buffer)
        bad = build_tiny_valid_clip(rng, false, false, 0);
        bad[4] = 0xfe;  // size = 126, overflows header into Segment
      } else {
        // Garbage bytes
        bad.resize(16 + static_cast<size_t>(i));
        rng.fill(bad.data(), bad.size());
        bad[0] = 0x00;
      }
    } else if (i < 50) {
      // Class 2: Zero-leading-bit VINT overflow (0x00 byte or >4-byte element ID)
      int sub = (i - 24) % 5;
      if (sub == 0) {
        // 0x00 at EBML ID
        bad = build_tiny_valid_clip(rng, false, false, 0);
        bad[0] = 0x00;
      } else if (sub == 1) {
        // 0x00 at EBML size VINT
        bad = build_tiny_valid_clip(rng, false, false, 0);
        bad[4] = 0x00;
      } else if (sub == 2) {
        // 0x00 at Segment ID (immediately after EBML header)
        EbmlBuf b;
        emit_ebml_header(b);
        b.put_u8(0x00);
        b.put_u8(0x81);
        b.put_u8(0x00);
        bad = b.data;
      } else if (sub == 3) {
        // 0x00 at SimpleBlock track number VINT inside Cluster
        EbmlBuf b;
        emit_ebml_header(b);
        size_t seg = b.start_elem(0x18538067, 4);
        emit_info(b, 1000000, false, 0);
        emit_tracks(b, make_clip_tracks(0, false));
        size_t cl = b.start_elem(0x1f43b675, 4);
        b.put_uint_elem(0xe7, 0);
        size_t sb = b.start_elem(0xa3, 2);
        b.put_u8(0x00);  // invalid zero-leading-bit track VINT
        b.put_u16_be(0);
        b.put_u8(0x80);
        b.put_u32_be(0xdeadbeef);
        b.finish_elem(sb, 2);
        b.finish_elem(cl, 4);
        b.finish_elem(seg, 4);
        bad = b.data;
      } else {
        // 5-byte element ID (> 4 byte max ID width) inside Cluster
        EbmlBuf b;
        emit_ebml_header(b);
        size_t seg = b.start_elem(0x18538067, 4);
        emit_info(b, 1000000, false, 0);
        emit_tracks(b, make_clip_tracks(0, false));
        size_t cl = b.start_elem(0x1f43b675, 4);
        b.put_uint_elem(0xe7, 0);
        b.put_u8(0x08);  // 5-byte VINT ID (invalid)
        b.put_u32_be(0x01020304);
        b.put_u8(0x84);
        b.put_u32_be(0x11223344);
        b.finish_elem(cl, 4);
        b.finish_elem(seg, 4);
        bad = b.data;
      }
    } else if (i < 76) {
      // Class 3: Truncated element payload (header, Info, Tracks, Cluster, SimpleBlock, Cues)
      int sub = (i - 50) % 6;
      if (sub == 0) {
        bad = build_tiny_valid_clip(rng, false, false, 0);
        bad.resize(bad.size() / 4);  // truncated in header/Info
      } else if (sub == 1) {
        bad = build_tiny_valid_clip(rng, false, false, 0);
        bad.resize(bad.size() / 2);  // truncated in Tracks
      } else if (sub == 2) {
        bad = build_tiny_valid_clip(rng, false, false, 0);
        bad.resize(bad.size() - 5 - static_cast<size_t>((i % 7)));  // truncated mid-SimpleBlock
      } else if (sub == 3) {
        // SimpleBlock body shorter than 3 bytes after track VINT
        EbmlBuf b;
        emit_ebml_header(b);
        size_t seg = b.start_elem(0x18538067, 4);
        emit_info(b, 1000000, false, 0);
        emit_tracks(b, make_clip_tracks(0, false));
        size_t cl = b.start_elem(0x1f43b675, 4);
        b.put_uint_elem(0xe7, 0);
        size_t sb = b.start_elem(0xa3, 1);
        b.put_vint(1);
        b.put_u8(0x00);  // only 1 byte after track VINT
        b.finish_elem(sb, 1);
        b.finish_elem(cl, 4);
        b.finish_elem(seg, 4);
        bad = b.data;
      } else if (sub == 4) {
        // Truncated BlockGroup
        EbmlBuf b;
        emit_ebml_header(b);
        size_t seg = b.start_elem(0x18538067, 4);
        emit_info(b, 1000000, false, 0);
        emit_tracks(b, make_clip_tracks(0, false));
        size_t cl = b.start_elem(0x1f43b675, 4);
        b.put_uint_elem(0xe7, 0);
        b.put_id(0xa0);
        b.put_vint(120);  // declares 120 bytes but ends immediately
        b.put_id(0xa1);
        b.put_vint(100);
        b.put_u32_be(0x81000000);
        b.finish_elem(cl, 4);
        b.finish_elem(seg, 4);
        bad = b.data;
      } else {
        // Truncated Cues element before Cluster (caught by both ParseHeaders and video_probe/demux)
        EbmlBuf b;
        emit_ebml_header(b);
        size_t seg = b.start_elem(0x18538067, 4);
        emit_info(b, 1000000, false, 0);
        emit_tracks(b, make_clip_tracks(0, false));
        b.put_id(0x1c53bb6b);  // Cues
        b.put_vint(64);        // declares 64 bytes, only 6 follow
        b.put_id(0xbb);
        b.put_vint(40);
        b.put_u32_be(0xb3810000);
        b.finish_elem(seg, 4);
        bad = b.data;
      }
    } else if (i < 102) {
      // Class 4: Out-of-bounds lacing sum (Xiph, Fixed, EBML)
      int sub = (i - 76) % 6;
      EbmlBuf b;
      emit_ebml_header(b);
      size_t seg = b.start_elem(0x18538067, 4);
      emit_info(b, 1000000, false, 0);
      emit_tracks(b, make_clip_tracks(0, false));
      size_t cl = b.start_elem(0x1f43b675, 4);
      b.put_uint_elem(0xe7, 0);
      size_t sb = b.start_elem(0xa3, 2);
      b.put_vint(1);
      b.put_u16_be(0);
      if (sub == 0) {
        // Xiph lacing sum exceeds block payload
        b.put_u8(0x82);  // key + Xiph
        b.put_u8(3);     // 4 frames
        b.put_u8(100);
        b.put_u8(100);
        b.put_u8(100);
        for (int k = 0; k < 40; ++k) b.put_u8(0xaa);  // only 40 bytes left
      } else if (sub == 1) {
        // Xiph 0xff continuation running off end of block
        b.put_u8(0x82);
        b.put_u8(2);
        for (int k = 0; k < 8; ++k) b.put_u8(0xff);
      } else if (sub == 2) {
        // Fixed-size lacing where remaining payload is not divisible by frame count
        b.put_u8(0x84);  // key + Fixed
        b.put_u8(3);     // 4 frames
        for (int k = 0; k < 37; ++k) b.put_u8(0xbb);  // 37 % 4 != 0
      } else if (sub == 3) {
        // EBML lacing sum exceeds payload
        b.put_u8(0x86);  // key + EBML
        b.put_u8(2);     // 3 frames
        b.put_vint(200);
        b.put_ebml_signed_vint(50);
        for (int k = 0; k < 60; ++k) b.put_u8(0xcc);
      } else if (sub == 4) {
        // EBML lacing negative resulting frame size
        b.put_u8(0x86);
        b.put_u8(2);
        b.put_vint(10);
        b.put_ebml_signed_vint(-25);  // 10 - 25 = -15 < 0
        for (int k = 0; k < 40; ++k) b.put_u8(0xdd);
      } else {
        // Laced flag set but block ends right before lace count byte
        b.put_u8(0x82);
      }
      b.finish_elem(sb, 2);
      b.finish_elem(cl, 4);
      b.finish_elem(seg, 4);
      bad = b.data;
    } else {
      // Class 5: Unknown-length cluster truncation & framing violations
      int sub = (i - 102) % 5;
      if (sub == 0) {
        // Unknown-size Cluster truncated mid-SimpleBlock
        bad = build_tiny_valid_clip(rng, true, false, 0);
        bad.resize(bad.size() - 10);
      } else if (sub == 1) {
        // Unknown-size Cluster truncated mid-SimpleBlock with laced payload
        bad = build_tiny_valid_clip(rng, true, false, 1);
        bad.resize(bad.size() - 15);
      } else if (sub == 2) {
        // Unknown-size Cluster containing truncated child element header
        EbmlBuf b;
        emit_ebml_header(b);
        b.put_id(0x18538067);
        b.put_u8(0xff);  // unknown-size Segment
        emit_info(b, 1000000, false, 0);
        emit_tracks(b, make_clip_tracks(0, false));
        b.put_id(0x1f43b675);
        b.put_u8(0xff);  // unknown-size Cluster
        b.put_uint_elem(0xe7, 0);
        b.put_id(0xa3);
        b.put_vint(500);  // declares 500-byte SimpleBlock, only 8 bytes follow
        b.put_u64_be(0x8100008011223344ULL);
        bad = b.data;
      } else if (sub == 3) {
        // Track number 0 in SimpleBlock
        EbmlBuf b;
        emit_ebml_header(b);
        size_t seg = b.start_elem(0x18538067, 4);
        emit_info(b, 1000000, false, 0);
        emit_tracks(b, make_clip_tracks(0, false));
        size_t cl = b.start_elem(0x1f43b675, 4);
        b.put_uint_elem(0xe7, 0);
        size_t sb = b.start_elem(0xa3, 2);
        b.put_u8(0x80);  // VINT value 0 (illegal track number 0)
        b.put_u16_be(0);
        b.put_u8(0x80);
        b.put_u64_be(0x1122334455667788ULL);
        b.finish_elem(sb, 2);
        b.finish_elem(cl, 4);
        b.finish_elem(seg, 4);
        bad = b.data;
      } else {
        // Cluster with unknown-size SimpleBlock (illegal)
        EbmlBuf b;
        emit_ebml_header(b);
        size_t seg = b.start_elem(0x18538067, 4);
        emit_info(b, 1000000, false, 0);
        emit_tracks(b, make_clip_tracks(0, false));
        size_t cl = b.start_elem(0x1f43b675, 4);
        b.put_uint_elem(0xe7, 0);
        b.put_id(0xa3);
        b.put_u8(0xff);  // unknown-size SimpleBlock (invalid)
        b.put_u8(0x81);
        b.put_u16_be(0);
        b.put_u8(0x80);
        b.put_u32_be(0x01020304);
        b.finish_elem(cl, 4);
        b.finish_elem(seg, 4);
        bad = b.data;
      }
    }

    std::string bad_path = dir + "/bad" + std::to_string(i) + ".webm";
    if (!write_file(bad_path, bad.data(), bad.size())) return 1;
    gen_verdicts << "bad " << i << " refused_" << mode << "\n";
  }

  if (!write_string(dir + "/generator.verdicts", gen_verdicts.str())) return 1;
  std::cout << "generated 64 clips (" << total_valid_bytes << " bytes, " << total_valid_frames
            << " frames, " << total_vod_cues << " cues), 20 mux queues, 128 bad clips\n";
  return 0;
}

// ---------- In-memory IMkvReader & IMkvWriter for libwebm ----------
class MemMkvReader final : public mkvparser::IMkvReader {
 public:
  MemMkvReader(const uint8_t* data, size_t len) : data_(data), len_(len) {}

  int Read(long long pos, long len, unsigned char* buf) override {
    if (pos < 0 || len < 0) return -1;
    if (len == 0) return 0;
    uint64_t upos = static_cast<uint64_t>(pos);
    uint64_t ulen = static_cast<uint64_t>(len);
    if (upos > len_ || ulen > len_ - upos) return -1;
    std::memcpy(buf, data_ + upos, static_cast<size_t>(ulen));
    return 0;
  }

  int Length(long long* total, long long* available) override {
    if (total) *total = static_cast<long long>(len_);
    if (available) *available = static_cast<long long>(len_);
    return 0;
  }

 private:
  const uint8_t* data_;
  size_t len_;
};

class MemMkvWriter final : public mkvmuxer::IMkvWriter {
 public:
  explicit MemMkvWriter(std::vector<uint8_t>& out) : out_(out) { out_.clear(); }

  mkvmuxer::int32 Write(const void* buf, mkvmuxer::uint32 len) override {
    const auto* p = static_cast<const uint8_t*>(buf);
    out_.insert(out_.end(), p, p + len);
    return 0;
  }

  mkvmuxer::int64 Position() const override { return static_cast<mkvmuxer::int64>(out_.size()); }
  mkvmuxer::int32 Position(mkvmuxer::int64) override { return -1; }
  bool Seekable() const override { return false; }
  void ElementStartNotify(mkvmuxer::uint64, mkvmuxer::int64) override {}

 private:
  std::vector<uint8_t>& out_;
};

// Helper: read discardable bit (0x01) from a SimpleBlock's header byte.
inline bool simple_block_discardable(const uint8_t* buf, size_t len, const mkvparser::Block* blk) {
  size_t pos = static_cast<size_t>(blk->m_start);
  if (pos >= len) return false;
  uint8_t first = buf[pos];
  int width = 1;
  uint8_t mask = 0x80;
  while (width < 8 && (first & mask) == 0) {
    mask >>= 1;
    ++width;
  }
  size_t flags_pos = pos + static_cast<size_t>(width) + 2;
  if (flags_pos >= len) return false;
  return (buf[flags_pos] & 0x01u) != 0;
}

bool load_cues_if_present(mkvparser::Segment* seg) {
  const mkvparser::Cues* cues = seg->GetCues();
  if (!cues) {
    const mkvparser::SeekHead* sh = seg->GetSeekHead();
    if (sh) {
      for (int i = 0; i < sh->GetCount(); ++i) {
        const auto* e = sh->GetEntry(i);
        if (e && e->id == libwebm::kMkvCues) {
          long long ppos = 0;
          long plen = 0;
          long st = seg->ParseCues(e->pos, ppos, plen);
          if (st < 0) return false;
          cues = seg->GetCues();
          break;
        }
      }
    }
  }
  if (cues) {
    while (!cues->DoneParsing()) {
      if (!cues->LoadCuePoint()) return false;
    }
  }
  return true;
}

bool parse_and_demux_clip(const std::vector<uint8_t>& buf, bool verify_cues,
                          uint64_t& out_scale, bool& out_has_dur, uint64_t& out_dur_ns,
                          std::vector<GenTrack>& out_tracks, std::vector<GenCue>& out_cues,
                          uint64_t& out_frame_count, Sha256& out_frame_sha, Sha256& out_cue_sha) {
  MemMkvReader reader(buf.data(), buf.size());
  long long pos = 0;
  mkvparser::EBMLHeader hdr;
  if (hdr.Parse(&reader, pos) < 0) return false;
  if (!hdr.m_docType ||
      (std::strcmp(hdr.m_docType, "webm") != 0 && std::strcmp(hdr.m_docType, "matroska") != 0)) {
    return false;
  }

  mkvparser::Segment* raw_seg = nullptr;
  if (mkvparser::Segment::CreateInstance(&reader, pos, raw_seg) != 0 || !raw_seg) return false;
  std::unique_ptr<mkvparser::Segment> seg(raw_seg);

  if (seg->ParseHeaders() < 0) return false;
  const mkvparser::SegmentInfo* info = seg->GetInfo();
  const mkvparser::Tracks* tracks = seg->GetTracks();
  if (!info || !tracks || tracks->GetTracksCount() == 0) return false;

  long long tc_scale = info->GetTimeCodeScale();
  if (tc_scale <= 0) return false;
  out_scale = static_cast<uint64_t>(tc_scale);
  long long dur = info->GetDuration();
  if (dur >= 0) {
    out_has_dur = true;
    out_dur_ns = static_cast<uint64_t>(dur);
  } else {
    out_has_dur = false;
    out_dur_ns = 0;
  }

  out_tracks.clear();
  for (unsigned long i = 0; i < tracks->GetTracksCount(); ++i) {
    const mkvparser::Track* t = tracks->GetTrackByIndex(i);
    if (!t || t->GetNumber() <= 0 || !t->GetCodecId()) return false;
    GenTrack gt{};
    gt.number = static_cast<uint64_t>(t->GetNumber());
    gt.kind = static_cast<uint64_t>(t->GetType());
    gt.codec_id = t->GetCodecId();
    gt.default_duration = t->GetDefaultDuration();
    gt.codec_delay = t->GetCodecDelay();
    gt.seek_preroll = t->GetSeekPreRoll();
    size_t plen = 0;
    const unsigned char* pdata = t->GetCodecPrivate(plen);
    if (pdata && plen > 0) gt.private_data.assign(pdata, pdata + plen);
    if (t->GetType() == mkvparser::Track::kVideo) {
      const auto* vt = static_cast<const mkvparser::VideoTrack*>(t);
      gt.width = static_cast<uint16_t>(vt->GetWidth());
      gt.height = static_cast<uint16_t>(vt->GetHeight());
    } else if (t->GetType() == mkvparser::Track::kAudio) {
      const auto* at = static_cast<const mkvparser::AudioTrack*>(t);
      gt.channels = static_cast<uint8_t>(at->GetChannels());
      gt.sample_rate = at->GetSamplingRate();
    }
    out_tracks.push_back(std::move(gt));
  }

  if (verify_cues) {
    if (!load_cues_if_present(seg.get())) return false;
  }

  // Load all clusters and demux all blocks & frames.
  // Check strict element-by-element loading to catch truncations and malformed clusters.
  long long cl_pos = 0;
  long cl_len = 0;
  long st = seg->LoadCluster(cl_pos, cl_len);
  while (st >= 0) {
    if (st > 0) break;  // done
    st = seg->LoadCluster(cl_pos, cl_len);
  }
  if (st < 0) return false;

  // Verify segment wasn't truncated mid-unknown-cluster or with trailing bad data:
  // If segment has known size, ensure m_start + m_size <= buf.size().
  if (seg->m_size >= 0 && static_cast<uint64_t>(seg->m_start + seg->m_size) > buf.size()) {
    return false;
  }

  out_frame_count = 0;
  unsigned long cluster_count = 0;
  const mkvparser::Cluster* cluster = seg->GetFirst();
  while (cluster && !cluster->EOS()) {
    ++cluster_count;
    // Check that cluster's timecode was present and valid
    if (cluster->GetTimeCode() < 0) return false;

    const mkvparser::BlockEntry* entry = nullptr;
    long bst = cluster->GetFirst(entry);
    if (bst < 0) return false;
    while (entry && !entry->EOS()) {
      const mkvparser::Block* block = entry->GetBlock();
      if (!block) return false;
      long long track_num = block->GetTrackNumber();
      if (track_num <= 0) return false;
      long long ts = block->GetTimeCode(cluster);
      bool is_key = block->IsKey();
      bool is_inv = block->IsInvisible();
      bool is_disc = (entry->GetKind() == mkvparser::BlockEntry::kBlockSimple)
                         ? simple_block_discardable(buf.data(), buf.size(), block)
                         : false;
      bool has_dur_blk = false;
      uint64_t dur_blk = 0;
      if (entry->GetKind() == mkvparser::BlockEntry::kBlockGroup) {
        const auto* bg = static_cast<const mkvparser::BlockGroup*>(entry);
        long long d = bg->GetDurationTimeCode();
        if (d >= 0) {
          has_dur_blk = true;
          dur_blk = static_cast<uint64_t>(d);
        }
      }
      int64_t disc_pad = block->GetDiscardPadding();
      int fc = block->GetFrameCount();
      if (fc <= 0) return false;
      for (int fi = 0; fi < fc; ++fi) {
        const auto& fr = block->GetFrame(fi);
        if (fr.pos < 0 || fr.len < 0 ||
            static_cast<uint64_t>(fr.pos) + static_cast<uint64_t>(fr.len) > buf.size()) {
          return false;
        }
        hash_frame_record(out_frame_sha, static_cast<uint64_t>(track_num), ts, is_key, is_inv,
                          is_disc, has_dur_blk, dur_blk, disc_pad, buf.data() + fr.pos,
                          static_cast<size_t>(fr.len));
        ++out_frame_count;
      }
      bst = cluster->GetNext(entry, entry);
      if (bst < 0) return false;
    }
    cluster = seg->GetNext(cluster);
  }
  if (cluster_count == 0 || out_frame_count == 0) return false;

  if (verify_cues) {
    out_cues.clear();
    const mkvparser::Cues* cues = seg->GetCues();
    if (cues) {
      const mkvparser::CuePoint* cp = cues->GetFirst();
      while (cp) {
        for (unsigned long ti = 0; ti < tracks->GetTracksCount(); ++ti) {
          const mkvparser::Track* tr = tracks->GetTrackByIndex(ti);
          const mkvparser::CuePoint::TrackPosition* tp = cp->Find(tr);
          if (tp) {
            uint64_t ctime = static_cast<uint64_t>(cp->GetTimeCode());
            uint64_t ctrack = static_cast<uint64_t>(tp->m_track);
            uint64_t cstart = static_cast<uint64_t>(seg->m_start + tp->m_pos);
            const mkvparser::BlockEntry* be = cues->GetBlock(cp, tp);
            if (!be || be->EOS() || !be->GetBlock() || be->GetBlock()->GetFrameCount() != 1) {
              return false;
            }
            const auto& fr = be->GetBlock()->GetFrame(0);
            if (fr.pos < 0 || fr.len <= 0 ||
                static_cast<uint64_t>(fr.pos) + static_cast<uint64_t>(fr.len) > buf.size()) {
              return false;
            }
            out_cue_sha.add_u64_le(ctime);
            out_cue_sha.add_u64_le(ctrack);
            out_cue_sha.add_u64_le(cstart);
            out_cue_sha.add_u64_le(static_cast<uint64_t>(fr.len));
            out_cue_sha.update(buf.data() + fr.pos, static_cast<size_t>(fr.len));
            out_cues.push_back({ctime, ctrack, cstart, false, 0, {}});
          }
        }
        cp = cues->GetNext(cp);
      }
    }
  }
  return true;
}

// ---------- Mux queue loader & interleaver ----------
struct MuxTrackSpec {
  uint64_t number;
  uint8_t codec_tag;
  uint8_t channels;
  uint16_t param_a;
  uint16_t param_b;
  std::vector<uint8_t> private_data;
};

struct MuxFrameSpec {
  uint64_t track;
  uint64_t ts;
  uint8_t key;
  uint32_t offset;
  uint32_t len;
};

struct MuxClipSpec {
  uint64_t scale;
  std::vector<MuxTrackSpec> tracks;
  std::vector<MuxFrameSpec> frames;
};

struct MuxCorpus {
  std::vector<uint8_t> raw;
  std::vector<MuxClipSpec> clips;
  uint64_t total_payload_bytes = 0;
};

bool load_mux_corpus(const std::string& path, MuxCorpus& out) {
  if (!read_file(path, out.raw)) return false;
  size_t pos = 0;
  auto need = [&](size_t n) { return pos + n <= out.raw.size(); };
  auto rd_u8 = [&]() -> uint8_t { return out.raw[pos++]; };
  auto rd_u16 = [&]() -> uint16_t {
    uint16_t v = uint16_t(out.raw[pos]) | (uint16_t(out.raw[pos + 1]) << 8);
    pos += 2;
    return v;
  };
  auto rd_u32 = [&]() -> uint32_t {
    uint32_t v = 0;
    for (int i = 0; i < 4; ++i) v |= uint32_t(out.raw[pos + i]) << (8 * i);
    pos += 4;
    return v;
  };
  auto rd_u64 = [&]() -> uint64_t {
    uint64_t v = 0;
    for (int i = 0; i < 8; ++i) v |= uint64_t(out.raw[pos + i]) << (8 * i);
    pos += 8;
    return v;
  };

  if (!need(4)) return false;
  uint32_t nclips = rd_u32();
  out.clips.reserve(nclips);
  for (uint32_t ci = 0; ci < nclips; ++ci) {
    if (!need(12)) return false;
    MuxClipSpec clip;
    clip.scale = rd_u64();
    uint32_t ntracks = rd_u32();
    clip.tracks.reserve(ntracks);
    for (uint32_t ti = 0; ti < ntracks; ++ti) {
      if (!need(16)) return false;
      MuxTrackSpec t;
      t.number = rd_u64();
      t.codec_tag = rd_u8();
      t.channels = rd_u8();
      t.param_a = rd_u16();
      t.param_b = rd_u16();
      uint16_t plen = rd_u16();
      if (!need(plen)) return false;
      t.private_data.assign(out.raw.begin() + pos, out.raw.begin() + pos + plen);
      pos += plen;
      clip.tracks.push_back(std::move(t));
    }
    if (!need(4)) return false;
    uint32_t nframes = rd_u32();
    clip.frames.reserve(nframes);
    for (uint32_t fi = 0; fi < nframes; ++fi) {
      if (!need(21)) return false;
      MuxFrameSpec f;
      f.track = rd_u64();
      f.ts = rd_u64();
      f.key = rd_u8();
      f.len = rd_u32();
      if (!need(f.len)) return false;
      f.offset = static_cast<uint32_t>(pos);
      pos += f.len;
      out.total_payload_bytes += f.len;
      clip.frames.push_back(f);
    }
    out.clips.push_back(std::move(clip));
  }
  return pos == out.raw.size();
}

// Same interleaver semantics as media_container/webm.hirsel Interleave.
struct FrameInterleaver {
  std::vector<uint64_t> open;
  std::vector<MuxFrameSpec> queued;
  size_t limit;
  uint64_t last = 0;

  FrameInterleaver(const std::vector<MuxTrackSpec>& tracks, size_t lim) : limit(lim) {
    open.reserve(tracks.size());
    for (const auto& t : tracks) open.push_back(t.number);
    queued.reserve(lim + 16);
  }

  void queue(const MuxFrameSpec& f) {
    size_t at = queued.size();
    while (at > 0 && queued[at - 1].ts > f.ts) --at;
    queued.insert(queued.begin() + at, f);
  }

  void close(uint64_t track) {
    for (size_t i = 0; i < open.size(); ++i) {
      if (open[i] == track) {
        open.erase(open.begin() + i);
        break;
      }
    }
  }

  bool next(MuxFrameSpec& out) {
    if (queued.empty()) return false;
    if (queued.size() <= limit) {
      for (uint64_t t : open) {
        bool found = false;
        for (const auto& q : queued) {
          if (q.track == t) {
            found = true;
            break;
          }
        }
        if (!found) return false;
      }
    }
    out = queued.front();
    queued.erase(queued.begin());
    if (out.ts < last) out.ts = last;
    last = out.ts;
    return true;
  }
};

bool mux_one_clip_libwebm(const MuxCorpus& corpus, const MuxClipSpec& clip,
                          std::vector<uint8_t>& out) {
  MemMkvWriter writer(out);
  mkvmuxer::Segment seg;
  if (!seg.Init(&writer)) return false;
  seg.set_mode(mkvmuxer::Segment::kLive);
  seg.OutputCues(false);
  seg.GetSegmentInfo()->set_timecode_scale(clip.scale);

  for (const auto& t : clip.tracks) {
    if (t.codec_tag == 0) {
      uint64_t num = seg.AddAudioTrack(48000, t.channels, static_cast<int32_t>(t.number));
      if (num != t.number) return false;
      auto* tr = seg.GetTrackByNumber(num);
      tr->set_codec_id(mkvmuxer::Tracks::kOpusCodecId);
      tr->set_codec_delay(static_cast<uint64_t>(t.param_a) * 1000000000ULL / 48000ULL);
      tr->set_seek_pre_roll(80000000ULL);
      if (!t.private_data.empty()) {
        if (!tr->SetCodecPrivate(t.private_data.data(), t.private_data.size())) return false;
      }
    } else {
      uint64_t num = seg.AddVideoTrack(t.param_a, t.param_b, static_cast<int32_t>(t.number));
      if (num != t.number) return false;
      auto* tr = seg.GetTrackByNumber(num);
      if (t.codec_tag == 1) {
        tr->set_codec_id(mkvmuxer::Tracks::kVp8CodecId);
      } else if (t.codec_tag == 2) {
        tr->set_codec_id(mkvmuxer::Tracks::kVp9CodecId);
      } else {
        tr->set_codec_id(mkvmuxer::Tracks::kAv1CodecId);
      }
      if (!t.private_data.empty()) {
        if (!tr->SetCodecPrivate(t.private_data.data(), t.private_data.size())) return false;
      }
    }
  }

  FrameInterleaver il(clip.tracks, 64);
  MuxFrameSpec ready{};
  for (const auto& f : clip.frames) {
    il.queue(f);
    while (il.next(ready)) {
      if (!seg.AddFrame(corpus.raw.data() + ready.offset, ready.len, ready.track,
                        ready.ts * clip.scale, ready.key != 0)) {
        return false;
      }
    }
  }
  for (const auto& t : clip.tracks) il.close(t.number);
  while (il.next(ready)) {
    if (!seg.AddFrame(corpus.raw.data() + ready.offset, ready.len, ready.track,
                      ready.ts * clip.scale, ready.key != 0)) {
      return false;
    }
  }
  return seg.Finalize();
}

bool demux_muxed_summary(const std::vector<uint8_t>& buf, uint64_t& track_count,
                         uint64_t& frame_count, Sha256& sha, uint32_t* opt_crc) {
  MemMkvReader reader(buf.data(), buf.size());
  long long pos = 0;
  mkvparser::EBMLHeader hdr;
  if (hdr.Parse(&reader, pos) < 0) return false;
  mkvparser::Segment* raw_seg = nullptr;
  if (mkvparser::Segment::CreateInstance(&reader, pos, raw_seg) != 0 || !raw_seg) return false;
  std::unique_ptr<mkvparser::Segment> seg(raw_seg);
  if (seg->ParseHeaders() < 0) return false;
  const mkvparser::Tracks* tracks = seg->GetTracks();
  if (!tracks) return false;
  track_count = tracks->GetTracksCount();
  long long cl_pos = 0;
  long cl_len = 0;
  long st = seg->LoadCluster(cl_pos, cl_len);
  while (st == 0) st = seg->LoadCluster(cl_pos, cl_len);
  if (st < 0) return false;
  frame_count = 0;
  const mkvparser::Cluster* cluster = seg->GetFirst();
  while (cluster && !cluster->EOS()) {
    const mkvparser::BlockEntry* entry = nullptr;
    if (cluster->GetFirst(entry) < 0) return false;
    while (entry && !entry->EOS()) {
      const mkvparser::Block* block = entry->GetBlock();
      if (!block) return false;
      uint64_t tr = static_cast<uint64_t>(block->GetTrackNumber());
      uint64_t ts = static_cast<uint64_t>(block->GetTimeCode(cluster));
      uint8_t key = block->IsKey() ? 1 : 0;
      int fc = block->GetFrameCount();
      for (int fi = 0; fi < fc; ++fi) {
        const auto& fr = block->GetFrame(fi);
        if (fr.pos < 0 || fr.len < 0 ||
            static_cast<uint64_t>(fr.pos) + static_cast<uint64_t>(fr.len) > buf.size()) {
          return false;
        }
        sha.add_u64_le(tr);
        sha.add_u64_le(ts);
        sha.add_byte(key);
        sha.add_u64_le(static_cast<uint64_t>(fr.len));
        sha.update(buf.data() + fr.pos, static_cast<size_t>(fr.len));
        if (opt_crc) {
          *opt_crc = crc32_u64(*opt_crc, tr);
          *opt_crc = crc32_u64(*opt_crc, ts);
          *opt_crc = crc32_update(*opt_crc, &key, 1);
          *opt_crc = crc32_u64(*opt_crc, static_cast<uint64_t>(fr.len));
          *opt_crc = crc32_update(*opt_crc, buf.data() + fr.pos, static_cast<size_t>(fr.len));
        }
        ++frame_count;
      }
      if (cluster->GetNext(entry, entry) < 0) return false;
    }
    cluster = seg->GetNext(cluster);
  }
  return true;
}

int cmd_verify(const std::string& dir) {
  std::ostringstream verdicts;
  for (int i = 0; i < 64; ++i) {
    std::vector<uint8_t> buf;
    if (!read_file(dir + "/clip" + std::to_string(i) + ".webm", buf)) {
      std::fprintf(stderr, "missing clip%d.webm\n", i);
      return 1;
    }
    uint64_t scale = 0, dur_ns = 0, fcount = 0;
    bool has_dur = false;
    std::vector<GenTrack> tracks;
    std::vector<GenCue> cues;
    Sha256 fsha, csha;
    if (!parse_and_demux_clip(buf, true, scale, has_dur, dur_ns, tracks, cues, fcount, fsha,
                              csha)) {
      std::fprintf(stderr, "libwebm failed on valid clip%d\n", i);
      return 1;
    }
    verdicts << format_clip_verdict(i, scale, has_dur, dur_ns, tracks, cues, fcount, fsha.hex(),
                                    csha.hex());
  }

  for (int i = 0; i < 128; ++i) {
    std::vector<uint8_t> buf;
    if (!read_file(dir + "/bad" + std::to_string(i) + ".webm", buf)) {
      std::fprintf(stderr, "missing bad%d.webm\n", i);
      return 1;
    }
    uint64_t scale = 0, dur_ns = 0, fcount = 0;
    bool has_dur = false;
    std::vector<GenTrack> tracks;
    std::vector<GenCue> cues;
    Sha256 fsha, csha;
    bool ok = parse_and_demux_clip(buf, true, scale, has_dur, dur_ns, tracks, cues, fcount, fsha,
                                   csha);
    if (ok) {
      std::fprintf(stderr, "libwebm ACCEPTED malformed bad%d.webm!\n", i);
      return 1;
    }
    verdicts << "bad " << i << " refused_demux\n";
  }

  if (!write_string(dir + "/peer.verdicts", verdicts.str())) return 1;

  // Mux all 20 clips and emit peer_mux_*.webm + verify own remux
  MuxCorpus mc;
  if (!load_mux_corpus(dir + "/mux_queue.bin", mc)) {
    std::fprintf(stderr, "failed loading mux_queue.bin\n");
    return 1;
  }
  std::ostringstream self_mux;
  std::vector<uint8_t> out;
  out.reserve(2 * 1024 * 1024);
  for (size_t i = 0; i < mc.clips.size(); ++i) {
    if (!mux_one_clip_libwebm(mc, mc.clips[i], out)) {
      std::fprintf(stderr, "mkvmuxer failed on clip %zu\n", i);
      return 1;
    }
    if (!write_file(dir + "/peer_mux_" + std::to_string(i) + ".webm", out.data(), out.size())) {
      return 1;
    }
    uint64_t tcnt = 0, fcnt = 0;
    Sha256 sha;
    if (!demux_muxed_summary(out, tcnt, fcnt, sha, nullptr)) {
      std::fprintf(stderr, "mkvparser failed re-demuxing peer_mux_%zu\n", i);
      return 1;
    }
    self_mux << "mux " << i << " tracks=" << tcnt << " frames=" << fcnt << " sha=" << sha.hex()
             << "\n";
  }
  if (!write_string(dir + "/peer_self_mux.verdicts", self_mux.str())) return 1;
  return 0;
}

int cmd_cross(const std::string& dir) {
  std::ostringstream cross;
  for (int i = 0; i < 20; ++i) {
    std::vector<uint8_t> buf;
    if (!read_file(dir + "/hirsel_mux_" + std::to_string(i) + ".webm", buf)) {
      std::fprintf(stderr, "missing hirsel_mux_%d.webm\n", i);
      return 1;
    }
    uint64_t tcnt = 0, fcnt = 0;
    Sha256 sha;
    if (!demux_muxed_summary(buf, tcnt, fcnt, sha, nullptr)) {
      std::fprintf(stderr, "mkvparser failed re-demuxing hirsel_mux_%d.webm\n", i);
      return 1;
    }
    cross << "mux " << i << " tracks=" << tcnt << " frames=" << fcnt << " sha=" << sha.hex()
          << "\n";
  }
  if (!write_string(dir + "/peer_cross.verdicts", cross.str())) return 1;
  return 0;
}

int cmd_probe(const std::string& dir, const std::string& sample_arg) {
  std::vector<std::vector<uint8_t>> clips(20);
  for (int i = 0; i < 20; ++i) {
    if (!read_file(dir + "/clip" + std::to_string(44 + i) + ".webm", clips[i])) return 1;
  }
  std::string fifo_dir;
  if (!sample_arg.empty() && file_exists(sample_arg + "/perf.ctl")) fifo_dir = sample_arg;
  uint64_t passes = (sample_arg == "profile") ? 256 : 64;

  uint32_t crc = 0;
  uint64_t total_cues = 0;
  perf_ctl(fifo_dir, "enable\n");
  uint64_t t0 = mono_ns();
  for (uint64_t p = 0; p < passes; ++p) {
    uint32_t pass_crc = 0;
    for (int i = 0; i < 20; ++i) {
      MemMkvReader reader(clips[i].data(), clips[i].size());
      long long pos = 0;
      mkvparser::EBMLHeader hdr;
      if (hdr.Parse(&reader, pos) < 0) return 2;
      mkvparser::Segment* raw_seg = nullptr;
      if (mkvparser::Segment::CreateInstance(&reader, pos, raw_seg) != 0 || !raw_seg) return 2;
      std::unique_ptr<mkvparser::Segment> seg(raw_seg);
      if (seg->ParseHeaders() < 0) return 2;
      if (!load_cues_if_present(seg.get())) return 2;
      const auto* info = seg->GetInfo();
      const auto* tracks = seg->GetTracks();
      const auto* cues = seg->GetCues();
      if (!info || !tracks || !cues) return 2;
      pass_crc = crc32_u64(pass_crc, static_cast<uint64_t>(info->GetTimeCodeScale()));
      pass_crc = crc32_u64(pass_crc, static_cast<uint64_t>(info->GetDuration()));
      unsigned long nt = tracks->GetTracksCount();
      pass_crc = crc32_u64(pass_crc, nt);
      for (unsigned long ti = 0; ti < nt; ++ti) {
        const auto* tr = tracks->GetTrackByIndex(ti);
        pass_crc = crc32_u64(pass_crc, static_cast<uint64_t>(tr->GetNumber()));
        pass_crc = crc32_u64(pass_crc, static_cast<uint64_t>(tr->GetType()));
      }
      const mkvparser::Track* vtr = tracks->GetTrackByNumber(1);
      const mkvparser::CuePoint* cp = cues->GetFirst();
      while (cp) {
        const auto* tp = cp->Find(vtr);
        if (tp) {
          pass_crc = crc32_u64(pass_crc, static_cast<uint64_t>(cp->GetTimeCode()));
          pass_crc = crc32_u64(pass_crc, static_cast<uint64_t>(tp->m_track));
          pass_crc = crc32_u64(pass_crc, static_cast<uint64_t>(seg->m_start + tp->m_pos));
          ++total_cues;
        }
        cp = cues->GetNext(cp);
      }
    }
    crc = pass_crc;
  }
  uint64_t ns = mono_ns() - t0;
  perf_ctl(fifo_dir, "disable\n");
  std::printf("{\"op\":\"probe\",\"units\":%llu,\"crc\":%u,\"kernel_ns\":%llu}\n",
              static_cast<unsigned long long>(total_cues), crc,
              static_cast<unsigned long long>(ns));
  return 0;
}

int cmd_demux(const std::string& dir, const std::string& sample_arg) {
  std::vector<std::vector<uint8_t>> clips(64);
  uint64_t corpus_bytes = 0;
  for (int i = 0; i < 64; ++i) {
    if (!read_file(dir + "/clip" + std::to_string(i) + ".webm", clips[i])) return 1;
    corpus_bytes += clips[i].size();
  }
  std::string fifo_dir;
  if (!sample_arg.empty() && file_exists(sample_arg + "/perf.ctl")) fifo_dir = sample_arg;
  uint64_t passes = (sample_arg == "profile") ? 8 : 1;

  uint32_t crc = 0;
  perf_ctl(fifo_dir, "enable\n");
  uint64_t t0 = mono_ns();
  for (uint64_t p = 0; p < passes; ++p) {
    uint32_t pass_crc = 0;
    for (int i = 0; i < 64; ++i) {
      const auto& buf = clips[i];
      MemMkvReader reader(buf.data(), buf.size());
      long long pos = 0;
      mkvparser::EBMLHeader hdr;
      if (hdr.Parse(&reader, pos) < 0) return 2;
      mkvparser::Segment* raw_seg = nullptr;
      if (mkvparser::Segment::CreateInstance(&reader, pos, raw_seg) != 0 || !raw_seg) return 2;
      std::unique_ptr<mkvparser::Segment> seg(raw_seg);
      if (seg->ParseHeaders() < 0) return 2;
      long long cl_pos = 0;
      long cl_len = 0;
      long st = seg->LoadCluster(cl_pos, cl_len);
      while (st == 0) st = seg->LoadCluster(cl_pos, cl_len);
      if (st < 0) return 2;
      const mkvparser::Cluster* cluster = seg->GetFirst();
      while (cluster && !cluster->EOS()) {
        const mkvparser::BlockEntry* entry = nullptr;
        if (cluster->GetFirst(entry) < 0) return 2;
        while (entry && !entry->EOS()) {
          const mkvparser::Block* block = entry->GetBlock();
          uint64_t tr = static_cast<uint64_t>(block->GetTrackNumber());
          int64_t ts = block->GetTimeCode(cluster);
          bool is_key = block->IsKey();
          bool is_inv = block->IsInvisible();
          bool is_disc = (entry->GetKind() == mkvparser::BlockEntry::kBlockSimple)
                             ? simple_block_discardable(buf.data(), buf.size(), block)
                             : false;
          int64_t pad = block->GetDiscardPadding();
          int fc = block->GetFrameCount();
          for (int fi = 0; fi < fc; ++fi) {
            const auto& fr = block->GetFrame(fi);
            pass_crc = crc_frame_meta(pass_crc, tr, ts, is_key, is_inv, is_disc, pad,
                                      buf.data() + fr.pos, static_cast<size_t>(fr.len));
          }
          if (cluster->GetNext(entry, entry) < 0) return 2;
        }
        cluster = seg->GetNext(cluster);
      }
    }
    crc = pass_crc;
  }
  uint64_t ns = mono_ns() - t0;
  perf_ctl(fifo_dir, "disable\n");
  std::printf("{\"op\":\"demux\",\"units\":%llu,\"crc\":%u,\"kernel_ns\":%llu}\n",
              static_cast<unsigned long long>(corpus_bytes * passes), crc,
              static_cast<unsigned long long>(ns));
  return 0;
}

int cmd_mux(const std::string& dir, const std::string& sample_arg) {
  MuxCorpus mc;
  if (!load_mux_corpus(dir + "/mux_queue.bin", mc)) return 1;
  std::string fifo_dir;
  if (!sample_arg.empty() && file_exists(sample_arg + "/perf.ctl")) fifo_dir = sample_arg;
  uint64_t passes = (sample_arg == "profile") ? 8 : 1;

  std::vector<std::vector<uint8_t>> outputs(mc.clips.size());
  for (size_t i = 0; i < mc.clips.size(); ++i) outputs[i].reserve(2 * 1024 * 1024);

  perf_ctl(fifo_dir, "enable\n");
  uint64_t t0 = mono_ns();
  for (uint64_t p = 0; p < passes; ++p) {
    for (size_t i = 0; i < mc.clips.size(); ++i) {
      if (!mux_one_clip_libwebm(mc, mc.clips[i], outputs[i])) return 2;
    }
  }
  uint64_t ns = mono_ns() - t0;
  perf_ctl(fifo_dir, "disable\n");

  // Re-demux muxed outputs outside the timed window to produce canonical semantic CRC.
  uint32_t crc = 0;
  for (size_t i = 0; i < outputs.size(); ++i) {
    uint64_t tcnt = 0, fcnt = 0;
    Sha256 sha;
    if (!demux_muxed_summary(outputs[i], tcnt, fcnt, sha, &crc)) return 3;
  }
  std::printf("{\"op\":\"mux\",\"units\":%llu,\"crc\":%u,\"kernel_ns\":%llu}\n",
              static_cast<unsigned long long>(mc.total_payload_bytes * passes), crc,
              static_cast<unsigned long long>(ns));
  return 0;
}

}  // namespace

int main(int argc, char** argv) {
  if (argc < 3) {
    std::fprintf(stderr, "usage: %s DIR (generate|verify|cross|probe|demux|mux) [sample_dir]\n",
                 argv[0]);
    return 1;
  }
  std::string dir = argv[1];
  std::string op = argv[2];
  std::string arg = (argc >= 4) ? argv[3] : "";
  if (op == "generate") return cmd_generate(dir);
  if (op == "verify") return cmd_verify(dir);
  if (op == "cross") return cmd_cross(dir);
  if (op == "probe") return cmd_probe(dir, arg);
  if (op == "demux") return cmd_demux(dir, arg);
  if (op == "mux") return cmd_mux(dir, arg);
  std::fprintf(stderr, "unknown op: %s\n", op.c_str());
  return 1;
}
