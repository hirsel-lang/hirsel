#include "bench.hpp"

using namespace bench;

int main(int argc, char** argv) {
    require(argc == 4, "expected mode, setup and sample");
    const std::string mode = argv[1];
    constexpr size_t n = 1600;
    Run run(argv[2], argv[3], n);
    const auto path = run.setup / "index.usearch";
    if (mode == "prepare") {
        auto index = run.build(false);
        require(bool(index.save(path.c_str())), "USearch save");
        return 0;
    }
    const bool build = mode == "build", compact = mode == "compact", flat = mode == "flat";
    const size_t stride = mode == "filtered-1" ? 100 : mode == "filtered-10" ? 10 : 1;
    require(build || compact || flat || stride != 1 || mode == "ann", "unknown mode");
    index_dense_t index;
    if (build) {
        index = run.build(true);
    } else {
        require(bool(index.load(path.c_str())) && index.size() == n, "USearch load");
        index.change_expansion_search(128);
    }
    if (compact)
        run.measure(true, [&] { require(bool(index.compact()), "USearch compact"); });
    std::vector<bool> bits(n);
    for (size_t key = 0; key < n; ++key) bits[key] = key * 73 % n < n / stride;
    Answers results;
    run.measure(!build && !compact, [&] {
        for (size_t i = 0; i < queries; ++i) {
            auto q = run.data[n + i].data();
            auto top = stride == 1 ? index.search(q, k, 0, flat)
                                   : index.filtered_search(q, k, [&](uint64_t id) { return bits[id]; }, 0);
            require(bool(top) && top.size() == k, "USearch top ten");
            for (size_t j = 0; j < k; ++j) results[i][j] = {top[j].member.key, 0, 0};
        }
    });
    run.report(results, stride, build || compact ? n : queries);
}
