#pragma once

#include <algorithm>
#include <cstdint>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>

using Word = std::uint64_t;
using Words = std::vector<Word>;
using Names = std::vector<std::string>;
constexpr Word missing = UINT64_MAX;
constexpr Word users = 32508;
enum Op : Word { put, scan, get, remove_key };

inline void require(bool test, const std::string& reason) {
    if (!test) throw std::runtime_error(reason);
}

inline Words read_words(const std::string& file) {
    std::ifstream input(file, std::ios::binary | std::ios::ate);
    auto n = input.tellg();
    require(n >= 0 && n % 8 == 0, file);
    Words data(n / 8);
    input.seekg(0);
    require(bool(input.read(reinterpret_cast<char*>(data.data()), n)), file);
    return data;
}

inline void save(const std::string& file, const Words& data) {
    std::ofstream out(file, std::ios::binary);
    out.write(reinterpret_cast<const char*>(data.data()), data.size() * sizeof(Word));
    require(bool(out), file);
}

inline Word key(Word op) { return op & 65535; }
inline Word tick(Word op) { return op >> 32; }
inline Word kind(Word op) { return op >> 16 & 3; }
