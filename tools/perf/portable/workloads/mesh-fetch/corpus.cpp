// Writes the input meshes. `corpus` makes the generated ones. `corpus obj IN.obj NAME` converts an
// external model. Each NAME gets NAME.dedup, one vertex per emitted corner, and NAME.fetch, the same
// mesh welded, with its triangles ordered for the vertex cache.
#include <math.h>
#include <string>

#include "mesh.h"
#include "meshoptimizer.h"

struct Vertex {
    float position[3], normal[3];
    uint32_t tag, uv;
};
static_assert(sizeof(Vertex) == 32, "vertex size");

static uint32_t mix(uint32_t x) {
    x = (x ^ (x >> 16)) * 0x7feb352du;
    x = (x ^ (x >> 15)) * 0x846ca68bu;
    return x ^ (x >> 16);
}

static float height(uint32_t x, uint32_t y, uint32_t seed) {
    return float(mix(x * 65537 + y + seed) & 255) / 256.0f;
}

static Vertex corner(uint32_t x, uint32_t y, uint32_t cell_x, uint32_t tag, uint32_t seed) {
    float dx = height(x + 1, y, seed) - height(x, y, seed);
    float dy = height(x, y + 1, seed) - height(x, y, seed);
    float len = sqrtf(dx * dx + dy * dy + 1.0f);
    // The texture wraps every 32 cells: the shared lattice point is u = 1 on the left, u = 0 on the right.
    uint32_t u = ((cell_x % 32) + (x - cell_x)) * 65535 / 32;
    Vertex v = {{float(x) * 0.1f, height(x, y, seed), float(y) * 0.1f}, {-dx / len, 1.0f / len, -dy / len}, tag, u | ((y % 32) * 2047 << 16)};
    // Bits that a float comparison would confuse: both zeros, and NaNs that differ in payload only.
    if (x == 0) v.position[0] = tag & 1 ? -0.0f : 0.0f;
    if (x % 29 == 3) {
        uint32_t nan = 0x7fc00000u | (tag & 7);
        memcpy(&v.normal[1], &nan, 4);
    }
    return v;
}

static void put(Mesh &m, const Vertex &v) {
    const uint8_t *p = reinterpret_cast<const uint8_t *>(&v);
    m.vertices.insert(m.vertices.end(), p, p + 32);
}

// A sheet of w by h cells in blocks of 8 by 8, one material per block. Every cell brings its own four
// corners, and every 37th cell a vertex that no index names.
static void sheet(Mesh &m, uint32_t w, uint32_t h, uint32_t seed) {
    Draw d = {uint32_t(m.indices.size()), 0, uint32_t(m.vertices.size() / 32), 0};
    std::vector<uint32_t> blocks((w / 8) * (h / 8));
    for (uint32_t i = 0; i < blocks.size(); i++) blocks[i] = i;
    for (uint32_t i = uint32_t(blocks.size()); i > 1; i--) std::swap(blocks[i - 1], blocks[mix(i + seed) % i]);
    uint32_t cell = 0;
    for (uint32_t b : blocks)
        for (uint32_t c = 0; c < 64; c++, cell++) {
            uint32_t x = b % (w / 8) * 8 + c % 8, y = b / (w / 8) * 8 + c / 8;
            uint32_t tag = mix(b + seed) % 5;
            if (cell % 37 == 0) put(m, corner(x, y, x, 1000 + cell, seed));
            uint32_t at = uint32_t(m.vertices.size() / 32) - d.first_vertex;
            put(m, corner(x, y, x, tag, seed));
            put(m, corner(x, y + 1, x, tag, seed));
            put(m, corner(x + 1, y + 1, x, tag, seed));
            put(m, corner(x + 1, y, x, tag, seed));
            for (uint32_t i : {0, 1, 2, 0, 2, 3}) m.indices.push_back(at + i);
        }
    d.index_count = uint32_t(m.indices.size()) - d.first_index;
    d.vertex_count = uint32_t(m.vertices.size() / 32) - d.first_vertex;
    m.draws.push_back(d);
}

static Mesh weld(const Mesh &in) {
    Mesh out;
    out.stride = in.stride;
    for (const Draw &d : in.draws) {
        const uint32_t *indices = &in.indices[d.first_index];
        const uint8_t *vertices = &in.vertices[size_t(d.first_vertex) * in.stride];
        std::vector<uint32_t> remap(d.vertex_count), order(d.index_count);
        size_t n = meshopt_generateVertexRemap(remap.data(), indices, d.index_count, vertices, d.vertex_count, in.stride);
        std::vector<uint8_t> welded(n * in.stride);
        meshopt_remapVertexBuffer(welded.data(), vertices, d.vertex_count, in.stride, remap.data());
        meshopt_remapIndexBuffer(order.data(), indices, d.index_count, remap.data());
        meshopt_optimizeVertexCache(order.data(), order.data(), d.index_count, n);
        Draw e = {d.first_index, d.index_count, uint32_t(out.vertices.size() / in.stride), 0};
        for (size_t v = 0; v < n; v++) {
            if (v % 37 == 0) out.vertices.insert(out.vertices.end(), in.stride, uint8_t(v));
            out.vertices.insert(out.vertices.end(), &welded[v * in.stride], &welded[v * in.stride] + in.stride);
        }
        e.vertex_count = uint32_t(out.vertices.size() / in.stride) - e.first_vertex;
        for (uint32_t v : order) out.indices.push_back(v + v / 37 + 1);
        out.draws.push_back(e);
    }
    return out;
}

static void both(const std::string &name, const Mesh &m) {
    store((name + ".dedup").c_str(), m);
    store((name + ".fetch").c_str(), weld(m));
}

// Position, normal and texture coordinate as eight floats. Polygons become fans.
static Mesh obj(const char *path) {
    FILE *f = fopen(path, "r");
    require(f, path);
    std::vector<float> v, vn, vt;
    Mesh m;
    m.stride = 32;
    char line[4096];
    while (fgets(line, sizeof line, f)) {
        float x = 0, y = 0, z = 0;
        if (sscanf(line, "v %f %f %f", &x, &y, &z) == 3) v.insert(v.end(), {x, y, z});
        else if (sscanf(line, "vn %f %f %f", &x, &y, &z) == 3) vn.insert(vn.end(), {x, y, z});
        else if (sscanf(line, "vt %f %f", &x, &y) == 2) vt.insert(vt.end(), {x, y});
        else if (line[0] == 'f' && line[1] == ' ') {
            std::vector<uint8_t> face;
            char *save = nullptr;
            for (char *w = strtok_r(line + 2, " \r\n", &save); w; w = strtok_r(nullptr, " \r\n", &save)) {
                size_t p = 0, t = 0, n = 0;
                require(sscanf(w, "%zu/%zu/%zu", &p, &t, &n) == 3 || sscanf(w, "%zu//%zu", &p, &n) == 2, "face corner");
                require(p && p * 3 <= v.size() && n && n * 3 <= vn.size() && t * 2 <= vt.size(), "face index");
                float c[8] = {v[p * 3 - 3], v[p * 3 - 2], v[p * 3 - 1], vn[n * 3 - 3], vn[n * 3 - 2], vn[n * 3 - 1], t ? vt[t * 2 - 2] : 0, t ? vt[t * 2 - 1] : 0};
                face.insert(face.end(), reinterpret_cast<uint8_t *>(c), reinterpret_cast<uint8_t *>(c) + 32);
            }
            for (size_t i = 2; i < face.size() / 32; i++)
                for (size_t k : {size_t(0), i - 1, i}) {
                    m.indices.push_back(uint32_t(m.vertices.size() / 32));
                    m.vertices.insert(m.vertices.end(), &face[k * 32], &face[k * 32] + 32);
                }
        }
    }
    fclose(f);
    m.draws.push_back({0, uint32_t(m.indices.size()), 0, uint32_t(m.vertices.size() / 32)});
    return m;
}

int main(int argc, char **argv) {
    if (argc == 4 && !strcmp(argv[1], "obj")) {
        both(argv[3], obj(argv[2]));
        return 0;
    }
    require(argc == 1, "usage: corpus [obj IN.obj NAME]");
    Mesh seams, catalog, large;
    seams.stride = catalog.stride = large.stride = 32;
    sheet(seams, 64, 48, 1);
    for (uint32_t i = 0; i < 48; i++) sheet(catalog, 8 + mix(i) % 6 * 8, 8 + mix(i + 99) % 5 * 8, i * 7919);
    sheet(large, 1280, 1280, 3);
    both("seams", seams);
    both("catalog", catalog);
    both("large", large);
}
