// check IN OUT dedup|fetch: proves OUT is a correct answer from the two files alone.
#include <string>
#include <unordered_set>

#include "mesh.h"

int main(int argc, char **argv) {
    require(argc == 4, "usage: check IN OUT dedup|fetch");
    Mesh in = load(argv[1]), out = load(argv[2]);
    bool dedup = !strcmp(argv[3], "dedup");
    size_t stride = in.stride;
    require(out.stride == in.stride && out.draws.size() == in.draws.size() && out.indices.size() == in.indices.size(), "shape");
    size_t next = 0;
    for (size_t i = 0; i < in.draws.size(); i++) {
        Draw a = in.draws[i], b = out.draws[i];
        require(a.first_index == b.first_index && a.index_count == b.index_count, "index range moved");
        require(b.first_vertex == next && b.vertex_count <= a.vertex_count, "vertex range");
        next += b.vertex_count;
        require(next * stride <= out.vertices.size(), "vertex bounds");
        uint32_t fresh = 0;
        std::vector<uint32_t> source(b.vertex_count, ~0u);
        for (uint32_t k = 0; k < a.index_count; k++) {
            uint32_t x = in.indices[a.first_index + k], y = out.indices[b.first_index + k];
            require(x < a.vertex_count && y < b.vertex_count, "index bounds");
            require(a.vertex_count > 65536 || y < 65536, "index no longer fits 16 bits");
            require(y <= fresh, "not in first-use order");
            require(!memcmp(&in.vertices[(a.first_vertex + x) * stride], &out.vertices[(b.first_vertex + y) * stride], stride), "corner bytes");
            if (y == fresh) {
                source[y] = x;
                fresh++;
            }
            require(dedup || source[y] == x, "fetch order merged two vertices");
        }
        require(fresh == b.vertex_count, "unused output vertex");
        std::unordered_set<std::string> seen;
        for (uint32_t v = 0; dedup && v < b.vertex_count; v++)
            require(seen.emplace(reinterpret_cast<char *>(&out.vertices[(b.first_vertex + v) * stride]), stride).second, "duplicate left");
    }
    require(next * stride == out.vertices.size(), "vertex buffer length");
}
