#include <algorithm>
#include <chrono>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <openssl/sha.h>
#include <spawn.h>
#include <stdexcept>
#include <string>
#include <string_view>
#include <sys/wait.h>
#include <thread>
#include <unistd.h>
#include <fcntl.h>
#include <vector>
#include <cstdlib>

namespace fs = std::filesystem;
using Clock = std::chrono::steady_clock;
using Args = std::vector<std::string>;

static void require(bool ok, const std::string &why) {
    if (!ok) throw std::runtime_error(why);
}
static void check(int error) { if (error) throw std::runtime_error(std::strerror(error)); }

static std::string hex_digest(std::string_view bytes) {
    unsigned char hash[SHA256_DIGEST_LENGTH];
    require(SHA256(reinterpret_cast<const unsigned char *>(bytes.data()), bytes.size(), hash), "SHA256");
    std::string out;
    out.reserve(64);
    for (unsigned char c : hash) {
        char buf[3];
        std::snprintf(buf, sizeof(buf), "%02x", c);
        out.append(buf);
    }
    return out;
}
static std::string read_file(const fs::path &path) {
    std::ifstream in(path, std::ios::binary);
    require(in.good(), "cannot read " + path.string());
    return {std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>()};
}
static void write_file(const fs::path &path, std::string_view data) {
    fs::create_directories(path.parent_path());
    std::ofstream out(path, std::ios::binary | std::ios::trunc);
    require(out.good(), "cannot write " + path.string());
    out.write(data.data(), std::streamsize(data.size()));
    require(out.good(), "cannot finish " + path.string());
}
static uint64_t splitmix64(uint64_t &state) {
    state += 0x9e3779b97f4a7c15ull;
    uint64_t z = state;
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
    return z ^ (z >> 31);
}

struct Script { std::string text; bool quiet; };
static const std::vector<Script> &scripts() {
    static const std::vector<Script> rows = {
        {"1,3{s/INFO/OK/g; p}; $=", true},
        {"/ERROR/,/END/{s/(svc)-([0-9]+)/\\2:\\1/g; p}", true},
        {"2,5d; y/abc/XYZ/", false},
        {"/DEBUG/d; s/foo/bar/g", false},
        {"1,8{s/name-([0-9]+)/id=\\1/g; y/aeiou/AEIOU/}", false},
        {"$p", true},
        {"2,6{p; =}", true},
        {"3q", false},
        {"1i inserted-by-sed", false},
        {"4a appended-by-sed", false},
        {"2c changed-by-sed", false},
        {"/START/,/END/{ y/ab/XY/; s/(row)-([0-9]+)/\\2-\\1/g; }", false},
        {"s/(name)-([0-9]+)/\\2:\\1/g", false},
        {"s/[[:space:]]+/_/g", false},
        {"s#foo#bar#gp", true},
        {"/WARN/,/DONE/{d}; $p", true},
    };
    return rows;
}
static const std::vector<std::string> &bad_scripts() {
    static const std::vector<std::string> rows = {
        "}", "{", "1,", "1,2", "s/foo", "s/foo/bar", "s/foo/bar/0", "s/foo/bar/z",
        "s/foo/bar/0p", "s|foo|bar", "s|foo|bar|0", "y/abc/xy/", "y|abc|xy|", "y/abc/",
        "/foo", "/foo/", "/foo/I", "1,2,3p", "1,2,3=", "1,2{", "1,2}", "s/foo/bar/0i", "s/foo/bar/0I",
        "s/foo/bar/0g", "s/foo/bar/00", "y/ab/", "y/ab//", "1,2,3=", "-1p", "999999999999999999999999p",
        "s/foo/bar/2x", "{/foo/d",
    };
    return rows;
}

static std::string line_for(uint64_t n, bool source, uint64_t &state) {
    uint64_t r = splitmix64(state);
    std::string line = source
        ? "fn row_" + std::to_string(n) + "(name: String) { let svc = \"svc-" + std::to_string(r % 10000) + "\"; // name-" + std::to_string(r % 100000) + " START"
        : "2026-12-29T07:" + std::to_string(n % 60) + ":00Z INFO svc-" + std::to_string(r % 10000) + " name-" + std::to_string(r % 100000) + " foo WARN";
    static constexpr std::string_view utf8 = " café βeta";
    line += std::string(utf8);
    line += (n % 11 == 0 ? " END" : " payload");
    static constexpr std::string_view filler = " alpha beta gamma delta epsilon {} [] /tmp/example";
    while (line.size() < 83) line += filler;
    line.resize(83);
    return line + "\n";
}
static std::string small_text(size_t index) {
    uint64_t state = 0x48534544ull + uint64_t(index) * 0x9e3779b97f4a7c15ull;
    std::string out;
    out.reserve(8192);
    for (uint64_t n = 0; n < 128; ++n) {
        uint64_t r = splitmix64(state);
        bool source = (n + index) % 2;
        std::string line = source
            ? "fn row_" + std::to_string(n + index * 128) + " name-" + std::to_string(r % 100000) + " START café"
            : "INFO svc-" + std::to_string(r % 10000) + " name-" + std::to_string(r % 100000) + " foo DEBUG WARN café";
        if (n % 11 == 0) line += " END";
        while (line.size() < 63) line += " x";
        line.resize(63);
        out += line + "\n";
    }
    return out;
}
static std::string warm_text(bool source) {
    uint64_t state = 0x4853454400000000ull + (source ? 0xabcdef0123456789ull : 0x123456789abcdef0ull);
    std::string out;
    out.reserve(8400000);
    for (uint64_t n = 0; n < 100000; ++n) out += line_for(n, source, state);
    return out;
}

struct Result { std::string output; int status = -1; uint64_t ns = 0; };
static std::vector<char *> argv_view(Args &args) {
    std::vector<char *> result;
    for (auto &arg : args) result.push_back(arg.data());
    result.push_back(nullptr);
    return result;
}
static Result spawn_capture(const Args &args, const fs::path &input = {}) {
    require(!args.empty(), "empty argv");
    int output[2]; check(pipe2(output, O_CLOEXEC));
    int input_file = -1;
    if (!input.empty()) {
        input_file = ::open(input.c_str(), O_RDONLY | O_CLOEXEC);
        require(input_file >= 0, "cannot open " + input.string());
    }
    posix_spawn_file_actions_t actions; check(posix_spawn_file_actions_init(&actions));
    if (input_file >= 0) check(posix_spawn_file_actions_adddup2(&actions, input_file, STDIN_FILENO));
    check(posix_spawn_file_actions_adddup2(&actions, output[1], STDOUT_FILENO));
    check(posix_spawn_file_actions_addopen(&actions, STDERR_FILENO, "/dev/null", O_WRONLY, 0));
    auto mutable_args = args; auto argv = argv_view(mutable_args);
    char locale[] = "LC_ALL=C.UTF-8", home[] = "HOME=/nonexistent", xdg[] = "XDG_CONFIG_HOME=/nonexistent", rayon[] = "RAYON_NUM_THREADS=1";
    char *env[] = {locale, home, xdg, rayon, nullptr};
    pid_t pid; auto start = Clock::now();
    check(posix_spawn(&pid, argv.front(), &actions, nullptr, argv.data(), env));
    close(output[1]); if (input_file >= 0) close(input_file);
    check(posix_spawn_file_actions_destroy(&actions));
    Result result; char buf[65536];
    for (;;) {
        ssize_t n = ::read(output[0], buf, sizeof(buf));
        if (n < 0 && errno == EINTR) continue;
        if (n < 0) { int e = errno; close(output[0]); check(e); }
        if (n == 0) break;
        result.output.append(buf, size_t(n));
    }
    close(output[0]); int status;
    while (waitpid(pid, &status, 0) < 0) if (errno != EINTR) check(errno);
    result.ns = uint64_t(std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - start).count());
    require(WIFEXITED(status), "child did not exit normally"); result.status = WEXITSTATUS(status); return result;
}
static void toggle(int ctl, int ack, std::string_view command) {
    if (ctl < 0) return;
    require(::write(ctl, command.data(), command.size()) == ssize_t(command.size()), "perf control write");
    char buf[5]; size_t got = 0;
    while (got < sizeof(buf)) {
        ssize_t n = ::read(ack, buf + got, sizeof(buf) - got);
        if (n < 0 && errno == EINTR) continue;
        require(n > 0, "perf acknowledgement read"); got += size_t(n);
    }
    require(std::memcmp(buf, "ack\n\0", 5) == 0, "bad perf acknowledgement");
}
static Args cli_args(bool peer, const Script &script, const fs::path &input) {
    Args args = {peer ? "./peer" : "./hsed", "-E"};
    if (script.quiet) args.push_back("-n");
    args.insert(args.end(), {"-e", script.text, input.string()});
    return args;
}
static void generate(const fs::path &root) {
    fs::remove_all(root); fs::create_directories(root / "small"); fs::create_directories(root / "warm"); fs::create_directories(root / "scripts"); fs::create_directories(root / "malformed");
    for (size_t i = 0; i < 64; ++i) write_file(root / "small" / (std::string("input") + (i < 10 ? "0" : "") + std::to_string(i) + ".txt"), small_text(i));
    write_file(root / "warm" / "structured-log.txt", warm_text(false));
    write_file(root / "warm" / "source-code.txt", warm_text(true));
    for (size_t i = 0; i < scripts().size(); ++i) write_file(root / "scripts" / (std::string("script") + (i < 10 ? "0" : "") + std::to_string(i) + ".sed"), scripts()[i].text + "\n");
    std::string all; for (const auto &row : scripts()) all += row.text + "\n"; write_file(root / "scripts/all.sed", all);
    for (size_t i = 0; i < bad_scripts().size(); ++i) write_file(root / "malformed" / (std::string("bad") + (i < 10 ? "0" : "") + std::to_string(i) + ".sed"), bad_scripts()[i] + "\n");
}
static fs::path small_path(size_t i) { return fs::path("inputs/small") / (std::string("input") + (i < 10 ? "0" : "") + std::to_string(i) + ".txt"); }

static void oracle() {
    std::string answers;
    for (size_t si = 0; si < scripts().size(); ++si) {
        for (size_t ii = 0; ii < 64; ++ii) {
            auto input = small_path(ii); auto h = spawn_capture(cli_args(false, scripts()[si], input)); auto p = spawn_capture(cli_args(true, scripts()[si], input));
            require(h.status == 0 && p.status == 0, "valid small script failed script" + std::to_string(si) + " input" + std::to_string(ii)); require(h.output == p.output, "small stdout mismatch script" + std::to_string(si) + " input" + std::to_string(ii));
            answers += "script" + std::to_string(si) + " input" + std::to_string(ii) + " status=0 stdout_sha256=" + hex_digest(p.output) + "\n";
        }
        for (const char *name : {"structured-log.txt", "source-code.txt"}) {
            fs::path input = fs::path("inputs/warm") / name; auto h = spawn_capture(cli_args(false, scripts()[si], input)); auto p = spawn_capture(cli_args(true, scripts()[si], input));
            require(h.status == 0 && p.status == 0, "valid warm script failed script" + std::to_string(si) + " " + name); require(h.output == p.output, "warm stdout mismatch script" + std::to_string(si) + " " + name);
            answers += "script" + std::to_string(si) + " " + name + " status=0 stdout_sha256=" + hex_digest(p.output) + "\n";
        }
    }
    for (size_t i = 0; i < bad_scripts().size(); ++i) {
        fs::path input = small_path(0); Script bad{bad_scripts()[i], false};
        auto h = spawn_capture(cli_args(false, bad, input)); auto p = spawn_capture(cli_args(true, bad, input));
        require(h.status != 0 && p.status != 0, "malformed script accepted bad" + std::to_string(i) + " h=" + std::to_string(h.status) + " p=" + std::to_string(p.status));
        answers += "bad" + std::to_string(i) + " hirsel=nonzero peer=nonzero\n";
    }
    std::cout << answers;
}

static std::vector<uint64_t> startup(bool peer, size_t reps) {
    std::vector<uint64_t> times; times.reserve(reps * 64);
    for (size_t r = 0; r < reps; ++r) for (size_t i = 0; i < 64; ++i) {
        auto result = spawn_capture(cli_args(peer, scripts()[0], small_path(i)));
        require(result.status == 0, "startup command failed"); times.push_back(result.ns);
    }
    return times;
}
static void print_timing(std::string_view row, bool peer, const std::vector<uint64_t> &times, size_t units, size_t bytes, const std::string &digest) {
    auto ordered = times; std::sort(ordered.begin(), ordered.end());
    auto p95 = ordered[(ordered.size() * 95 + 99) / 100 - 1];
    std::cout << "{\"case\":\"" << row << "\",\"engine\":\"" << (peer ? "uutils-sed" : "hirsel") << "\",\"units\":" << units << ",\"bytes\":" << bytes << ",\"digest\":\"" << digest << "\",\"median_ns\":" << ordered[ordered.size()/2] << ",\"p95_ns\":" << p95 << ",\"kernel_ns\":" << ordered[ordered.size()/2] << "}\n";
}
static std::string warm_digest(bool peer) {
    std::string combined;
    for (size_t si = 0; si < scripts().size(); ++si) for (const char *name : {"structured-log.txt", "source-code.txt"}) {
        auto result = spawn_capture(cli_args(peer, scripts()[si], fs::path("inputs/warm") / name)); require(result.status == 0, "warm peer failed"); combined += result.output;
    }
    return hex_digest(combined);
}
static uint64_t warm_bytes(bool peer) {
    uint64_t bytes = 0;
    for (size_t si = 0; si < scripts().size(); ++si) for (const char *name : {"structured-log.txt", "source-code.txt"}) {
        auto result = spawn_capture(cli_args(peer, scripts()[si], fs::path("inputs/warm") / name)); require(result.status == 0, "warm peer failed"); bytes += result.output.size();
    }
    return bytes;
}
static Result run_hirsel_bench(const std::string &op) {
    return spawn_capture({"./bench", op, "inputs/scripts/all.sed", "inputs/warm/structured-log.txt", "inputs/warm/source-code.txt"});
}
static std::string all_script_text() { std::string s; for (const auto &row : scripts()) s += row.text + "\n"; return s; }

int main(int argc, char **argv) try {
    require(argc >= 2, "expected generate, oracle or bench");
    std::string op = argv[1];
    if (op == "generate") { require(argc == 3, "driver generate INPUT_DIR"); generate(argv[2]); return 0; }
    if (op == "oracle") { require(argc == 2, "driver oracle"); oracle(); return 0; }
    require(op == "bench" && (argc == 5 || argc == 8), "driver bench SETUP ENGINE ROW [--perf-fifo CTL ACK]");
    fs::path setup = argv[2]; std::string engine = argv[3], row = argv[4]; int ctl = -1, ack = -1;
    if (argc == 8) { require(std::string(argv[5]) == "--perf-fifo", "bad perf arguments"); ctl = ::open(argv[6], O_WRONLY | O_CLOEXEC); ack = ::open(argv[7], O_RDONLY | O_CLOEXEC); require(ctl >= 0 && ack >= 0, "cannot open perf fifos"); }
    require(::chdir(setup.c_str()) == 0, "cannot enter setup"); bool peer = engine == "uutils-sed"; require(engine == "hirsel" || peer, "unknown engine");
    if (row == "startup") {
        size_t reps = 501; if (const char *value = std::getenv("HSED_STARTUP_REPS")) reps = std::stoull(value);
        auto digest = hex_digest(spawn_capture(cli_args(peer, scripts()[0], small_path(0))).output);
        toggle(ctl, ack, "enable\n"); auto times = startup(peer, reps); toggle(ctl, ack, "disable\n");
        print_timing(row, peer, times, reps * 64, read_file(small_path(0)).size(), digest); return 0;
    }
    require(row == "warm-compile" || row == "warm-execute", "unknown row");
    if (!peer) {
        auto result = run_hirsel_bench(row == "warm-compile" ? "compile" : "execute"); require(result.status == 0, "Hirsel bench failed"); std::cout << result.output; return 0;
    }
    if (row == "warm-compile") {
        std::vector<uint64_t> times; times.reserve(16); for (size_t i = 0; i < 16; ++i) { auto start = Clock::now(); auto result = spawn_capture(cli_args(true, scripts()[i], "/dev/null")); require(result.status == 0, "peer compile failed"); times.push_back(uint64_t(std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now()-start).count())); }
        print_timing(row, true, times, 16, all_script_text().size(), hex_digest(all_script_text())); return 0;
    }
    toggle(ctl, ack, "enable\n"); auto start = Clock::now(); auto digest = warm_digest(true); auto bytes = warm_bytes(true); auto ns = uint64_t(std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now()-start).count()); toggle(ctl, ack, "disable\n");
    std::cout << "{\"case\":\"warm-execute\",\"engine\":\"uutils-sed\",\"units\":16,\"bytes\":" << bytes << ",\"digest\":\"" << digest << "\",\"kernel_ns\":" << ns << ",\"median_ns\":" << ns << "}\n"; return 0;
} catch (const std::exception &e) { std::cerr << e.what() << '\n'; return 1; }
