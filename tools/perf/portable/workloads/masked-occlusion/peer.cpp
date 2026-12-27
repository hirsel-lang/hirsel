#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <map>
#include <string>
#include <vector>

#include "MaskedOcclusionCulling.h"

typedef MaskedOcclusionCulling Moc;

namespace MaskedOcclusionCullingAVX512 {
Moc *CreateMaskedOcclusionCulling(Moc::pfnAlignedAlloc, Moc::pfnAlignedFree) { return nullptr; }
}

enum { CLEAR = 0, DRAW = 1, QUERY = 2, QUERY_BYTES = 20 };

struct Mesh {
    std::vector<float> at;
    std::vector<uint32_t> index;
};
struct Op {
    uint32_t kind, first, count;
    float matrix[16];
};
struct Rect {
    float x0, y0, x1, y1, w;
};
struct Corpus {
    uint32_t width = 1920, height = 1080;
    float near_w = 0.1f;
    std::vector<Mesh> meshes;
    std::vector<Op> ops;
    std::vector<Rect> rects;
};

[[noreturn]] static void die(const std::string &why) {
    fprintf(stderr, "%s\n", why.c_str());
    exit(1);
}

static std::vector<uint8_t> slurp(const std::string &path) {
    FILE *f = fopen(path.c_str(), "rb");
    if (!f) die("cannot open " + path);
    std::vector<uint8_t> out;
    uint8_t buf[65536];
    for (size_t n; (n = fread(buf, 1, sizeof buf, f)) > 0;) out.insert(out.end(), buf, buf + n);
    fclose(f);
    return out;
}

static void spill(const std::string &path, const std::vector<uint8_t> &data) {
    FILE *f = fopen(path.c_str(), "wb");
    if (!f || fwrite(data.data(), 1, data.size(), f) != data.size() || fclose(f)) die("cannot write " + path);
}

struct Reader {
    const std::vector<uint8_t> &data;
    size_t at = 0;
    void take(void *to, size_t n) {
        if (n > data.size() - at) die("truncated input");
        if (n) memcpy(to, data.data() + at, n);
        at += n;
    }
    template <class T> T get() {
        T v;
        take(&v, sizeof v);
        return v;
    }
};

static void put(std::vector<uint8_t> &out, const void *from, size_t n) {
    const uint8_t *p = (const uint8_t *)from;
    out.insert(out.end(), p, p + n);
}

static void save(const std::string &path, const Corpus &c) {
    std::vector<uint8_t> out;
    uint32_t head[7] = {0x31434f4d, c.width, c.height, 0, (uint32_t)c.meshes.size(), (uint32_t)c.ops.size(), (uint32_t)c.rects.size()};
    memcpy(&head[3], &c.near_w, 4);
    put(out, head, sizeof head);
    for (const Mesh &m : c.meshes) {
        uint32_t size[2] = {(uint32_t)m.at.size() / 3, (uint32_t)m.index.size() / 3};
        put(out, size, 8);
        put(out, m.at.data(), 4 * m.at.size());
        put(out, m.index.data(), 4 * m.index.size());
    }
    put(out, c.ops.data(), sizeof(Op) * c.ops.size());
    put(out, c.rects.data(), QUERY_BYTES * c.rects.size());
    spill(path, out);
}

static Corpus load(const std::vector<uint8_t> &raw) {
    Reader r{raw};
    if (r.get<uint32_t>() != 0x31434f4d) die("bad corpus");
    Corpus c;
    c.width = r.get<uint32_t>();
    c.height = r.get<uint32_t>();
    c.near_w = r.get<float>();
    c.meshes.resize(r.get<uint32_t>());
    c.ops.resize(r.get<uint32_t>());
    c.rects.resize(r.get<uint32_t>());
    for (Mesh &m : c.meshes) {
        m.at.resize(3 * (size_t)r.get<uint32_t>());
        m.index.resize(3 * (size_t)r.get<uint32_t>());
        r.take(m.at.data(), 4 * m.at.size());
        r.take(m.index.data(), 4 * m.index.size());
    }
    r.take(c.ops.data(), sizeof(Op) * c.ops.size());
    r.take(c.rects.data(), QUERY_BYTES * c.rects.size());
    return c;
}

// Each upstream recording becomes one frame. Meshes shared between draws are stored once.
static void record(const std::string &out, int limit, int argc, char **argv) {
    Corpus c;
    std::map<std::vector<uint8_t>, uint32_t> seen;
    for (int i = 0; i < argc; i++) {
        const std::vector<uint8_t> raw = slurp(argv[i]);
        Reader r{raw};
        if (r.get<uint32_t>() != 0xA701B600) die("not a recording");
        c.near_w = r.get<float>();
        c.width = r.get<uint32_t>();
        c.height = r.get<uint32_t>();
        c.ops.push_back({CLEAR, 0, 0, {}});
        int draws = 0;
        for (uint8_t kind; (kind = r.get<uint8_t>()) != 0x7f;) {
            if (kind != 0) die("unexpected call in recording");
            r.get<int32_t>();
            int32_t verts = r.get<int32_t>(), stride = r.get<int32_t>();
            if (stride != 12) die("unexpected vertex stride");
            Mesh m;
            m.at.resize(3 * verts);
            r.take(m.at.data(), 12 * verts);
            m.index.resize(3 * r.get<int32_t>());
            r.take(m.index.data(), 4 * m.index.size());
            Op op{DRAW, 0, 0, {}};
            if (!r.get<uint8_t>()) die("missing matrix");
            r.take(op.matrix, 64);
            const int32_t want[5] = {Moc::CLIP_PLANE_ALL, Moc::BACKFACE_CW, 12, 4, 8};
            for (int32_t w : want)
                if (r.get<int32_t>() != w) die("unexpected draw state");
            if (limit && draws++ >= limit) continue;
            std::vector<uint8_t> key;
            put(key, m.at.data(), 4 * m.at.size());
            put(key, m.index.data(), 4 * m.index.size());
            auto hit = seen.emplace(key, (uint32_t)c.meshes.size());
            if (hit.second) c.meshes.push_back(m);
            op.first = hit.first->second;
            op.count = (uint32_t)m.index.size() / 3;
            c.ops.push_back(op);
        }
    }
    save(out, c);
}

struct Box {
    float lo[3], hi[3];
};

static uint32_t mix(uint32_t x) {
    x ^= x >> 16;
    x *= 0x7feb352du;
    x ^= x >> 15;
    x *= 0x846ca68bu;
    return x ^ (x >> 16);
}

static void add_box(Mesh &m, const Box &b) {
    const uint32_t base = (uint32_t)m.at.size() / 3;
    for (int i = 0; i < 8; i++) {
        m.at.push_back(i & 1 ? b.hi[0] : b.lo[0]);
        m.at.push_back(i & 2 ? b.hi[1] : b.lo[1]);
        m.at.push_back(i & 4 ? b.hi[2] : b.lo[2]);
    }
    static const uint8_t faces[36] = {0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4,
                                      2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5};
    for (uint8_t f : faces) m.index.push_back(base + f);
}

static void transform(const float *m, const float *p, float *out) {
    for (int i = 0; i < 4; i++) out[i] = p[0] * m[i] + (p[1] * m[4 + i] + (p[2] * m[8 + i] + m[12 + i]));
}

// A box with a corner nearer than the near plane is asked as the whole screen at the near plane.
static Rect project(const float *m, const Box &b, float near_w) {
    Rect r{1e30f, 1e30f, -1e30f, -1e30f, 1e30f};
    for (int i = 0; i < 8; i++) {
        const float p[3] = {i & 1 ? b.hi[0] : b.lo[0], i & 2 ? b.hi[1] : b.lo[1], i & 4 ? b.hi[2] : b.lo[2]};
        float v[4];
        transform(m, p, v);
        if (!(v[3] > near_w)) return {-1, -1, 1, 1, near_w};
        const float x = v[0] / v[3], y = v[1] / v[3];
        r = {std::min(r.x0, x), std::min(r.y0, y), std::max(r.x1, x), std::max(r.y1, y), std::min(r.w, v[3])};
    }
    return r;
}

static bool outside(const Rect &r) { return r.x1 < -1 || r.x0 > 1 || r.y1 < -1 || r.y0 > 1; }

// Columns of solid ground and thin walls, some of which open between frames, seen by a moving camera.
static void boxes(const std::string &out) {
    Corpus c;
    const int side = 32;
    const float cell = 8;
    static const float turn[8][2] = {{0, 1}, {0.28f, 0.96f}, {0.6f, 0.8f}, {0.8f, 0.6f}, {0.6f, 0.8f}, {0.28f, 0.96f}, {0, 1}, {-0.6f, 0.8f}};
    for (int frame = 0; frame < 8; frame++) {
        const float s = turn[frame][0], k = turn[frame][1];
        const float eye[3] = {100.5f + 6.25f * frame, frame == 6 ? 9.0f : 17.0f, 20.25f + 9.5f * frame};
        // Right-handed view along (s, 0, k), depth in w.
        const float fx = 0.75f, fy = fx * 16 / 9;
        float m[16] = {fx * -k, 0, 0, s, 0, fy, 0, 0, fx * s, 0, 0, k, 0, 0, c.near_w, 0};
        m[12] = -(fx * -k * eye[0] + fx * s * eye[2]);
        m[13] = -fy * eye[1];
        m[15] = -(s * eye[0] + k * eye[2]);
        struct Item {
            float far;
            Box box;
            bool solid;
        };
        std::vector<Item> items;
        auto add = [&](const Box &b, bool solid) {
            const float dx = (b.lo[0] + b.hi[0]) / 2 - eye[0], dz = (b.lo[2] + b.hi[2]) / 2 - eye[2];
            items.push_back({(float)fabs(dx) + (float)fabs(dz), b, solid});
        };
        for (int z = 0; z < side; z++)
            for (int x = 0; x < side; x++) {
                const uint32_t h = mix(x + 977 * z + 1), rough = mix((x >> 2) + 613 * (z >> 2) + 7);
                const float x0 = cell * x, z0 = cell * z, top = 2.0f * (rough % 7) + (float)(h % 5);
                const bool open = frame >= 3 && h % 11 == 0;
                add({{x0, -8, z0}, {x0 + cell, top, z0 + cell}}, !open);
                add({{x0 + 3, top, z0 + 3}, {x0 + 5, top + 2, z0 + 5}}, false);
                if (h % 9 == 1) {
                    const bool gone = frame >= 5 && h % 2 == 0;
                    add({{x0, top, z0 + 4}, {x0 + cell, top + 12, z0 + 4.0625f}}, !gone);
                }
            }
        std::stable_sort(items.begin(), items.end(), [](const Item &a, const Item &b) { return a.far < b.far; });
        c.ops.push_back({CLEAR, 0, 0, {}});
        const size_t group = (items.size() + 3) / 4;
        for (size_t at = 0; at < items.size(); at += group) {
            Mesh mesh;
            const uint32_t first = (uint32_t)c.rects.size();
            for (size_t i = at; i < std::min(items.size(), at + group); i++) {
                if (items[i].solid) add_box(mesh, items[i].box);
                const Rect r = project(m, items[i].box, c.near_w);
                if (!outside(r)) c.rects.push_back(r);
            }
            Op op{DRAW, (uint32_t)c.meshes.size(), (uint32_t)mesh.index.size() / 3, {}};
            memcpy(op.matrix, m, 64);
            c.ops.push_back(op);
            c.meshes.push_back(mesh);
            c.ops.push_back({QUERY, first, (uint32_t)c.rects.size() - first, {}});
        }
    }
    save(out, c);
}

static Moc *create(const std::string &isa, const Corpus &c) {
    const Moc::Implementation want = isa == "avx2" ? Moc::AVX2 : Moc::SSE41;
    Moc *m = Moc::Create(want);
    if (!m || m->GetImplementation() != want) die("CPU lacks " + isa);
    m->SetResolution(c.width, c.height);
    m->SetNearClipPlane(c.near_w);
    return m;
}

static inline void draw(Moc *m, const Corpus &c, const Op &op) {
    const Mesh &mesh = c.meshes[op.first];
    m->RenderTriangles(mesh.at.data(), mesh.index.data(), (int)mesh.index.size() / 3, op.matrix, Moc::BACKFACE_CW, Moc::CLIP_PLANE_ALL, Moc::VertexLayout(12, 4, 8));
}

static inline void ask(const Moc *m, const Corpus &c, size_t first, size_t count, uint8_t *out) {
    for (size_t i = first; i < first + count; i++) {
        const Rect &r = c.rects[i];
        out[i] = (uint8_t)m->TestRect(r.x0, r.y0, r.x1, r.y1, r.w);
    }
}

struct Frame {
    size_t begin, end, first, count;
};

static std::vector<Frame> frames(const Corpus &c) {
    std::vector<Frame> out;
    for (size_t i = 0; i < c.ops.size(); i++) {
        const Op &op = c.ops[i];
        if (op.kind == CLEAR) out.push_back({i, i, out.empty() ? 0 : out.back().first + out.back().count, 0});
        if (op.kind == QUERY) out.back().count += op.count;
        out.back().end = i + 1;
    }
    return out;
}

// Adds a fixed grid of rectangles behind, in front of and exactly at the buffer's depth.
static void grid(const std::string &from, const std::string &to) {
    const Corpus c = load(slurp(from));
    Corpus d = c;
    d.ops.clear();
    d.rects.clear();
    Moc *m = create("avx2", c);
    std::vector<float> depth(c.width * c.height);
    for (const Frame &f : frames(c)) {
        size_t draws = 0;
        for (size_t i = f.begin; i < f.end; i++) {
            if (c.ops[i].kind == CLEAR) m->ClearBuffer();
            if (c.ops[i].kind == DRAW) draw(m, c, c.ops[i]), draws++;
        }
        m->ComputePixelDepthBuffer(depth.data(), true);
        std::vector<Rect> rects;
        for (int j = 0; j < 14; j++)
            for (int i = 0; i < 24; i++) {
                const float x = (2 * i + 1) / 24.0f - 1, y = (2 * j + 1) / 14.0f - 1;
                const uint32_t px = (uint32_t)((x + 1) * 0.5f * c.width), py = (uint32_t)((1 - y) * 0.5f * c.height);
                const float z = depth[(c.height - 1 - py) * c.width + px];
                const float w = z > 0 && z < 1e30f ? 1 / z : 50;
                const float depths[6] = {1e4f, w * 2, std::nextafterf(w, 1e30f), w, std::nextafterf(w, 0), w * 0.5f};
                static const float half[3][2] = {{0.0005f, 0.0005f}, {0.02f, 0.03f}, {0.3f, 0.02f}};
                for (const auto &h : half)
                    for (float q : depths) rects.push_back({x - h[0], y - h[1], x + h[0], y + h[1], q});
            }
        size_t done = 0, at = 0;
        for (size_t i = f.begin; i < f.end; i++) {
            const Op &op = c.ops[i];
            if (op.kind != QUERY) d.ops.push_back(op);
            Op q{QUERY, (uint32_t)d.rects.size(), 0, {}};
            if (op.kind == QUERY) d.rects.insert(d.rects.end(), c.rects.begin() + op.first, c.rects.begin() + op.first + op.count);
            if (op.kind == DRAW) {
                const size_t stop = rects.size() * ++done / draws;
                d.rects.insert(d.rects.end(), rects.begin() + at, rects.begin() + stop);
                at = stop;
            }
            q.count = (uint32_t)d.rects.size() - q.first;
            if (q.count) d.ops.push_back(q);
        }
    }
    Moc::Destroy(m);
    save(to, d);
}

static uint64_t digest(uint64_t h, const std::vector<uint8_t> &data) {
    for (uint8_t b : data) h = (h ^ b) * 1099511628211ull;
    return h;
}

static void toggle(FILE *ctl, FILE *ack, const char *command) {
    if (!ctl) return;
    char got[5];
    if (fputs(command, ctl) < 0 || fflush(ctl) || fread(got, 1, 5, ack) != 5 || memcmp(got, "ack\n", 5)) die("perf did not acknowledge");
}

struct Timing {
    uint64_t ns = 0, units = 0;
};

static std::vector<uint8_t> play(const std::string &isa, const std::string &mode, const Corpus &c, uint64_t reps, FILE *ctl, FILE *ack, Timing &t) {
    std::vector<uint8_t> out(c.rects.size(), 255);
    const std::vector<Frame> all = frames(c);
    const bool query = mode == "query";
    if (!query && mode != "frame") die("unknown mode");
    std::vector<Moc *> buffers;
    for (size_t i = 0; i < (query ? all.size() : 1); i++) {
        buffers.push_back(create(isa, c));
        buffers[i]->ClearBuffer();
        for (size_t j = all[i].begin; query && j < all[i].end; j++)
            if (c.ops[j].kind == DRAW) draw(buffers[i], c, c.ops[j]);
    }
    for (const Op &op : c.ops)
        if (op.kind == (query ? QUERY : DRAW)) t.units += reps * op.count;
    toggle(ctl, ack, "enable\n");
    const auto start = std::chrono::steady_clock::now();
    for (uint64_t r = 0; r < reps; r++) {
        if (query) {
            for (size_t i = 0; i < all.size(); i++) ask(buffers[i], c, all[i].first, all[i].count, out.data());
            continue;
        }
        for (const Op &op : c.ops) {
            if (op.kind == CLEAR) buffers[0]->ClearBuffer();
            if (op.kind == DRAW) draw(buffers[0], c, op);
            if (op.kind == QUERY) ask(buffers[0], c, op.first, op.count, out.data());
        }
    }
    t.ns = std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() - start).count();
    toggle(ctl, ack, "disable\n");
    for (Moc *m : buffers) Moc::Destroy(m);
    return out;
}

static void compare(const Corpus &c) {
    for (const char *mode : {"frame", "query"}) {
        Timing t;
        const std::vector<uint8_t> a = play("avx2", mode, c, 1, nullptr, nullptr, t), b = play("sse41", mode, c, 1, nullptr, nullptr, t);
        size_t split = 0, first = a.size(), count[4] = {};
        for (size_t i = 0; i < a.size(); i++) {
            count[a[i] & 3]++;
            if (a[i] != b[i] && split++ == 0) first = i;
        }
        printf("%s: %zu queries, %zu visible, %zu occluded, %zu view culled, %zu differ between avx2 and sse41\n", mode, a.size(), count[0], count[1], count[3], split);
        if (first < a.size()) {
            const Rect &r = c.rects[first];
            printf("  first: query %zu, rect %a %a %a %a, w %a, avx2 %d, sse41 %d\n", first, r.x0, r.y0, r.x1, r.y1, r.w, a[first], b[first]);
        }
    }
}

// Depth at every pixel centre from homogeneous edge functions in binary64, with no clipping,
// snapping or tiles. `grow` widens each triangle by that many pixels.
static void raster(const Corpus &c, const Op &op, double grow, std::vector<double> &depth) {
    const Mesh &mesh = c.meshes[op.first];
    const double W = c.width, H = c.height;
    for (size_t t = 0; t < mesh.index.size(); t += 3) {
        double v[3][3];
        for (int i = 0; i < 3; i++) {
            const float *p = &mesh.at[3 * mesh.index[t + i]];
            double q[4];
            for (int k = 0; k < 4; k++) q[k] = (double)p[0] * op.matrix[k] + (double)p[1] * op.matrix[4 + k] + (double)p[2] * op.matrix[8 + k] + op.matrix[12 + k];
            v[i][0] = q[0] * W / 2 + q[3] * W / 2;
            v[i][1] = q[1] * -H / 2 + q[3] * H / 2;
            v[i][2] = q[3];
        }
        double e[3][3];
        for (int i = 0; i < 3; i++) {
            const double *a = v[(i + 1) % 3], *b = v[(i + 2) % 3];
            e[i][0] = a[1] * b[2] - a[2] * b[1];
            e[i][1] = a[2] * b[0] - a[0] * b[2];
            e[i][2] = a[0] * b[1] - a[1] * b[0];
        }
        const double det = v[0][0] * e[0][0] + v[0][1] * e[0][1] + v[0][2] * e[0][2];
        if (!(det < 0)) continue;
        double x0 = W, y0 = H, x1 = 0, y1 = 0;
        for (int i = 0; i < 3; i++) {
            if (v[i][2] <= c.near_w) {
                x0 = y0 = 0, x1 = W, y1 = H;
                break;
            }
            x0 = std::min(x0, v[i][0] / v[i][2] - 1), x1 = std::max(x1, v[i][0] / v[i][2] + 1);
            y0 = std::min(y0, v[i][1] / v[i][2] - 1), y1 = std::max(y1, v[i][1] / v[i][2] + 1);
        }
        const double slack[3] = {grow * hypot(e[0][0], e[0][1]), grow * hypot(e[1][0], e[1][1]), grow * hypot(e[2][0], e[2][1])};
        for (int y = std::max(0, (int)y0); y < std::min(H, y1); y++)
            for (int x = std::max(0, (int)x0); x < std::min(W, x1); x++) {
                double z = 0;
                bool in = true;
                for (int i = 0; i < 3; i++) {
                    const double d = -(e[i][0] * (x + 0.5) + e[i][1] * (y + 0.5) + e[i][2]);
                    in = in && d >= -slack[i];
                    z += d;
                }
                z /= -det;
                if (in && z > 0 && z * c.near_w <= 1 + grow) depth[(size_t)y * c.width + x] = std::max(depth[(size_t)y * c.width + x], z);
            }
    }
}

// No query answered as hidden may cover a pixel that the plain raster leaves open at that depth.
static void safety(const Corpus &c, const std::vector<uint8_t> &gold, double grow) {
    std::vector<double> depth(c.width * c.height);
    size_t hidden = 0, bad = 0, sound = 0;
    for (const Op &op : c.ops) {
        if (op.kind == CLEAR) std::fill(depth.begin(), depth.end(), 0.0);
        if (op.kind == DRAW) raster(c, op, grow, depth);
        for (size_t i = op.first; op.kind == QUERY && i < op.first + op.count; i++) {
            const Rect &r = c.rects[i];
            auto pixel = [](double v, uint32_t n) { return std::min((double)n - 1, std::max(0.0, floor(v * n))); };
            const int x0 = pixel(r.x0 * 0.5 + 0.5, c.width), x1 = pixel(r.x1 * 0.5 + 0.5, c.width);
            const int y0 = pixel(0.5 - r.y1 * 0.5, c.height), y1 = pixel(0.5 - r.y0 * 0.5, c.height);
            double low = 1e300;
            for (int y = y0; y <= y1; y++)
                for (int x = x0; x <= x1; x++) low = std::min(low, depth[(size_t)y * c.width + x]);
            const bool truth = low * (1 + 1e-5 * (grow > 0)) > 1.0 / r.w;
            sound += truth;
            if (gold[i] != Moc::OCCLUDED) continue;
            hidden++;
            if (!truth && bad++ == 0) printf("  first open pixel under a hidden answer: query %zu, buffer %.17g, query %.17g\n", i, low, 1.0 / r.w);
        }
    }
    printf("grow %g: %zu hidden answers, %zu cover an open pixel, plain raster hides %zu\n", grow, hidden, bad, sound);
    if (bad && grow > 0) die("a visible rectangle was reported hidden");
}

int main(int argc, char **argv) {
    const std::vector<std::string> a(argv + 1, argv + argc);
    const std::string mode = a.empty() ? "" : a[0];
    if (mode == "record" && a.size() > 3) return record(a[1], atoi(a[2].c_str()), argc - 4, argv + 4), 0;
    if (mode == "boxes" && a.size() == 2) return boxes(a[1]), 0;
    if (mode == "grid" && a.size() == 3) return grid(a[1], a[2]), 0;
    if (mode == "compare" && a.size() == 2) return compare(load(slurp(a[1]))), 0;
    if (mode == "safety" && a.size() == 4) return safety(load(slurp(a[1])), slurp(a[2]), atof(a[3].c_str())), 0;
    if (mode == "gold" && a.size() == 5) {
        Timing t;
        spill(a[4], play(a[1], a[2], load(slurp(a[3])), 1, nullptr, nullptr, t));
        return 0;
    }
    if (mode != "run" || (a.size() != 6 && a.size() != 9)) die("usage: peer run ISA MODE CORPUS REPS GOLD [--perf-fifo CTL ACK]");
    const std::vector<uint8_t> raw = slurp(a[3]), gold = slurp(a[5]);
    const uint64_t reps = strtoull(a[4].c_str(), nullptr, 10);
    if (!reps) die("zero repetitions");
    FILE *ctl = nullptr, *ack = nullptr;
    if (a.size() == 9 && (ctl = fopen(a[7].c_str(), "w")) && !(ack = fopen(a[8].c_str(), "r"))) die("cannot open perf.ack");
    const Corpus c = load(raw);
    Timing t;
    const std::vector<uint8_t> got = play(a[1], a[2], c, reps, ctl, ack, t);
    if (got.size() != gold.size()) die("wrong answer count");
    for (size_t i = 0; i < got.size(); i++)
        if (got[i] != gold[i]) die("query " + std::to_string(i) + " got " + std::to_string(got[i]) + ", expected " + std::to_string(gold[i]));
    printf("{\"units\":%llu,\"queries\":%zu,\"input\":\"%016llx\",\"oracle\":\"%016llx\",\"kernel_ns\":%llu}\n", (unsigned long long)t.units, got.size(),
           (unsigned long long)digest(14695981039346656037ull, raw), (unsigned long long)digest(14695981039346656037ull, got), (unsigned long long)t.ns);
    return 0;
}
