#define TOML_LANG_MINOR 0
#include <toml++/toml.hpp>
#include "digest.hpp"
#include <chrono>
#include <cstring>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <unistd.h>
#include <vector>

using namespace std;

static vector<string> load(const char* path) {
    ifstream in(path, ios::binary);
    in.exceptions(ios::badbit | ios::failbit);
    auto word = [&]() {
        uint64_t value;
        in.read(reinterpret_cast<char*>(&value), 8);
        return value;
    };
    const auto count = word();
    if (!count || count > 1024) throw runtime_error("bad document count");
    vector<string> docs;
    for (size_t i = 0; i < count; ++i) {
        const auto size = word();
        if (size > 1048576) throw runtime_error("bad document size");
        docs.emplace_back(size, '\0');
        in.read(docs.back().data(), size);
    }
    if (in.peek() != EOF) throw runtime_error("trailing data");
    return docs;
}

struct Canonical {
    string out;
    void word(uint64_t n) {
        for (int k = 0; k < 8; ++k) out.push_back(static_cast<char>(n >> (8 * k)));
    }
    void text(string_view s) {
        word(s.size());
        out += s;
    }
    void date(toml::date d) {
        word(d.year);
        word(d.month);
        word(d.day);
    }
    void time(toml::time t) {
        word(t.hour);
        word(t.minute);
        word(t.second);
        word(t.nanosecond);
    }
    void node(const toml::node& n) {
        if (auto t = n.as_table()) {
            out += 'T';
            word(t->size());
            for (const auto& [key, value] : *t) {
                text(key.str());
                node(value);
            }
        } else if (auto a = n.as_array()) {
            out += 'A';
            word(a->size());
            for (const auto& v : *a) node(v);
        } else if (auto s = n.as_string()) {
            out += 'S';
            text(s->get());
        } else if (auto i = n.as_integer()) {
            out += 'I';
            word(static_cast<uint64_t>(i->get()));
        } else if (auto f = n.as_floating_point()) {
            out += 'F';
            uint64_t bits;
            static_assert(sizeof(bits) == sizeof(double));
            memcpy(&bits, &f->get(), sizeof bits);
            word(bits);
        } else if (auto b = n.as_boolean()) {
            out += b->get() ? '1' : '0';
        } else if (auto d = n.as_date()) {
            out += 'D';
            date(d->get());
        } else if (auto t = n.as_time()) {
            out += 't';
            time(t->get());
        } else if (auto dt = n.as_date_time()) {
            const auto& v = dt->get();
            out += v.offset ? 'O' : 'L';
            date(v.date);
            time(v.time);
            if (v.offset) {
                const int m = v.offset->minutes;
                word(m < 0);
                word(abs(m));
            }
        } else throw runtime_error("unknown node");
    }
};

static uint64_t lookup(const toml::table& doc) {
    uint64_t h = 0;
    for (const auto& service : *doc.at("service").as_array()) {
        const auto& route = *service.as_table()->at("route").as_table();
        h = h * 31 + route.at("zone").as_integer()->get();
        for (const auto& port : *route.at("ports").as_array())
            h = h * 31 + port.as_integer()->get();
    }
    return h;
}

static void toggle(char** paths, const char* command) {
    if (!paths) return;
    ofstream ctl(paths[0]);
    ctl << command;
    ctl.close();
    if (!ctl) throw runtime_error("perf.ctl");
    char ack[5];
    if (!ifstream(paths[1]).read(ack, 5) || memcmp(ack, "ack\n", 5))
        throw runtime_error("perf.ack");
}

int main(int argc, char** argv) try {
    if (argc != 3 && argc != 6) return 2;
    const string_view mode = argv[1];
    const auto docs = load(argv[2]);
    if (mode == "check" || mode == "reject") {
        for (size_t i = 0; i < docs.size(); ++i) {
            try {
                auto doc = toml::parse(string_view(docs[i]));
                if (mode == "reject") throw runtime_error("accepted invalid #" + to_string(i));
                Canonical c;
                c.node(doc);
                cout << i << " " << digest(c.out) << '\n';
            } catch (const toml::parse_error& e) {
                if (mode != "reject") {
                    cerr << "rejected valid #" << i << ": " << e << '\n';
                    return 1;
                }
                cout << i << " rejected\n";
            }
        }
        return 0;
    }
    const bool walk = mode == "lookup";
    if (!walk && mode != "parse") return 2;
    char** fifo = argc == 6 && !strcmp(argv[3], "--perf-fifo") && !access(argv[4], F_OK)
                  ? argv + 4 : nullptr;
    uint64_t bytes = 0, sum = 0;
    for (const auto& doc : docs) bytes += doc.size();
    toggle(fifo, "enable\n");
    const auto start = chrono::steady_clock::now();
    for (const auto& input : docs) {
        auto doc = toml::parse(string_view(input));
        sum += walk ? lookup(doc) : doc.size();
    }
    const auto elapsed = chrono::steady_clock::now() - start;
    toggle(fifo, "disable\n");
    cout << "{\"bytes\":" << bytes << ",\"docs\":" << docs.size() << ",\"digest\":\""
         << sum << "\",\"kernel_ns\":" << chrono::duration_cast<chrono::nanoseconds>(elapsed).count()
         << "}\n";
} catch (const exception& e) {
    cerr << e.what() << '\n';
    return 1;
}
