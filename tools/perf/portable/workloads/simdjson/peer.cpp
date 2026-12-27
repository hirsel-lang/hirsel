#include "simdjson.h"
#include <chrono>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <fstream>
#include <iostream>
#include <unistd.h>

using namespace simdjson;
constexpr uint64_t seed = 14695981039346656037ULL;
using Clock = std::chrono::steady_clock;

uint64_t mix(uint64_t h, uint64_t x) {
    return (h ^ x) * 1099511628211ULL;
}

uint64_t word(uint64_t h, std::string_view s) {
    h = mix(h, s.size());
    for (unsigned char c : s) h = mix(h, c);
    return h;
}

uint64_t walk(dom::element x, uint64_t h) {
    using T = dom::element_type;
    switch (x.type()) {
        case T::NULL_VALUE: return mix(h, 1);
        case T::BOOL: return mix(h, x.get_bool().value() ? 3 : 2);
        case T::UINT64: return mix(mix(h, 4), x.get_uint64().value());
        case T::INT64: {
            auto n = x.get_int64().value();
            return mix(mix(h, n < 0 ? 5 : 4), n);
        }
        case T::DOUBLE: {
            double n = x.get_double().value();
            uint64_t bits;
            std::memcpy(&bits, &n, sizeof bits);
            return mix(mix(h, 6), bits);
        }
        case T::STRING: return word(mix(h, 7), x.get_string().value());
        case T::ARRAY:
            h = mix(h, 8);
            for (auto item : dom::array(x)) h = walk(item, h);
            return mix(h, 9);
        case T::OBJECT:
            h = mix(h, 10);
            for (auto item : dom::object(x)) h = walk(item.value, word(h, item.key));
            return mix(h, 11);
    }
    std::abort();
}

auto ns(Clock::duration d) {
    return std::chrono::duration_cast<std::chrono::nanoseconds>(d).count();
}

static void perf_toggle(int argc, char **argv, int at, const char *command) {
    if (argc != at + 2) return;
    int out = open(argv[at], O_WRONLY), in = open(argv[at + 1], O_RDONLY);
    ssize_t size = strlen(command);
    char got[5] = {};
    if (out < 0 || in < 0 || write(out, command, size) != size) abort();
    for (ssize_t n = 0; n < 5;) {
        ssize_t more = read(in, got + n, 5 - n);
        if (more <= 0) abort();
        n += more;
    }
    if (memcmp(got, "ack\n", 5)) abort();
    close(out);
    close(in);
}

int check() {
    for (std::string name : {"canada", "twitter", "citm_catalog"}) {
        auto input = padded_string::load(name + ".json").value();
        dom::parser parser;
        auto doc = parser.parse(input).value();
        auto hash = walk(doc, seed);
        auto encoded = simdjson::to_string(doc);
        std::ofstream(name + ".peer.json") << encoded;
        for (auto suffix : {".hirsel.json", ".peer.json"}) {
            auto decoded = parser.load(name + suffix).value();
            if (simdjson::to_string(decoded) != encoded) {
                std::cerr << name << suffix << " round trip differs\n";
                return 1;
            }
        }
        std::cout << name << ' ' << input.size() << ' ' << hash << ' ' << encoded.size() << '\n';
    }
    return 0;
}

int main(int argc, char **argv) {
    std::string mode = argc > 1 ? argv[1] : "";
    if (mode == "check") return check();
    if (argc < 5) return 2;
    auto input = padded_string::load(std::string(argv[2]) + "/" + argv[3] + ".json").value();
    uint64_t rounds = strtoull(argv[4], nullptr, 10), bytes = 0, checksum = seed;
    dom::parser parser;
    auto doc = parser.parse(input).value();
    perf_toggle(argc, argv, 5, "enable\n");
    auto start = Clock::now();
    if (mode == "parse") {
        for (uint64_t i = 0; i < rounds; ++i) {
            dom::parser fresh;
            if (fresh.parse(input).value().is_object()) bytes += input.size();
        }
    } else if (mode == "walk") {
        for (uint64_t i = 0; i < rounds; ++i) {
            checksum = walk(doc, checksum);
            bytes += input.size();
        }
    } else if (mode == "serialize") {
        for (uint64_t i = 0; i < rounds; ++i) bytes += simdjson::to_string(doc).size();
    } else return 2;
    auto took = ns(Clock::now() - start);
    perf_toggle(argc, argv, 5, "disable\n");
    if (mode != "walk") checksum = walk(doc, checksum);
    std::cout << "{\"bytes\":" << bytes << ",\"digest\":\"" << checksum << "\",\"kernel_ns\":" << took << "}\n";
}
