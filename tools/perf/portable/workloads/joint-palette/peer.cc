#include <fcntl.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

#include "ozz/animation/runtime/local_to_model_job.h"
#include "ozz/animation/runtime/skeleton.h"
#include "ozz/base/maths/simd_math.h"
#include "ozz/base/maths/soa_transform.h"

namespace ozz::animation::offline {
class SkeletonBuilder {
 public:
  static void Make(Skeleton& s, const std::vector<int32_t>& parents) {
    s.Allocate(parents.size(), parents.size());
    for (size_t i = 0; i < parents.size(); ++i) s.joint_parents_[i] = int16_t(parents[i]);
  }
};
}  // namespace ozz::animation::offline

using ozz::math::Float4x4;
using ozz::math::SoaTransform;

static const float kGuard = 5.0f;

struct Input {
  std::vector<uint8_t> raw;
  std::vector<int32_t> parents;
  std::vector<SoaTransform> poses;
  size_t joints, blocks, count;
};

static void fail(const char* why) {
  fprintf(stderr, "joint-palette: %s\n", why);
  exit(1);
}

static std::vector<uint8_t> slurp(const std::string& path) {
  FILE* f = fopen(path.c_str(), "rb");
  if (!f) fail("cannot open input");
  std::vector<uint8_t> v;
  uint8_t buf[65536];
  for (size_t n; (n = fread(buf, 1, sizeof buf, f)) > 0;) v.insert(v.end(), buf, buf + n);
  fclose(f);
  return v;
}

static Input load(const std::string& path) {
  Input in;
  in.raw = slurp(path);
  uint32_t head[2];
  if (in.raw.size() < 8) fail("short input");
  memcpy(head, in.raw.data(), 8);
  in.joints = head[0], in.count = head[1], in.blocks = (in.joints + 3) / 4;
  const size_t poses = in.blocks * in.count * sizeof(SoaTransform);
  if (in.raw.size() != 8 + 4 * in.joints + poses) fail("input size");
  in.parents.resize(in.joints);
  in.poses.resize(in.blocks * in.count);
  memcpy(in.parents.data(), &in.raw[8], 4 * in.joints);
  memcpy(static_cast<void*>(in.poses.data()), &in.raw[8 + 4 * in.joints], poses);
  return in;
}

static uint32_t fold(const void* data, size_t bytes) {
  const uint8_t* p = static_cast<const uint8_t*>(data);
  uint32_t sum = 0;
  for (size_t i = 0; i < bytes; ++i) sum = sum * 31 + p[i];
  return sum;
}

static void toggle(const char* ctl, const char* ack, const char* cmd) {
  int fd = open(ctl, O_WRONLY);
  if (fd < 0 || write(fd, cmd, strlen(cmd)) != ssize_t(strlen(cmd)) || close(fd)) fail("perf.ctl");
  fd = open(ack, O_RDONLY);
  char buf[5];
  size_t got = 0;
  while (fd >= 0 && got < 5) {
    ssize_t n = read(fd, buf + got, 5 - got);
    if (n <= 0) fail("perf.ack");
    got += size_t(n);
  }
  if (fd < 0 || close(fd) || memcmp(buf, "ack\n\0", 5)) fail("perf.ack");
}

static uint32_t next(uint32_t& s) {
  s = s * 1664525u + 1013904223u;
  return s >> 8;
}

static void generate(const char* path, uint32_t joints, uint32_t poses, uint32_t roots) {
  static const int quads[5][5] = {
      {1, 1, 1, 1, 2}, {2, 4, 5, 6, 9}, {1, 3, 5, 1, 6}, {1, 1, 7, 7, 10}, {2, 2, 4, 5, 7}};
  uint32_t s = joints;
  const uint32_t head[2] = {joints, poses};
  FILE* f = fopen(path, "wb");
  if (!f) fail("cannot write input");
  fwrite(head, 4, 2, f);
  const uint32_t span = joints / roots;
  for (uint32_t i = 0; i < joints; ++i) {
    const uint32_t root = i / span < roots ? i / span * span : (roots - 1) * span;
    int32_t parent = -1;
    if (i > root) parent = next(s) % 3 ? int32_t(i - 1) : int32_t(root + next(s) % (i - root));
    fwrite(&parent, 4, 1, f);
  }
  for (uint32_t b = 0; b < poses * ((joints + 3) / 4); ++b) {
    float lanes[10][4];
    for (int l = 0; l < 4; ++l) {
      for (int k = 0; k < 3; ++k) lanes[k][l] = (int(next(s) % 257) - 128) / 64.0f;
      const int* q = quads[next(s) % 5];
      const uint32_t turn = next(s);
      for (int k = 0; k < 4; ++k)
        lanes[3 + k][l] = float(turn >> (8 + k) & 1 ? -q[(k + turn) % 4] : q[(k + turn) % 4]) / q[4];
      for (int k = 0; k < 3; ++k) lanes[7 + k][l] = (120 + int(next(s) % 17)) / 128.0f;
    }
    fwrite(lanes, 4, 40, f);
  }
  if (fclose(f)) fail("cannot write input");
}

static void compose(const float* a, const float* b, float* out) {
  for (int c = 0; c < 4; ++c)
    for (int r = 0; r < 4; ++r) {
      const float x = b[4 * c] * a[r], y = b[4 * c + 1] * a[4 + r];
      const float z = b[4 * c + 2] * a[8 + r], w = b[4 * c + 3] * a[12 + r];
      out[4 * c + r] = (y + x) + (w + z);
    }
}

static void local(const Input& in, size_t pose, size_t joint, float* m) {
  float v[10];
  const uint8_t* at = &in.raw[8 + 4 * in.joints + 160 * (pose * in.blocks + joint / 4)];
  for (int k = 0; k < 10; ++k) memcpy(&v[k], at + 16 * k + 4 * (joint % 4), 4);
  const float x = v[3], y = v[4], z = v[5], w = v[6];
  const float n[16] = {v[7] * (1 - 2 * (y * y + z * z)), v[7] * 2 * (x * y + z * w), v[7] * 2 * (x * z - y * w), 0,
                       v[8] * 2 * (x * y - z * w), v[8] * (1 - 2 * (x * x + z * z)), v[8] * 2 * (y * z + x * w), 0,
                       v[9] * 2 * (x * z + y * w), v[9] * 2 * (y * z - x * w), v[9] * (1 - 2 * (x * x + y * y)), 0,
                       v[0], v[1], v[2], 1};
  memcpy(m, n, sizeof n);
}

static void gold(const Input& in, size_t instances, const std::string& path) {
  static const float identity[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
  std::vector<float> m(16 * (instances * in.joints + 2), kGuard), rows;
  for (size_t i = 0; i < instances; ++i) {
    float* out = &m[16 * (1 + i * in.joints)];
    for (size_t j = 0; j < in.joints; ++j) {
      float l[16];
      local(in, i % in.count, j, l);
      const int32_t p = in.parents[j];
      compose(p < 0 ? identity : out + 16 * p, l, out + 16 * j);
      for (int r = 0; r < 3; ++r)
        for (int c = 0; c < 4; ++c) rows.push_back(out[16 * j + 4 * c + r]);
    }
  }
  FILE* f = fopen(path.c_str(), "wb");
  if (!f || fwrite(m.data(), 4, m.size(), f) != m.size() ||
      fwrite(rows.data(), 4, rows.size(), f) != rows.size() || fclose(f))
    fail("cannot write oracle");
}

int main(int argc, char** argv) {
  if (argc == 2 && !strcmp(argv[1], "generate")) {
    generate("small.pose", 7, 32, 2);
    generate("large.pose", 1021, 4, 3);
    return 0;
  }
  if (argc < 4) fail("usage: native NAME INSTANCES ROUNDS|gold [perf.ctl perf.ack [DIR]]");
  const std::string dir = argc > 6 ? std::string(argv[6]) + "/" : "";
  const Input in = load(dir + argv[1] + ".pose");
  const size_t instances = strtoul(argv[2], nullptr, 10), rounds = strtoul(argv[3], nullptr, 10);
  const std::string want = dir + argv[1] + "-" + argv[2] + ".gold";
  if (!strcmp(argv[3], "gold")) return gold(in, instances, want), 0;
  if (!instances || !rounds) fail("counts");

  ozz::animation::Skeleton skeleton;
  ozz::animation::offline::SkeletonBuilder::Make(skeleton, in.parents);
  const size_t joints = instances * in.joints;
  std::vector<Float4x4> out(joints + 2);
  for (Float4x4& m : out)
    for (ozz::math::SimdFloat4& c : m.cols) c = ozz::math::simd_float4::Load1(kGuard);

  struct stat st;
  const bool fifo = argc > 5 && !stat(argv[4], &st) && !stat(argv[5], &st);
  if (fifo) toggle(argv[4], argv[5], "enable\n");
  timespec a, b;
  clock_gettime(CLOCK_MONOTONIC, &a);
  bool ok = true;
  for (size_t r = 0; r < rounds; ++r)
    for (size_t i = 0; i < instances; ++i) {
      ozz::animation::LocalToModelJob job;
      job.skeleton = &skeleton;
      job.input = {in.poses.data() + (i % in.count) * in.blocks, in.blocks};
      job.output = {out.data() + 1 + i * in.joints, in.joints};
      ok &= job.Run();
    }
  clock_gettime(CLOCK_MONOTONIC, &b);
  if (fifo) toggle(argv[4], argv[5], "disable\n");
  if (!ok) fail("job rejected");

  const std::vector<uint8_t> oracle = slurp(want);
  const size_t words = 16 * (joints + 2);
  if (oracle.size() != 4 * words + 48 * joints) fail("oracle size");
  std::vector<float> got(words), expected(words);
  memcpy(got.data(), static_cast<const void*>(out.data()), 4 * words);
  memcpy(expected.data(), oracle.data(), 4 * words);
  size_t bad = 0;
  float worst = 0;
  for (size_t i = 0; i < words; ++i) {
    if (!memcmp(&got[i], &expected[i], 4)) continue;
    if (!bad++) fprintf(stderr, "matrix %zu element %zu got %a expected %a\n", i / 16, i % 16, got[i], expected[i]);
    worst = std::fmax(worst, std::fabs(got[i] - expected[i]));
  }
  if (bad) fprintf(stderr, "%zu of %zu elements differ, by at most %g\n", bad, 16 * joints, worst);
#ifndef CONTEXT
  if (bad) return 1;
#endif
  const double ns = double(b.tv_sec - a.tv_sec) * 1e9 + double(b.tv_nsec - a.tv_nsec);
  printf("{\"units\":%zu,\"bytes\":%zu,\"input\":%u,\"output\":%u,\"kernel_ns\":%.0f}\n", rounds * joints,
         4 * words, fold(in.raw.data(), in.raw.size()), fold(got.data(), 4 * words), ns);
}
