#pragma once
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <vector>

// A mesh file holds little-endian u32 words: stride, vertex count, index count and draw count, then
// four words per draw, then the indices, each counted from its draw's first vertex, then the vertices.
struct Draw {
    uint32_t first_index, index_count, first_vertex, vertex_count;
};

struct Mesh {
    uint32_t stride;
    std::vector<Draw> draws;
    std::vector<uint32_t> indices;
    std::vector<uint8_t> vertices;
};

inline void require(bool ok, const char *what) {
    if (!ok) {
        fprintf(stderr, "mesh-fetch: %s\n", what);
        exit(1);
    }
}

inline Mesh load(const char *path) {
    FILE *f = fopen(path, "rb");
    require(f, path);
    uint32_t h[4];
    require(fread(h, 4, 4, f) == 4, "header");
    Mesh m;
    m.stride = h[0];
    m.vertices.resize(size_t(h[0]) * h[1]);
    m.indices.resize(h[2]);
    m.draws.resize(h[3]);
    require(fread(m.draws.data(), 16, h[3], f) == h[3], "draws");
    require(fread(m.indices.data(), 4, h[2], f) == h[2], "indices");
    require(fread(m.vertices.data(), 1, m.vertices.size(), f) == m.vertices.size(), "vertices");
    require(fgetc(f) == EOF && fclose(f) == 0, "file end");
    return m;
}

inline void store(const char *path, const Mesh &m) {
    FILE *f = fopen(path, "wb");
    require(f, path);
    uint32_t h[4] = {m.stride, uint32_t(m.vertices.size() / m.stride), uint32_t(m.indices.size()), uint32_t(m.draws.size())};
    require(fwrite(h, 4, 4, f) == 4 && fwrite(m.draws.data(), 16, h[3], f) == h[3] && fwrite(m.indices.data(), 4, h[2], f) == h[2] && fwrite(m.vertices.data(), 1, m.vertices.size(), f) == m.vertices.size() && fclose(f) == 0, "write");
}
