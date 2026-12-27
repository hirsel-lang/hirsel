#include <fcntl.h>
#include <inttypes.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#include <string>

#include "mesh.h"
#include "meshoptimizer.h"

static void toggle(const std::string &dir, const char *cmd) {
    int w = open((dir + "/perf.ctl").c_str(), O_WRONLY);
    require(w >= 0 && write(w, cmd, strlen(cmd)) == ssize_t(strlen(cmd)) && close(w) == 0, "perf.ctl");
    int r = open((dir + "/perf.ack").c_str(), O_RDONLY);
    require(r >= 0, "perf.ack");
    char got[5];
    for (size_t n = 0; n < 5;) {
        ssize_t k = read(r, got + n, 5 - n);
        require(k > 0, "perf.ack");
        n += size_t(k);
    }
    require(close(r) == 0 && !memcmp(got, "ack\n", 5), "perf.ack");
}

template <typename I>
struct Out {
    uint8_t *vertices;
    I *indices;
    Draw *draws;
    size_t count;
};

// One pass allocates every output and all scratch. The caller frees the outputs inside the timed part.
template <typename I>
static Out<I> pass(const Mesh &m, const I *indices, bool dedup) {
    Out<I> out = {static_cast<uint8_t *>(malloc(m.vertices.size())), static_cast<I *>(malloc(m.indices.size() * sizeof(I))), static_cast<Draw *>(malloc(m.draws.size() * sizeof(Draw))), 0};
    require(out.vertices && out.indices && out.draws, "allocation");
    if (!dedup) memcpy(out.indices, indices, m.indices.size() * sizeof(I));
    for (size_t i = 0; i < m.draws.size(); i++) {
        const Draw &d = m.draws[i];
        const uint8_t *vertices = m.vertices.data() + size_t(d.first_vertex) * m.stride;
        uint8_t *to = out.vertices + out.count * m.stride;
        size_t n;
        if (dedup) {
            unsigned int *remap = static_cast<unsigned int *>(malloc(d.vertex_count * sizeof(unsigned int)));
            require(remap, "allocation");
            n = meshopt_generateVertexRemap(remap, indices + d.first_index, d.index_count, vertices, d.vertex_count, m.stride);
            meshopt_remapVertexBuffer(to, vertices, d.vertex_count, m.stride, remap);
            meshopt_remapIndexBuffer(out.indices + d.first_index, indices + d.first_index, d.index_count, remap);
            free(remap);
        } else {
            n = meshopt_optimizeVertexFetch(to, out.indices + d.first_index, d.index_count, vertices, d.vertex_count, m.stride);
        }
        out.draws[i] = {d.first_index, d.index_count, uint32_t(out.count), uint32_t(n)};
        out.count += n;
    }
    return out;
}

template <typename I>
static void release(Out<I> &out) {
    free(out.vertices);
    free(out.indices);
    free(out.draws);
}

static uint64_t fold(uint64_t h, const void *data, size_t n) {
    const uint8_t *p = static_cast<const uint8_t *>(data);
    for (size_t i = 0; i < n; i++) h = (h ^ p[i]) * 1099511628211u;
    return h;
}

template <typename I>
static void run(const Mesh &m, bool dedup, uint64_t passes, const std::string &work, const char *emit) {
    std::vector<I> indices(m.indices.begin(), m.indices.end());
    for (size_t i = 0; i < indices.size(); i++) require(indices[i] == m.indices[i], "index width");
    struct stat st;
    bool fifo = !work.empty() && stat((work + "/perf.ctl").c_str(), &st) == 0;
    if (fifo) toggle(work, "enable\n");
    timespec a, b;
    clock_gettime(CLOCK_MONOTONIC, &a);
    size_t kept = 0;
    for (uint64_t i = 0; i < passes; i++) {
        Out<I> out = pass(m, indices.data(), dedup);
        kept += out.count;
        release(out);
    }
    clock_gettime(CLOCK_MONOTONIC, &b);
    if (fifo) toggle(work, "disable\n");
    Out<I> out = pass(m, indices.data(), dedup);
    require(kept == out.count * passes, "vertex count changed between passes");
    uint64_t h = fold(14695981039346656037u, out.draws, m.draws.size() * sizeof(Draw));
    h = fold(h, out.indices, indices.size() * sizeof(I));
    h = fold(h, out.vertices, out.count * m.stride);
    printf("{\"indices\":%zu,\"vertices\":%zu,\"saved_bytes\":%zu,\"hash\":\"%" PRIu64 "\",\"kernel_ns\":%lld}\n", indices.size() * passes, out.count, m.vertices.size() - out.count * m.stride, h, (b.tv_sec - a.tv_sec) * 1000000000ll + b.tv_nsec - a.tv_nsec);
    if (emit) {
        Mesh r;
        r.stride = m.stride;
        r.draws.assign(out.draws, out.draws + m.draws.size());
        r.indices.assign(out.indices, out.indices + indices.size());
        r.vertices.assign(out.vertices, out.vertices + out.count * m.stride);
        store(emit, r);
    }
    release(out);
}

int main(int argc, char **argv) {
    require(argc >= 5 && argc <= 7, "usage: peer FILE dedup|fetch 32|16 PASSES [WORK [OUT]]");
    Mesh m = load(argv[1]);
    bool dedup = !strcmp(argv[2], "dedup");
    require(dedup || !strcmp(argv[2], "fetch"), "operation");
    uint64_t passes = strtoull(argv[4], nullptr, 10);
    std::string work = argc > 5 ? argv[5] : "";
    const char *emit = argc > 6 ? argv[6] : nullptr;
    if (!strcmp(argv[3], "16")) run<uint16_t>(m, dedup, passes, work, emit);
    else run<uint32_t>(m, dedup, passes, work, emit);
}
