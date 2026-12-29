#include <array>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <string>

namespace fs = std::filesystem;
using namespace std::string_literals;

static uint64_t splitmix() {
    static uint64_t state = 0x484c4f43;
    uint64_t z = (state += UINT64_C(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
    return z ^ (z >> 31);
}

static void write_file(const fs::path &path, const std::string &text) {
    fs::create_directories(path.parent_path());
    std::ofstream out;
    out.exceptions(std::ios::failbit | std::ios::badbit);
    out.open(path, std::ios::binary);
    out << text;
    out.close();
}

struct Language {
    std::string ext, statement, literal, block;
};

static const std::array<Language, 8> languages = {{
    {"rs", "let value = item.wrapping_add(17);",
     "let raw = r##\"/* literal\n// still raw\n*/\"##;",
     "/* outer\n  /* inner */\n  still inside\n*/"},
    {"c", "unsigned int value = item + 17u;",
     "const char *url = \"https://example.test/*path*/\";", "/* header\n * details\n */"},
    {"cpp", "auto value = items.at(index) + 17;",
     "auto raw = R\"(// raw /* data */)\";", "/* header\n * details\n */"},
    {"go", "value := items[index] + 17",
     "raw := `// raw /* data */`", "/* header\n * details\n */"},
    {"py", "value = items[index] + 17",
     "raw = \"\"\"# raw\n# still raw\n/* end */\"\"\"", "# header\n# details"},
    {"js", "const value = items[index] + 17;",
     "const raw = `/* open\n// still raw\nclose */`;", "/* header\n * details\n */"},
    {"ts", "const value: number = items[index] + 17;",
     "const raw: string = `/* open\n// still raw\nclose */`;", "/* header\n * details\n */"},
    {"sh", "value=$((item + 17))",
     "printf '%s' '# literal /* not a comment */'", "# header\n# details"},
}};

static std::string source(const Language &lang, unsigned file) {
    std::string comment = lang.ext == "py" || lang.ext == "sh" ? "# " : "// ";
    std::string text;
    auto append = [&](const std::string &part) {
        for (char c : part) {
            if (c == '\n' && splitmix() % 3 == 0) text += '\r';
            text += c;
        }
        text += splitmix() % 3 ? "\n" : "\r\n";
    };
    append(comment + "unit " + std::to_string(file));
    append(lang.literal);
    append(lang.block);
    auto target = 7650 + splitmix() % 1024;
    while (text.size() < target) {
        auto n = splitmix();
        switch (n % 10) {
        case 0: append(""); break;
        case 1: append("  \t"); break;
        case 2: append(lang.block); break;
        case 3: append("    " + lang.literal); break;
        case 4: append("    " + comment + "offset " + std::to_string(n >> 8)); break;
        case 5: append(lang.statement + " " + comment + "next item"); break;
        default: append(std::string((n >> 8) % 4 * 4, ' ') + lang.statement);
        }
    }
    text += "\r\n\n";
    return text;
}

static void tree(const std::string &name, unsigned files) {
    for (unsigned i = 0; i < files; ++i) {
        const auto &lang = languages[i % languages.size()];
        fs::path dir = fs::path(name) / lang.ext / ("unit" + std::to_string(i / 128));
        unsigned depth = (i / 8) % 16;
        for (unsigned j = 0; j < depth; ++j) dir /= "d" + std::to_string(j);
        write_file(dir / ("source" + std::to_string(i) + "." + lang.ext), source(lang, i));
    }
}

int main() {
    tree("full", 1024);
    tree("small", 32);
    write_file("other/invalid.unknown", "\xff\xfe\xff"s);
    write_file("other/image.bin", "\0\x01\0\xff"s);
    write_file("mixed/.gitignore", "kept.*\n");
    for (const auto &lang : languages) {
        std::string suffix = "." + lang.ext;
        write_file("mixed/kept" + suffix, lang.statement + "\n");
        write_file("mixed/nul" + suffix, lang.statement + "\n\0\xff\n"s);
    }
}
