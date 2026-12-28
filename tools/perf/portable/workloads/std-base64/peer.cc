// Twin of hirsel/main.hirsel over simdutf 7.3.0 (haswell / x86-64-v3 ISA).
//   corpus | oracle | whitespace | time OP SIZE ITERS [CTL ACK]
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <string>
#include <time.h>
#include <unistd.h>
#include <vector>

#include "simdutf.h"

namespace {

constexpr uint64_t kSeed = 0x42363431ULL;
constexpr size_t kSizes[] = {
    0, 1, 2, 3, 15, 16, 17, 63, 64, 65, 1024, 65536, 16777216,
};

void require(bool ok, const char *what) {
  if (ok) return;
  std::fprintf(stderr, "%s\n", what);
  std::exit(1);
}

void count(const char *ctl, const char *ack, const char *command) {
  char got[5];
  int out = open(ctl, O_WRONLY);
  int in = open(ack, O_RDONLY);
  ssize_t n = static_cast<ssize_t>(std::strlen(command));
  require(out >= 0 && in >= 0 && write(out, command, n) == n, "perf.ctl");
  for (size_t at = 0; at < 5;) {
    ssize_t r = read(in, got + at, 5 - at);
    require(r > 0, "perf.ack");
    at += static_cast<size_t>(r);
  }
  require(std::memcmp(got, "ack\n", 5) == 0, "perf.ack");
  close(out);
  close(in);
}

struct Sha256 {
  uint32_t h[8];
  uint8_t buf[64];
  size_t len;
  uint64_t total;

  static inline uint32_t rotr(uint32_t x, uint32_t n) {
    return (x >> n) | (x << (32 - n));
  }

  void init() {
    h[0] = 0x6a09e667u;
    h[1] = 0xbb67ae85u;
    h[2] = 0x3c6ef372u;
    h[3] = 0xa54ff53au;
    h[4] = 0x510e527fu;
    h[5] = 0x9b05688cu;
    h[6] = 0x1f83d9abu;
    h[7] = 0x5be0cd19u;
    len = 0;
    total = 0;
  }

  void compress(const uint8_t block[64]) {
    static constexpr uint32_t K[64] = {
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
        0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u,
    };
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
      w[i] = (uint32_t(block[i * 4]) << 24) |
             (uint32_t(block[i * 4 + 1]) << 16) |
             (uint32_t(block[i * 4 + 2]) << 8) | uint32_t(block[i * 4 + 3]);
    }
    for (int i = 16; i < 64; i++) {
      uint32_t s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >> 3);
      uint32_t s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >> 10);
      w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = h[0], b = h[1], c = h[2], d = h[3];
    uint32_t e = h[4], f = h[5], g = h[6], hh = h[7];
    for (int i = 0; i < 64; i++) {
      uint32_t S1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
      uint32_t ch = (e & f) ^ ((~e) & g);
      uint32_t t1 = hh + S1 + ch + K[i] + w[i];
      uint32_t S0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
      uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
      uint32_t t2 = S0 + maj;
      hh = g;
      g = f;
      f = e;
      e = d + t1;
      d = c;
      c = b;
      b = a;
      a = t1 + t2;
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

  void update(const uint8_t *data, size_t n) {
    total += n;
    size_t i = 0;
    if (len > 0) {
      while (len < 64 && i < n) buf[len++] = data[i++];
      if (len == 64) {
        compress(buf);
        len = 0;
      }
    }
    while (i + 64 <= n) {
      compress(data + i);
      i += 64;
    }
    while (i < n) buf[len++] = data[i++];
  }

  std::string hex() {
    uint64_t bits = total * 8;
    buf[len++] = 0x80;
    if (len > 56) {
      std::memset(buf + len, 0, 64 - len);
      compress(buf);
      len = 0;
    }
    std::memset(buf + len, 0, 56 - len);
    for (int i = 0; i < 8; i++) {
      buf[56 + i] = static_cast<uint8_t>(bits >> (56 - i * 8));
    }
    compress(buf);
    static constexpr char kHex[] = "0123456789abcdef";
    std::string out(64, '0');
    for (int i = 0; i < 8; i++) {
      for (int j = 0; j < 8; j++) {
        out[i * 8 + j] = kHex[(h[i] >> (28 - j * 4)) & 0xf];
      }
    }
    return out;
  }
};

std::string sha256_hex(const char *data, size_t len) {
  Sha256 s;
  s.init();
  s.update(reinterpret_cast<const uint8_t *>(data), len);
  return s.hex();
}

std::vector<char> splitmix_corpus(size_t size) {
  std::vector<char> out;
  out.resize((size + 7) & ~size_t(7));
  uint64_t state = kSeed;
  for (size_t i = 0; i < size; i += 8) {
    state += 0x9e3779b97f4a7c15ULL;
    uint64_t z = state;
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    z = z ^ (z >> 31);
    std::memcpy(out.data() + i, &z, 8);
  }
  out.resize(size);
  return out;
}

bool check_all_256_bytes(const std::vector<char> &b) {
  uint8_t seen[256] = {};
  size_t count = 0;
  for (char c : b) {
    uint8_t u = static_cast<uint8_t>(c);
    if (!seen[u]) {
      seen[u] = 1;
      count++;
    }
  }
  return count == 256;
}

simdutf::base64_options option_for_variant(const std::string &variant) {
  if (variant == "std-padded") return simdutf::base64_default;
  if (variant == "std-unpadded") return simdutf::base64_default_no_padding;
  if (variant == "url-unpadded") return simdutf::base64_url;
  require(false, "unknown variant");
  return simdutf::base64_default;
}

inline simdutf::result decode_unpadded_strict(const char *in, size_t len,
                                              char *out,
                                              simdutf::base64_options opt) {
  if ((len & 3) == 1) {
    return {simdutf::BASE64_INPUT_REMAINDER, len};
  }
  size_t full = len & ~size_t(3);
  size_t rem = len & 3;
  size_t written = 0;
  if (full > 0) {
    if (in[full - 1] == '=') {
      return {simdutf::INVALID_BASE64_CHARACTER, full - 1};
    }
    simdutf::result r = simdutf::base64_to_binary(
        in, full, out, opt, simdutf::last_chunk_handling_options::strict);
    if (r.error != simdutf::SUCCESS) return r;
    if (r.count != (full / 4) * 3) {
      return {simdutf::INVALID_BASE64_CHARACTER, full};
    }
    written = r.count;
  }
  if (rem != 0) {
    char tail[4] = {'=', '=', '=', '='};
    for (size_t i = 0; i < rem; i++) {
      if (in[full + i] == '=') {
        return {simdutf::INVALID_BASE64_CHARACTER, full + i};
      }
      tail[i] = in[full + i];
    }
    simdutf::result r = simdutf::base64_to_binary(
        tail, 4, out + written, opt,
        simdutf::last_chunk_handling_options::strict);
    if (r.error != simdutf::SUCCESS) {
      return {r.error, full + r.count};
    }
    written += r.count;
  }
  return {simdutf::SUCCESS, written};
}

inline simdutf::result decode_strict(const std::string &variant, const char *in,
                                     size_t len, char *out) {
  if (variant == "std-padded") {
    return simdutf::base64_to_binary(
        in, len, out, simdutf::base64_default,
        simdutf::last_chunk_handling_options::strict);
  }
  return decode_unpadded_strict(in, len, out, option_for_variant(variant));
}

struct Case {
  std::string name;
  std::string variant;
  std::string data;
};

std::string make_simd_bad(size_t len, char fill, size_t bad_pos,
                          char bad_byte) {
  std::string s(len, fill);
  s[bad_pos] = bad_byte;
  return s;
}

std::string make_simd_tail(size_t prefix_len, char fill, const char *tail) {
  std::string s(prefix_len, fill);
  s.append(tail);
  return s;
}

std::string make_simd_ws(size_t left_len, char left_fill, const char *ws,
                         size_t right_len, char right_fill) {
  std::string s(left_len, left_fill);
  s.append(ws);
  s.append(right_len, right_fill);
  return s;
}

std::vector<Case> strict_malformed_cases() {
  std::string highbit = std::string("Zm9", 3);
  highbit.push_back(static_cast<char>(0xff));
  return {
      {"bad_alpha_short_bang_std_pad", "std-padded", "Zm!v"},
      {"bad_alpha_short_bang_std_unpad", "std-unpadded", "Zm!v"},
      {"bad_alpha_short_bang_url_unpad", "url-unpadded", "Zm!v"},
      {"bad_alpha_highbit_std_pad", "std-padded", highbit},
      {"bad_alpha_highbit_std_unpad", "std-unpadded", highbit},
      {"bad_alpha_highbit_url_unpad", "url-unpadded", highbit},
      {"bad_alpha_url_in_std_pad", "std-padded", "-_8="},
      {"bad_alpha_url_in_std_unpad", "std-unpadded", "-_8"},
      {"bad_alpha_std_in_url_unpad", "url-unpadded", "+/8"},
      {"bad_alpha_simd_mid_std_pad", "std-padded",
       make_simd_bad(96, 'A', 45, '!')},
      {"bad_alpha_simd_mid_std_unpad", "std-unpadded",
       make_simd_bad(96, 'A', 45, '!')},
      {"bad_alpha_simd_mid_url_unpad", "url-unpadded",
       make_simd_bad(96, 'A', 45, '+')},
      {"bad_alpha_simd_end_url_unpad", "url-unpadded",
       make_simd_bad(96, 'A', 95, '/')},
      {"noncanon_tail2_std_pad", "std-padded", "Zh=="},
      {"noncanon_tail3_std_pad", "std-padded", "Zm9="},
      {"noncanon_tail2_std_unpad", "std-unpadded", "Zh"},
      {"noncanon_tail3_std_unpad", "std-unpadded", "Zm9"},
      {"noncanon_tail2_url_unpad", "url-unpadded", "-x"},
      {"noncanon_tail3_url_unpad", "url-unpadded", "-_9"},
      {"noncanon_simd_tail2_std_pad", "std-padded",
       make_simd_tail(64, 'A', "Zh==")},
      {"noncanon_simd_tail3_url_unpad", "url-unpadded",
       make_simd_tail(64, 'A', "-_9")},
      {"trunc_len1_std_pad", "std-padded", "A"},
      {"trunc_len1_std_unpad", "std-unpadded", "A"},
      {"trunc_len1_url_unpad", "url-unpadded", "A"},
      {"trunc_len5_std_pad", "std-padded", "AAAAA"},
      {"trunc_len5_std_unpad", "std-unpadded", "AAAAA"},
      {"trunc_len5_url_unpad", "url-unpadded", "AAAAA"},
      {"trunc_missing_pad2_std_pad", "std-padded", "Zg"},
      {"trunc_missing_pad1_std_pad", "std-padded", "Zm8"},
      {"trunc_missing_pad_half_std_pad", "std-padded", "Zg="},
      {"bad_pad_only_std_pad", "std-padded", "===="},
      {"bad_pad_interior_std_pad", "std-padded", "Zg==AAAA"},
      {"bad_pad_in_unpad_std", "std-unpadded", "Zg=="},
      {"bad_pad_in_unpad_url", "url-unpadded", "-_8="},
  };
}

std::vector<Case> whitespace_cases() {
  return {
      {"ws_space_short_std_pad", "std-padded", "Z g=="},
      {"ws_lf_short_std_pad", "std-padded", "Zm9v\nYmFy"},
      {"ws_tab_short_std_unpad", "std-unpadded", "Zm9v\tYmFy"},
      {"ws_tab_short_url_unpad", "url-unpadded", "Zm9v\t-_8A"},
      {"ws_crlf_simd_std_pad", "std-padded",
       make_simd_ws(64, 'A', "\r\n", 32, 'B')},
      {"ws_space_simd_url_unpad", "url-unpadded",
       make_simd_ws(64, '-', " ", 32, '_')},
  };
}

void run_corpus() {
  static constexpr const char *kVariants[3] = {"std-padded", "std-unpadded",
                                               "url-unpadded"};
  static constexpr const char *kLabels[3] = {"std_padded", "std_unpadded",
                                             "url_unpadded"};
  for (size_t size : kSizes) {
    std::vector<char> raw = splitmix_corpus(size);
    if (size == 65536) require(check_all_256_bytes(raw), "missing byte value");
    std::printf("%s  raw_%zu\n", sha256_hex(raw.data(), raw.size()).c_str(),
                size);
    for (int i = 0; i < 3; i++) {
      auto opt = option_for_variant(kVariants[i]);
      size_t out_len = simdutf::base64_length_from_binary(size, opt);
      std::vector<char> enc(out_len);
      size_t written =
          simdutf::binary_to_base64(raw.data(), raw.size(), enc.data(), opt);
      require(written == out_len, "encoded length mismatch");
      std::printf("%s  %s_%zu\n", sha256_hex(enc.data(), enc.size()).c_str(),
                  kLabels[i], size);
    }
  }
  for (const auto &c : strict_malformed_cases()) {
    std::printf("%s  malformed_%s\n",
                sha256_hex(c.data.data(), c.data.size()).c_str(),
                c.name.c_str());
  }
  for (const auto &c : whitespace_cases()) {
    std::printf("%s  whitespace_%s\n",
                sha256_hex(c.data.data(), c.data.size()).c_str(),
                c.name.c_str());
  }
}

void run_oracle() {
  static constexpr const char *kVariants[3] = {"std-padded", "std-unpadded",
                                               "url-unpadded"};
  for (size_t size : kSizes) {
    std::vector<char> raw = splitmix_corpus(size);
    if (size == 65536) require(check_all_256_bytes(raw), "missing byte value");
    for (const char *v : kVariants) {
      auto opt = option_for_variant(v);
      size_t enc_len = simdutf::base64_length_from_binary(size, opt);
      std::vector<char> enc(enc_len);
      size_t written =
          simdutf::binary_to_base64(raw.data(), raw.size(), enc.data(), opt);
      require(written == enc_len, "encode length");
      std::printf("%zu %s enc %zu %s\n", size, v, enc_len,
                  sha256_hex(enc.data(), enc.size()).c_str());
      std::vector<char> dec(
          simdutf::maximal_binary_length_from_base64(enc.data(), enc.size()) +
          4);
      simdutf::result r = decode_strict(v, enc.data(), enc.size(), dec.data());
      require(r.error == simdutf::SUCCESS && r.count == size, "decode failed");
      require(size == 0 || std::memcmp(dec.data(), raw.data(), size) == 0,
              "decode byte mismatch");
      std::printf("%zu %s dec %zu %s\n", size, v, r.count,
                  sha256_hex(dec.data(), r.count).c_str());
    }
  }
  for (const auto &c : strict_malformed_cases()) {
    std::vector<char> dec(c.data.size() + 16);
    simdutf::result r =
        decode_strict(c.variant, c.data.data(), c.data.size(), dec.data());
    require(r.error != simdutf::SUCCESS, "malformed unexpectedly accepted");
    std::printf("malformed %s %s reject\n", c.name.c_str(), c.variant.c_str());
  }
}

void run_whitespace() {
  for (const auto &c : whitespace_cases()) {
    std::vector<char> dec(c.data.size() + 16);
    auto opt = option_for_variant(c.variant);
    simdutf::result r = simdutf::base64_to_binary(
        c.data.data(), c.data.size(), dec.data(), opt,
        simdutf::last_chunk_handling_options::strict);
    require(r.error == simdutf::SUCCESS,
            "expected simdutf default mode to skip ASCII whitespace");
    std::printf("whitespace %s %s simdutf_default_skips_ws decoded=%zu\n",
                c.name.c_str(), c.variant.c_str(), r.count);
  }
}

void run_time(const std::string &op, size_t size, uint64_t iters,
              const char *ctl, const char *ack) {
  require(size > 0 && iters > 0, "size and iters must be positive");
  bool is_counted = ctl != nullptr && ack != nullptr && access(ctl, F_OK) == 0;
  std::vector<char> raw = splitmix_corpus(size);
  uint64_t acc = 0;
  size_t in_bytes = 0;
  size_t out_bytes = 0;
  std::string digest;
  uint64_t kernel_ns = 0;
  struct timespec t0 {}, t1 {};

  if (op == "encode-std" || op == "encode-url") {
    auto opt = (op == "encode-url") ? simdutf::base64_url
                                    : simdutf::base64_default;
    size_t out_cap = simdutf::base64_length_from_binary(size, opt);
    in_bytes = size;
    out_bytes = out_cap;
    std::vector<char> dst(out_cap);
    size_t warm =
        simdutf::binary_to_base64(raw.data(), raw.size(), dst.data(), opt);
    require(warm == out_cap, "warm encode length");
    const char *in_ptr = raw.data();
    char *out_ptr = dst.data();

    if (is_counted) count(ctl, ack, "enable\n");
    clock_gettime(CLOCK_MONOTONIC, &t0);
    for (uint64_t i = 0; i < iters; i++) {
      asm volatile("" : "+r"(in_ptr), "+r"(out_ptr) : : "memory");
      size_t n = simdutf::binary_to_base64(in_ptr, size, out_ptr, opt);
      acc += static_cast<uint8_t>(out_ptr[0]) +
             static_cast<uint8_t>(out_ptr[n - 1]);
    }
    clock_gettime(CLOCK_MONOTONIC, &t1);
    if (is_counted) count(ctl, ack, "disable\n");
    digest = sha256_hex(dst.data(), out_cap);
  } else if (op == "decode-std" || op == "decode-url") {
    bool is_url = (op == "decode-url");
    auto opt = is_url ? simdutf::base64_url : simdutf::base64_default;
    size_t enc_len = simdutf::base64_length_from_binary(size, opt);
    std::vector<char> encoded(enc_len);
    size_t ew =
        simdutf::binary_to_base64(raw.data(), raw.size(), encoded.data(), opt);
    require(ew == enc_len, "prep encode length");
    in_bytes = enc_len;
    out_bytes = size;
    std::vector<char> dst(
        simdutf::maximal_binary_length_from_base64(encoded.data(), enc_len));
    simdutf::result wr =
        is_url ? decode_unpadded_strict(encoded.data(), enc_len, dst.data(),
                                        simdutf::base64_url)
               : simdutf::base64_to_binary(
                     encoded.data(), enc_len, dst.data(),
                     simdutf::base64_default,
                     simdutf::last_chunk_handling_options::strict);
    require(wr.error == simdutf::SUCCESS && wr.count == size, "warm decode");
    const char *in_ptr = encoded.data();
    char *out_ptr = dst.data();

    if (is_counted) count(ctl, ack, "enable\n");
    clock_gettime(CLOCK_MONOTONIC, &t0);
    if (is_url) {
      for (uint64_t i = 0; i < iters; i++) {
        asm volatile("" : "+r"(in_ptr), "+r"(out_ptr) : : "memory");
        simdutf::result r = decode_unpadded_strict(in_ptr, enc_len, out_ptr,
                                                   simdutf::base64_url);
        if (r.error != simdutf::SUCCESS) std::exit(4);
        acc += static_cast<uint8_t>(out_ptr[0]) +
               static_cast<uint8_t>(out_ptr[r.count - 1]);
      }
    } else {
      for (uint64_t i = 0; i < iters; i++) {
        asm volatile("" : "+r"(in_ptr), "+r"(out_ptr) : : "memory");
        simdutf::result r = simdutf::base64_to_binary(
            in_ptr, enc_len, out_ptr, simdutf::base64_default,
            simdutf::last_chunk_handling_options::strict);
        if (r.error != simdutf::SUCCESS) std::exit(4);
        acc += static_cast<uint8_t>(out_ptr[0]) +
               static_cast<uint8_t>(out_ptr[r.count - 1]);
      }
    }
    clock_gettime(CLOCK_MONOTONIC, &t1);
    if (is_counted) count(ctl, ack, "disable\n");
    digest = sha256_hex(dst.data(), size);
  } else {
    require(false, "unknown op");
  }

  kernel_ns = static_cast<uint64_t>(t1.tv_sec - t0.tv_sec) * 1000000000ULL +
              static_cast<uint64_t>(t1.tv_nsec - t0.tv_nsec);
  uint64_t total_in_bytes = static_cast<uint64_t>(in_bytes) * iters;
  uint64_t total_out_bytes = static_cast<uint64_t>(out_bytes) * iters;
  std::printf(
      "{\"op\":\"%s\",\"size\":%zu,\"iters\":%llu,\"in_bytes\":%zu,"
      "\"out_bytes\":%zu,\"total_in_bytes\":%llu,\"total_out_bytes\":%llu,"
      "\"checksum\":%llu,\"digest\":\"%s\",\"kernel_ns\":%llu}\n",
      op.c_str(), size, static_cast<unsigned long long>(iters), in_bytes,
      out_bytes, static_cast<unsigned long long>(total_in_bytes),
      static_cast<unsigned long long>(total_out_bytes),
      static_cast<unsigned long long>(acc), digest.c_str(),
      static_cast<unsigned long long>(kernel_ns));
}

}  // namespace

int main(int argc, char **argv) {
  require(simdutf::get_active_implementation()->name() == "haswell",
          "expected simdutf haswell (x86-64-v3) implementation");
  if (argc == 2 && std::strcmp(argv[1], "corpus") == 0) {
    run_corpus();
    return 0;
  }
  if (argc == 2 && std::strcmp(argv[1], "oracle") == 0) {
    run_oracle();
    return 0;
  }
  if (argc == 2 && std::strcmp(argv[1], "whitespace") == 0) {
    run_whitespace();
    return 0;
  }
  if ((argc == 5 || argc == 7) && std::strcmp(argv[1], "time") == 0) {
    size_t size = std::strtoull(argv[3], nullptr, 10);
    uint64_t iters = std::strtoull(argv[4], nullptr, 10);
    const char *ctl = (argc == 7) ? argv[5] : nullptr;
    const char *ack = (argc == 7) ? argv[6] : nullptr;
    run_time(argv[2], size, iters, ctl, ack);
    return 0;
  }
  require(false, "usage: corpus | oracle | whitespace | time OP SIZE ITERS [CTL ACK]");
  return 2;
}
