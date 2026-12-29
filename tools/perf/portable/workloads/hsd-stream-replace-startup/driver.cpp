#include <algorithm>
#include <array>
#include <chrono>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <openssl/sha.h>
#include <poll.h>
#include <spawn.h>
#include <stdexcept>
#include <string>
#include <string_view>
#include <sys/wait.h>
#include <thread>
#include <unistd.h>
#include <fcntl.h>
#include <vector>

namespace fs = std::filesystem;
using Clock = std::chrono::steady_clock;
using Args = std::vector<std::string>;

static void require(bool ok, const std::string &why) {
    if (!ok) throw std::runtime_error(why);
}

static void check(int error) {
    if (error) throw std::runtime_error(std::strerror(error));
}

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

static std::string make_text(size_t size, uint64_t seed, bool boundaries) {
    static constexpr std::string_view alphabet =
        "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 _./,:;()[]{}<>\n";
    uint64_t state = seed;
    std::string out;
    out.reserve(size);
    while (out.size() < size) {
        uint64_t n = splitmix64(state);
        std::string row = "row-" + std::to_string(n % 1000000) +
            " foo FoObAr FooBar name-" + std::to_string(n % 10000) +
            " boundary-token [payload]\\path\n";
        out.append(row);
        while (out.size() < size && out.size() % 79 != 0) {
            out.push_back(alphabet[(splitmix64(state) >> 8) % alphabet.size()]);
        }
    }
    out.resize(size);
    if (boundaries) {
        for (size_t at : {size_t(63), size_t(4095), size_t(65535)}) {
            static constexpr std::string_view marker = "boundary-token";
            if (at + marker.size() <= out.size()) std::memcpy(out.data() + at, marker.data(), marker.size());
        }
    }
    return out;
}

static std::string small_text(size_t index) {
    return make_text(4096, 0x48534431ull + index * 0x9e3779b9ull, false);
}

static std::string large_text(size_t index) {
    return make_text(4 * 1024 * 1024, 0x4853443100000000ull + index * 0x9e3779b97f4a7c15ull, true);
}

static std::string literal_replace(std::string_view source, std::string_view find,
                                   std::string_view replacement, size_t limit = 0) {
    std::string out;
    size_t at = 0, count = 0;
    for (;;) {
        size_t hit = source.find(find, at);
        if (hit == std::string_view::npos || (limit && count == limit)) break;
        out.append(source.substr(at, hit - at));
        out.append(replacement);
        at = hit + find.size();
        ++count;
    }
    if (count == 0) return std::string(source);
    out.append(source.substr(at));
    return out;
}

static char fold_ascii(char c) {
    if (c >= 'A' && c <= 'Z') return char(c + ('a' - 'A'));
    return c;
}

static std::string fold_replace(std::string_view source, std::string_view find,
                                std::string_view replacement) {
    std::string out;
    size_t at = 0, count = 0;
    for (;;) {
        size_t hit = std::string_view::npos;
        for (size_t i = at; i + find.size() <= source.size(); ++i) {
            bool same = true;
            for (size_t j = 0; j < find.size(); ++j)
                if (fold_ascii(source[i + j]) != fold_ascii(find[j])) { same = false; break; }
            if (same) { hit = i; break; }
        }
        if (hit == std::string_view::npos) break;
        out.append(source.substr(at, hit - at));
        out.append(replacement);
        at = hit + find.size();
        ++count;
    }
    if (count == 0) return std::string(source);
    out.append(source.substr(at));
    return out;
}

static bool letter(char c) { return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z'); }
static bool digit(char c) { return c >= '0' && c <= '9'; }

static std::string regex_replace_records(std::string_view source) {
    std::string out;
    size_t at = 0, count = 0;
    while (at < source.size()) {
        size_t hit = std::string_view::npos;
        for (size_t i = at; i + 3 <= source.size(); ++i) {
            if (!letter(source[i])) continue;
            size_t j = i;
            while (j < source.size() && letter(source[j])) ++j;
            if (j >= source.size() || source[j] != '-') continue;
            size_t k = j + 1;
            while (k < source.size() && digit(source[k])) ++k;
            if (k > j + 1) { hit = i; out.append(source.substr(at, i - at)); out.append(source.substr(j + 1, k - j - 1)); out.push_back(':'); out.append(source.substr(i, j - i)); at = k; ++count; break; }
        }
        if (hit == std::string_view::npos) break;
    }
    if (count == 0) return std::string(source);
    out.append(source.substr(at));
    return out;
}

static std::string expected(std::string_view source, std::string_view name) {
    if (name == "literal") return literal_replace(source, "foo", "bar");
    if (name == "fold") return fold_replace(source, "foobar", "FOLD");
    if (name == "regex") return regex_replace_records(source);
    if (name == "limit") return literal_replace(source, "foo", "limited", 3);
    if (name.rfind("stream-", 0) == 0) return literal_replace(source, "boundary-token", "B");
    throw std::runtime_error("unknown case " + std::string(name));
}

static void generate(const fs::path &root) {
    fs::remove_all(root / "small");
    fs::remove_all(root / "large");
    fs::create_directories(root / "small");
    fs::create_directories(root / "large");
    std::string all;
    for (size_t i = 0; i < 32; ++i) {
        auto data = small_text(i);
        write_file(root / "small" / (std::string("file") + (i < 10 ? "0" : "") + std::to_string(i) + ".txt"), data);
    }
    for (size_t i = 0; i < 4; ++i) {
        auto data = large_text(i);
        write_file(root / "large" / ("part" + std::to_string(i) + ".txt"), data);
        all += data;
    }
    write_file(root / "large.txt", all);
}

struct Result {
    std::string output;
    int status = -1;
    uint64_t ns = 0;
};

static std::vector<char *> argv_view(Args &args) {
    std::vector<char *> result;
    result.reserve(args.size() + 1);
    for (auto &arg : args) result.push_back(arg.data());
    result.push_back(nullptr);
    return result;
}

static Result spawn_capture(const Args &args, const fs::path &input = {},
                            const std::string *pipe_data = nullptr, size_t chunk = 0) {
    require(!args.empty(), "empty argv");
    int output[2];
    check(pipe2(output, O_CLOEXEC));
    int input_pipe[2] = {-1, -1};
    int input_file = -1;
    if (pipe_data) check(pipe2(input_pipe, O_CLOEXEC));
    else if (!input.empty()) input_file = ::open(input.c_str(), O_RDONLY | O_CLOEXEC);
    if (!pipe_data && !input.empty()) require(input_file >= 0, "cannot open stdin input");
    posix_spawn_file_actions_t actions;
    check(posix_spawn_file_actions_init(&actions));
    if (pipe_data) check(posix_spawn_file_actions_adddup2(&actions, input_pipe[0], STDIN_FILENO));
    else if (input_file >= 0) check(posix_spawn_file_actions_adddup2(&actions, input_file, STDIN_FILENO));
    check(posix_spawn_file_actions_adddup2(&actions, output[1], STDOUT_FILENO));
    check(posix_spawn_file_actions_addopen(&actions, STDERR_FILENO, "/dev/null", O_WRONLY, 0));
    auto mutable_args = args;
    auto argv = argv_view(mutable_args);
    char locale[] = "LC_ALL=C", home[] = "HOME=/nonexistent", xdg[] = "XDG_CONFIG_HOME=/nonexistent", rayon[] = "RAYON_NUM_THREADS=1";
    char *env[] = {locale, home, xdg, rayon, nullptr};
    pid_t pid;
    auto start = Clock::now();
    check(posix_spawn(&pid, argv.front(), &actions, nullptr, argv.data(), env));
    close(output[1]);
    if (pipe_data) close(input_pipe[0]);
    if (input_file >= 0) close(input_file);
    check(posix_spawn_file_actions_destroy(&actions));
    std::thread writer;
    if (pipe_data) {
        writer = std::thread([&] {
            size_t at = 0;
            while (at < pipe_data->size()) {
                size_t n = std::min(chunk ? chunk : pipe_data->size(), pipe_data->size() - at);
                size_t sent = 0;
                while (sent < n) {
                    ssize_t got = ::write(input_pipe[1], pipe_data->data() + at + sent, n - sent);
                    if (got < 0 && errno == EINTR) continue;
                    require(got > 0, "stdin write failed");
                    sent += size_t(got);
                }
                at += n;
            }
            close(input_pipe[1]);
        });
    }
    Result result;
    char buf[65536];
    for (;;) {
        ssize_t n = ::read(output[0], buf, sizeof(buf));
        if (n < 0 && errno == EINTR) continue;
        if (n < 0) { int e = errno; close(output[0]); if (writer.joinable()) writer.join(); check(e); }
        if (n == 0) break;
        result.output.append(buf, size_t(n));
    }
    close(output[0]);
    if (writer.joinable()) writer.join();
    int status;
    while (waitpid(pid, &status, 0) < 0) if (errno != EINTR) check(errno);
    result.ns = uint64_t(std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - start).count());
    require(WIFEXITED(status), "child did not exit normally");
    result.status = WEXITSTATUS(status);
    return result;
}

static void toggle(int ctl, int ack, std::string_view command) {
    if (ctl < 0) return;
    require(::write(ctl, command.data(), command.size()) == ssize_t(command.size()), "perf control write");
    char buf[5];
    size_t got = 0;
    while (got < sizeof(buf)) {
        ssize_t n = ::read(ack, buf + got, sizeof(buf) - got);
        if (n < 0 && errno == EINTR) continue;
        require(n > 0, "perf acknowledgement read");
        got += size_t(n);
    }
    require(std::memcmp(buf, "ack\n\0", 5) == 0, "bad perf acknowledgement");
}

static std::string json_field(const std::string &json, const std::string &field) {
    auto needle = "\"" + field + "\":\"";
    auto at = json.find(needle);
    require(at != std::string::npos, "missing JSON field " + field);
    at += needle.size();
    auto end = json.find('"', at);
    require(end != std::string::npos, "unterminated JSON field " + field);
    return json.substr(at, end - at);
}

static uint64_t json_number(const std::string &json, const std::string &field) {
    auto needle = "\"" + field + "\":";
    auto at = json.find(needle);
    require(at != std::string::npos, "missing JSON number " + field);
    at += needle.size();
    return std::stoull(json.substr(at));
}

static Args startup_args(bool peer, const fs::path &path, std::string_view name) {
    Args args = {peer ? "./peer" : "./hsd"};
    if (name == "regex") {
        args.insert(args.end(), {"([A-Za-z]+)-([0-9]+)", "$2:$1", path.string()});
        return args;
    }
    if (name == "limit") {
        if (peer) args.push_back("-A");
        args.insert(args.end(), {"-n", "3"});
    }
    args.insert(args.end(), {"-F", "foo", name == "limit" ? "limited" : "bar", path.string()});
    return args;
}

static Args peer_stream_args(size_t width) {
    (void)width;
    return {"./peer", "-p", "-F", "boundary-token", "B"};
}

static void assert_status(const Result &result, int status, const std::string &what) {
    require(result.status == status, what + " status=" + std::to_string(result.status));
}

static std::string run_in_place(bool peer, const fs::path &path, std::string_view name) {
    auto source = read_file(path);
    auto result = spawn_capture(startup_args(peer, path, name));
    assert_status(result, 0, "replace");
    require(result.output.empty(), "in-place command wrote stdout");
    auto output = read_file(path);
    require(output == expected(source, name), "wrong in-place output");
    return output;
}

static void oracle(const fs::path &root) {
    auto large = read_file(root / "large.txt");
    for (std::string name : {"literal", "regex", "limit"}) {
        auto source = read_file(root / "small" / "file00.txt");
        auto actual_h = run_in_place(false, root / "small" / "file00.txt", name);
        write_file(root / "small" / "file00.txt", source);
        auto actual_p = run_in_place(true, root / "small" / "file00.txt", name);
        write_file(root / "small" / "file00.txt", source);
        auto want = expected(source, name);
        require(actual_h == want && actual_p == want, name + " oracle mismatch");
        std::cout << name << " input_sha256=" << hex_digest(source)
                  << " output_sha256=" << hex_digest(want) << '\n';
    }

    auto fold_source = large;
    auto fold_h = spawn_capture({"./bench", "replace", "fold", "foobar", "FOLD", "0", "inputs/large.txt"});
    assert_status(fold_h, 0, "fold hirsel");
    auto fold_p = spawn_capture({"./peer", "-p", "-f", "i", "foobar", "FOLD"}, {}, &fold_source, 4096);
    assert_status(fold_p, 0, "fold peer");
    auto fold_want = expected(fold_source, "fold");
    require(fold_h.output == fold_want, "fold Hirsel mismatch");
    require(fold_p.output == fold_want, "fold peer mismatch");
    std::cout << "fold input_sha256=" << hex_digest(fold_source)
              << " output_sha256=" << hex_digest(fold_want) << '\n';

    for (size_t width : {size_t(64), size_t(4096), size_t(65536)}) {
        auto stream_name = "stream-" + std::to_string(width);
        auto h = spawn_capture({"./stream", "stream", "boundary-token", "B", "0", std::to_string(width), "inputs/large.txt"});
        assert_status(h, 0, "stream Hirsel");
        auto p = spawn_capture(peer_stream_args(width), {}, &large, width);
        assert_status(p, 0, "stream peer");
        auto want = expected(large, stream_name);
        require(json_field(h.output, "digest") == hex_digest(want), "stream Hirsel digest mismatch");
        require(json_number(h.output, "bytes") == want.size(), "stream Hirsel byte mismatch");
        require(p.output == want, "stream peer output mismatch");
        std::cout << stream_name << " input_sha256=" << hex_digest(large)
                  << " output_sha256=" << hex_digest(want) << '\n';
    }

    auto bad_h = spawn_capture({"./hsd", "(", "x", "small/file00.txt"});
    auto bad_p = spawn_capture({"./peer", "(", "x", "small/file00.txt"});
    require(bad_h.status != 0 && bad_p.status != 0, "invalid regex accepted");
    auto missing_h = spawn_capture({"./hsd", "-F", "foo", "bar", "missing-file.txt"});
    auto missing_p = spawn_capture({"./peer", "-F", "foo", "bar", "missing-file.txt"});
    require(missing_h.status != 0 && missing_p.status != 0, "missing path accepted");
    std::cout << "negative invalid_regex=nonzero missing_path=nonzero\n";
}

static std::vector<uint64_t> times_startup(bool peer, const fs::path &root, std::string_view name) {
    std::vector<uint64_t> times;
    for (size_t i = 0; i < 32; ++i) {
        fs::path path = root / "small" / (std::string("file") + (i < 10 ? "0" : "") + std::to_string(i) + ".txt");
        write_file(path, small_text(i));
        auto result = spawn_capture(startup_args(peer, path, name));
        assert_status(result, 0, "startup");
        require(result.output.empty(), "startup wrote stdout");
        require(read_file(path) == expected(small_text(i), name), "startup output mismatch");
        times.push_back(result.ns);
    }
    return times;
}

static void print_timing(std::string_view name, bool peer, const std::vector<uint64_t> &times,
                         size_t units, size_t bytes, const std::string &digest) {
    auto ordered = times;
    std::sort(ordered.begin(), ordered.end());
    auto p95 = ordered[(ordered.size() * 95 + 99) / 100 - 1];
    std::cout << "{\"case\":\"" << name << "\",\"engine\":\"" << (peer ? "sd" : "hirsel")
              << "\",\"units\":" << units << ",\"bytes\":" << bytes
              << ",\"digest\":\"" << digest << "\",\"median_ns\":" << ordered[ordered.size() / 2]
              << ",\"p95_ns\":" << p95 << "}\n";
}

static std::vector<uint64_t> timed_warm(bool peer, const fs::path &root, std::string_view name,
                                        std::string &out_digest, size_t &out_bytes) {
    auto source = read_file(root / "large.txt");
    auto want = expected(source, name);
    out_digest = hex_digest(want);
    out_bytes = want.size();
    std::vector<uint64_t> times;
    if (!peer) {
        auto result = spawn_capture({"./bench", "time", std::string(name),
                                     name == "regex" ? "([A-Za-z]+)-([0-9]+)" : "foo",
                                     name == "regex" ? "$2:$1" : "bar",
                                     name == "limit" ? "3" : "0", "inputs/large.txt", "8"});
        assert_status(result, 0, "warm Hirsel");
        require(json_field(result.output, "digest") == out_digest, "warm Hirsel digest mismatch");
        require(json_number(result.output, "bytes") == want.size() * 8, "warm Hirsel byte mismatch");
        for (size_t i = 0; i < 8; ++i) times.push_back(result.ns / 8);
    } else {
        for (size_t i = 0; i < 8; ++i) {
            Args args = {"./peer", "-p"};
            if (name == "literal" || name == "limit") args.push_back("-F");
            if (name == "limit") args.insert(args.end(), {"-n", "3"});
            args.push_back(name == "regex" ? "([A-Za-z]+)-([0-9]+)" : "foo");
            args.push_back(name == "regex" ? "$2:$1" : (name == "limit" ? "limited" : "bar"));
            auto result = spawn_capture(args, root / "large.txt");
            assert_status(result, 0, "warm peer");
            require(result.output == want, "warm peer digest mismatch");
            times.push_back(result.ns);
        }
    }
    return times;
}

static std::vector<uint64_t> timed_stream(bool peer, const fs::path &root, size_t width,
                                          std::string &out_digest, size_t &out_bytes) {
    auto source = read_file(root / "large.txt");
    auto want = expected(source, "stream-" + std::to_string(width));
    out_digest = hex_digest(want);
    out_bytes = want.size();
    if (!peer) {
        auto result = spawn_capture({"./stream", "stream", "boundary-token", "B", "0", std::to_string(width), "inputs/large.txt"});
        assert_status(result, 0, "stream Hirsel");
        require(json_field(result.output, "digest") == out_digest, "stream Hirsel digest mismatch");
        return {result.ns};
    }
    auto result = spawn_capture(peer_stream_args(width), {}, &source, width);
    assert_status(result, 0, "stream peer");
    require(result.output == want, "stream peer digest mismatch");
    return {result.ns};
}

int main(int argc, char **argv) try {
    require(argc >= 2, "expected generate, oracle or bench");
    std::string op = argv[1];
    if (op == "generate") {
        require(argc == 3, "driver generate INPUT_DIR");
        generate(argv[2]);
        return 0;
    }
    if (op == "oracle") {
        require(argc == 2, "driver oracle");
        oracle("inputs");
        return 0;
    }
    require(op == "bench" && (argc == 5 || argc == 8),
            "driver bench SETUP ENGINE ROW [--perf-fifo CTL ACK]");
    fs::path setup = argv[2];
    std::string engine = argv[3], row = argv[4];
    int ctl = -1, ack = -1;
    if (argc == 8) {
        require(std::string(argv[5]) == "--perf-fifo", "bad perf arguments");
        ctl = ::open(argv[6], O_WRONLY | O_CLOEXEC);
        ack = ::open(argv[7], O_RDONLY | O_CLOEXEC);
        require(ctl >= 0 && ack >= 0, "cannot open perf fifos");
    }
    require(::chdir(setup.c_str()) == 0, "cannot enter setup");
    bool peer = engine == "sd";
    require(engine == "hirsel" || peer, "unknown engine");
    if (row == "startup") {
        auto source = small_text(0);
        auto want = expected(source, "literal");
        auto warmup = times_startup(peer, "inputs", "literal");
        (void)warmup;
        toggle(ctl, ack, "enable\n");
        auto times = times_startup(peer, "inputs", "literal");
        toggle(ctl, ack, "disable\n");
        print_timing(row, peer, times, 32, want.size(), hex_digest(want));
        return 0;
    }
    std::string name = row;
    if (row == "warm-literal") name = "literal";
    if (row == "warm-regex") name = "regex";
    if (row.rfind("stream-", 0) == 0) {
        auto width = std::stoull(row.substr(7));
        std::string digest;
        size_t bytes;
        toggle(ctl, ack, "enable\n");
        auto times = timed_stream(peer, "inputs", width, digest, bytes);
        toggle(ctl, ack, "disable\n");
        print_timing(row, peer, times, 1, bytes, digest);
        return 0;
    }
    require(row == "warm-literal" || row == "warm-regex", "unknown row");
    std::string digest;
    size_t bytes;
    toggle(ctl, ack, "enable\n");
    auto times = timed_warm(peer, "inputs", name, digest, bytes);
    toggle(ctl, ack, "disable\n");
    print_timing(row, peer, times, 8, bytes * 8, digest);
    return 0;
} catch (const std::exception &e) {
    std::cerr << e.what() << '\n';
    return 1;
}
