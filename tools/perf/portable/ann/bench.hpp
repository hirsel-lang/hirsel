#pragma once
#include <algorithm>
#include <array>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>
#include <usearch/index_dense.hpp>

namespace bench {
using namespace unum::usearch;
using Clock = std::chrono::steady_clock;
constexpr size_t dims = 384, queries = 16, k = 10;
using Code = std::array<int8_t, dims>;
struct Hit {
    uint64_t key, lexical, vector;
};
using Answers = std::array<std::array<Hit, k>, queries>;

void require(bool ok, const char* message) {
    if (!ok) throw std::runtime_error(message);
}

struct Run {
    std::filesystem::path setup, sample;
    std::vector<Code> data;
    uint64_t ns = 0;
    Run(const char* root, const char* work, size_t n) : setup(root), sample(work), data(n + queries) {
        std::ifstream input(setup / "vectors.bin", std::ios::binary);
        input.exceptions(std::ios::failbit | std::ios::badbit);
        input.read(reinterpret_cast<char*>(data.data()), data.size() * sizeof(Code));
        for (auto& row : data)
            for (auto& x : row) x -= 63;
    }

    void toggle(const char* op) {
        if (!std::filesystem::exists(sample / "perf.ctl")) return;
        std::ofstream(sample / "perf.ctl") << op << '\n';
        std::array<char, 5> ack{};
        std::ifstream(sample / "perf.ack").read(ack.data(), ack.size());
        require(std::string(ack.data(), 5) == std::string("ack\n\0", 5), "perf ack");
    }

    template<class F> void measure(bool enabled, F work) {
        if (!enabled) return work();
        toggle("enable");
        auto start = Clock::now();
        work();
        ns = std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - start).count();
        toggle("disable");
    }

    index_dense_t build(bool timed) {
        index_dense_config_t config;
        config.expansion_add = 64;
        config.expansion_search = 128;
        auto created = index_dense_t::make(metric_punned_t(dims, metric_kind_t::l2sq_k, scalar_kind_t::i8_k),
                                           config, UINT64_MAX, {data.size() - queries, 1});
        require(bool(created), "USearch index");
        auto& index = created.index;
        measure(timed, [&] {
            for (size_t key = 0; key < data.size() - queries; ++key)
                require(bool(index.add(key, data[key].data(), 0)), "USearch insert");
        });
        return std::move(index);
    }

    void report(const Answers& results, size_t stride, size_t units) const {
        std::ifstream truth(setup / ("truth-" + std::to_string(stride)));
        truth.exceptions(std::ios::failbit | std::ios::badbit);
        uint64_t digest = 14695981039346656037ull;
        size_t hits = 0;
        for (const auto& answer : results) {
            std::array<uint64_t, k> exact;
            for (auto& key : exact) truth >> key;
            for (const auto& hit : answer) {
                require(std::count_if(answer.begin(), answer.end(), [&](Hit other) {
                    return hit.key == other.key;
                }) == 1, "duplicate hit");
                hits += std::find(exact.begin(), exact.end(), hit.key) != exact.end();
                for (auto value : {hit.key, hit.lexical, hit.vector})
                    digest = (digest ^ value) * 1099511628211ull;
            }
        }
        require(hits * 10 >= queries * k * 9, "recall@10 below 0.90");
        std::cout << "{\"kernel_ns\":" << ns << ",\"units\":" << units << ",\"hits\":" << hits
                  << ",\"total\":" << queries * k << ",\"digest\":\"" << digest << "\"}\n";
    }
};
}
