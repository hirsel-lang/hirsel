// Exercise Direct's production entry boundary. Each fault run gets an isolated
// child and a fresh report. Only the harness owns a filesystem path.
#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;

extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_host_clock(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_host_sleep_until(Word, Word, Word, Word);
extern Allocation hirsel_core_frame_admit(Word, Word, bool);
extern void hirsel_core_frame_refund(Word, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern bool hirsel_core_observers_install(const void *);

typedef struct { char *data; Word len, cap; } Buffer;
extern Outcome hirsel_core_provide_dir(Word, Word, Word);
extern Outcome hirsel_core_provide_clock(Word, Word, Word, Word);
extern Outcome hirsel_core_host_op(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
extern Outcome hirsel_core_port_reply(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);
extern Outcome hirsel_core_port_fill(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_call_word(Word, Word, Word, Word);

static char path[] = "sim-controls-XXXXXX";
static unsigned requested;
static bool admission;

static uint8_t fault(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    for (unsigned i = 1; i <= 3; ++i) {
        if (admission) {
            Allocation a = hirsel_core_frame_admit(ctx, i * 8, false);
            assert(!a.ptr == (i == requested));
            if (a.ptr) hirsel_core_frame_refund(ctx, i * 8);
            else assert(a.requested == i * 8);
        } else {
            Word buf[] = {(Word)&"ABC"[i - 1], 1, 1};
            Outcome r = hirsel_core_host_io(ctx, 12, 5, (Word)buf, 0, 40 + i);
            assert(!r.status && r.error == (i == requested ? 0x500000005ULL : 0));
            assert(r.written == (i == requested ? 0 : 1));
        }
    }
    return 0;
}

static size_t report(void *raw, size_t cap) {
    FILE *f = fopen(path, "rb");
    assert(f);
    size_t n = fread(raw, 1, cap, f);
    assert(n && n < cap && feof(f) && !fclose(f) && !unlink(path));
    return n;
}

static void sweep(bool frames) {
    Word baseline[16];
    size_t width = frames ? 4 : 2;
    for (unsigned ordinal = 0; ordinal <= 4; ++ordinal) {
        int fds[2];
        assert(!pipe(fds));
        pid_t child = fork();
        assert(child >= 0);
        if (!child) {
            close(fds[0]);
            admission = frames;
            requested = ordinal;
            char number[] = {(char)('0' + ordinal), 0};
            assert(!setenv(frames ? "HIRSEL_TEST_ADMISSION_REPORT_V1" : "HIRSEL_TEST_IO_REPORT_V1", path, 1));
            assert(!setenv(frames ? "HIRSEL_TEST_ADMISSION_ORDINAL_V1" : "HIRSEL_TEST_IO_ORDINAL_V1", number, 1));
            Word params[] = {4, 0};
            Word input[48] = {[0]=65536, [5]=16, [6]=fds[1], [7]=(Word)params, [8]=1};
            _exit(hirsel_core_os_run(input, 0, fault));
        }
        close(fds[1]);
        int status;
        assert(waitpid(child, &status, 0) == child && WIFEXITED(status));
        assert(WEXITSTATUS(status) == (ordinal == 4 ? 103 : 0));
        char seen[4] = {0};
        const char *expected[] = {"ABC", "BC", "AC", "AB", "ABC"};
        assert(read(fds[0], seen, sizeof seen) >= 0 && !close(fds[0]));
        assert(!strcmp(seen, frames ? "" : expected[ordinal]));
        Word words[17];
        size_t bytes = report(words, sizeof words);
        bool fired = ordinal > 0 && ordinal <= 3;
        size_t rows = fired ? ordinal : 3;
        assert(bytes == (4 + width * rows) * sizeof(Word));
        assert(words[0] == 65536 && !words[1] && !words[2] && words[3] == fired);
        if (!ordinal) memcpy(baseline, words, bytes);
        assert(!memcmp(words + 4, baseline + 4, width * rows * sizeof(Word)));
        for (size_t i = 0; i < rows; ++i) {
            Word *row = words + 4 + width * i;
            if (frames) assert(row[0] == 1 && !row[1] && row[2] == 8 * (i + 1) && row[3] == 65536 - 288);
            else assert(row[0] == 12 && row[1] == 41 + i);
        }
    }
}

static Word order, opened, emitted, closed;
static void emit(uint32_t name, Word data, Word len, Word stamp) {
    assert(name == 7 && len == 1 && *(const char *)data == 'x');
    emitted = stamp;
}
static void begin(Word span, Word stamp) {
    assert(span == 9);
    opened = stamp;
}
static void end(Word span, uint32_t name, Word data, Word len, Word stamp) {
    assert(span == 9 && name == 7 && !data && !len);
    closed = stamp;
}
static void unused(void) { abort(); }

static uint8_t turn(Word ctx, Word *out, Word *input) {
    order = 10 * order + *input;
    *out = *input;
    Word event[] = {7, (Word)"x", 1};
    assert(!hirsel_core_host_io(ctx, 235, 0, (Word)event, 0, 0).error);
    return 0;
}

static uint8_t schedule(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    const Value word = {8, 8, 8, 0};
    Unit unit = {.bridge=turn, .layout={word, word}, .input={8}, .output={8}};
    Word a = 1, b = 2, result;
    Word span[] = {9, 7, 0, 0};
    assert(!hirsel_core_host_io(ctx, 235, 0, (Word)span, 1, 0).error);
    Spawn first = hirsel_core_spawn(ctx, 10, 4096, &a, turn, unit.layout, 1);
    UnitSpawn second = hirsel_core_spawn_unit(ctx, 10, 4096, &b, &unit, 2);
    assert(first.task && second.task);
    assert(!hirsel_core_join(ctx, first.task, &result, 3).kind && result == 1);
    assert(!hirsel_core_join(ctx, second.task, &result, 4).kind && result == 2);
    assert(!opened && emitted == hirsel_core_host_clock(ctx, 11, 3, 0, 0, 0).value);
    assert(!hirsel_core_host_sleep_until(ctx, 3, 123456789, 0).status);
    assert(!hirsel_core_host_io(ctx, 235, 0, (Word)span, 2, 0).error);
    Word stamp[] = {UINTPTR_MAX, 0, 1};
    assert(closed == 123456789 && hirsel_core_host_io(ctx, 235, 0, (Word)stamp, 5, 0).value == closed);
    return 0;
}

#define TOKEN "hsim1:0000000000000000:0000000000000007:bounded:"
static void replay(void) {
    Word params[] = {2, 0, 9, 0};
    Word input[48] = {[0]=65536, [5]=516, [7]=(Word)params, [8]=2};
    char first[4096] = {0}, again[4096] = {0};
    assert(!setenv("HIRSEL_TEST_SIM_CAPTURE", path, 1));
    // Record a seeded PCT turn first. Its sole non-greedy choice encodes
    // as [1,1,1,0,1,0] (version, skew map present, choice 0 -> 1, no skew).
    assert(!setenv("HIRSEL_TEST_SIM_SEED", "8", 1));
    assert(!setenv("HIRSEL_TEST_SIM_STRATEGY", "pct", 1));
    assert(!setenv("HIRSEL_TEST_SIM_SKEW", "off", 1));
    assert(!hirsel_core_os_run(input, 0, schedule) && order == 21 && !emitted);
    report(first, sizeof first);
    assert(strstr(first, "\"sparse_overrides\":[[0,1]],\"skew_events\":[]"));
    assert(!unsetenv("HIRSEL_TEST_SIM_SEED"));
    assert(!unsetenv("HIRSEL_TEST_SIM_STRATEGY"));
    assert(!unsetenv("HIRSEL_TEST_SIM_SKEW"));
    assert(!setenv("HIRSEL_TEST_SIM_REPLAY", "hsim1:0000000000000000:0000000000000008:off:aeaqcaabaa", 1));
    order = 0;
    assert(!hirsel_core_os_run(input, 0, schedule) && order == 21 && !emitted);
    report(again, sizeof again);
    const char *digest = strstr(first, "\"trace_digest\":");
    const char *replayed = strstr(again, "\"trace_digest\":");
    assert(digest && replayed && !memcmp(digest, replayed, 16 + 64));
    memset(first, 0, sizeof first);
    order = 0;
    assert(!setenv("HIRSEL_TEST_SIM_REPLAY", TOKEN "aeaqcaabaeau2", 1));
    assert(!hirsel_core_os_run(input, 0, schedule) && order == 21 && emitted == 77);
    size_t n = report(first, sizeof first);
    assert(strstr(first, "\"script_matched\":true") && strstr(first, "\"run 2 at 77\",\"run 1 at 77\""));
    order = 0;
    assert(!hirsel_core_os_run(input, 0, schedule) && order == 21);
    assert(report(again, sizeof again) == n && !memcmp(first, again, n));
    // Same seed and build, no overrides. The recorded script caused the switch.
    order = 0;
    assert(!setenv("HIRSEL_TEST_SIM_REPLAY", TOKEN "aeaqaaa", 1));
    assert(!hirsel_core_os_run(input, 0, schedule) && order == 12 && !emitted);
    report(again, sizeof again);
    const char *bad[] = {TOKEN "aeaqcaacaeau2", TOKEN "aeaqcyybaa", TOKEN "aeaqcaaaafru2",
                         "hsim1:0000000000000000:0000000000000007:off:aeaqcaabaeau2"};
    for (unsigned i = 0; i < sizeof bad / sizeof *bad; ++i) {
        assert(!setenv("HIRSEL_TEST_SIM_REPLAY", bad[i], 1));
        assert(hirsel_core_os_run(input, 0, schedule) == 103);
        memset(again, 0, sizeof again);
        report(again, sizeof again);
        assert(strstr(again, "\"script_matched\":false"));
    }
    assert(!unsetenv("HIRSEL_TEST_SIM_CAPTURE"));
    assert(hirsel_core_os_run(input, 0, schedule) == 103);
    assert(!setenv("HIRSEL_TEST_SIM_SEED", "8", 1));
    order = 0;
    assert(hirsel_core_os_run(input, 0, schedule) == 103 && !order);
    assert(!unsetenv("HIRSEL_TEST_SIM_REPLAY"));
    assert(!unsetenv("HIRSEL_TEST_SIM_SEED"));
}

static uint8_t mark(Word ctx, Word cfg, Word out) {
    (void)ctx;
    (void)cfg;
    (void)out;
    ++order;
    return 0;
}

static void live_grants(void) {
    // All three are valid for ordinary runs. With a simulation control the
    // guest must never be entered, even when the launcher supplied a grant.
    Word rules[11] = {[2]=0x7f000001, [3]=32 | (65535UL << 32)};
    Word dir[] = {(Word)".", 1};
    const Word kinds[] = {0, 1, 3};
    for (unsigned i = 0; i < 3; ++i) {
        Word kind = kinds[i], params[] = {kind, 0};
        Word input[48] = {[0]=65536, [5]=1UL << kind, [7]=(Word)params, [8]=1};
        if (!kind) {
            input[3] = (Word)dir;
            input[4] = 1;
        } else if (kind == 1) {
            input[9] = (Word)rules;
            input[10] = 1;
        }
        order = 0;
        assert(!hirsel_core_os_run(input, 0, mark) && order == 1);
        assert(!setenv("HIRSEL_TEST_SIM_SEED", "8", 1));
        assert(hirsel_core_os_run(input, 0, mark) == 103 && order == 1);
        assert(!unsetenv("HIRSEL_TEST_SIM_SEED"));
    }
}

static Word ok(Outcome r) {
    assert(!r.error && !r.status);
    return r.value;
}

static unsigned variant;
static uint8_t disk(Word ctx, Word *out, Word *input) {
    const Word ops[] = {0, 12, 10, 18};
    Word port = *input;
    for (unsigned i = 0; i < 4; ++i) {
        Word id = ok(hirsel_core_port_next(ctx, port, 0));
        assert(id && ok(hirsel_core_call_word(ctx, id, 0, 0)) == ops[i]);
        Word tag = 0, value = 0;
        if (!i) {
            tag = 6;
            value = 41;
        } else if (i == 2 && variant == 4) {
            tag = 1;
            value = 2;
        } else if (i == 2) {
            Buffer bytes = {variant == 3 ? "replY" : "reply", 5, 5};
            assert(ok(hirsel_core_port_fill(ctx, port, id, &bytes, 0)) == 5);
            tag = 3;
            value = 5;
        }
        assert(!ok(hirsel_core_port_reply(ctx, port, id, tag, value, 0, 0, 0, 0, 0, 0)));
    }
    *out = 1;
    return 0;
}

static uint8_t fixture(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    const Value word = {8, 8, 8, 0};
    Word dir = ok(hirsel_core_provide_dir(ctx, 128, 0)), result;
    Spawn server = hirsel_core_spawn(ctx, 10, 4096, &dir, disk, (Layout){word, word}, 1);
    assert(server.task);
    Buffer name = {"log", 3, 3};
    Word file = ok(hirsel_core_host_op(ctx, 0, dir, &name, 4, 0));
    char storage[64];
    memset(storage, (int)variant, sizeof storage);
    char *ptr = storage + variant;
    memcpy(ptr, variant == 2 ? "draFt" : "draft", 5);
    Buffer write = {ptr, 5, sizeof storage - variant};
    Outcome sent = hirsel_core_host_op(ctx, 2, file, &write, 0, 0);
    assert(!ok(sent) && sent.written == 5);
    Buffer read = {ptr + 16, 0, 12};
    Outcome received = hirsel_core_host_op(ctx, 1, file, &read, 0, 0);
    if (variant == 4) assert(received.error == 2 && !read.len);
    else assert(ok(received) == 5 && read.len == 5 && !memcmp(read.data, variant == 3 ? "replY" : "reply", 5));
    assert(!ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0)));
    assert(!hirsel_core_join(ctx, server.task, &result, 3).kind && result == 1);
    Word now = variant == 5 ? 43 : 42;
    Word supplied = ok(hirsel_core_provide_clock(ctx, now, 0, 0));
    assert(ok(hirsel_core_host_clock(ctx, 11, supplied, 0, 0, 0)) == now);
    return 0;
}

static const char *evidence(const char *json) {
    const char prefix[] = "\"provider_evidence_digest\":\"v1:";
    const char *p = strstr(json, prefix);
    assert(p);
    p += sizeof prefix - 1;
    assert(strspn(p, "0123456789abcdef") == 64 && p[64] == '"');
    return p;
}

static void providers(void) {
    Word params[] = {9, 0};
    Word input[48] = {[0]=65536, [5]=512, [7]=(Word)params, [8]=1};
    assert(!setenv("HIRSEL_TEST_SIM_CAPTURE", path, 1));
    assert(!setenv("HIRSEL_TEST_SIM_SEED", "7", 1));
    assert(!setenv("HIRSEL_TEST_SIM_SKEW", "off", 1));
    char first[4096] = {0};
    assert(!hirsel_core_os_run(input, 0, fixture));
    report(first, sizeof first);
    assert(!strstr(first, "draft") && !strstr(first, "reply"));
    assert(!unsetenv("HIRSEL_TEST_SIM_SKEW"));
    assert(!setenv("HIRSEL_TEST_SIM_REPLAY", "hsim1:0000000000000000:0000000000000007:off:aeaqaaa", 1));
    for (variant = 1; variant <= 5; ++variant) {
        char next[4096] = {0};
        assert(!hirsel_core_os_run(input, 0, fixture));
        report(next, sizeof next);
        assert(!memcmp(strstr(first, "\"trace_digest\":"), strstr(next, "\"trace_digest\":"), 16 + 64));
        assert((!memcmp(evidence(first), evidence(next), 64)) == (variant == 1));
        assert(strstr(next, "\"script_matched\":true"));
    }
    assert(!unsetenv("HIRSEL_TEST_SIM_CAPTURE"));
    assert(!unsetenv("HIRSEL_TEST_SIM_SEED"));
    assert(!unsetenv("HIRSEL_TEST_SIM_REPLAY"));
}

static uint8_t advance(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    for (Word i = 5; i <= 10; i += 5) {
        assert(!ok(hirsel_core_host_clock(ctx, 13, 0, i, 0, 0)));
        assert(ok(hirsel_core_host_clock(ctx, 11, 3, 0, 0, 0)) == i);
    }
    if (variant == 1) hirsel_core_host_clock(ctx, 13, 0, 15, 0, 0);
    if (variant == 2) hirsel_core_host_sleep_until(ctx, 3, 15, 0);
    assert(!variant);
    return 0;
}

static void horizon(void) {
    Word params[] = {2, 0, 9, 0};
    Word input[48] = {[0]=65536, [5]=516, [7]=(Word)params, [8]=2};
    assert(!setenv("HIRSEL_TEST_SIM_CAPTURE", path, 1));
    for (variant = 0; variant < 4; ++variant) {
        assert(!setenv("HIRSEL_TEST_SIM_UNTIL_NS", variant == 3 ? "76" : "10", 1));
        if (variant == 3) assert(!setenv("HIRSEL_TEST_SIM_REPLAY", TOKEN "aeaqcaabaeau2", 1));
        pid_t child = fork();
        assert(child >= 0);
        if (!child) _exit(hirsel_core_os_run(input, 0, variant == 3 ? schedule : advance));
        int status;
        assert(waitpid(child, &status, 0) == child && WIFEXITED(status));
        assert(WEXITSTATUS(status) == (variant ? 103 : 0));
        char json[4096] = {0};
        report(json, sizeof json);
        if (!variant) {
            assert(strstr(json, "\"outcome\":\"exited:0\"") && strstr(json, "\"now_world_ns\":10,"));
            continue;
        }
        assert(strstr(json, "\"outcome\":\"horizon_exceeded\"") && strstr(json, "\"script_matched\":false"));
        assert(strstr(json, "\"last_progress\":{\"step\":0,\"elapsed_ns\":"));
        if (variant == 3) {
            assert(strstr(json, "\"horizon_ns\":76,\"next_timer_ns\":null"));
            assert(strstr(json, "\"unrun_units\":[2],\"unrun_tasks\":[[0,1]]"));
            assert(strstr(json, "\"now_world_ns\":0,") && strstr(json, "\"interleaving\":[]"));
        } else {
            assert(strstr(json, "\"horizon_ns\":10,\"next_timer_ns\":15"));
            assert(strstr(json, "\"elapsed_ns\":10,") && strstr(json, "\"now_world_ns\":10,"));
        }
    }
    assert(!unsetenv("HIRSEL_TEST_SIM_REPLAY"));
    assert(!unsetenv("HIRSEL_TEST_SIM_CAPTURE"));
    assert(!setenv("HIRSEL_TEST_SIM_UNTIL_NS", "18446744073709551616", 1));
    assert(hirsel_core_os_run(input, 0, advance) == 103);
    assert(!unsetenv("HIRSEL_TEST_SIM_UNTIL_NS"));
}

int main(void) {
    int fd = mkstemp(path);
    assert(fd >= 0 && !close(fd) && !unlink(path));
    sweep(true);
    sweep(false);
    static const Word ops[10] = {(Word)emit, (Word)begin, (Word)end, (Word)unused, (Word)unused,
                                 (Word)unused, (Word)unused, (Word)unused, (Word)unused, (Word)unused};
    assert(hirsel_core_observers_install(ops));
    replay();
    live_grants();
    providers();
    horizon();
    puts("Sim capture, evidence, replay, horizon and refusals passed");
    return 0;
}
