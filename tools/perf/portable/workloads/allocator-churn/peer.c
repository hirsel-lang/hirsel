// The twin of hirsel/main.hirsel over mimalloc.
//   peer TRACE CAP malloc|calloc TOUCH check OBSERVED
//   peer TRACE CAP malloc|calloc TOUCH time [CTL ACK]
#include <fcntl.h>
#include <mimalloc.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

static const uint32_t sizes[8] = {0, 1, 7, 16, 64, 256, 4096, 65536};

struct block { uint8_t *data; uint64_t size; };

struct seen { uint64_t bytes; uint32_t live, size; uint64_t digest; };

static void require(int ok, const char *what) {
    if (ok) return;
    fprintf(stderr, "%s\n", what);
    exit(1);
}

static void toggle(const char *ctl, const char *ack, const char *command) {
    char got[5];
    int out = open(ctl, O_WRONLY), in = open(ack, O_RDONLY);
    ssize_t n = strlen(command);
    require(out >= 0 && in >= 0 && write(out, command, n) == n, "perf.ctl");
    for (size_t at = 0; at < 5; at += n) require((n = read(in, got + at, 5 - at)) > 0, "perf.ack");
    require(!memcmp(got, "ack\n", 5), "perf.ack");
    close(out);
    close(in);
}

static inline uint64_t least(uint64_t a, uint64_t b) { return a < b ? a : b; }

static uint64_t digest(const struct block *b, uint64_t touch) {
    uint64_t n = least(b->size, touch), h = n, w;
    for (uint64_t at = 0; at < n; at += 8) {
        w = 0;
        memcpy(&w, b->data + at, least(8, n - at));
        h ^= w;
        h = (h << 29 | h >> 35) * 0x9e3779b97f4a7c15;
    }
    return h;
}

static inline uint64_t apply(struct block *b, uint32_t op, uint64_t i, int zeroed, uint64_t touch) {
    uint32_t kind = op & 3;
    uint64_t size = sizes[op >> 2 & 7], from = 0;
    if (kind == 2) {
        mi_free(b->data);
        *b = (struct block){0};
        return 0;
    }
    if (kind == 0) {
        b->data = zeroed ? mi_calloc(1, size) : mi_malloc(size);
    } else {
        from = least(b->size, touch);
        b->data = mi_realloc(b->data, size);
    }
    if (!b->data) abort();
    b->size = size;
    uint64_t to = least(size, touch);
    if (to > from) memset(b->data + from, 1 + i % 255, to - from);
    return size;
}

int main(int argc, char **argv) {
    require(argc >= 6, "TRACE CAP malloc|calloc TOUCH check|time ...");
    uint64_t cap = strtoull(argv[2], 0, 10), touch = strtoull(argv[4], 0, 10);
    int zeroed = !strcmp(argv[3], "calloc"), check = !strcmp(argv[5], "check");
    int fd = open(argv[1], O_RDONLY);
    struct stat st;
    require(fd >= 0 && !fstat(fd, &st) && cap, "trace");
    uint64_t ops = st.st_size / 4, held = 0, bytes = 0;
    uint32_t *trace = malloc(st.st_size);
    struct block *blocks = calloc(cap, sizeof *blocks);
    require(trace && blocks, "memory");
    for (uint64_t at = 0; at < (uint64_t)st.st_size;) {
        ssize_t n = read(fd, (char *)trace + at, st.st_size - at);
        require(n > 0, "read");
        at += n;
    }
    memset(blocks, 0, cap * sizeof *blocks);
    for (uint64_t i = 0; i < ops; i++) require(trace[i] >> 5 < cap && (trace[i] & 3) < 3, "op");
    struct timespec a = {0}, b = {0};
    if (check) {
        require(argc == 7, "OBSERVED");
        FILE *out = fopen(argv[6], "wb");
        require(out != 0, "OBSERVED");
        for (uint64_t i = 0; i < ops; i++) {
            struct block *at = &blocks[trace[i] >> 5];
            uint32_t kind = trace[i] & 3;
            struct seen seen = {.size = at->size, .digest = kind == 2 ? digest(at, touch) : 0};
            require((at->data != 0) == (kind != 0), "slot");
            bytes -= at->size;
            bytes += apply(at, trace[i], i, zeroed, touch);
            held += (kind == 0) - (uint64_t)(kind == 2);
            if (kind != 2) {
                require(mi_usable_size(at->data) >= at->size, "usable size");
                seen.size = at->size;
                seen.digest = digest(at, touch);
            }
            seen.bytes = bytes;
            seen.live = held;
            require(fwrite(&seen, 24, 1, out) == 1, "write");
        }
        require(!fclose(out), "write");
    } else {
        int counted = argc == 8 && !access(argv[6], F_OK);
        if (counted) toggle(argv[6], argv[7], "enable\n");
        clock_gettime(CLOCK_MONOTONIC, &a);
        for (uint64_t i = 0; i < ops; i++)
            apply(&blocks[trace[i] >> 5], trace[i], i, zeroed, touch);
        clock_gettime(CLOCK_MONOTONIC, &b);
        if (counted) toggle(argv[6], argv[7], "disable\n");
    }
    uint64_t all = 0;
    held = bytes = 0;
    for (uint64_t i = 0; i < cap; i++) {
        if (!blocks[i].data) continue;
        held++;
        bytes += blocks[i].size;
        all = (all ^ digest(&blocks[i], touch)) * 0x100000001b3 + i;
    }
    printf("{\"ops\":%lu,\"live\":%lu,\"bytes\":%lu,\"digest\":\"%lu\",\"kernel_ns\":%lu}\n", ops, held,
           bytes, all, (b.tv_sec - a.tv_sec) * 1000000000 + b.tv_nsec - a.tv_nsec);
}
