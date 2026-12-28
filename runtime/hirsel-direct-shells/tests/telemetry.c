#define _GNU_SOURCE
#include <assert.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern bool hirsel_core_observers_install(const void *);

static unsigned calls;
static const Word large = UINT64_C(0x100000005);
static const uint8_t event[] = {7, 0, 9};
static uint8_t output[5];

static void emit(uint32_t name, Word data, Word len, Word time) {
    assert(calls++ == 0 && name == UINT32_MAX && time);
    assert(data == (Word)event && len == sizeof event);
}

static void open_span(Word span, Word time) {
    assert(calls++ == 1 && span == 0 && time);
}

static void close_span(Word span, uint32_t name, Word data, Word len, Word time) {
    assert(calls++ == 2 && span == large && name == 13 && time);
    assert(data == (Word)(event + 1) && len == 2);
}

static void add(uint32_t cell, Word n) {
    assert(calls++ == 3 && cell == 31 && n == large);
}

static Word drain(Word region, Word at, Word data, Word cap) {
    assert(calls++ == 4 && region == large && at == 17);
    assert(data == (Word)output && cap == sizeof output);
    memcpy((void *)data, event, sizeof event);
    return sizeof event;
}

static Word cell(Word region, Word at, Word id) {
    assert(calls++ == 5 && region == 77 && at == 4 && id == large);
    return large + 1;
}

static Word invoke(uint8_t mode, Word handle, const Word *args, Word error) {
    Outcome r = hirsel_core_host_io(0, 235, handle, (Word)args, mode, 11);
    assert(!r.status && !r.kind && !r.written && r.error == error);
    if (error) assert(!r.value);
    return r.value;
}

#ifdef __linux__
extern uint8_t hirsel_core_os_run(Word *, Word, uint8_t (*)(Word, Word, Word));
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern void hirsel_core_telemetry_emit(uint32_t, Word, Word);

enum { slots = 4096, stride = 272, writers = 8, rounds = 4096, total = writers * rounds };
static const char key[] = "HIRSEL_DEV_TELEMETRY";
static Word *ring;
static pthread_barrier_t ready;

static void *publish(void *arg) {
    pthread_barrier_wait(&ready);
    for (Word i = 0; i < rounds; i++) {
        uint32_t id = (Word)arg * rounds + i;
        uint32_t body[60];
        for (unsigned j = 0; j < 60; j++) body[j] = id ^ (j * 0x9e3779b9u);
        hirsel_core_telemetry_emit(id, (Word)body, sizeof body);
    }
    return NULL;
}

static void exited(pid_t pid, int expected) {
    int status;
    assert(pid > 0 && waitpid(pid, &status, 0) == pid);
    assert(WIFEXITED(status) && WEXITSTATUS(status) == expected);
}

static uint8_t guest(Word ctx, Word cfg, Word out) {
    (void)out;
    assert(hirsel_core_entry_grant(cfg, 19, 0) == 20);
    Word name[] = {(Word)key, sizeof key - 1};
    Outcome env = hirsel_core_host_io(ctx, 185, 8, (Word)name, 0, 0);
    assert(!env.status && env.error == 1 && !env.value && !getenv(key));
    pid_t pid = fork();
    if (!pid) _exit(getenv(key) != NULL);
    exited(pid, 0);

    const uint8_t bytes[] = {1, 2, 3};
    static const uint8_t expected[] = {
        1, 0, 0, 0, 0, 0, 0, 0,   0, 0, 0, 0, 0, 0, 0, 0,
        1, 0, 3, 0, 4, 3, 2, 1,   0, 0, 0, 0, 0, 0, 0, 0,
        1, 2, 3, 0, 0, 0, 0, 0,
    };
    ring[4] = UINT64_MAX;
    assert(!invoke(1, 0, (Word[]){1}, 0));
    assert(!invoke(2, 0, (Word[]){1, 4, 0, 0}, 0));
    assert(!invoke(3, 0, (Word[]){1, 2}, 0));
    assert(!invoke(4, 0, (Word[]){0, 0, (Word)output, sizeof output}, 0));
    assert(!invoke(5, 0, (Word[]){0, 0, 1}, 0));
    assert(!invoke(0, 0, (Word[]){0x01020304, (Word)bytes, sizeof bytes}, 0));
    assert(ring[3] && !memcmp(ring, expected, 24) && !memcmp(ring + 4, expected + 32, 8));

    // A stalled writer and a writer a lap ahead both keep their slots.
    Word *busy = ring + stride / 8, *newer = ring + 2 * stride / 8;
    *busy = UINT64_MAX;
    *newer = slots + 3;
    hirsel_core_telemetry_emit(1, 0, 0);
    hirsel_core_telemetry_emit(2, 0, 0);
    assert(*busy == UINT64_MAX && *newer == slots + 3 && !busy[2] && !newer[2]);
    *busy = *newer = 0;

    pthread_t threads[writers];
    assert(!pthread_barrier_init(&ready, NULL, writers));
    for (Word i = 0; i < writers; i++) assert(!pthread_create(&threads[i], NULL, publish, (void *)i));
    for (Word i = 0; i < writers; i++) assert(!pthread_join(threads[i], NULL));
    assert(!pthread_barrier_destroy(&ready));
    hirsel_core_telemetry_emit(7, 0, 0);
    return 0;
}

static void launch(pid_t parent, const char *path, int expected) {
    pid_t pid = fork();
    if (!pid) {
        char spec[160];
        assert(snprintf(spec, sizeof spec, "%ld:%s", (long)parent, path) < (int)sizeof spec);
        assert(!setenv(key, spec, 1));
        Word params[][2] = {{19, 0}, {7, 0}};
        Word input[64] = {1048576, [5] = (1UL << 19) | (1UL << 7), [7] = (Word)params,
                          [8] = 2, [19] = (Word)key, [20] = sizeof key - 1};
        _exit(hirsel_core_os_run(input, 0, guest));
    }
    exited(pid, expected);
}

static void dev_telemetry(void) {
    char path[] = "/tmp/hirsel-telemetry-XXXXXX", link[64];
    int fd = mkstemp(path);
    assert(fd >= 0 && !fchmod(fd, 0600) && !ftruncate(fd, slots * stride - 1));
    launch(getpid(), path, 103);
    assert(!ftruncate(fd, slots * stride));
    launch(getpid() + 1, path, 103);
    assert(!fchmod(fd, 0640));
    launch(getpid(), path, 103);
    assert(!fchmod(fd, 0600));
    snprintf(link, sizeof link, "%s.link", path);
    assert(!symlink(path, link));
    launch(getpid(), link, 103);
    assert(!unlink(link));
    ring = mmap(NULL, slots * stride, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    assert(ring != MAP_FAILED && !close(fd));
    launch(getpid(), path, 0);
    assert(!unlink(path));

    static bool seen[total + 4], payload[total];
    unsigned accepted = 0, missing = 0;
    for (unsigned slot = 0; slot < slots; slot++) {
        const Word *p = ring + slot * stride / 8;
        assert(p[0] && p[0] <= total + 4 && (p[0] - 1) % slots == slot);
        assert(!seen[p[0] - 1] && !p[1] && p[3]);
        seen[p[0] - 1] = true;
        accepted++;
        if (slot == 3) {
            assert(p[0] == total + 4 && p[2] == 0x700000001);
            continue;
        }
        unsigned id = p[2] >> 32;
        assert(id < total && !payload[id] && (uint32_t)p[2] == 0x00f00001);
        payload[id] = true;
        uint32_t body[60];
        memcpy(body, p + 4, sizeof body);
        for (unsigned j = 0; j < 60; j++) assert(body[j] == (id ^ (j * 0x9e3779b9u)));
    }
    for (unsigned i = 0; i < total + 4; i++) missing += !seen[i];
    assert(accepted == slots && accepted + missing == total + 4);
    assert(!munmap(ring, slots * stride));
    printf("Dev telemetry: %u accepted, %u missing, %u emitted\n", accepted, missing, total + 4);
}
#endif

int main(void) {
#ifdef __linux__
    dev_telemetry();
#endif
    static const Word sink[10] = {(Word)emit, (Word)open_span, (Word)close_span,
                                 (Word)add, (Word)drain, (Word)cell};
    Word args[][4] = {
        {UINT32_MAX, (Word)event, sizeof event},
        {0},
        {large, 13, (Word)(event + 1), 2},
        {31, large},
        {large, 17, (Word)output, sizeof output},
        {77, 4, large},
    };
    for (uint8_t mode = 0; mode < 6; ++mode) assert(!invoke(mode, 0, args[mode], 0));
    assert(invoke(5, 0, (Word[]){UINT64_MAX, 0, 1}, 0));
    assert(hirsel_core_observers_install(sink));
    for (uint8_t mode = 0; mode < 6; ++mode) {
        invoke(mode, 1, args[mode], 1);
        invoke(mode, 0, NULL, 1);
    }
    invoke(6, 0, args[0], 1);
    invoke(255, 0, args[0], 1);
    invoke(0, 0, (Word[]){large, (Word)event, 1}, 1);
    invoke(2, 0, (Word[]){1, large, (Word)event, 1}, 1);
    invoke(3, 0, (Word[]){large, 1}, 1);
    invoke(0, 0, (Word[]){1, 0, 1}, 1);
    invoke(2, 0, (Word[]){1, 1, 0, 1}, 1);
    invoke(4, 0, (Word[]){1, 1, 0, 1}, 1);
    assert(!invoke(4, 0, (Word[]){1, 1, 0, 0}, 0));
    assert(!calls && !output[0]);
    for (uint8_t mode = 0; mode < 4; ++mode) assert(!invoke(mode, 0, args[mode], 0));
    assert(invoke(4, 0, args[4], 0) == sizeof event && !memcmp(output, event, sizeof event));
    assert(invoke(5, 0, args[5], 0) == large + 1 && calls == 6);
    puts("Direct telemetry: six observer operations, absent sink, clock and refusals passed");
}
