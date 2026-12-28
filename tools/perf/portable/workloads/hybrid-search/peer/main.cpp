#include "bench.hpp"

using namespace bench;
extern "C" void build_text(size_t rows);
extern "C" void lexical(size_t topic, uint32_t* ids);

constexpr size_t n = 512, depth = 100;

struct Candidate {
    uint64_t text = 0, vector = 0;
    std::pair<uint64_t, uint64_t> score() const {
        if (!text || !vector) return {1, 60 + text + vector};
        return {120 + text + vector, (60 + text) * (60 + vector)};
    }
};

int main(int argc, char** argv) {
    require(argc == 4 && std::string(argv[1]) == "rrf", "expected rrf, setup and sample");
    Run run(argv[2], argv[3], n);
    build_text(n);
    auto index = run.build(false);
    Answers results;
    run.measure(true, [&] {
        for (size_t i = 0; i < queries; ++i) {
            std::array<uint32_t, depth> words;
            lexical(i % 4, words.data());
            auto nearest = index.search(run.data[n + i].data(), depth, 0, true);
            require(bool(nearest) && nearest.size() == depth, "USearch top 100");
            std::array<Candidate, n> ranks{};
            std::vector<uint64_t> ids;
            ids.reserve(2 * depth);
            for (size_t j = 0; j < depth; ++j) {
                ids.push_back(words[j]);
                ranks[words[j]].text = j + 1;
            }
            for (size_t j = 0; j < depth; ++j) {
                uint64_t id = nearest[j].member.key;
                if (!ranks[id].text) ids.push_back(id);
                ranks[id].vector = j + 1;
            }
            std::partial_sort(ids.begin(), ids.begin() + k, ids.end(), [&](uint64_t a, uint64_t b) {
                auto [an, ad] = ranks[a].score();
                auto [bn, bd] = ranks[b].score();
                return an * bd == bn * ad ? a < b : an * bd > bn * ad;
            });
            for (size_t j = 0; j < k; ++j) {
                auto id = ids[j];
                results[i][j] = {id, ranks[id].text, ranks[id].vector};
            }
        }
    });
    run.report(results, 1, queries);
}
