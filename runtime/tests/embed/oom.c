#define _GNU_SOURCE
#include "hirsel_embed.h"
#include "fixture.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <unistd.h>

static uint8_t reason[128], fp[32];
static hirsel_buffer report = {reason, sizeof reason, 0};
static hirsel_embed_inputs inputs = {.size = sizeof inputs, .abi = HIRSEL_EMBED_ABI};
static hirsel_embed_config cfg = {.size = sizeof cfg, .abi = HIRSEL_EMBED_ABI,
    .manifest_fp = {fp, sizeof fp}, .n_place = PLACE_BYTES, .client_bytes = FRAME + 64,
    .start_timeout_ms = 5000, .inputs = &inputs};

static void refuse(hirsel_status expected) {
    unsigned before = launches;
    hirsel_runtime rt = {99};
    hirsel_status actual = hirsel_embed_v4_start(&cfg, &rt, &report);
    if (actual != expected) fprintf(stderr, "expected %d, got %d (%.*s)\n", expected, actual, (int)report.len, reason);
    assert(actual == expected);
    assert(!rt.generation && launches == before);
    assert_idle();
}

static void memory(void) {
    install_image(ARGS, fp);
    uint8_t arg[4097];
    memset(arg, 'x', sizeof arg);
    hirsel_bytes view = {arg, sizeof arg};
    inputs.argv = &view;
    inputs.argc = 1;

    // Leave space for fingerprint validation and small binding tables, but
    // deny the runtime's 1 MiB provider mapping, including raw mmap syscalls.
    FILE *statm = fopen("/proc/self/statm", "r");
    unsigned long pages;
    assert(statm && fscanf(statm, "%lu", &pages) == 1 && !fclose(statm));
    struct rlimit original;
    assert(!getrlimit(RLIMIT_AS, &original));
    struct rlimit cap = original;
    cap.rlim_cur = pages * sysconf(_SC_PAGESIZE) + 131072;
    assert(cap.rlim_cur < original.rlim_cur && !setrlimit(RLIMIT_AS, &cap));
    refuse(HIRSEL_HOST_MEMORY);
    assert(!setrlimit(RLIMIT_AS, &original));
    hirsel_runtime rt;
    assert(!hirsel_embed_v4_start(&cfg, &rt, &report));
    memset(arg, 0, sizeof arg);
    cap.rlim_cur = 0;
    assert(!setrlimit(RLIMIT_AS, &cap));
    hirsel_session s = {1, 1};
    uint64_t max = 1;
    assert(hirsel_embed_v4_dial(rt, (hirsel_bytes){0}, &max, &s) == HIRSEL_HOST_MEMORY);
    assert(!max && !s.generation && !s.session && !opens);
    assert(!setrlimit(RLIMIT_AS, &original));
    assert(!hirsel_embed_v4_dial(rt, (hirsel_bytes){0}, &max, &s) && max == FRAME);
    uint8_t payload[4083], copy[sizeof payload];
    memset(payload, 0xab, sizeof payload);
    hirsel_buffer out = {copy, sizeof copy, 0};
    allocate_send = 1;
    assert(!setrlimit(RLIMIT_AS, &cap));
    assert(hirsel_embed_v4_send(s, (hirsel_bytes){payload, sizeof payload}) == HIRSEL_HOST_MEMORY);
    assert(last_sequence == 1 && send_attempts == 1);
    assert(hirsel_embed_v4_recv(s, &out) == HIRSEL_AGAIN && !out.len);
    assert(!setrlimit(RLIMIT_AS, &original));
    assert(!hirsel_embed_v4_send(s, (hirsel_bytes){payload, sizeof payload}));
    assert(last_sequence == 1 && send_attempts == 2);
    out.cap--;
    assert(hirsel_embed_v4_recv(s, &out) == HIRSEL_TOO_SMALL && out.len == sizeof payload);
    out.cap++;
    assert(!hirsel_embed_v4_recv(s, &out) && out.len == sizeof payload);
    assert(hirsel_embed_v4_recv(s, &out) == HIRSEL_AGAIN && !out.len);
    assert(!hirsel_embed_v4_hangup(s));
    assert(!hirsel_embed_v4_stop(rt, &report));
    assert(hirsel_embed_v4_send(s, (hirsel_bytes){0}) == HIRSEL_STOPPED);
    assert(!memcmp(copy, payload, sizeof copy));
    assert_idle();
    inputs.argv = NULL;
    inputs.argc = 0;
}

static void pinned(int root, const char *path) {
    int fd = openat(root, path, O_RDONLY | O_NOFOLLOW);
    char bytes[16];
    assert(fd >= 0 && read(fd, bytes, sizeof bytes) == 11 && !memcmp(bytes, "pinned-root", 11));
    assert(!close(fd));
}

static hirsel_bytes text(const char *s) {
    return (hirsel_bytes){(const uint8_t *)s, strlen(s)};
}

static void directories(void) {
    install_image(DIRECTORIES, fp);
    char scratch[] = "/tmp/hirsel-embed-XXXXXX";
    assert(mkdtemp(scratch));
    int root = open(scratch, O_DIRECTORY | O_RDONLY);
    assert(root >= 0 && !mkdirat(root, "store", 0700) && !mkdirat(root, "data", 0700));
    int store = openat(root, "store", O_DIRECTORY | O_RDONLY);
    int data = openat(root, "data", O_DIRECTORY | O_RDONLY);
    int file = openat(data, "state.bin", O_WRONLY | O_CREAT | O_EXCL, 0600);
    assert(store >= 0 && data >= 0 && file >= 0);
    assert(write(file, "pinned-root", 11) == 11 && !close(file));
    hirsel_dir_handle dirs[] = {{text("store"), store, 2}, {text("data"), data, 1}};
    inputs.dirs = dirs;
    inputs.dirc = 2;
    assert(!setenv("HOME", "/nonexistent", 1) && !setenv("XDG_CACHE_HOME", "/nonexistent", 1));
    assert(!setenv("EMBED_TEST", "not-a-grant", 1));
    cfg.grants = text("Dir=relative");
    refuse(HIRSEL_REFUSED);
    char grant[PATH_MAX];
    const char *invalid[] = {"env:EMBED_TEST", "file:relative"};
    for (int i = 0; i < 2; ++i) {
        char cache[] = "cache0";
        cache[5] += i;
        assert(!mkdirat(root, cache, 0700));
        int n = snprintf(grant, sizeof grant, "Dir=%s/%s", scratch, cache);
        assert(n > 0 && (size_t)n < sizeof grant);
        cfg.grants = text(grant);
        cfg.dir_bases = text("cache=relative");
        refuse(HIRSEL_REFUSED);
        cfg.dir_bases = text("cache=/tmp\ndata=/tmp");
        int extra = snprintf(grant + n, sizeof grant - n, "\nSecret:api_key=%s verify", invalid[i]);
        assert(extra > 0 && (size_t)extra < sizeof grant - n);
        cfg.grants = text(grant);
        refuse(HIRSEL_REFUSED);
        grant[n] = 0;
        cfg.grants = text(grant);
        dirs[1].fd = store;
        refuse(HIRSEL_REFUSED);
        dirs[1].fd = data;
        cfg.n_place = 1;
        refuse(HIRSEL_TOO_LARGE);
        cfg.n_place = 64;
        refuse(HIRSEL_REFUSED);
        assert(report.len > 32 && !memcmp(reason, "PlaceCapacity(Room { requested: ", 32));
        cfg.n_place = PLACE_BYTES;
        hirsel_runtime rt;
        assert(!hirsel_embed_v4_start(&cfg, &rt, &report));
        assert(!hirsel_embed_v4_stop(rt, &report));
        assert_idle();
        int dir = openat(root, cache, O_DIRECTORY | O_RDONLY);
        assert(dir >= 0);
        assert(faccessat(dir, "state.bin", F_OK, 0) == -1 && errno == ENOENT);
        assert(faccessat(data, "tmp.bin", F_OK, 0) == -1 && errno == ENOENT);
        pinned(data, "state.bin");
        pinned(dir, "tmp.bin");
        assert(!unlinkat(dir, "tmp.bin", 0) && !close(dir) && !unlinkat(root, cache, AT_REMOVEDIR));
    }
    assert(!unlinkat(data, "state.bin", 0) && !close(data) && !close(store));
    assert(!unlinkat(root, "data", AT_REMOVEDIR) && !unlinkat(root, "store", AT_REMOVEDIR));
    assert(!close(root) && !rmdir(scratch));
}

static void guest_memory(void) {
    install_image(ECHO, fp);
    cfg.inputs = NULL;
    struct rlimit original;
    assert(!getrlimit(RLIMIT_AS, &original));
    const size_t sizes[] = {224, 225, 4096, 16384};
    for (size_t i = 0; i < sizeof sizes / sizeof sizes[0]; ++i) {
        guest_bytes = sizes[i];
        hirsel_runtime rt = {99};
        assert(hirsel_embed_v4_start(&cfg, &rt, &report) == HIRSEL_REFUSED);
        assert(!setrlimit(RLIMIT_AS, &original));
        assert(!rt.generation && report.len == 10 && !memcmp(reason, "HostMemory", 10));
        assert_idle();
        guest_bytes = 0;
        assert(!hirsel_embed_v4_start(&cfg, &rt, &report));
        uint64_t max, seq;
        uint32_t flags;
        hirsel_session session;
        assert(!hirsel_embed_v4_dial(rt, (hirsel_bytes){0}, &max, &session));
        guest_bytes = sizes[i];
        assert(hirsel_embed_v4_send(session, text("request")) == HIRSEL_ENDED);
        assert(!setrlimit(RLIMIT_AS, &original));
        guest_bytes = 0;
        assert(hirsel_embed_v4_wait(session, HIRSEL_READY_RECV, 1, 0, &seq, &flags) == HIRSEL_ENDED);
        assert(seq > 1 && (flags & HIRSEL_READY_END) && !(flags & HIRSEL_READY_SEND));
        assert(hirsel_embed_v4_send(session, text("retry")) == HIRSEL_ENDED);
        const uint8_t end[] = {HIRSEL_END_RUN_STOP, 0, 0, 0, 0, 0, 0, 0,
            'H', 'o', 's', 't', 'M', 'e', 'm', 'o', 'r', 'y'};
        hirsel_buffer short_end = {reason, sizeof end - 1, 0};
        assert(hirsel_embed_v4_stop(rt, &short_end) == HIRSEL_TOO_SMALL && short_end.len == sizeof end);
        assert(hirsel_embed_v4_recv(session, &report) == HIRSEL_ENDED);
        assert(report.len == sizeof end && !memcmp(reason, end, sizeof end));
        memset(reason, 0, sizeof reason);
        assert(!hirsel_embed_v4_stop(rt, &report));
        assert(report.len == sizeof end && !memcmp(reason, end, sizeof end));
        assert_idle();
        assert(!hirsel_embed_v4_start(&cfg, &rt, &report));
        assert(!hirsel_embed_v4_stop(rt, &report));
        assert_idle();
    }
    cfg.inputs = &inputs;
}

int main(void) {
    memory();
    guest_memory();
    directories();
    puts("embed allocation refusal, retry and directory isolation passed");
}
