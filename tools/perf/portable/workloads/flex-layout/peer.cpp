#include <yoga/Yoga.h>
#include <openssl/sha.h>
#include <vector>
#include <cmath>

#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

static int perf_fifo_ready(const char *ctl, const char *ack) {
    struct stat st;
    return ctl && ack && stat(ctl, &st) == 0 && stat(ack, &st) == 0;
}

static int perf_toggle(const char *ctl, const char *ack, const char *cmd) {
    int wfd = open(ctl, O_WRONLY);
    if (wfd < 0) return -1;
    size_t len = strlen(cmd);
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(wfd, cmd + off, len - off);
        if (n <= 0) { close(wfd); return -1; }
        off += (size_t)n;
    }
    if (close(wfd) != 0) return -1;

    int rfd = open(ack, O_RDONLY);
    if (rfd < 0) return -1;
    unsigned char buf[5];
    size_t got = 0;
    while (got < 5) {
        ssize_t n = read(rfd, buf + got, 5 - got);
        if (n <= 0) { close(rfd); return -1; }
        got += (size_t)n;
    }
    if (close(rfd) != 0) return -1;
    if (memcmp(buf, "ack\n\0", 5) != 0) return -1;
    return 0;
}

static uint64_t now(void)
{
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) exit(1);
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

using Bytes = std::vector<unsigned char>;
using Nodes = std::vector<YGNodeRef>;

static YGNodeRef add(Nodes& nodes, YGNodeRef parent, float w, float h) {
    auto node = YGNodeNew();
    if (parent) YGNodeInsertChild(parent, node, YGNodeGetChildCount(parent));
    nodes.push_back(node);
    if (w >= 0) YGNodeStyleSetWidth(node, w);
    if (h >= 0) YGNodeStyleSetHeight(node, h);
    return node;
}

static void row(Nodes& nodes, YGNodeRef parent, const Bytes& p, int depth) {
    auto node = add(nodes, parent, -1, parent ? p[6] : -1);
    YGNodeStyleSetFlexDirection(node, YGFlexDirectionRow);
    YGNodeStyleSetFlexWrap(node, YGWrapWrap);
    YGNodeStyleSetGap(node, YGGutterAll, p[1]);
    if (parent) {
        YGNodeStyleSetFlexBasis(node, 0);
        YGNodeStyleSetFlexGrow(node, 1);
    } else {
        YGNodeStyleSetWidthPercent(node, 100);
    }
    add(nodes, node, p[2], p[5]);
    if (depth > 1) row(nodes, node, p, depth-1);
    else YGNodeStyleSetFlexShrink(add(nodes, node, p[3], p[5]), 1);
    add(nodes, node, p[4], p[5]);
}

static void solve(Nodes& tree, float width) {
    YGNodeCalculateLayout(tree[0], width, YGUndefined, YGDirectionLTR);
    if (YGNodeLayoutGetWidth(tree[0]) != width) exit(1);
}

static void snapshot(const Nodes& nodes, Bytes& bytes) {
    for (auto node : nodes) {
        for (auto value : {YGNodeLayoutGetLeft(node), YGNodeLayoutGetTop(node),
                           YGNodeLayoutGetWidth(node), YGNodeLayoutGetHeight(node)}) {
            if (!(value >= 0 && value <= 65535 && value == std::floor(value))) exit(1);
            bytes.push_back(static_cast<uint16_t>(value) & 255);
            bytes.push_back(static_cast<uint16_t>(value) >> 8);
        }
    }
}

int main(int argc, char** argv) {
    if (argc != 4 && argc != 6) return 2;
    auto file = fopen(argv[1], "rb");
    Bytes p(9);
    if (!file || fread(p.data(), 1, p.size(), file) != p.size() || fgetc(file) != EOF) return 2;
    fclose(file);
    const bool full = !strcmp(argv[2], "full");
    const auto rounds = strtoul(argv[3], nullptr, 10);
    if (!full && strcmp(argv[2], "resize")) return 2;
    if ((p[0] != 8 && p[0] != 64) || !rounds || rounds > (full ? 2048 : 1000000)) return 2;
    const auto side = (p[0]-1) * (p[2]+2*p[1]+p[4]);
    const float widths[] = {float(side+p[7]), float(side+p[8])};
    std::vector<Nodes> trees(full ? rounds : 1);
    for (auto& tree : trees) row(tree, nullptr, p, p[0]);
    if (!full) solve(trees[0], widths[1]);
    Bytes result;
    const bool verify = rounds == 2;
    const bool fifo = argc == 6 && perf_fifo_ready(argv[4], argv[5]);
    if (fifo && perf_toggle(argv[4], argv[5], "enable\n")) return 1;
    auto start = now();
    for (size_t i = 0; i < rounds; ++i) {
        auto& tree = trees[full ? i : 0];
        solve(tree, widths[i & 1]);
        if (verify) snapshot(tree, result);
    }
    auto elapsed = now() - start;
    if (fifo && perf_toggle(argv[4], argv[5], "disable\n")) return 1;
    if (verify) {
        for (auto b : result) printf("%02x", b);
        puts("");
    } else {
        for (auto& tree : trees) snapshot(tree, result);
        unsigned char digest[SHA256_DIGEST_LENGTH];
        SHA256(result.data(), result.size(), digest);
        printf("{\"trees\":%lu,\"sha256\":\"", rounds);
        for (auto b : digest) printf("%02x", b);
        printf("\",\"kernel_ns\":%llu}\n", (unsigned long long)elapsed);
    }
    for (auto& tree : trees) YGNodeFreeRecursive(tree[0]);
}
