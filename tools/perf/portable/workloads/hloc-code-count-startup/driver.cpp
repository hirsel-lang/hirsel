#include "json.hpp"
#include <algorithm>
#include <chrono>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <memory>
#include <openssl/sha.h>
#include <set>
#include <spawn.h>
#include <stdexcept>
#include <sys/wait.h>
#include <unistd.h>
#include <fcntl.h>

using Json = nlohmann::json;
using Clock = std::chrono::steady_clock;
using Args = std::vector<std::string>;
namespace fs = std::filesystem;

static void require(bool ok, const std::string &why) {
    if (!ok) throw std::runtime_error(why);
}

static void check(int error) {
    if (error) throw std::runtime_error(strerror(error));
}

static int checked(int fd) {
    if (fd < 0) check(errno);
    return fd;
}

static std::string digest(const Json &rows) {
    auto text = rows.dump();
    unsigned char hash[SHA256_DIGEST_LENGTH];
    require(SHA256(reinterpret_cast<const unsigned char *>(text.data()), text.size(), hash),
            "SHA256");
    char hex[65];
    for (size_t i = 0; i < sizeof(hash); ++i) snprintf(hex + 2 * i, 3, "%02x", hash[i]);
    return hex;
}

struct Reply {
    std::string bytes;
    uint64_t ns;
};

class Process {
    int request[2], response[2];
    pid_t pid;
    bool warm;
    Clock::time_point start;
public:
    Process(Args args, bool persistent, int err = -1) : warm(persistent) {
        checked(pipe2(request, O_CLOEXEC));
        checked(pipe2(response, O_CLOEXEC));
        posix_spawn_file_actions_t actions;
        check(posix_spawn_file_actions_init(&actions));
        check(posix_spawn_file_actions_adddup2(&actions, request[0], STDIN_FILENO));
        check(posix_spawn_file_actions_adddup2(&actions, response[1], STDOUT_FILENO));
        if (err >= 0) check(posix_spawn_file_actions_adddup2(&actions, err, STDERR_FILENO));
        std::vector<char *> argv;
        for (auto &a : args) argv.push_back(a.data());
        argv.push_back(nullptr);
        char locale[] = "LC_ALL=C", home[] = "HOME=/nonexistent", xdg[] = "XDG_CONFIG_HOME=/nonexistent";
        char rayon[] = "RAYON_NUM_THREADS=1";
        char *env[] = {locale, home, xdg, rayon, nullptr};
        start = Clock::now();
        check(posix_spawn(&pid, argv.front(), &actions, nullptr, argv.data(), env));
        close(request[0]);
        close(response[1]);
        check(posix_spawn_file_actions_destroy(&actions));
    }

    void read(Reply &r, bool missing = false) {
        if (warm) {
            start = Clock::now();
            require(write(request[1], "x", 1) == 1, "scan request failed");
        }
        char buf[16384];
        for (;;) {
            ssize_t n = ::read(response[0], buf, sizeof(buf));
            if (n < 0 && errno == EINTR) continue;
            if (n < 0) check(errno);
            if (!n) break;
            r.bytes.append(buf, n);
            require(r.bytes.size() < 1024 * 1024, "oversized JSON");
            if (warm && r.bytes.back() == '\n') break;
        }
        r.ns = std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - start).count();
        if (!warm) finish(missing);
        require(missing == r.bytes.empty(), "unexpected stdout on success or failure");
    }

    void finish(bool missing = false) {
        close(request[1]);
        close(response[0]);
        int status;
        while (waitpid(pid, &status, 0) < 0)
            if (errno != EINTR) check(errno);
        require(WIFEXITED(status) && WEXITSTATUS(status) == (missing ? 1 : 0),
                "unexpected child status " + std::to_string(status));
    }
};

static Args cli(bool peer, const std::string &tree) {
    return peer ? Args{"../tokei", "--output", "json", "--no-ignore", tree}
                : Args{"../hloc", "--json", "--no-ignore", "-j", "1", tree};
}

static Args server(bool peer) {
    if (peer) return {"../warm", "full"};
    auto args = cli(false, "full");
    args.push_back("--repeat");
    return args;
}

static Json run(const Args &args) {
    Reply reply;
    Process(args, false).read(reply);
    return Json::parse(reply.bytes);
}

static Json counts(const Json &s, size_t files) {
    auto code = s.at("code").get<uint64_t>(), comments = s.at("comments").get<uint64_t>();
    auto blanks = s.at("blanks").get<uint64_t>();
    return {{"files", files}, {"code", code}, {"comments", comments}, {"blanks", blanks},
            {"lines", code + comments + blanks}};
}

static Json summary(const Json &raw, bool individual = false) {
    Json result;
    std::set<std::string> files;
    for (auto &[name, row] : raw.items()) {
        require(row.at("inaccurate") == false, "inaccurate tokei row " + name);
        if (name == "Total") continue;
        require(row.at("children").empty(), "unexpected nested language");
        const auto &reports = row.at("reports");
        result[name] = counts(row, reports.size());
        for (const auto &report : reports) {
            auto path = report.at("name").get<std::string>();
            require(files.insert(path).second, "duplicate " + path);
            if (individual) {
                Json one = counts(report.at("stats"), 1);
                require(run(cli(false, path)) == Json{{name, one}, {"Total", one}}, path);
            }
        }
    }
    result["Total"] = counts(raw.at("Total"), files.size());
    return result;
}

static void oracle() {
    for (auto tree : {"small", "full", "other", "mixed"}) {
        auto args = cli(true, tree);
        if (std::string(tree) == "mixed") {
            size_t excluded = 0;
            for (const auto &entry : fs::directory_iterator(tree)) {
                std::ifstream in(entry.path(), std::ios::binary);
                char prefix[8192];
                in.read(prefix, sizeof(prefix));
                require(in.good() || in.eof(), "cannot read prefix");
                if (memchr(prefix, 0, in.gcount())) {
                    auto skipped = run(cli(false, entry.path().string()));
                    for (const auto &row : skipped) {
                        require(row == Json{{"files", 0}, {"lines", 0}, {"code", 0},
                                            {"comments", 0}, {"blanks", 0}}, "binary counted");
                    }
                    require(skipped.contains("Total"), "no binary summary");
                    args.insert(args.end(), {"--exclude", entry.path().string()});
                    ++excluded;
                }
            }
            require(excluded == 8, "wrong binary fixture count");
        }
        auto expected = summary(run(args), true);
        auto actual = run(cli(false, tree));
        require(actual == expected, std::string(tree) + " summary mismatch\n" + actual.dump() +
                "\n" + expected.dump());
        if (std::string(tree) == "full") {
            for (bool peer : {false, true}) {
                Process child(server(peer), true);
                for (int i = 0; i < 2; ++i) {
                    Reply r;
                    child.read(r);
                    require(Json::parse(r.bytes) == expected, "warm summary mismatch");
                }
                child.finish();
            }
        }
        std::cout << tree << ' ' << digest(expected) << ' ' << expected.dump() << '\n';
    }
    for (bool peer : {false, true}) {
        FILE *err = tmpfile();
        require(err, "cannot capture stderr");
        Reply r;
        Process(cli(peer, "missing"), false, fileno(err)).read(r, true);
        rewind(err);
        require(fgetc(err) != EOF, "missing diagnostic");
        fclose(err);
    }
    std::cout << "missing exit=1 stdout=empty stderr=present\n";
}

static void toggle(int ctl, int ack, const std::string &command) {
    if (ctl < 0) return;
    require(write(ctl, command.data(), command.size()) == ssize_t(command.size()), "perf write");
    char buf[5];
    for (size_t got = 0; got < sizeof(buf);) {
        ssize_t n = read(ack, buf + got, sizeof(buf) - got);
        if (n < 0 && errno == EINTR) continue;
        require(n > 0, "missing perf acknowledgement");
        got += n;
    }
    require(!memcmp(buf, "ack\n", 5), "bad perf acknowledgement");
}

struct Engine {
    bool peer;
    std::unique_ptr<Process> child;
    std::vector<Reply> replies;

    Engine(bool is_peer, bool warm, size_t n) : peer(is_peer), replies(n) {
        if (warm) child = std::make_unique<Process>(server(peer), true);
        for (auto &r : replies) r.bytes.reserve(warm ? 2048 : 16384);
    }

    void trial(Reply &reply) {
        if (child) child->read(reply);
        else Process(cli(peer, "small"), false).read(reply);
    }

    void verify(const Reply &reply, const Json &expected) const {
        auto rows = Json::parse(reply.bytes);
        if (!child && peer) rows = summary(rows);
        require(rows == expected, "wrong timed summary");
    }

    void report(const Json &expected) {
        if (child) child->finish();
        std::vector<uint64_t> times;
        for (auto &r : replies) {
            verify(r, expected);
            times.push_back(r.ns);
        }
        std::sort(times.begin(), times.end());
        auto n = times.size();
        std::cout << Json{{"case", child ? "scan" : "startup"}, {"engine", peer ? "tokei" : "hirsel"},
                          {"units", n}, {"files", expected.at("Total").at("files")},
                          {"out_sha256", digest(expected)}, {"median_ns", times[n / 2]},
                          {"p95_ns", times[(n * 95 + 99) / 100 - 1]}} << '\n';
    }
};

int main(int argc, char **argv) try {
    if (argc == 2 && std::string(argv[1]) == "oracle") {
        checked(chdir("inputs"));
        oracle();
        return 0;
    }
    require((argc == 5 || argc == 8) && std::string(argv[1]) == "bench",
            "driver bench SETUP hirsel|tokei|ab startup|scan [--perf-fifo CTL ACK]");
    std::string mode(argv[3]), row(argv[4]);
    bool warm = row == "scan";
    require(warm || row == "startup", "unknown row");
    int ctl = -1, ack = -1;
    if (argc == 8 && access(argv[6], F_OK) == 0) {
        require(std::string(argv[5]) == "--perf-fifo", "bad perf arguments");
        ctl = checked(open(argv[6], O_WRONLY | O_CLOEXEC));
        ack = checked(open(argv[7], O_RDONLY | O_CLOEXEC));
    }
    checked(chdir(argv[2]));
    checked(chdir("inputs"));
    auto expected = run(cli(false, warm ? "full" : "small"));
    size_t n = warm ? 31 : 201;
    std::vector<Engine> engines;
    if (mode == "hirsel" || mode == "ab") engines.emplace_back(false, warm, n);
    if (mode == "tokei" || mode == "ab") engines.emplace_back(true, warm, n);
    require(!engines.empty(), "unknown engine");
    for (auto &e : engines) {
        Reply init;
        e.trial(init);
        e.verify(init, expected);
    }
    toggle(ctl, ack, "enable\n");
    for (size_t i = 0; i < n; ++i)
        for (auto &e : engines) e.trial(e.replies[i]);
    toggle(ctl, ack, "disable\n");
    for (auto &e : engines) e.report(expected);
    return 0;
} catch (const std::exception &e) {
    std::cerr << e.what() << '\n';
    return 1;
}
