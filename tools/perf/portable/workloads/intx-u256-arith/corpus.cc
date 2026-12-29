#include <intx/intx.hpp>
#include <cstdint>
#include <fstream>
#include <stdexcept>
#include <string>

using intx::uint256;
static uint64_t state = 0x494e5458;
static uint64_t draw() {
    auto x = (state += 0x9e3779b97f4a7c15ULL);
    x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ULL;
    x = (x ^ (x >> 27)) * 0x94d049bb133111ebULL;
    return x ^ (x >> 31);
}

static uint256 value() { return {draw(), draw(), draw(), draw()}; }

static void put(std::ofstream& file, const uint256& v) {
    for (auto w : intx::as_words(v))
        for (int i = 0; i < 8; ++i)
            file.put(static_cast<char>(w >> (8 * i)));
}

int main(int argc, char** argv) {
    if (argc > 1)
        state = std::stoull(argv[1]);
    std::ofstream operands("operands.bin"), numbers("numbers.bin"), text("decimal.txt");
    const auto max = ~uint256{};
    const auto msb = uint64_t{1} << 63;
    for (unsigned i = 0; i < 65536; ++i) {
        auto a = value(), b = value(), d = value();
        const auto full = a | (uint256{1} << 255);
        const uint256 small = 100000000000000000ULL + draw() % 9900000000000000000ULL;
        switch (i % 1024) {
        case 0: a = 0; b = 1; d = 0; break;
        case 1: a = max; b = max; d = max; break;
        case 2: a = max; b = max; d = 1; break;
        case 3: a = 1; b = 1; d = 2; break;
        case 4: a = 5; b = 1; d = 2; break;
        case 5: a = 7; b = 1; d = 2; break;
        case 6: a = max; b = 0; d = max; break;
        case 7: a = {0, 0, msb, 0}; d = {~0ULL, msb}; break;
        case 8: a = {1, 0, 0, msb}; d = {~0ULL, ~0ULL, msb}; break;
        case 9: a = {0, 0, msb - 1, msb}; d = {1, msb, msb}; break;
        case 10: a = max; d = {1, 0, 0, 1}; break;
        case 11: a = max; b = max - 1; d = {~0ULL, ~0ULL, 1}; break;
        }
        put(operands, a);
        put(operands, b);
        put(operands, d);
        put(numbers, small);
        put(numbers, full);
        text << intx::to_string(small) << '\n' << intx::to_string(full) << '\n';
        if (i % 1024 == 0) text << "115792089237316195423570985008687907853269984665640564039457584007913129639936";
        else if (i % 1024 == 1) text << "000000000000000000000000000000000001";
        else if (i % 1024 == 2) text << "0x12";
        else if (i % 1024 != 3) text << intx::to_string(full).substr(0, i % 78 + 1);
        text << '\n';
    }
    operands.close();
    numbers.close();
    text.close();
    return !(operands && numbers && text);
}
