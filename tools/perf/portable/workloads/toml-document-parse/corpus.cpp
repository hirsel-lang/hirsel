#include "digest.hpp"
#include <cstdint>
#include <fstream>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <vector>

using namespace std;

static uint64_t splitmix64() {
    static uint64_t seed = 0x544f4d4c;
    uint64_t z = (seed += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
}

static string config(unsigned id) {
    const unsigned depth = id % 24 + 1;
    ostringstream s;
    s << "# Cluster " << id << "\nversion = 1\n";
    for (unsigned i = 0; i < depth; ++i) s << "region" << i << '.';
    s << "name = 'north-" << id << "'\nplan = ";
    for (unsigned i = 0; i < depth; ++i) s << "{ tier = ";
    s << splitmix64() % 100 << string(depth, '}') << '\n';
    unsigned n = 0;
    while (s.tellp() < 96 * 1024) {
        const auto zone = splitmix64() % 32;
        s << "\n[[service]] # rollout group " << zone
          << "\nname = \"worker-" << n++ << "-\\u03bb\"\n"
          << "enabled = " << (splitmix64() & 1 ? "true" : "false") << '\n'
          << "route = { zone = " << zone << ", ports = [";
        for (int j = 0; j < 4; ++j) s << (j ? ", " : "") << 1024 + splitmix64() % 64000;
        s << "], tls = { verify = true, retries = " << splitmix64() % 10 << " } }\n"
          << "weight = " << splitmix64() % 1000 << '.' << splitmix64() % 100000 << "e-2\n"
          << "mask = [0xCA_FE, 0o7_55, 0b1100_0011, -" << splitmix64() % 100000 << "]\n"
          << R"(created = 2024-02-29T23:59:58.123456789-07:30
rotate = 2026-03-01 05:30:45.123
window = [09:00:00, 18:30:00]
expires = 2032-12-31
description = """
Rolling upgrade \U0001F680
Wait for readiness before traffic."""
script = '''
cd /srv/ünit
run --filter='\w+' --verbose
'''
)";
    }
    return s.str();
}

struct Pack {
    vector<string> docs;
    void add(const string& name, const string& bytes) {
        cout << digest(bytes) << "  " << name << '\n';
        docs.push_back(bytes);
    }
    void save(const string& path) const {
        ofstream out(path, ios::binary);
        out.exceptions(ios::badbit | ios::failbit);
        auto word = [&](uint64_t v) {
            for (int k = 0; k < 8; ++k) out.put(static_cast<char>(v >> (8 * k)));
        };
        word(docs.size());
        for (const auto& doc : docs) {
            word(doc.size());
            out << doc;
        }
        out.close();
    }
};

int main(int argc, char** argv) {
    if (argc != 2) return 2;
    ifstream vectors(argv[1]);
    Pack valid, invalid, configs;
    string line;
    while (getline(vectors, line)) {
        const auto sep = line.find('\t');
        if (sep == string::npos || sep % 2 != 0) return 1;
        string bytes;
        for (size_t i = 0; i < sep; i += 2)
            bytes += static_cast<char>(stoi(line.substr(i, 2), nullptr, 16));
        const string name = line.substr(sep + 1);
        (name.compare(0, 6, "valid/") == 0 ? valid : invalid).add(name, bytes);
    }
    if (valid.docs.size() != 208 || invalid.docs.size() != 509) return 1;
    invalid.add("negative/duplicate.toml", "port=1\n'port'=2\n");
    invalid.add("negative/redefined.toml", "[a.b]\n[a.b]\n");
    invalid.add("negative/escape.toml", "name=\"\\q\"\n");
    invalid.add("negative/key.toml", "wrong key=1\n");
    invalid.add("negative/date.toml", "start=2025-02-29T15:00:00Z\n");
    for (unsigned id = 0; id < 256; ++id)
        configs.add("config/" + to_string(id) + ".toml", config(id));
    valid.save("valid.pack");
    invalid.save("invalid.pack");
    configs.save("config.pack");
    return cout.flush() ? 0 : 1;
}
