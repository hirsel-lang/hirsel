#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>
#include <unistd.h>
#include "serialize/serialize.h"

namespace {
using Bytes = std::vector<uint8_t>;
constexpr int packets = 16384, per_packet = 32, count = packets * per_packet;
constexpr int low = -32768, high = 32767;
constexpr double radius = 0.7071067811865475244;

void require(bool ok, const char *why) {
    if (!ok) throw std::runtime_error(why);
}

struct Record {
    uint32_t raw, width;
    int32_t bounded, base, value;
    float coordinate, rotation[4];
    uint64_t u;
    int64_t s, z;
};
static_assert(sizeof(Record) == 64);

uint64_t next(uint64_t &state) {
    uint64_t z = (state += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
}

std::vector<Record> generate() {
    uint64_t state = 0x42495450;
    std::vector<Record> result(count);
    for (auto &r : result) {
        const auto x = next(state);
        r.width = 1 + (x & 31);
        r.raw = (x >> 32) & ((1ULL << r.width) - 1);
        r.bounded = int((x >> 8) & 65535) + low;
        const auto y = next(state);
        r.base = int(y & 65535) + low;
        const int step = 1 + ((y >> 16) & 15);
        switch ((y >> 20) & 3) {
        case 0: r.value = r.base; break;
        case 1: r.value = std::min(high, r.base + step); break;
        case 2: r.value = std::max(low, r.base - step); break;
        default: r.value = int((y >> 32) & 65535) + low;
        }
        r.coordinate = float(int((y >> 22) % 257) - 128) / 128;
        const auto a = next(state);
        int axis = a & 3, other = (axis + 1 + (a >> 2) % 3) % 4;
        double t = double((a >> 8) & 1023) / 2560;
        r.rotation[axis] = float((a & 16 ? -1 : 1) * (1 - t*t) / (1 + t*t));
        r.rotation[other] = float((a & 32 ? -1 : 1) * 2*t / (1 + t*t));
        bool small = a & 64;
        r.u = next(state);
        r.s = int64_t(next(state));
        r.z = int64_t(next(state));
        if (small && (a & 128)) {
            r.u &= 16383;
            r.s %= 8192;
            r.z %= 8192;
        }
    }
    return result;
}

template<class T> void save(const std::string &name, const std::vector<T> &values) {
    std::ofstream out(name, std::ios::binary);
    out.write(reinterpret_cast<const char *>(values.data()), values.size() * sizeof(T));
    out.close();
    require(out.good(), "write failed");
}

Bytes read_file(const std::string &name) {
    std::ifstream in(name, std::ios::binary | std::ios::ate);
    auto n = in.tellg();
    require(n > 0 && n <= 67108864, "invalid input size");
    Bytes data(n);
    in.seekg(0);
    require(bool(in.read(reinterpret_cast<char *>(data.data()), n)), "short input");
    return data;
}

template<class T> void put(Bytes &out, T value) {
    auto p = reinterpret_cast<const uint8_t *>(&value);
    out.insert(out.end(), p, p + sizeof(T));
}

// Timed kernels use fixed storage. ReadStream needs eight accessible guard bytes.
struct Packet {
    uint32_t size = 0;
    uint8_t data[1024 + 8] = {};
};
using Frames = std::vector<Packet>;

Bytes join(const Frames &frames) {
    Bytes out;
    out.reserve(frames.size() * 1028);
    for (const auto &p : frames) {
        put(out, p.size);
        out.insert(out.end(), p.data, p.data + p.size);
    }
    return out;
}

Frames split(const Bytes &wire) {
    Frames out(packets);
    size_t at = 0;
    for (auto &p : out) {
        require(at + 4 <= wire.size(), "missing frame");
        std::memcpy(&p.size, &wire[at], 4);
        at += 4;
        require(p.size <= 1024 && at + p.size <= wire.size(), "bad frame");
        std::memcpy(p.data, &wire[at], p.size);
        at += p.size;
    }
    require(at == wire.size(), "trailing frame");
    return out;
}

enum Kind { Bits, Delta, Quant, Quat, Varint };
const std::string names[] = {"bits", "delta", "quant", "quat", "varint"};

void pack_bits(Packet &p, const Record *records) {
    serialize::WriteStream w(p.data, 1024);
    for (int i = 0; i < per_packet; ++i) {
        const Record &r = records[i];
        require(w.SerializeBits(r.raw, r.width) && w.SerializeInteger(r.bounded, low, high),
                "bit write failed");
    }
    require(w.SerializeAlign(), "write alignment");
    w.Flush();
    p.size = w.GetBytesProcessed();
}

void unpack_bits(const Packet &p, const Record *records, Bytes &out) {
    serialize::ReadStream r(p.data, p.size);
    for (int i = 0; i < per_packet; ++i) {
        uint32_t raw;
        int32_t bounded;
        require(r.SerializeBits(raw, records[i].width) && r.SerializeInteger(bounded, low, high),
                "bit read failed");
        put(out, raw);
        put(out, bounded);
    }
    require(r.SerializeAlign() && r.SerializeEnd(), "read alignment");
}

struct Writer {
    Packet &p;
    uint64_t pending = 0;
    unsigned bits = 0;
    void write(uint32_t value, unsigned width) {
        pending |= uint64_t(value) << bits;
        bits += width;
        while (bits >= 8) {
            p.data[p.size++] = uint8_t(pending);
            pending >>= 8;
            bits -= 8;
        }
    }
    void finish() {
        if (bits) p.data[p.size++] = uint8_t(pending);
    }
};

struct Reader {
    const Packet &p;
    uint32_t pos = 0;
    uint32_t read(unsigned width) {
        require(pos + width <= p.size * 8, "truncated field");
        uint64_t word;
        std::memcpy(&word, p.data + pos / 8, 8);
        word >>= pos % 8;
        pos += width;
        return word & ((1ULL << width) - 1);
    }
};

void write_delta(Writer &w, const Record &r) {
    int diff = r.value - r.base;
    w.write(diff != 0, 1);
    if (!diff) return;
    if (std::abs(diff) <= 16) {
        w.write(0, 1);
        w.write(2 * (std::abs(diff) - 1) + (diff < 0), 5);
    } else {
        w.write(1, 1);
        w.write(r.value - low, 16);
    }
}

int32_t read_delta(Reader &r, int32_t base) {
    if (!r.read(1)) return base;
    if (r.read(1)) return int(r.read(16)) + low;
    int code = r.read(5);
    int value = base + (code / 2 + 1) * ((code & 1) ? -1 : 1);
    require(value >= low && value <= high, "delta range");
    return value;
}

void write_rotation(Writer &w, const float *q) {
    int axis = 0;
    double norm = 0;
    for (int i = 0; i < 4; ++i) {
        if (std::abs(q[i]) > std::abs(q[axis])) axis = i;
        norm += double(q[i]) * q[i];
    }
    require(std::isfinite(norm) && norm > 0, "rotation norm");
    double scale = std::copysign(1 / std::sqrt(norm), q[axis]);
    w.write(axis, 2);
    for (int i = 0; i < 4; ++i) {
        if (i == axis) continue;
        double v = (q[i] * scale + radius) / (2 * radius);
        w.write(uint32_t(std::floor(v * 1023 + 0.5)), 10);
    }
}

void read_rotation(Reader &r, Bytes &out) {
    unsigned axis = r.read(2);
    float q[4];
    double sum = 0;
    for (unsigned i = 0; i < 4; ++i) {
        if (i == axis) continue;
        double value = r.read(10) / 1023.0 * (2 * radius) - radius;
        q[i] = float(value);
        sum += value * value;
    }
    require(sum <= 1, "invalid rotation");
    q[axis] = float(std::sqrt(1 - sum));
    for (float v : q) put(out, v);
}

void uleb(Packet &p, uint64_t x) {
    while (x >= 128) {
        p.data[p.size++] = uint8_t(x | 128);
        x >>= 7;
    }
    p.data[p.size++] = uint8_t(x);
}

void sleb(Packet &p, int64_t x) {
    for (;;) {
        uint8_t byte = x & 127;
        x >>= 7;
        bool end = x == ((byte & 64) ? -1 : 0);
        p.data[p.size++] = end ? byte : byte | 128;
        if (end) return;
    }
}

uint64_t leb(const Packet &p, uint32_t &at, bool sign) {
    uint64_t x = 0;
    for (int shift = 0; shift <= 63; shift += 7) {
        require(at < p.size, "short LEB128");
        uint8_t byte = p.data[at++];
        if (shift == 63)
            require(byte == 0 || byte == (sign ? 127 : 1), "LEB128 overflow");
        x |= uint64_t(byte & 127) << shift;
        if (byte < 128) {
            if (sign && (byte & 64) && shift < 57) x |= ~0ULL << (shift + 7);
            return x;
        }
    }
    throw std::runtime_error("long LEB128");
}

void pack(Kind kind, const std::vector<Record> &records, Frames &frames) {
    for (int n = 0; n < packets; ++n) {
        Packet &p = frames[n];
        auto first = &records[n * per_packet];
        if (kind == Bits) {
            pack_bits(p, first);
            continue;
        }
        Writer w{p};
        for (int i = 0; i < per_packet; ++i) {
            const Record &r = first[i];
            switch (kind) {
            case Delta: write_delta(w, r); break;
            case Quant: w.write(uint32_t(std::floor((double(r.coordinate) + 1) * 8 + 0.5)), 5); break;
            case Quat: write_rotation(w, r.rotation); break;
            case Varint:
                uleb(p, r.u);
                sleb(p, r.s);
                uleb(p, (uint64_t(r.z) << 1) ^ uint64_t(-(r.z < 0)));
                break;
            case Bits: break;
            }
        }
        w.finish();
    }
}

void unpack(Kind kind, const std::vector<Record> &records, const Frames &frames, Bytes &out) {
    for (int n = 0; n < packets; ++n) {
        const Packet &p = frames[n];
        auto first = &records[n * per_packet];
        if (kind == Bits) {
            unpack_bits(p, first, out);
            continue;
        }
        Reader r{p};
        uint32_t at = 0;
        for (int i = 0; i < per_packet; ++i) {
            switch (kind) {
            case Delta: put(out, read_delta(r, first[i].base)); break;
            case Quant: {
                auto code = r.read(5);
                require(code <= 16, "quant range");
                put(out, float(code) / 8 - 1);
                break;
            }
            case Quat: read_rotation(r, out); break;
            case Varint: {
                put(out, leb(p, at, false));
                put(out, leb(p, at, true));
                auto z = leb(p, at, false);
                put(out, (z >> 1) ^ (0ULL - (z & 1)));
                break;
            }
            case Bits: break;
            }
        }
        require(kind == Varint ? at == p.size : p.size * 8 - r.pos < 8, "trailing data");
    }
}

void negatives(const Frames &frames) {
    Frames bad(256);
    Bytes answer;
    for (int i = 0; i < 256; ++i) {
        Packet &p = bad[i];
        bool short_input = i < 128;
        if (short_input) {
            p.size = 1 + i % 3;
            std::memcpy(p.data, frames[i].data, p.size);
        } else {
            p.size = 2;
            p.data[0] = 129 + i % 127;
            p.data[1] = i;
        }
        serialize::ReadStream r(p.data, p.size);
        uint32_t bits;
        int32_t value;
        bool ok = short_input ? r.SerializeBits(bits, 32) : r.SerializeInteger(value, 0, 128);
        auto reason = short_input ? serialize::REFUSAL_PAST_END : serialize::REFUSAL_VALUE_OUT_OF_RANGE;
        require(!ok && r.GetRefusal() == reason, "wrong refusal");
        require(!r.SerializeBits(bits, 1) && r.GetRefusal() == reason, "lost refusal");
        answer.push_back(short_input ? 1 : 2);
    }
    save("negative.wire", join(bad));
    save("negative.answer", answer);
}

void corpus() {
    auto records = generate();
    save("records.bin", records);
    for (Kind k : {Bits, Delta, Quant, Quat, Varint}) {
        Frames frames(packets);
        pack(k, records, frames);
        save(names[k] + ".wire", join(frames));
        Bytes answer;
        answer.reserve(count * 24);
        unpack(k, records, frames, answer);
        save(names[k] + ".answer", answer);
        if (k == Bits) negatives(frames);
    }
}

void read_hirsel() {
    auto records = generate();
    auto frames = split(read_file("hirsel-bits.wire"));
    Bytes values;
    unpack(Bits, records, frames, values);
    require(values == read_file("bits.answer"), "Hirsel to Yojimbo mismatch");
}

void toggle(const char *ctl, const char *ack, const char *command) {
    if (!ctl) return;
    std::ofstream(ctl) << command << '\n';
    char reply[5];
    require(bool(std::ifstream(ack).read(reply, 5)) && std::memcmp(reply, "ack\n", 5) == 0,
            "perf acknowledgement");
}

void run(const std::string &row, const std::string &dir, const char *ctl, const char *ack) {
    Kind kind = Bits;
    while (names[kind] + "-pack" != row && names[kind] + "-unpack" != row) {
        require(kind != Varint, "unknown row");
        kind = Kind(kind + 1);
    }
    bool packing = row == names[kind] + "-pack";
    std::vector<Record> records(count);
    std::ifstream input(dir + "/records.bin", std::ios::binary);
    require(bool(input.read(reinterpret_cast<char *>(records.data()), count * sizeof(Record))), "records");
    auto base = dir + "/" + names[kind];
    Frames frames = packing ? Frames(packets) : split(read_file(base + ".wire"));
    Bytes result;
    result.reserve(count * 24);
    toggle(ctl, ack, "enable");
    auto start = std::chrono::steady_clock::now();
    if (packing) pack(kind, records, frames);
    else unpack(kind, records, frames, result);
    auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(
        std::chrono::steady_clock::now() - start).count();
    toggle(ctl, ack, "disable");
    if (packing) result = join(frames);
    require(result == read_file(base + (packing ? ".wire" : ".answer")), "answer mismatch");
    uint64_t hash = 14695981039346656037ULL;
    for (auto byte : result) hash = (hash ^ byte) * 1099511628211ULL;
    std::cout << "{\"row\":\"" << row << "\",\"units\":" << count * (kind == Varint ? 3 : 1)
              << ",\"kernel_ns\":" << ns << ",\"digest\":\"" << std::hex << std::setw(16)
              << std::setfill('0') << hash << "\"}\n";
}
}

int main(int argc, char **argv) {
    try {
        if (argc == 2 && std::string(argv[1]) == "generate") {
            corpus();
        } else if (argc == 2 && std::string(argv[1]) == "read-hirsel") {
            read_hirsel();
        } else {
            require(argc == 3 || argc == 5, "usage: peer ROW SETUP [CTL ACK]");
            bool perf = argc == 5 && access(argv[3], F_OK) == 0;
            run(argv[1], argv[2], perf ? argv[3] : nullptr, perf ? argv[4] : nullptr);
        }
    } catch (const std::exception &err) {
        std::cerr << err.what() << '\n';
        return 1;
    }
}
