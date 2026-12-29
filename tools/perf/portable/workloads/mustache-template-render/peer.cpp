#include "mustache.hpp"
#include "json.hpp"

#include <openssl/evp.h>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>

using kainjow::mustache::data;
using kainjow::mustache::mustache;
using json = nlohmann::json;
using Clock = std::chrono::steady_clock;
namespace fs = std::filesystem;

static constexpr size_t pages = 128;

static std::string read(const fs::path& path) {
    std::ifstream in(path, std::ios::binary);
    if (!in) throw std::runtime_error("cannot read " + path.string());
    return {std::istreambuf_iterator<char>(in), {}};
}

static void write(const fs::path& path, const std::string& value) {
    std::ofstream out;
    out.exceptions(std::ios::badbit | std::ios::failbit);
    out.open(path, std::ios::binary);
    out << value;
    out.close();
}

static data convert(const json& v) {
    if (v.is_boolean()) return data(v.get<bool>());
    if (v.is_null()) return data(false);
    if (v.is_string()) return data(v.get_ref<const std::string&>());
    if (v.is_number()) return data(v.dump());
    if (v.is_array()) {
        data list(data::type::list);
        for (const auto& item : v) list.push_back(convert(item));
        return list;
    }
    data object;
    for (const auto& [key, val] : v.items()) object[key] = convert(val);
    return object;
}

struct Input {
    std::string source;
    data context;

    explicit Input(const fs::path& dir, const std::string& name)
        : source(read(dir / (name + ".tmpl"))),
          context(convert(json::parse(read(dir / (name + ".json"))))) {
        const auto parts = json::parse(read(dir / (name + ".partials")));
        for (const auto& [key, val] : parts.items()) {
            if (!context.is_object() || context.get(key)) throw std::runtime_error("partial collision");
            context[key] = convert(val);
        }
    }
};

static std::string escape_html(const std::string& s) {
    std::string out;
    out.reserve(s.size() * 2);
    for (char c : s) {
        switch (c) {
        case '&': out += "&amp;"; break;
        case '<': out += "&lt;"; break;
        case '>': out += "&gt;"; break;
        case '"': out += "&quot;"; break;
        case '\'': out += "&#39;"; break;
        default: out += c; break;
        }
    }
    return out;
}

static std::string plain(const std::string& s) { return s; }

struct Output {
    std::string body;
    Output& operator<<(const std::string& s) {
        body.append(s);
        return *this;
    }
};

static void render(mustache& tmpl, const data& context, Output& stream) {
    stream.body.clear();
    tmpl.render(context, stream);
    if (!tmpl.is_valid()) throw std::runtime_error(tmpl.error_message());
}

static void check(const fs::path& dir) {
    std::ifstream cases(dir / "cases");
    if (!cases) throw std::runtime_error("missing cases");
    for (std::string name; std::getline(cases, name); ) {
        Input input(dir, name);
        mustache tmpl(input.source);
        if (name.rfind("bad-", 0) == 0) {
            if (tmpl.is_valid()) throw std::runtime_error("accepted " + name);
            write("oracle/" + name + ".reject", "reject\n");
            continue;
        }
        if (!tmpl.is_valid()) throw std::runtime_error(name + ": " + tmpl.error_message());
        Output stream;
        tmpl.set_custom_escape(escape_html);
        render(tmpl, input.context, stream);
        write("oracle/" + name + ".html", stream.body);
        tmpl.set_custom_escape(plain);
        render(tmpl, input.context, stream);
        write("oracle/" + name + ".text", stream.body);
    }
}

static void control(const fs::path& dir, const std::string& command) {
    if (dir.empty()) return;
    write(dir / "perf.ctl", command + "\n");
    std::ifstream in(dir / "perf.ack", std::ios::binary);
    char ack[5];
    if (!in.read(ack, sizeof ack) || std::string(ack, 5) != std::string("ack\n\0", 5))
        throw std::runtime_error("missing perf acknowledgement");
}

static std::string digest(const std::vector<Output>& outputs) {
    std::unique_ptr<EVP_MD_CTX, decltype(&EVP_MD_CTX_free)> hash(EVP_MD_CTX_new(), EVP_MD_CTX_free);
    if (!hash || !EVP_DigestInit_ex(hash.get(), EVP_sha256(), nullptr))
        throw std::runtime_error("sha256 init");
    for (const auto& out : outputs)
        if (!EVP_DigestUpdate(hash.get(), out.body.data(), out.body.size()))
            throw std::runtime_error("sha256 update");
    unsigned char raw[32];
    if (!EVP_DigestFinal_ex(hash.get(), raw, nullptr)) throw std::runtime_error("sha256 final");
    std::string hex;
    for (unsigned char c : raw) {
        hex += "0123456789abcdef"[c >> 4];
        hex += "0123456789abcdef"[c & 15];
    }
    return hex;
}

int main(int argc, char** argv) try {
    if (argc < 3) return 2;
    const std::string mode = argv[1];
    const fs::path dir = fs::path(argv[2]) / "inputs";
    if (mode == "check") {
        check(dir);
        return 0;
    }
    const bool compiling = mode == "compile";
    if (argc < 4 || (!compiling && mode != "render_html" && mode != "render_text")) return 2;
    const auto rounds = std::stoull(argv[3]);
    if (rounds == 0) return 2;
    const fs::path fifo = argc > 4 && fs::exists(fs::path(argv[4]) / "perf.ctl") ? argv[4] : "";
    std::vector<Input> inputs;
    std::vector<mustache> trees;
    std::vector<Output> outputs(pages);
    inputs.reserve(pages);
    trees.reserve(pages);
    for (size_t i = 0; i < pages; ++i) {
        inputs.emplace_back(dir, "page-" + std::to_string(i));
        outputs[i].body.reserve(262144);
    }
    auto compile = [&] {
        trees.clear();
        for (const auto& input : inputs) {
            auto& tmpl = trees.emplace_back(input.source);
            if (!tmpl.is_valid()) throw std::runtime_error(tmpl.error_message());
        }
    };
    auto configure = [&] {
        for (auto& tmpl : trees) tmpl.set_custom_escape(mode == "render_text" ? plain : escape_html);
    };
    auto render_all = [&] {
        for (size_t i = 0; i < pages; ++i) render(trees[i], inputs[i].context, outputs[i]);
    };
    if (!compiling) {
        compile();
        configure();
    }
    control(fifo, "enable");
    const auto start = Clock::now();
    for (size_t i = 0; i < rounds; ++i) {
        if (compiling) compile();
        else render_all();
    }
    const auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - start).count();
    control(fifo, "disable");
    if (compiling) {
        configure();
        render_all();
    }
    size_t bytes = 0;
    for (size_t i = 0; i < pages; ++i)
        bytes += compiling ? inputs[i].source.size() : outputs[i].body.size();
    std::cout << "{\"pages\":" << pages * rounds << ",\"bytes\":" << bytes * rounds
              << ",\"digest\":\"" << digest(outputs) << "\",\"kernel_ns\":" << ns << "}\n";
    return 0;
} catch (const std::exception& e) {
    std::cerr << e.what() << '\n';
    return 1;
}
