#define _GNU_SOURCE
#include <assert.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <sys/stat.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>
#include <string.h>
#include "../../tests/openat2.h"
#ifdef __x86_64__
#include <sys/personality.h>
#include <sys/wait.h>
#include "refuse.h"
#endif

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Outcome outcome; Word inode; } StatOutcome;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
typedef struct { Word kind, available; } Pair;
typedef struct { Word ptr, requested, available; } Allocation;
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Pair hirsel_core_test_index_probes(Word, Word);
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
extern Channel hirsel_core_conn_new(Word, Word, Word, Word *, Word, Word);
extern Pair hirsel_core_conn_receive(Word, Word, Word *, Word, bool);
extern void hirsel_core_client_drop(Word, Word);
extern uint8_t hirsel_core_inbox_drop(Word, Word);
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { char *data; Word len, cap; } Buffer;
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);
extern Outcome hirsel_core_served_cell(Word, Word, Word, Word);
extern Outcome hirsel_core_host_dir_restrict(Word, Word, Word, Word);
extern Outcome hirsel_core_host_dir_cwd_relative(Word, Word, char *, Word, Word);
extern Outcome hirsel_core_provide_dir(Word, Word, Word);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern Outcome hirsel_core_host_op(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern StatOutcome hirsel_core_host_stat(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_host_dir_entry(Word, uint8_t, Word, Buffer *, Buffer *, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
extern uint8_t hirsel_core_step_out(Word, Word);
extern bool hirsel_core_direct_yield(Word);
extern Outcome hirsel_core_call_word(Word, Word, Word, Word);
extern Outcome hirsel_core_call_payload_prefix(Word, Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_call_payload(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_fill(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_reply(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static Word request(Word ctx, Word port, Word op, Word peer, Word n, Word extra) {
    Outcome r = hirsel_core_port_next(ctx, port, 0);
    Word call = ok(r);
    assert(r.written == 1 && call);
    Word expected[] = {op, peer, n, extra};
    for (Word i = 0; i < 4; i++) assert(ok(hirsel_core_call_word(ctx, call, i, 0)) == expected[i]);
    return call;
}

static void field(Word ctx, Word call, Word index, const char *expected) {
    char bytes[16] = "!";
    Buffer buf = {bytes, 1, sizeof bytes};
    assert(!ok(hirsel_core_call_payload(ctx, call, index, &buf, 0)));
    assert(buf.len == 1 + strlen(expected) && bytes[0] == '!');
    assert(!memcmp(bytes + 1, expected, buf.len - 1));
}

static void fill(Word ctx, Word port, Word call, char *bytes, Word n, Word accepted) {
    Buffer buf = {bytes, n, n};
    assert(ok(hirsel_core_port_fill(ctx, port, call, &buf, 0)) == accepted);
}

static void reply(Word ctx, Word port, Word call, Word tag, Word a, Word b, Word d) {
    assert(!ok(hirsel_core_port_reply(ctx, port, call, tag, a, b, d, 0, 0, 0, 0)));
}

static char wake[] = "__hirsel_sim_fs_park_wake__";

static uint8_t server(Word ctx, Word *result, Word *input) {
    Word port = *input;
    Word call = request(ctx, port, 21, 0, 3, 5);
    field(ctx, call, 1, "tmp");
    fill(ctx, port, call, "Z7", 2, 2);
    reply(ctx, port, call, 6, 42, 0, 0);
    call = request(ctx, port, 12, 42, 5, 0);
    field(ctx, call, 1, "draft");
    reply(ctx, port, call, 0, 0, 0, 0);
    call = request(ctx, port, 15, 42, 0, 0);
    reply(ctx, port, call, 0, 0, 0, 0);
    call = request(ctx, port, 18, 42, 0, 0);
    reply(ctx, port, call, 0, 0, 0, 0);
    call = request(ctx, port, 7, 0, 5, 4);
    field(ctx, call, 1, "tmpZ7");
    field(ctx, call, 2, "save");
    reply(ctx, port, call, 0, 0, 0, 0);
    call = request(ctx, port, 8, 0, 0, 0);
    reply(ctx, port, call, 1, 5, 28, 0);
    call = request(ctx, port, 3, 0, 4, 0);
    field(ctx, call, 1, "save");
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 5, 2, 123, UINT64_MAX, 4294967297UL, 0, 0, 0)));
    call = request(ctx, port, 3, 0, 27, 0);
    char path[27];
    Buffer buf = {path, 0, sizeof path};
    assert(!ok(hirsel_core_call_payload_prefix(ctx, call, 1, 27, &buf, 0)));
    assert(buf.len == 27 && !memcmp(path, wake, 27));
    reply(ctx, port, call, 1, 1, 0, 0);
    call = request(ctx, port, 0, 0, 4, 4);
    field(ctx, call, 1, "save");
    reply(ctx, port, call, 6, 42, 0, 0);
    call = request(ctx, port, 10, 42, 5, 0);
    fill(ctx, port, call, "dr", 2, 2);
    fill(ctx, port, call, "aft!", 4, 3);
    reply(ctx, port, call, 3, 5, 0, 0);
    call = request(ctx, port, 12, 42, 5, 0);
    reply(ctx, port, call, 2, 2, 5, 28);
    call = request(ctx, port, 20, 42, 0, 0);
    hirsel_core_hostfile_drop(ctx, call);
    call = request(ctx, port, 9, 0, 3, 0);
    field(ctx, call, 1, "sub");
    reply(ctx, port, call, 8, 42, 0, 0);
    call = request(ctx, port, 19, 42, 7, 0);
    fill(ctx, port, call, "\0\4\0save", 7, 7);
    reply(ctx, port, call, 3, 1, 0, 0);
    call = request(ctx, port, 20, 42, 0, 0);
    reply(ctx, port, call, 0, 0, 0, 0);
    call = request(ctx, port, 5, 0, 4, 0);
    field(ctx, call, 1, "save");
    reply(ctx, port, call, 0, 0, 0, 0);
    call = request(ctx, port, 21, 0, 3, 5);
    fill(ctx, port, call, "bad", 3, 3);
    reply(ctx, port, call, 1, 3, 0, 0);
    *result = 1;
    return 0;
}

// The top bit of a stream id is free and selects Stderr.
static uint8_t closed_writer(Word ctx, Word *result, Word *input) {
    Buffer text = {"x", 1, 0};
    Outcome r = hirsel_core_host_io(ctx, 12 + (*input >> 63), *input << 1 >> 1, &text, 0, 0);
    assert(!r.status && r.error == 4 && !r.written);
    *result = 1;
    return 0;
}

static Word spawn(Word ctx, Word port, Body body) {
    Value word = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port, body, (Layout){word, word}, 1);
    assert(s.task && !s.status);
    return s.task;
}

// provider-operations.md: a dropped Call and every call on a sealed stream,
// whether taken, queued or later, answer Closed.
static void sealed_streams(Word ctx) {
    for (Word err = 0; err <= 1; err++) {
        Outcome port = hirsel_core_served_cell(ctx, 8 + err, 64, 0);
        Word stream = ok(port) | err << 63, value = 0, tasks[3];
        tasks[0] = spawn(ctx, stream, closed_writer);
        hirsel_core_hostfile_drop(ctx, request(ctx, port.written, 0, 1, 0, 0));
        tasks[1] = spawn(ctx, stream, closed_writer);
        Word taken = request(ctx, port.written, 0, 1, 0, 0);
        tasks[2] = spawn(ctx, stream, closed_writer);
        assert(hirsel_core_direct_yield(ctx));
        hirsel_core_hostfile_drop(ctx, port.written);
        for (int i = 0; i < 3; i++) {
            value = 0;
            Join j = hirsel_core_join(ctx, tasks[i], &value, 1);
            assert(!j.status && !j.kind && value == 1);
        }
        hirsel_core_hostfile_drop(ctx, taken);
        assert(!closed_writer(ctx, &value, &stream));
    }
}

// provider-operations.md: another port's reply consumes a Call as a dropped
// one and answers Withdrawn, whether or not the Call's own port is sealed.
static void foreign_reply(Word ctx) {
    Outcome own = hirsel_core_served_cell(ctx, 8, 64, 0), other = hirsel_core_served_cell(ctx, 9, 64, 0);
    Word stream = ok(own), port = other.written;
    ok(other);
    for (int sealed = 0; sealed <= 1; sealed++) {
        Word value = 0, task = spawn(ctx, stream, closed_writer);
        Word call = request(ctx, own.written, 0, 1, 0, 0);
        if (sealed) hirsel_core_hostfile_drop(ctx, own.written);
        assert(ok(hirsel_core_port_reply(ctx, port, call, 0, 0, 0, 0, 0, 0, 0, 0)) == 1);
        Join j = hirsel_core_join(ctx, task, &value, 1);
        assert(!j.status && !j.kind && value == 1);
    }
    hirsel_core_hostfile_drop(ctx, port);
}

static uint8_t stat_waiter(Word ctx, Word *result, Word *input) {
    (void)result;
    Buffer name = {"save", 4, 0};
    StatOutcome r = hirsel_core_host_stat(ctx, 46, *input, &name, 0, 0);
    assert(r.outcome.status == 1 && !r.outcome.error && !r.outcome.value && !r.inode);
    return r.outcome.status;
}

// host_dir_entry has two pointer-sized slots. For positional operations
// the fourth argument is the raw offset and ZeroAt takes a raw length.
static Outcome file_at(Word ctx, uint8_t op, Word file, Word at, Word data) {
    return hirsel_core_host_dir_entry(ctx, op, file, (Buffer *)at, (Buffer *)data, 0);
}

static const Word far_at = (1UL << 40) + 77;

static uint8_t position_server(Word ctx, Word *result, Word *input) {
    Word port = *input;
    reply(ctx, port, request(ctx, port, 0, 0, 3, 4), 6, 74, 0, 0);
    Word call = request(ctx, port, 11, 74, far_at, 5);
    fill(ctx, port, call, "abc", 3, 3);
    reply(ctx, port, call, 3, 3, 0, 0);
    call = request(ctx, port, 11, 74, 0, 2);
    fill(ctx, port, call, "zz", 2, 2);
    reply(ctx, port, call, 1, 5, 5, 0);
    call = request(ctx, port, 13, 74, 0, 4);
    field(ctx, call, 1, "");
    field(ctx, call, 2, "!abc");
    reply(ctx, port, call, 2, 2, 5, 28);
    reply(ctx, port, request(ctx, port, 13, 74, far_at, 4), 0, 0, 0, 0);
    reply(ctx, port, request(ctx, port, 24, 74, far_at, 4097), 0, 0, 0, 0);
    reply(ctx, port, request(ctx, port, 24, 74, 0, 0), 1, 5, 5, 0);
    reply(ctx, port, request(ctx, port, 38, 74, far_at, 4097), 1, 5, 5, 5);
    reply(ctx, port, request(ctx, port, 18, 74, 0, 0), 0, 0, 0, 0);
    reply(ctx, port, request(ctx, port, 0, 0, 3, 2), 6, 75, 0, 0);
    reply(ctx, port, request(ctx, port, 18, 75, 0, 0), 0, 0, 0, 0);
    reply(ctx, port, request(ctx, port, 0, 0, 3, 6), 6, 76, 0, 0);
    reply(ctx, port, request(ctx, port, 18, 76, 0, 0), 0, 0, 0, 0);
    *result = 1;
    return 0;
}

static void gone(Word ctx, Outcome r) {
    Word causes = hirsel_core_causes_take(ctx);
    assert(r.status == 1 && !r.value && !r.error && !r.written && causes);
    hirsel_core_causes_drop(causes);
}

static void served_positions(Word ctx) {
    Word dir = ok(hirsel_core_provide_dir(ctx, 128, 0));
    Word task = spawn(ctx, dir, position_server);
    Buffer name = {"log", 3, 0};
    Word file = ok(hirsel_core_host_op(ctx, 0, dir, &name, 4, 0));
    char bytes[6] = "!";
    Buffer buf = {bytes, 1, 1};
    assert(file_at(ctx, 37, file, 0, (Word)&buf).error == 6);
    buf.cap = sizeof bytes;
    Outcome r = file_at(ctx, 37, file, far_at, (Word)&buf);
    assert(ok(r) == 3 && !r.written && buf.len == 4 && !memcmp(bytes, "!abc", 4));
    r = file_at(ctx, 37, file, 0, (Word)&buf);
    assert(r.error == (5 | (5UL << 32)) && !r.status && !r.value && !r.written);
    assert(buf.len == 4 && !bytes[4] && !bytes[5]);
    r = file_at(ctx, 38, file, 0, (Word)&buf);
    assert(r.error == (5 | (28UL << 32)) && r.written == 2 && !r.status && !r.value);
    r = file_at(ctx, 38, file, far_at, (Word)&buf);
    assert(!ok(r) && r.written == 4);
    assert(file_at(ctx, 173, file, INT64_MAX, 1).error == (5 | (27UL << 32)));
    assert(!ok(file_at(ctx, 173, file, far_at, 4097)));
    assert(file_at(ctx, 173, file, 0, 0).error == (5 | (5UL << 32)));
    assert(file_at(ctx, 178, file, INT64_MAX, 1).error == (5 | (27UL << 32)));
    assert(file_at(ctx, 178, file, far_at, 4097).error == (5 | (5UL << 32)));
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    gone(ctx, file_at(ctx, 173, file, 0, 1));
    file = ok(hirsel_core_host_op(ctx, 0, dir, &name, 2, 0));
    assert(file_at(ctx, 37, file, 0, (Word)&buf).error == 2);
    assert(file_at(ctx, 38, file, 0, (Word)&buf).error == 2);
    assert(file_at(ctx, 173, file, 0, 1).error == 2);
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    ok(hirsel_core_host_op(ctx, 3, ok(hirsel_core_host_op(ctx, 0, dir, &name, 6, 0)), NULL, 0, 0));
    Word value = 0;
    Join j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && !j.kind && value == 1);
    hirsel_core_hostfile_drop(ctx, dir);
}

static void local_positions(Word ctx, Word dir) {
    char path[] = "position-XXXXXX";
    int fd = mkstemp(path);
    assert(fd >= 0 && !close(fd) && !unlink(path));
    Buffer name = {path, strlen(path), 0};
    assert(hirsel_core_host_op(ctx, 0, dir | (1UL << 62), &name, 4, 0).error == 2);
    assert(access(path, F_OK) == -1);
    Word file = ok(hirsel_core_host_op(ctx, 0, dir, &name, 4, 0));
    struct stat st;
    assert(!stat(path, &st) && !st.st_size && (st.st_mode & 0777) == 0664);
    fd = open(path, O_RDWR);
    assert(fd >= 0 && pwrite(fd, "kept", 4, 0) == 4);
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    file = ok(hirsel_core_host_op(ctx, 0, dir, &name, 4, 0));
    assert(!fstat(fd, &st) && st.st_size == 4 && !ftruncate(fd, 0));
    assert(!unlink(path));
    Buffer data = {"xyz", 3, 3};
    Outcome r = file_at(ctx, 38, file, 4095, (Word)&data);
    assert(!ok(r) && r.written == 3);
    assert(!ok(file_at(ctx, 173, file, 0, 4097)));
    char bytes[4] = "!";
    Buffer buf = {bytes, 1, 4};
    assert(ok(file_at(ctx, 37, file, 4095, (Word)&buf)) == 3);
    assert(buf.len == 4 && !memcmp(bytes, "!\0\0z", 4));
    assert(pread(fd, bytes, 3, 4095) == 3 && !memcmp(bytes, "\0\0z", 3));
    assert(!close(fd));
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
}

static void local_stream(Word ctx, Word dir) {
    char path[] = "stream-XXXXXX";
    int fd = mkstemp(path);
    assert(fd >= 0);
    Buffer name = {path, strlen(path), 0}, data = {"draft", 5, 5};
    Word out = ok(hirsel_core_host_op(ctx, 0, dir, &name, 4, 0));
    Outcome r = hirsel_core_host_op(ctx, 2, out, &data, 0, 0);
    assert(!ok(r) && r.written == 5);
    data = (Buffer){"ed", 2, 2};
    r = hirsel_core_host_op(ctx, 2, out, &data, 0, 0);
    assert(!ok(r) && r.written == 2);
    ok(hirsel_core_host_op(ctx, 16, out, NULL, 0, 0));

    // The view opens the same file read-only through its own handle.
    Word in = ok(hirsel_core_host_op(ctx, 0, dir | (1UL << 62), &name, 0, 0));
    char bytes[5] = "!";
    Buffer buf = {bytes, 1, 5};
    assert(ok(hirsel_core_host_op(ctx, 1, in, &buf, 0, 0)) == 4 && buf.len == 5 && !memcmp(bytes, "!draf", 5));
    assert(hirsel_core_host_op(ctx, 1, in, &buf, 0, 0).error == 6);
    buf.len = 0;
    assert(ok(hirsel_core_host_op(ctx, 1, in, &buf, 0, 0)) == 3 && !memcmp(bytes, "ted", 3));
    assert(ok(hirsel_core_host_op(ctx, 1, in, &buf, 0, 0)) == 0 && buf.len == 3);
    assert(hirsel_core_host_op(ctx, 2, in, &data, 0, 0).error == 2);

    assert(ok(hirsel_core_host_op(ctx, 4, out, NULL, 0, 0)) == 1);
    assert(ok(hirsel_core_host_op(ctx, 4, in, NULL, 0, 0)) == 0);
    assert(ok(hirsel_core_host_op(ctx, 172, in, NULL, 0, 0)) == 0);
    ok(hirsel_core_host_op(ctx, 5, out, NULL, 0, 0));
    assert(ok(hirsel_core_host_op(ctx, 172, in, NULL, 0, 0)) == 1);
    ok(hirsel_core_host_op(ctx, 3, in, NULL, 0, 0));
    ok(hirsel_core_host_op(ctx, 3, out, NULL, 0, 0));
    assert(hirsel_core_host_op(ctx, 1, in, &buf, 0, 0).error == 4);

    out = ok(hirsel_core_host_op(ctx, 0, dir, &name, 2, 0));
    data = (Buffer){"!", 1, 1};
    assert(!ok(hirsel_core_host_op(ctx, 2, out, &data, 0, 0)));
    buf.len = 0;
    assert(hirsel_core_host_op(ctx, 1, out, &buf, 0, 0).error == 2);
    ok(hirsel_core_host_op(ctx, 3, out, NULL, 0, 0));
    char all[9];
    assert(pread(fd, all, 9, 0) == 8 && !memcmp(all, "drafted!", 8));
    assert(!close(fd) && !unlink(path));
}

// rt-host's open contract: Durable (5) and Direct (6) open write-only,
// create and truncate. Direct writes and zero fills take a 4096-aligned
// offset, length and source, and refuse anything else with EINVAL.
static void local_durable(Word ctx, Word dir) {
    static _Alignas(4096) char block[8192];
    const Word einval = 5 | (22UL << 32);
    char path[] = "durable-XXXXXX";
    int fd = mkstemp(path);
    assert(fd >= 0);
    Buffer name = {path, strlen(path), 0};
    struct stat st;
    for (uint8_t mode = 5; mode <= 6; mode++) {
        assert(pwrite(fd, "stale", 5, 0) == 5);
        Word file = ok(hirsel_core_host_op(ctx, 0, dir, &name, mode, 0));
        assert(!fstat(fd, &st) && st.st_size == 0);
        char bytes[4] = "!";
        Buffer buf = {bytes, 1, 4};
        assert(file_at(ctx, 37, file, 0, (Word)&buf).error == 2 && buf.len == 1);
        Buffer data = {"xyz", 3, 3};
        Outcome r = file_at(ctx, 38, file, 1, (Word)&data);
        if (mode == 5) {
            assert(!ok(r) && r.written == 3);
            assert(pread(fd, bytes, 4, 0) == 4 && !memcmp(bytes, "\0xyz", 4));
        } else {
            assert(r.error == einval && !r.written);
            memset(block, 'd', sizeof block);
            Buffer aligned = {block, 4096, 4096};
            assert(file_at(ctx, 38, file, 1, (Word)&aligned).error == einval);
            aligned.len = 100;
            assert(file_at(ctx, 38, file, 0, (Word)&aligned).error == einval);
            aligned = (Buffer){block + 1, 4096, 4096};
            assert(file_at(ctx, 38, file, 0, (Word)&aligned).error == einval);
            assert(file_at(ctx, 173, file, 0, 100).error == einval);
            assert(file_at(ctx, 173, file, 100, 4096).error == einval);
            aligned.data = block;
            r = file_at(ctx, 38, file, 4096, (Word)&aligned);
            assert(!ok(r) && r.written == 4096);
            assert(!ok(file_at(ctx, 173, file, 0, 4096)));
            assert(!fstat(fd, &st) && st.st_size == 8192);
            assert(pread(fd, block, 8192, 0) == 8192);
            for (Word i = 0; i < 8192; i++) assert(block[i] == (i < 4096 ? 0 : 'd'));
        }
        ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    }
    for (unsigned ro = 0; ro <= 1; ++ro) {
        Word view = dir | ((Word)ro << 62);
        Outcome r = hirsel_core_host_op(ctx, 0, view, &name, 7, 0);
        assert(!r.status && !r.value && !r.written && r.error == (5 | (0x40000001UL << 32)));
        Word file = ok(hirsel_core_host_op(ctx, 0, view, &name, 0, 0));
        Buffer buf = {block, 0, 4};
        assert(ok(file_at(ctx, 37, file, 4096, (Word)&buf)) == 4);
        assert(buf.len == 4 && !memcmp(block, "dddd", 4));
        ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    }
    assert(hirsel_core_host_op(ctx, 0, dir, &name, 9, 0).error == 2);
    assert(hirsel_core_host_op(ctx, 0, dir | (1UL << 62), &name, 8, 0).error == 2);
    Word patch = ok(hirsel_core_host_op(ctx, 0, dir, &name, 8, 0));
    Buffer payload = {"xy", 2, 0};
    assert(file_at(ctx, 38, patch, 4097, (Word)&payload).written == 2);
    ok(hirsel_core_host_op(ctx, 3, patch, NULL, 0, 0));
    assert(pread(fd, block, 4, 4096) == 4 && !memcmp(block, "dxyd", 4));
    assert(!unlink(path) && !close(fd));
    assert(hirsel_core_host_op(ctx, 0, dir, &name, 8, 0).error == 1);
    assert(hirsel_core_host_op(ctx, 0, dir, &name, 7, 0).error == 1);
}

static void cancelled_stat(Word ctx, Word dir) {
    Word task = spawn(ctx, dir, stat_waiter);
    Word call = request(ctx, dir, 3, 0, 4, 0);
    hirsel_core_cancel(ctx, task);
    Word value = 0;
    Join j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
    assert(ok(hirsel_core_port_reply(ctx, dir, call, 5, 0, 1, 2, 3, 0, 0, 0)) == 1);
}

static unsigned fault;

static uint8_t patient_server(Word ctx, Word *result, Word *input) {
    Word call = request(ctx, *input, 3, 0, 4, 0);
    reply(ctx, *input, call, 1, 1, 0, 0);
    *result = 1;
    return 0;
}

// A client preempted mid-computation is still running: the server's next
// must keep waiting for its request rather than answer quiescence.
static void preempted_client(Word ctx, Buffer *target) {
    Outcome port = hirsel_core_provide_dir(ctx, 39, 0);
    Word task = spawn(ctx, port.written, patient_server);
    for (int slice = 0; slice < 4; slice++) {
        *(Word *)(ctx + 16) = 0;
        assert(!hirsel_core_step_out(ctx, 0));
    }
    StatOutcome stat = hirsel_core_host_stat(ctx, 46, port.value, target, 0, 0);
    assert(!stat.outcome.status && stat.outcome.error == 1);
    Word value = 0;
    Join j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && !j.kind && value == 1);
    hirsel_core_hostfile_drop(ctx, port.value);
}

static uint8_t stat_server(Word ctx, Word *result, Word *port) {
    *result = 0;
    for (;;) {
        Outcome r = hirsel_core_port_next(ctx, *port, 0);
        Word call = ok(r);
        if (!r.written) {
            assert(!call);
            hirsel_core_hostfile_drop(ctx, *port);
            return 0;
        }
        assert(r.written == 1 && ok(hirsel_core_call_word(ctx, call, 0, 0)) == 3);
        field(ctx, call, 1, "x");
        reply(ctx, *port, call, 1, 1, 0, 0);
        ++*result;
    }
}

static uint8_t stat_client(Word ctx, Word *result, Word *dir) {
    Buffer path = {"x", 1, 0};
    StatOutcome r = hirsel_core_host_stat(ctx, 46, *dir, &path, 0, 0);
    assert(!r.outcome.status && r.outcome.error == 1);
    *result = r.outcome.error;
    return 0;
}

static uint8_t blocked_client(Word ctx, Word *result, Word *inbox) {
    Pair r = hirsel_core_conn_receive(ctx, *inbox, result, 0, true);
    assert(r.kind == 1 && !hirsel_core_inbox_drop(ctx, *inbox));
    *result = 42;
    return 0;
}

static Word helper(Word ctx, Word input, Body body) {
    Value word = {8, 8, 8, 0};
    Unit unit = {.bridge=body, .layout={word, word}, .input={8}, .output={8}};
    UnitSpawn r = hirsel_core_spawn_unit(ctx, 10, 65536, &input, &unit, 1);
    assert(r.task && !r.status);
    return r.task;
}

enum { WithdrawRounds = 256 };
typedef struct { pthread_barrier_t ready; Word port; } DirRace;

static void meet(DirRace *race) {
    int rc = pthread_barrier_wait(&race->ready);
    assert(!rc || rc == PTHREAD_BARRIER_SERIAL_THREAD);
}

static uint8_t close_or_drop(Word ctx, Word *result, Word *input) {
    DirRace *race = (DirRace *)*input;
    Buffer name = {"x", 1, 0};
    for (Word i = 0; i < WithdrawRounds; ++i) {
        meet(race);
        Word file = ok(hirsel_core_host_op(ctx, 0, race->port, &name, 0, 0));
        assert(file);
        meet(race);
        if (i & 1) {
            hirsel_core_hostfile_drop(ctx, file);
        } else {
            Outcome r = hirsel_core_host_op(ctx, 3, file, NULL, 0, 0);
            if (r.status) gone(ctx, r);
            else assert(i % 4 == 2 && !r.error);
        }
        meet(race);
        gone(ctx, hirsel_core_host_stat(ctx, 47, file, NULL, 0, 0).outcome);
        hirsel_core_hostfile_drop(ctx, file);
    }
    *result = WithdrawRounds;
    return 0;
}

// Keep the client in a different unit, outside the provider's limit. Alternate
// withdrawal with a held Close/Released and a race from the same barrier.
static void withdraw_dir(Word ctx) {
    DirRace race;
    assert(!pthread_barrier_init(&race.ready, NULL, 2));
    Word task = helper(ctx, (Word)&race, close_or_drop);
    for (Word i = 0; i < WithdrawRounds; ++i) {
        assert(hirsel_core_limit_enter(ctx, 4096).ptr);
        race.port = ok(hirsel_core_provide_dir(ctx, 32, 0));
        meet(&race);
        reply(ctx, race.port, request(ctx, race.port, 0, 0, 1, 0), 6, 42, 0, 0);
        meet(&race);
        if (i % 4 < 2) request(ctx, race.port, i & 1 ? 20 : 18, 42, 0, 0);
        hirsel_core_limit_exit(ctx);
        meet(&race);
    }
    Word result;
    Join joined = hirsel_core_join(ctx, task, &result, 1);
    assert(!joined.status && !joined.kind && result == WithdrawRounds);
    assert(!pthread_barrier_destroy(&race.ready));
}

enum { Opened = 512 };

static uint8_t opening_server(Word ctx, Word *result, Word *input) {
    reply(ctx, *input, request(ctx, *input, 0, 0, 1, 0), 6, Opened + 1, 0, 0);
    for (Word i = 1; i <= Opened; ++i) reply(ctx, *input, request(ctx, *input, 1, 0, 1, 0), 7, i, 0, 0);
    *result = 1;
    return 0;
}

static void indexed(Word ctx, Word count) {
    Pair cost = hirsel_core_test_index_probes(ctx, 4);
    assert(cost.kind == count && cost.available <= 3 * count);
}

// The first slot holds the File, so closing it on the sealed port moves every
// opened Dir. Each id must still reach its own row.
static void moved_dirs(Word ctx) {
    static Word dirs[Opened];
    Word before = hirsel_core_test_index_probes(ctx, 4).kind, value = 0;
    Outcome port = hirsel_core_provide_dir(ctx, 32 * (Opened + 1), 0);
    Word task = spawn(ctx, port.written, opening_server);
    Buffer name = {"x", 1, 0};
    Word file = ok(hirsel_core_host_op(ctx, 0, ok(port), &name, 0, 0));
    for (Word i = 0; i < Opened; ++i) dirs[i] = ok(hirsel_core_host_op(ctx, 43, port.value, &name, 0, 0));
    Join j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && !j.kind && value == 1);
    indexed(ctx, before + Opened + 1);
    hirsel_core_hostfile_drop(ctx, port.written);
    hirsel_core_hostfile_drop(ctx, file);
    indexed(ctx, before + Opened);
    // Take the retired slots, so a stale entry reads another port's empty rows.
    Outcome reuse = hirsel_core_provide_dir(ctx, 32 * (Opened + 1), 0);
    ok(reuse);
    for (Word i = 0; i < Opened; ++i) {
        Word dir = dirs[i * 73 % Opened];
        Outcome r = hirsel_core_host_stat(ctx, 46, dir, &name, 0, 0).outcome;
        assert(!r.status && r.error == 4);
        hirsel_core_hostfile_drop(ctx, dir);
        gone(ctx, hirsel_core_host_stat(ctx, 46, dir, &name, 0, 0).outcome);
    }
    hirsel_core_hostfile_drop(ctx, reuse.written);
    assert(hirsel_core_test_index_probes(ctx, 4).kind == before);
}

static void cross_unit_dir(Word ctx) {
    Outcome dir = hirsel_core_provide_dir(ctx, 65536, 0);
    assert(ok(dir) && dir.written);
    Word server_task = spawn(ctx, dir.written, stat_server);
    Word value = 0;
    assert(!stat_client(ctx, &value, &dir.value));
    // Completing a unit makes its joiner runnable, even if the server is
    // already checking for quiescence on the joiner's dispatcher.
    const Word rounds = 128;
    for (Word i = 0; i < rounds; ++i) {
        Word client = helper(ctx, dir.value, stat_client);
        Join joined = hirsel_core_join(ctx, client, &value, 1);
        assert(!joined.kind && !joined.status && value == 1);
        assert(!stat_client(ctx, &value, &dir.value));
    }

    // An open but blocked connection in a live unit is an internal wait.
    // The server must see quiescence before we drop the last client.
    Word cross[5] = {8};
    Channel c = hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0);
    assert(c.sender && c.receiver && !c.status);
    Word task = helper(ctx, c.receiver, blocked_client);
    Join j = hirsel_core_join(ctx, server_task, &value, 1);
    assert(!j.kind && !j.status && value == 1 + 2 * rounds);
    Buffer path = {"x", 1, 0};
    StatOutcome closed = hirsel_core_host_stat(ctx, 46, dir.value, &path, 0, 0);
    assert(!closed.outcome.status && closed.outcome.error == 4);
    hirsel_core_client_drop(ctx, c.sender);
    j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.kind && !j.status && value == 42);
}

static uint8_t invalid_server(Word ctx, Word *result, Word *input) {
    (void)result;
    Word port = *input;
    Word call = fault == 5 ? request(ctx, port, 22, 0, 0, 0)
              : fault == 6 ? request(ctx, port, 26, 0, 0, 0)
              : request(ctx, port, 0, 0, 4, 0);
    Word tag = 6, value = 42;
    if (fault == 5) tag = 10;
    if (fault == 6) tag = 9;
    if (fault == 0) value = 0;
    if (fault == 1) tag = 8;
    if (fault == 2 || fault == 3) {
        reply(ctx, port, call, 6, 42, 0, 0);
        if (fault == 2) {
            call = request(ctx, port, 9, 0, 0, 0);
            tag = 8;
        } else {
            call = request(ctx, port, 10, 42, 5, 0);
            fill(ctx, port, call, "x", 1, 1);
            tag = 3;
            value = 2;
        }
    }
    Outcome r = hirsel_core_port_reply(ctx, port, call, tag, value, 0, 0, 0, 0, 0, 0);
    assert(r.status == 1);
    return r.status;
}

static void rejected(Word ctx, Buffer *target) {
    Outcome port = hirsel_core_provide_dir(ctx, fault == 4 ? 31 : 64, 0);
    Word task = spawn(ctx, port.written, invalid_server);
    Outcome r = fault == 5 ? hirsel_core_host_op(ctx, 124, port.value, NULL, 0, 0)
              : fault == 6 ? hirsel_core_host_op(ctx, 215, port.value, NULL, 0, 0)
              : hirsel_core_host_op(ctx, 0, port.value, target, 0, 0);
    if (fault == 2 || fault == 3) {
        Word f = ok(r);
        char bytes[6] = "!";
        Buffer buf = {bytes, 1, sizeof bytes};
        r = fault == 2 ? hirsel_core_host_op(ctx, 44, port.value, NULL, 0, 0)
                       : hirsel_core_host_op(ctx, 1, f, &buf, 0, 0);
        assert(buf.len == 1 && bytes[1] == 0);
        hirsel_core_hostfile_drop(ctx, f);
    }
    assert(!r.status && r.error == 4 && !r.value);
    Word value = 0;
    Join j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && j.kind == 1 && j.causes);
    Word *cause = (Word *)j.causes;
    if (fault == 4) assert(cause[0] == 32 && cause[1] == 31 && cause[2] == (1UL << 63) + 6);
    else assert(cause[2] == 0);
    hirsel_core_causes_drop(j.causes);
    hirsel_core_hostfile_drop(ctx, port.written);
}

static uint8_t views_server(Word ctx, Word *result, Word *input) {
    Word port = *input;
    Word call = request(ctx, port, 1, 0, 3, 0);
    field(ctx, call, 1, "sub");
    reply(ctx, port, call, 7, 61, 0, 0);
    reply(ctx, port, request(ctx, port, 26, 61, 0, 0), 10, 1, 0, 0);
    reply(ctx, port, request(ctx, port, 26, 0, 0, 0), 10, 0, 0, 0);
    reply(ctx, port, request(ctx, port, 26, 0, 0, 0), 1, 5, 5, 0);
    reply(ctx, port, request(ctx, port, 22, 61, 0, 0), 9, 7, 0, 0);
    reply(ctx, port, request(ctx, port, 22, 0, 0, 0), 9, 0, 0, 0);
    reply(ctx, port, request(ctx, port, 22, 0, 0, 0), 1, 2, 0, 0);
    call = request(ctx, port, 2, 61, 3, 32);
    field(ctx, call, 1, "tmp");
    fill(ctx, port, call, "A7", 2, 2);
    reply(ctx, port, call, 7, 62, 0, 0);
    call = request(ctx, port, 0, 62, 3, 3);
    field(ctx, call, 1, "app");
    reply(ctx, port, call, 6, 63, 0, 0);
    reply(ctx, port, request(ctx, port, 16, 63, 0, 0), 4, 0, 0, 0);
    reply(ctx, port, request(ctx, port, 23, 63, 0, 0), 4, 7, 0, 0);
    reply(ctx, port, request(ctx, port, 17, 63, 0, 0), 0, 0, 0, 0);
    call = request(ctx, port, 14, 63, 0, 0);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 5, 0, 123, UINT64_MAX, 4294967297UL, 0, 0, 0)));
    reply(ctx, port, request(ctx, port, 18, 63, 0, 0), 0, 0, 0, 0);
    call = request(ctx, port, 25, 61, 5, 3);
    field(ctx, call, 1, "tmpA7");
    field(ctx, call, 2, "bin");
    reply(ctx, port, call, 0, 0, 0, 0);
    call = request(ctx, port, 27, 62, 3, 0);
    field(ctx, call, 1, "app");
    reply(ctx, port, call, 6, 63, 0, 0);
    reply(ctx, port, request(ctx, port, 28, 63, 0, 0), 11, 1, 0, 0);
    reply(ctx, port, request(ctx, port, 20, 63, 0, 0), 0, 0, 0, 0);
    call = request(ctx, port, 29, 62, 3, 3);
    field(ctx, call, 1, "app");
    field(ctx, call, 2, "");
    fill(ctx, port, call, "../x", 4, 0);
    reply(ctx, port, call, 1, 6, 0, 0);
    call = request(ctx, port, 29, 62, 3, 4);
    fill(ctx, port, call, "..", 2, 2);
    fill(ctx, port, call, "/x", 2, 2);
    reply(ctx, port, call, 3, 4, 0, 0);
    call = request(ctx, port, 30, 62, 3, 0);
    field(ctx, call, 1, "app");
    reply(ctx, port, call, 12, 5, 28, 0);
    reply(ctx, port, request(ctx, port, 30, 62, 3, 0), 6, 64, 0, 0);
    reply(ctx, port, request(ctx, port, 18, 64, 0, 0), 0, 0, 0, 0);
    call = request(ctx, port, 31, 62, 3, 4);
    field(ctx, call, 1, "app");
    field(ctx, call, 2, "../x");
    reply(ctx, port, call, 0, 0, 0, 0);
    reply(ctx, port, request(ctx, port, 1, 62, 3, 0), 7, 65, 0, 0);
    reply(ctx, port, request(ctx, port, 27, 65, 3, 0), 6, 66, 0, 0);
    reply(ctx, port, request(ctx, port, 18, 66, 0, 0), 0, 0, 0, 0);
    reply(ctx, port, request(ctx, port, 20, 65, 0, 0), 0, 0, 0, 0);
    reply(ctx, port, request(ctx, port, 20, 62, 0, 0), 0, 0, 0, 0);
    reply(ctx, port, request(ctx, port, 20, 61, 0, 0), 0, 0, 0, 0);
    *result = 1;
    return 0;
}

static void denied(Outcome r) {
    assert(!r.status && r.error == 2 && !r.value && !r.written);
}

static void volume(Word ctx, uint8_t op, Word dir, Word value, Word error) {
    Outcome r = hirsel_core_host_op(ctx, op, dir, NULL, 0, 0);
    assert(!r.status && !r.kind && !r.written && r.value == value && r.error == error);
}

static void views(Word ctx) {
    Buffer sub = {"sub", 3, 0}, app = {"app", 3, 0}, bin = {"bin", 3, 0};
    Buffer bad = {"a/../b", 6, 0}, target = {"../x", 4, 0}, nul = {"a\0b", 3, 0};
    char name[35] = "tmp", bytes[5] = "!";
    Buffer tmp = {name, 3, sizeof name}, buf = {bytes, 1, 4};
    Word plain = ok(hirsel_core_provide_dir(ctx, 32, 0));
    Word none = ok(hirsel_core_host_dir_restrict(ctx, plain, 0, 0));
    assert(none && none != plain);
    denied(hirsel_core_host_dir_restrict(ctx, plain, 1, 0));
    denied(hirsel_core_host_dir_entry(ctx, 83, none, &app, &buf, 0));
    hirsel_core_hostfile_drop(ctx, plain);
    denied(hirsel_core_host_dir_restrict(ctx, none, 0, 0));

    Word root = ok(hirsel_core_served_cell(ctx, 5, 160, 15));
    Word task = spawn(ctx, root, views_server);
    Word dir = ok(hirsel_core_host_op(ctx, 43, root, &sub, 0, 0));
    Word readonly = dir | (1UL << 62);
    volume(ctx, 215, readonly, 1, 0);
    volume(ctx, 215, root, 0, 0);
    volume(ctx, 215, root, 0, 5 | (5UL << 32));
    volume(ctx, 124, readonly, 1, 0);
    volume(ctx, 124, root, 0, 0);
    volume(ctx, 124, root, 0, 2);
    Word temp = ok(hirsel_core_host_op(ctx, 7, dir, &tmp, 0, 0));
    assert(dir && dir != 61 && temp && temp != 62 && dir != temp);
    assert(tmp.len == 5 && !memcmp(name, "tmpA7", 5));
    Word file = ok(hirsel_core_host_op(ctx, 0, temp, &app, 3, 0));
    assert(file && file != 63);
    denied(hirsel_core_host_dir_restrict(ctx, file, 0, 0));
    denied(hirsel_core_host_dir_entry(ctx, 82, file, NULL, NULL, 0));
    assert(!ok(hirsel_core_host_op(ctx, 4, file, NULL, 0, 0)));
    assert(ok(hirsel_core_host_op(ctx, 172, file, NULL, 0, 0)) == 1);
    ok(hirsel_core_host_op(ctx, 5, file, NULL, 0, 0));
    StatOutcome stat = hirsel_core_host_stat(ctx, 47, file, NULL, 0, 0);
    assert(ok(stat.outcome) == 123 && !stat.outcome.kind);
    assert(stat.outcome.written == UINT64_MAX && stat.inode == 4294967297UL);
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    gone(ctx, hirsel_core_host_stat(ctx, 47, file, NULL, 0, 0).outcome);
    denied(hirsel_core_host_dir_entry(ctx, 214, dir | (1UL << 62), &tmp, &bin, 0));
    ok(hirsel_core_host_dir_entry(ctx, 214, dir, &tmp, &bin, 0));

    Word view = ok(hirsel_core_host_dir_restrict(ctx, temp, 3, 0));
    Word links = ok(hirsel_core_host_dir_restrict(ctx, view, 1, 0));
    assert(view != temp && links != view);
    denied(hirsel_core_host_dir_restrict(ctx, links, 2, 0));
    denied(hirsel_core_host_dir_restrict(ctx, temp, 16, 0));
    denied(hirsel_core_host_dir_entry(ctx, 81, view, &nul, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 84, temp, &bad, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 84, temp, &(Buffer){"/a", 2, 0}, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 84, temp, &(Buffer){"a//b", 4, 0}, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 84, temp, &(Buffer){"a/", 2, 0}, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 84, view, &app, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 85, view, &app, &target, 0));
    Word regular = ok(hirsel_core_host_dir_entry(ctx, 81, view, &app, NULL, 0));
    assert(regular && regular != file && regular != 63);
    denied(hirsel_core_host_op(ctx, 2, regular, &app, 0, 0));
    assert(ok(hirsel_core_host_dir_entry(ctx, 82, regular, NULL, NULL, 0)) == 1);
    hirsel_core_hostfile_drop(ctx, regular);
    assert(hirsel_core_host_dir_entry(ctx, 83, links, &app, &buf, 0).error == 6);
    assert(buf.len == 1 && bytes[1] == 0);
    buf.cap = sizeof bytes;
    assert(ok(hirsel_core_host_dir_entry(ctx, 83, links, &app, &buf, 0)) == 4);
    assert(buf.len == 5 && !memcmp(bytes, "!../x", 5));
    Outcome failed = hirsel_core_host_dir_entry(ctx, 84, temp, &app, NULL, 0);
    assert(!failed.status && failed.error == (5 | (28UL << 32)) && failed.written == 1 && !failed.value);
    Word created = ok(hirsel_core_host_dir_entry(ctx, 84, temp, &app, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 82, created, NULL, NULL, 0));
    ok(hirsel_core_host_op(ctx, 3, created, NULL, 0, 0));
    denied(hirsel_core_host_dir_entry(ctx, 85, temp, &app, &nul, 0));
    ok(hirsel_core_host_dir_entry(ctx, 85, temp, &app, &target, 0));

    Word ro = ok(hirsel_core_host_dir_restrict(ctx, links | (1UL << 62), 1, 0));
    Word child = ok(hirsel_core_host_op(ctx, 43, ro, &sub, 0, 0));
    assert((ro & child & (1UL << 62)) != 0);
    denied(hirsel_core_host_dir_restrict(ctx, child, 2, 0));
    denied(hirsel_core_host_op(ctx, 0, child, &app, 3, 0));
    Word other = ok(hirsel_core_host_dir_entry(ctx, 81, child, &app, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 82, other, NULL, NULL, 0));
    ok(hirsel_core_host_op(ctx, 3, other, NULL, 0, 0));
    hirsel_core_hostfile_drop(ctx, child);
    hirsel_core_hostfile_drop(ctx, temp);
    gone(ctx, hirsel_core_host_dir_restrict(ctx, view, 0, 0));
    hirsel_core_hostfile_drop(ctx, dir);
    Word value = 0;
    Join j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && !j.kind && value == 1);
    hirsel_core_hostfile_drop(ctx, root);
}

static uint8_t invalid_link(Word ctx, Word *result, Word *input) {
    (void)result;
    Word call = request(ctx, *input, 29, 0, 3, 4);
    fill(ctx, *input, call, "x\0y", 3, 3);
    Outcome r = hirsel_core_port_reply(ctx, *input, call, 3, 3, 0, 0, 0, 0, 0, 0);
    assert(r.status == 1);
    return r.status;
}

static uint8_t short_temp(Word ctx, Word *result, Word *input) {
    (void)result;
    char bytes[32] = "!";
    Buffer buf = {bytes, 1, sizeof bytes};
    Outcome r = hirsel_core_host_op(ctx, 7, *input, &buf, 0, 19);
    assert(r.status == 1 && buf.len == 1 && bytes[1] == 0);
    return r.status;
}

static void rejected_views(Word ctx) {
    Word port = ok(hirsel_core_served_cell(ctx, 5, 64, 1));
    Word task = spawn(ctx, port, invalid_link);
    char bytes[5] = "!";
    Buffer app = {"app", 3, 0}, buf = {bytes, 1, sizeof bytes};
    Outcome r = hirsel_core_host_dir_entry(ctx, 83, port, &app, &buf, 0);
    assert(!r.status && r.error == 4 && !r.value && !r.written);
    assert(buf.len == 1 && !memcmp(bytes, "!\0\0\0", 5));
    Word value = 0;
    Join j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && j.kind == 1 && j.causes);
    hirsel_core_causes_drop(j.causes);
    task = spawn(ctx, port, short_temp);
    j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && j.kind == 1 && j.causes);
    Word *cause = (Word *)j.causes;
    assert(cause[2] == (1UL << 63) + 1 && cause[3] == 19);
    hirsel_core_causes_drop(j.causes);
    hirsel_core_hostfile_drop(ctx, port);
}

static uint8_t run(Word ctx, Word cfg, Word out) {
    (void)out;
    Word local = hirsel_core_entry_grant(cfg, 0, 0);
    assert(local);
    volume(ctx, 215, local, 0, 0);
    volume(ctx, 124, local | (1UL << 62), 1, 0);
    local_positions(ctx, hirsel_core_entry_grant(cfg, 0, 1));
    local_stream(ctx, hirsel_core_entry_grant(cfg, 0, 1));
    local_durable(ctx, hirsel_core_entry_grant(cfg, 0, 1));
    served_positions(ctx);
    Outcome port = hirsel_core_provide_dir(ctx, 39, 0);
    Word dir = port.value;
    assert(dir && port.written == dir);
    Word task = spawn(ctx, port.written, server);
    char name[8] = "tmp", bytes[8] = "!";
    Buffer tmp = {name, 3, 8}, data = {"draft", 5, 0}, target = {"save", 4, 0};
    Buffer buf = {bytes, 1, 6}, sub = {"sub", 3, 0}, invalid = {"../sub", 6, 0};
    Word f = ok(hirsel_core_host_op(ctx, 119, dir, &tmp, 0, 0));
    assert(f && f != 42 && tmp.len == 5 && !memcmp(name, "tmpZ7", 5));
    Outcome write = hirsel_core_host_op(ctx, 2, f, &data, 0, 0);
    assert(!ok(write) && write.written == 5);
    ok(hirsel_core_host_op(ctx, 16, f, NULL, 0, 0));
    ok(hirsel_core_host_op(ctx, 3, f, NULL, 0, 0));
    hirsel_core_hostfile_drop(ctx, f);
    ok(hirsel_core_host_op(ctx, 3, f, NULL, 0, 0));
    Word ro = dir | (1UL << 62);
    assert(hirsel_core_host_dir_entry(ctx, 14, ro, &tmp, &target, 0).error == 2);
    ok(hirsel_core_host_dir_entry(ctx, 14, dir, &tmp, &target, 0));
    Word full = 5 | (28UL << 32);
    assert(hirsel_core_host_op(ctx, 17, dir, NULL, 0, 0).error == full);
    StatOutcome stat = hirsel_core_host_stat(ctx, 46, ro, &target, 0, 0);
    assert(ok(stat.outcome) == 123 && stat.outcome.kind == 2);
    assert(stat.outcome.written == UINT64_MAX && stat.inode == 4294967297UL);
    Buffer park = {wake, sizeof wake - 1, 0};
    stat = hirsel_core_host_stat(ctx, 46, dir, &park, 0, 0);
    assert(!stat.outcome.status && stat.outcome.error == 1 && !stat.inode);
    assert(!stat.outcome.value && !stat.outcome.written && !stat.outcome.kind);
    Word next = ok(hirsel_core_host_op(ctx, 0, dir, &target, 4, 0));
    assert(next && next != f && next != 42);
    assert(ok(hirsel_core_host_op(ctx, 1, next, &buf, 0, 0)) == 5);
    assert(buf.len == 6 && !memcmp(bytes, "!draft", 6));
    assert(hirsel_core_host_op(ctx, 1, next, &buf, 0, 0).error == 6);
    write = hirsel_core_host_op(ctx, 2, next, &data, 0, 0);
    assert(write.written == 2 && write.error == full && !write.status);
    hirsel_core_hostfile_drop(ctx, next);
    hirsel_core_hostfile_drop(ctx, next);
    assert(hirsel_core_host_op(ctx, 44, dir, &invalid, 0, 0).error == 2);
    Word entries = ok(hirsel_core_host_op(ctx, 44, dir, &sub, 0, 0));
    assert(entries && entries != next && entries != 42);
    buf.len = 1;
    buf.cap = 8;
    assert(hirsel_core_host_op(ctx, 1, entries, &buf, 0, 0).error == 4);
    assert(ok(hirsel_core_host_op(ctx, 45, entries, &buf, 0, 0)) == 1);
    assert(buf.len == 8 && !memcmp(bytes, "!\0\4\0save", 8));
    hirsel_core_hostfile_drop(ctx, entries);
    ok(hirsel_core_host_op(ctx, 8, dir, &target, 0, 0));
    tmp.len = 3;
    assert(hirsel_core_host_op(ctx, 119, dir, &tmp, 0, 0).error == 3);
    assert(tmp.len == 3 && !memcmp(name, "tmpZ7", 5));
    Word value = 0;
    Join j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && !j.kind && value == 1);
    cancelled_stat(ctx, dir);
    views(ctx);
    rejected_views(ctx);
    sealed_streams(ctx);
    foreign_reply(ctx);
    hirsel_core_hostfile_drop(ctx, dir);
    for (fault = 0; fault <= 6; fault++) rejected(ctx, &target);
    preempted_client(ctx, &target);
    cross_unit_dir(ctx);
    withdraw_dir(ctx);
    moved_dirs(ctx);
    return 0;
}

static uint8_t inspect(Word ctx, Word cfg, Word out) {
    (void)out;
    Buffer sub = {"sub", 3, 0}, app = {"app", 3, 0}, link = {"link", 4, 0};
    char bytes[6] = "!";
    Buffer buf = {bytes, 1, sizeof bytes};
    for (unsigned i = 0; i < 2; ++i) {
        Word plain = hirsel_core_entry_grant(cfg, 0, i);
        Word empty = ok(hirsel_core_host_dir_restrict(ctx, plain, 0, 0));
        denied(hirsel_core_host_dir_restrict(ctx, empty, 1, 0));
        denied(hirsel_core_host_dir_restrict(ctx, plain, 1, 0));
        Word child = ok(hirsel_core_host_op(ctx, 43, plain, &sub, 0, 0));
        Word f = ok(hirsel_core_host_dir_entry(ctx, 81, child, &app, NULL, 0));
        denied(hirsel_core_host_dir_entry(ctx, 82, f, NULL, NULL, 0));
        denied(hirsel_core_host_dir_entry(ctx, 83, child, &link, &buf, 0));
        ok(hirsel_core_host_op(ctx, 3, f, NULL, 0, 0));
    }
    Word view = hirsel_core_entry_grant(cfg, 0, 2);
    Word root = ok(hirsel_core_host_dir_restrict(ctx, view | (1UL << 62), 3, 0));
    Word dir = ok(hirsel_core_host_op(ctx, 43, root, &sub, 0, 0));
    Word file = ok(hirsel_core_host_dir_entry(ctx, 81, dir, &app, NULL, 0));
    assert(ok(hirsel_core_host_dir_entry(ctx, 82, file, NULL, NULL, 0)) == 1);
    assert(!chmod("sub/app", 0611));
    assert(ok(hirsel_core_host_dir_entry(ctx, 82, file, NULL, NULL, 0)) == 0);
    assert(!chmod("sub/app", 0700));
    denied(file_at(ctx, 38, file, 0, (Word)&buf));
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    for (uint8_t mode = 1; mode <= 6; ++mode)
        denied(hirsel_core_host_op(ctx, 0, dir, &app, mode, 0));
    denied(hirsel_core_host_dir_entry(ctx, 84, dir, &app, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 85, dir, &app, &link, 0));
    denied(hirsel_core_host_dir_restrict(ctx, dir, 4, 0));
    denied(hirsel_core_host_dir_restrict(ctx, dir, 32, 0));
    denied(hirsel_core_host_op(ctx, 43, dir, &link, 0, 0));
    Buffer bad[] = {{"..", 2, 0}, {".", 1, 0}, {"a/../b", 6, 0}, {"/a", 2, 0}, {"a//b", 4, 0},
                    {"a/", 2, 0}, {"link/x", 6, 0}, {"a\0b", 3, 0}, {"", 0, 0}};
    for (unsigned i = 0; i < sizeof bad / sizeof *bad; ++i)
        denied(hirsel_core_host_dir_entry(ctx, 83, dir, &bad[i], &buf, 0));
    assert(hirsel_core_host_dir_entry(ctx, 83, dir, &(Buffer){"a/b", 3, 0}, &buf, 0).error == 1);
    Word classify = ok(hirsel_core_host_dir_restrict(ctx, dir, 2, 0));
    denied(hirsel_core_host_dir_entry(ctx, 83, classify, &link, &buf, 0));
    file = ok(hirsel_core_host_op(ctx, 0, classify, &app, 0, 0));
    char content[6];
    Buffer text = {content, 0, sizeof content};
    assert(ok(hirsel_core_host_op(ctx, 1, file, &text, 0, 0)) == 4 && text.len == 4 && !memcmp(content, "tool", 4));
    denied(hirsel_core_host_op(ctx, 2, file, &text, 0, 0));
    assert(ok(hirsel_core_host_dir_entry(ctx, 82, file, NULL, NULL, 0)) == 1);
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    Word links = hirsel_core_entry_grant(cfg, 0, 3);
    links = ok(hirsel_core_host_op(ctx, 43, links, &sub, 0, 0));
    file = ok(hirsel_core_host_dir_entry(ctx, 81, links, &app, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 82, file, NULL, NULL, 0));
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    Word none = ok(hirsel_core_host_dir_restrict(ctx, links, 0, 0));
    denied(hirsel_core_host_op(ctx, 43, none, &(Buffer){"..", 2, 0}, 0, 0));
    denied(hirsel_core_host_dir_restrict(ctx, none, 1, 0));
    denied(hirsel_core_host_dir_entry(ctx, 83, none, &link, &buf, 0));
    denied(hirsel_core_host_op(ctx, 0, none, &app, 3, 0));
    buf.cap = 5;
    assert(hirsel_core_host_dir_entry(ctx, 83, links, &link, &buf, 0).error == 6);
    assert(buf.len == 1 && !memcmp(bytes, "!\0\0\0\0", 6));
    buf.cap = sizeof bytes;
    assert(ok(hirsel_core_host_dir_entry(ctx, 83, links, &link, &buf, 0)) == 5);
    assert(buf.len == 6 && !memcmp(bytes, "!../x\xff", 6));
    Word installed = hirsel_core_entry_grant(cfg, 0, 4);
    denied(hirsel_core_host_dir_restrict(ctx, installed, 1, 0));
    denied(hirsel_core_host_op(ctx, 0, installed, &app, 3, 0));
    return 0;
}

static void launch_views(void) {
    char tmp[] = "inspection-XXXXXX";
    assert(mkdtemp(tmp) && !chdir(tmp) && !mkdir("sub", 0700));
    FILE *f = fopen("sub/app", "wx");
    assert(f && fputs("tool", f) >= 0 && !fclose(f) && !chmod("sub/app", 0700) && !symlink("../x\xff", "sub/link"));
    Word params[] = {0, 0, 0, 1, 0, 2, 0, 3, 0, 4};
#define SLOT(s) (Word)(s), sizeof(s) - 1
    Word dirs[] = {SLOT("."), SLOT("\0ro:."), SLOT("\0view:ro:read_link_data,classify_executable:."),
                   SLOT("\0view:ro:read_link_data:."), SLOT("\0in:.")};
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = 5, [7] = (Word)params, [8] = 5};
    assert(!hirsel_core_os_run(input, 0, inspect));
    Word invalid[][2] = {{SLOT("\0view:rw:create_link,create_link:.")}, {SLOT("\0view:rw:unknown:.")},
                         {SLOT("\0view:ro:create_link:.")}, {SLOT("\0view:ro:create_executable:.")},
                         {SLOT("\0view:ro:read_link_data,read_link_data:.")},
                         {SLOT("\0view:ro:unknown:.")}, {SLOT("\0view:ro:read_link_data:.\0x")},
                         {SLOT("\0in:..")}, {SLOT("\0in:/")}};
#undef SLOT
    for (unsigned i = 0; i < sizeof invalid / sizeof *invalid; ++i) {
        input[3] = (Word)invalid[i];
        input[4] = input[8] = 1;
        assert(hirsel_core_os_run(input, 0, inspect) == 103);
    }
    assert(!unlink("sub/app") && !unlink("sub/link") && !rmdir("sub"));
    assert(!chdir("..") && !rmdir(tmp));
}

static uint8_t note_body(Word ctx, Word cfg, Word out) {
    (void)out;
    Buffer note = {"note", 4, 0};
    Word file = ok(hirsel_core_host_op(ctx, 0, hirsel_core_entry_grant(cfg, 0, 0), &note, 2, 0));
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    return 0;
}

static uint8_t note_launch(const char *slot, Word size, const char *extra, Word extra_size) {
    Word params[] = {0, 0, 0, 1}, dirs[] = {(Word)slot, size, (Word)extra, extra_size};
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = extra ? 2 : 1, [7] = (Word)params, [8] = extra ? 2 : 1};
    return hirsel_core_os_run(input, 0, note_body);
}

static void noted(const char *dir) {
    struct stat st;
    char path[256];
    assert(!stat(dir, &st) && S_ISDIR(st.st_mode) && (st.st_mode & 0777) == 0700);
    snprintf(path, sizeof path, "%s/note", dir);
    assert(!unlink(path) && !rmdir(dir));
}

// A writable directory grant creates what is missing. A scoped one takes its base
// from an absolute XDG variable, then from HOME.
static void launch_missing(void) {
#define SLOT(s) (s), sizeof(s) - 1
    char tmp[] = "missing-XXXXXX", here[4096];
    assert(mkdtemp(tmp) && !chdir(tmp) && getcwd(here, sizeof here) && !mkdir("home", 0700));
    char base[4200], home[4200];
    snprintf(base, sizeof base, "%s/base", here);
    snprintf(home, sizeof home, "%s/home", here);
    static const struct { const char *slot; Word size; const char *variable, *fallback; } forms[] = {
        {SLOT("\0xdg-config:app"), "XDG_CONFIG_HOME", "home/.config/app"},
        {SLOT("\0xdg-cache:app"), "XDG_CACHE_HOME", "home/.cache/app"},
        {SLOT("\0xdg-data:app"), "XDG_DATA_HOME", "home/.local/share/app"},
        {SLOT("\0xdg-state:app"), "XDG_STATE_HOME", "home/.local/state/app"}};
    for (unsigned i = 0; i < 4; ++i) {
        assert(!setenv("HOME", home, 1) && !setenv(forms[i].variable, base, 1));
        assert(!note_launch(forms[i].slot, forms[i].size, NULL, 0));
        noted("base/app");
        assert(!rmdir("base") && !setenv(forms[i].variable, "base", 1));
        assert(!note_launch(forms[i].slot, forms[i].size, NULL, 0));
        noted(forms[i].fallback);
        assert(!setenv("HOME", "home", 1) && note_launch(forms[i].slot, forms[i].size, NULL, 0) == 103);
        assert(access("base", F_OK));
        assert(!unsetenv(forms[i].variable));
    }
    assert(!rmdir("home/.config") && !rmdir("home/.cache") && !rmdir("home/.local/share")
           && !rmdir("home/.local/state") && !rmdir("home/.local"));
    assert(!setenv("HOME", home, 1));
    static const struct { const char *slot; Word size; } bad[] = {
        {SLOT("\0xdg-config:")}, {SLOT("\0xdg-config:..")}, {SLOT("\0xdg-config:a/b")},
        {SLOT("\0xdg-config:.a")}, {SLOT("\0xdg-config")}, {SLOT("\0xdg-music:app")},
        {SLOT("\0xdg-data:-flag")},
        {SLOT("\0xdg-data:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")},
        {SLOT("\0ro:absent")}, {SLOT("absent/../over")}};
    for (unsigned i = 0; i < sizeof bad / sizeof *bad; ++i)
        assert(note_launch(bad[i].slot, bad[i].size, NULL, 0) == 103);
    // Only a scoped slot takes its base from the environment. The same text as a path does not.
    assert(!setenv("XDG_CONFIG_HOME", base, 1) && !note_launch(SLOT("./xdg-config:x"), NULL, 0));
    noted("xdg-config:x");
    assert(access("base", F_OK) && !unsetenv("XDG_CONFIG_HOME"));
    // The second grant is refused before the first directory is created.
    assert(note_launch(SLOT("first/new"), SLOT("\0ro:none")) == 103 && access("first", F_OK));
    assert(!note_launch(SLOT("deep/er/"), NULL, 0));
    noted("deep/er");
    assert(!symlink("gone", "deep/dangling") && !symlink("home", "way"));
    assert(note_launch(SLOT("deep/dangling"), NULL, 0) == 103);
    assert(note_launch(SLOT("deep/dangling/x"), NULL, 0) == 103 && access("gone", F_OK));
    assert(!note_launch(SLOT("way/there"), NULL, 0));
    noted("home/there");
    assert(!unlink("deep/dangling") && !unlink("way") && !rmdir("deep") && !rmdir("home"));
    assert(!rmdir("absent"));
    assert(!chdir("..") && !rmdir(tmp));
#undef SLOT
}

static unsigned count_open_fds(void) {
    DIR *d = opendir("/proc/self/fd");
    assert(d);
    unsigned count = 0;
    while (readdir(d)) count++;
    closedir(d);
    return count;
}

static uint8_t sync_dir_at_body(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    assert(dir);
    Buffer nested = {"a/b/c", 5, 0}, parent = {"a/b", 3, 0};
    Buffer dot = {".", 1, 0}, empty = {"", 0, 0};
    assert(!ok(hirsel_core_host_dir_entry(ctx, 86, dir, &nested, NULL, 0)));
    assert(!ok(hirsel_core_host_dir_entry(ctx, 86, dir, &parent, NULL, 0)));
    assert(!ok(hirsel_core_host_dir_entry(ctx, 86, dir, &dot, NULL, 0)));
    assert(!ok(hirsel_core_host_dir_entry(ctx, 86, dir, &empty, NULL, 0)));
    assert(!ok(hirsel_core_host_dir_entry(ctx, 86, dir | (1UL << 62), &nested, NULL, 0)));

    Buffer bad[] = {
        {"sym", 3, 0}, {"mid/b/c", 7, 0}, {"..", 2, 0}, {"../x", 4, 0},
        {"a/../b", 6, 0}, {"/tmp", 4, 0}, {"a/", 2, 0}, {"a//b", 4, 0},
        {"a/./b", 5, 0}, {"a\0b", 3, 0}
    };
    for (unsigned i = 0; i < sizeof bad / sizeof *bad; ++i)
        denied(hirsel_core_host_dir_entry(ctx, 86, dir, &bad[i], NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 86, dir, NULL, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 86, dir, &nested, &dot, 0));

    Buffer regular_file = {"a/b/file", 8, 0};
    denied(hirsel_core_host_dir_entry(ctx, 86, dir, &regular_file, NULL, 0));
    Buffer missing = {"a/missing", 9, 0};
    Outcome nf = hirsel_core_host_dir_entry(ctx, 86, dir, &missing, NULL, 0);
    assert(!nf.status && nf.error == 1);

    unsigned fd_before = count_open_fds();
    char rel[16];
    for (unsigned i = 0; i < 1120; ++i) {
        int len = snprintf(rel, sizeof rel, "d/%04u", i);
        assert(len > 0);
        Buffer b = {rel, (Word)len, 0};
        assert(!ok(hirsel_core_host_dir_entry(ctx, 86, dir, &b, NULL, 0)));
    }
    unsigned fd_after = count_open_fds();
    assert(fd_after <= fd_before + 2);
    return 0;
}

static void launch_sync_dir_at(void) {
    char tmp[] = "sync-dir-at-XXXXXX";
    assert(mkdtemp(tmp) && !chdir(tmp));
    assert(!mkdir("a", 0700) && !mkdir("a/b", 0700) && !mkdir("a/b/c", 0700));
    FILE *f = fopen("a/b/file", "wx");
    assert(f && !fclose(f));
    assert(!symlink("a/b", "sym") && !symlink("a", "mid"));
    assert(!mkdir("d", 0700));
    char rel[16];
    for (unsigned i = 0; i < 1120; ++i) {
        int len = snprintf(rel, sizeof rel, "d/%04u", i);
        assert(len > 0 && !mkdir(rel, 0700));
    }
    Word params[] = {0, 0};
    Word dirs[] = {(Word)".", 1};
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = 1, [7] = (Word)params, [8] = 1};
    assert(!hirsel_core_os_run(input, 0, sync_dir_at_body));
    for (unsigned i = 0; i < 1120; ++i) {
        int len = snprintf(rel, sizeof rel, "d/%04u", i);
        assert(len > 0 && !rmdir(rel));
    }
    assert(!rmdir("d") && !unlink("mid") && !unlink("sym") && !unlink("a/b/file"));
    assert(!rmdir("a/b/c") && !rmdir("a/b") && !rmdir("a"));
    assert(!chdir("..") && !rmdir(tmp));
}

static Word entry_mode(const char *path) {
    struct stat st;
    return lstat(path, &st) ? 0 : st.st_mode & (S_IFMT | 0777);
}

// full/leaf holds ref and link. Mode 0111 lets it be searched but not listed.
static void search_only(Word ctx, Word dir, Word ro) {
    char bytes[16];
    Buffer leaf = {"full/leaf", 9, 0}, ref = {"ref", 3, 0}, up = {"up", 2, 0}, dot = {".", 1, 0};
    Buffer sub = {"full/leaf/sub", 13, 0}, moved = {"full/leaf/sub/dir", 17, 0}, below = {"sub", 3, 0};
    Buffer kept = {"full/leaf/sub/ref", 17, 0}, taken = {"full/ref", 8, 0}, buf = {bytes, 0, sizeof bytes};
    Word views[] = {dir, ro};
    ok(hirsel_core_host_op(ctx, 6, dir, &sub, 0, 0));
    assert(!chmod("full/leaf", 0111));
    unsigned fds = count_open_fds();
    for (unsigned v = 0; v < 2; ++v) {
        Word child = ok(hirsel_core_host_op(ctx, 43, views[v], &leaf, 0, 0));
        assert(ok(hirsel_core_host_stat(ctx, 46, child, &ref, 0, 0).outcome) == 4);
        Word file = ok(hirsel_core_host_op(ctx, 0, child, &ref, 0, 0));
        buf.len = 0;
        assert(ok(hirsel_core_host_op(ctx, 1, file, &buf, 0, 0)) == 4 && !memcmp(bytes, "main", 4));
        ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
        ok(hirsel_core_host_op(ctx, 43, child, &below, 0, 0));
        denied(hirsel_core_host_op(ctx, 0, child, &up, 0, 0));
        denied(hirsel_core_host_op(ctx, 43, child, &up, 0, 0));
        denied(hirsel_core_host_op(ctx, 43, child, &(Buffer){"..", 2, 0}, 0, 0));
        // Root may list any directory.
        if (geteuid()) {
            denied(hirsel_core_host_op(ctx, 44, views[v], &leaf, 0, 0));
            denied(hirsel_core_host_op(ctx, 44, child, NULL, 0, 0));
            denied(hirsel_core_host_dir_entry(ctx, 86, child, &dot, NULL, 0));
        }
    }
    // Each view keeps its two child directories open.
    assert(count_open_fds() == fds + 4);
    ok(hirsel_core_host_op(ctx, 6, dir, &moved, 0, 0));
    ok(hirsel_core_host_op(ctx, 9, dir, &moved, 0, 0));
    assert(!link("full/leaf/ref", "full/leaf/sub/ref"));
    ok(hirsel_core_host_dir_entry(ctx, 14, dir, &kept, &taken, 0));
    ok(hirsel_core_host_op(ctx, 8, dir, &taken, 0, 0));
    assert(!chmod("full/leaf", 0700) && !rmdir("full/leaf/sub"));
}

static void nested_names(Word ctx, Word dir, Word ro) {
    char bytes[16];
    Buffer nested = {"full/leaf/ref", 13, 0}, text = {"main", 4, 0}, buf = {bytes, 0, sizeof bytes};
    Buffer fresh = {"full/leaf/new", 13, 0}, missing[] = {{"full/none", 9, 0}, {"none/ref", 8, 0}};
    Buffer link = {"full/leaf/link", 14, 0}, tmp = {(char[64]){"full/leaf/t"}, 11, 64};
    Buffer inside = {"full/leaf/up/ref", 16, 0};
    Buffer refused[] = {{"door/safe", 9, 0}, {"full/up/safe", 12, 0}, {"../outside/safe", 15, 0}, {"full/../kept", 12, 0}, {"full/..", 7, 0},
                        {"/tmp", 4, 0}, {"full//inner", 11, 0}, {"full/./inner", 12, 0}, {"full/", 5, 0},
                        {"abcdefgh/../kept", 16, 0}, {"abcdefgh\0ij", 11, 0},
                        {"full/in\0er", 10, 0}, {"kept/x", 6, 0}, {"..", 2, 0}, {"", 0, 0}};
    unsigned fds = count_open_fds();
    assert(!mkdir("full/leaf", 0700) && !symlink("../../outside", "full/up"));
    assert(!symlink("../leaf", "full/leaf/up") && !symlink("ref", "full/leaf/link"));

    Word file = ok(hirsel_core_host_op(ctx, 0, dir, &nested, 3, 0));
    Outcome wrote = hirsel_core_host_op(ctx, 2, file, &text, 0, 0);
    assert(!ok(wrote) && wrote.written == 4);
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    assert(!chmod("full/leaf", 0100));
    Word views[] = {dir, ro};
    for (unsigned v = 0; v < 2; ++v) {
        struct stat st;
        StatOutcome stat = hirsel_core_host_stat(ctx, 46, views[v], &nested, 0, 0);
        assert(ok(stat.outcome) == 4 && stat.outcome.kind == 0);
        assert(!lstat("full/leaf/ref", &st) && stat.inode == st.st_ino);
        stat = hirsel_core_host_stat(ctx, 46, views[v], &link, 0, 0);
        assert(!stat.outcome.error && stat.outcome.kind == 2);
        assert(hirsel_core_host_stat(ctx, 46, views[v], &inside, 0, 0).inode == st.st_ino);
        Buffer *names[] = {&nested, &inside, &link};
        for (unsigned i = 0; i < 3; ++i) {
            file = ok(hirsel_core_host_op(ctx, 0, views[v], names[i], 0, 0));
            buf.len = 0;
            assert(ok(hirsel_core_host_op(ctx, 1, file, &buf, 0, 0)) == 4 && !memcmp(bytes, "main", 4));
            ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
        }
        for (unsigned i = 0; i < 2; ++i) {
            assert(hirsel_core_host_stat(ctx, 46, views[v], &missing[i], 0, 0).outcome.error == 1);
            assert(hirsel_core_host_op(ctx, 0, views[v], &missing[i], 0, 0).error == 1);
        }
        for (unsigned i = 0; i < sizeof refused / sizeof *refused; ++i) {
            denied(hirsel_core_host_stat(ctx, 46, views[v], &refused[i], 0, 0).outcome);
            denied(hirsel_core_host_op(ctx, 0, views[v], &refused[i], 0, 0));
            denied(hirsel_core_host_op(ctx, 0, views[v], &refused[i], 2, 0));
            denied(hirsel_core_host_dir_entry(ctx, 81, views[v], &refused[i], NULL, 0));
        }
        // A regular open follows no link, even one that stays inside.
        denied(hirsel_core_host_dir_entry(ctx, 81, views[v], &inside, NULL, 0));
        denied(hirsel_core_host_dir_entry(ctx, 81, views[v], &link, NULL, 0));
        for (unsigned i = 0; i < 2; ++i)
            assert(hirsel_core_host_dir_entry(ctx, 81, views[v], &missing[i], NULL, 0).error == 1);
        char deep[4096];
        for (unsigned i = 0; i < sizeof deep; ++i) deep[i] = i % 2 && i + 1 < sizeof deep ? '/' : 'n';
        Buffer longest = {deep, 4095, 0}, over = {deep, 4096, 0};
        Word absent = hirsel_core_host_dir_entry(ctx, 81, views[v], &longest, NULL, 0).error;
#ifdef __APPLE__
        assert(absent == ((Word)ENAMETOOLONG << 32 | 5));
#else
        assert(absent == 1);
#endif
        assert(hirsel_core_host_dir_entry(ctx, 81, views[v], &over, NULL, 0).error == ((Word)36 << 32 | 5));
        file = ok(hirsel_core_host_dir_entry(ctx, 81, views[v], &nested, NULL, 0));
        denied(hirsel_core_host_op(ctx, 2, file, &text, 0, 0));
        assert(ok(hirsel_core_host_dir_entry(ctx, 82, file, NULL, NULL, 0)) == 0);
        ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    }
    assert(!chmod("full/leaf", 0700));
    search_only(ctx, dir, ro);
    for (uint8_t mode = 1; mode <= 6; ++mode) {
        denied(hirsel_core_host_op(ctx, 0, ro, &nested, mode, 0));
        denied(hirsel_core_host_op(ctx, 0, ro, &fresh, mode, 0));
    }
    assert(!entry_mode("full/leaf/new") && entry_mode("../outside/safe") == (S_IFREG | 0600));

    // read_link, create_executable and create_link take nested RawPaths and refuse parent links.
    // Temporary file/dir prefixes remain single components (no slash).
    buf.len = 0;
    assert(ok(hirsel_core_host_dir_entry(ctx, 83, dir, &link, &buf, 0)) == 3);
    assert(buf.len == 3 && !memcmp(bytes, "ref", 3));
    file = ok(hirsel_core_host_dir_entry(ctx, 84, dir, &fresh, NULL, 0));
    assert(entry_mode("full/leaf/new") == (S_IFREG | 0775));
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    assert(!unlink("full/leaf/new"));
    ok(hirsel_core_host_dir_entry(ctx, 85, dir, &fresh, &text, 0));
    assert((entry_mode("full/leaf/new") & S_IFMT) == S_IFLNK);
    buf.len = 0;
    assert(ok(hirsel_core_host_dir_entry(ctx, 83, dir, &fresh, &buf, 0)) == 4);
    assert(buf.len == 4 && !memcmp(bytes, "main", 4));
    assert(!unlink("full/leaf/new"));
    Buffer link_parents[] = {{"full/leaf/up/link", 17, 0}, {"full/leaf/up/new", 16, 0}};
    denied(hirsel_core_host_dir_entry(ctx, 83, dir, &link_parents[0], &buf, 0));
    denied(hirsel_core_host_dir_entry(ctx, 84, dir, &link_parents[1], NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 85, dir, &link_parents[1], &text, 0));
    for (unsigned i = 0; i < sizeof refused / sizeof *refused; ++i) {
        denied(hirsel_core_host_dir_entry(ctx, 83, dir, &refused[i], &buf, 0));
        denied(hirsel_core_host_dir_entry(ctx, 84, dir, &refused[i], NULL, 0));
        denied(hirsel_core_host_dir_entry(ctx, 85, dir, &refused[i], &text, 0));
    }
    denied(hirsel_core_host_op(ctx, 119, dir, &tmp, 0, 0));
    denied(hirsel_core_host_op(ctx, 7, dir, &tmp, 0, 0));
    assert(tmp.len == 11);
    // The directories search_only opened stay open until the launch ends.
    assert(!entry_mode("full/leaf/new") && count_open_fds() == fds + 4);
    assert(!unlink("full/leaf/ref") && !unlink("full/leaf/link") && !unlink("full/leaf/up"));
    assert(!rmdir("full/leaf") && !unlink("full/up"));
}

static void refuses_changes(Word ctx, Word dir) {
    char name[64] = "tmp", bytes[1100];
    Buffer kept = {"kept", 4, 0}, full = {"full", 4, 0}, fresh = {"fresh", 5, 0};
    Buffer tmp = {name, 3, sizeof name}, buf = {bytes, 0, sizeof bytes};
    denied(hirsel_core_host_op(ctx, 6, dir, &fresh, 0, 0));
    denied(hirsel_core_host_op(ctx, 7, dir, &tmp, 0, 0));
    denied(hirsel_core_host_op(ctx, 119, dir, &tmp, 0, 0));
    denied(hirsel_core_host_op(ctx, 8, dir, &kept, 0, 0));
    denied(hirsel_core_host_op(ctx, 9, dir, &full, 0, 0));
    denied(hirsel_core_host_dir_entry(ctx, 14, dir, &kept, &fresh, 0));
    denied(hirsel_core_host_dir_entry(ctx, 214, dir, &full, &fresh, 0));
    denied(hirsel_core_host_dir_entry(ctx, 84, dir, &fresh, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 85, dir, &fresh, &kept, 0));
    assert(tmp.len == 3 && access("fresh", F_OK) == -1);
    ok(hirsel_core_host_op(ctx, 17, dir, NULL, 0, 0));
    Word entries = ok(hirsel_core_host_op(ctx, 44, dir, &full, 0, 0));
    assert(ok(hirsel_core_host_op(ctx, 45, entries, &buf, 0, 0)) == 1);
    assert(buf.len == 8 && !memcmp(bytes, "\0\5\0inner", 8));
    ok(hirsel_core_host_op(ctx, 3, entries, NULL, 0, 0));
}

typedef struct { uint8_t op, mode; Word handle; Buffer *operand; } Request;

static uint8_t requested(Word ctx, Word *result, Word *input) {
    (void)result;
    Request *q = (Request *)*input;
    Outcome r = q->op == 46 ? hirsel_core_host_stat(ctx, 46, q->handle, q->operand, 0, 0).outcome
                            : hirsel_core_host_op(ctx, q->op, q->handle, q->operand, q->mode, 0);
    assert(r.status == 1);
    return r.status;
}

// CONC-7: a cancelled task's next operation ends it before the operation has any effect.
static void cancelled_files(Word ctx, Word dir) {
    char bytes[8];
    Buffer kept = {"kept", 4, 0}, never = {"never", 5, 0}, bad = {"bad", 3, 0}, room = {bytes, 0, 8};
    Word file = ok(hirsel_core_host_op(ctx, 0, dir, &kept, 1, 0));
    Word source = ok(hirsel_core_host_op(ctx, 0, dir, &kept, 0, 0));
    Request rows[] = {{0, 1, dir, &never}, {1, 0, source, &room}, {2, 0, file, &bad},
                      {6, 0, dir, &never}, {8, 0, dir, &kept}, {46, 0, dir, &kept}};
    for (unsigned i = 0; i < sizeof rows / sizeof *rows; ++i) {
        Word value = 0, task = spawn(ctx, (Word)&rows[i], requested);
        hirsel_core_cancel(ctx, task);
        Join j = hirsel_core_join(ctx, task, &value, 1);
        assert(!j.status && j.kind == 2 && j.causes);
        hirsel_core_causes_drop(j.causes);
    }
    struct stat st;
    assert(access("never", F_OK) && !stat("kept", &st) && !st.st_size);
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    ok(hirsel_core_host_op(ctx, 3, source, NULL, 0, 0));
}

static uint8_t writable_views(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0), plain = hirsel_core_entry_grant(cfg, 0, 1);
    refuses_changes(ctx, dir | (1UL << 62));
    refuses_changes(ctx, hirsel_core_entry_grant(cfg, 0, 2));
    nested_names(ctx, dir, hirsel_core_entry_grant(cfg, 0, 2));

    char name[64] = "tmp", bytes[8192];
    Buffer sub = {"sub", 3, 0}, deep = {"sub/deep", 8, 0}, tool = {"tool", 4, 0}, link = {"link", 4, 0};
    Buffer away = {"../outside", 10, 0}, moved = {"sub/moved", 9, 0}, full = {"full", 4, 0};
    Buffer kept = {"kept", 4, 0}, through = {"door/x", 6, 0}, tmp = {name, 3, sizeof name};
    Buffer fresh = {"fresh", 5, 0};
    Buffer buf = {bytes, 0, sizeof bytes};
    unsigned fds = count_open_fds();

    // Creation rights are separate from plain write access.
    denied(hirsel_core_host_dir_entry(ctx, 84, plain, &tool, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 85, plain, &link, &away, 0));
    Word programs = ok(hirsel_core_host_dir_restrict(ctx, dir, 4, 0));
    Word links = ok(hirsel_core_host_dir_restrict(ctx, dir, 8, 0));
    denied(hirsel_core_host_dir_entry(ctx, 85, programs, &link, &away, 0));
    denied(hirsel_core_host_dir_entry(ctx, 84, links, &tool, NULL, 0));
    denied(hirsel_core_host_dir_restrict(ctx, programs, 12, 0));
    assert(hirsel_core_host_dir_entry(ctx, 84, dir, &deep, NULL, 0).error == 1);
    denied(hirsel_core_host_dir_entry(ctx, 84, dir, &through, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 84, dir, &away, NULL, 0));

    static const struct { mode_t mask, file, program; } masks[] = {{0022, 0644, 0755}, {0002, 0664, 0775}};
    Word file;
    for (unsigned i = 0; i < 2; ++i) {
        umask(masks[i].mask);
        ok(hirsel_core_host_op(ctx, 3, ok(hirsel_core_host_op(ctx, 0, dir, &fresh, 4, 0)), NULL, 0, 0));
        ok(hirsel_core_host_op(ctx, 6, dir, &sub, 0, 0));
        ok(hirsel_core_host_op(ctx, 3, ok(hirsel_core_host_dir_entry(ctx, 84, dir, &tool, NULL, 0)), NULL, 0, 0));
        assert(entry_mode("fresh") == (S_IFREG | masks[i].file));
        assert(entry_mode("sub") == (S_IFDIR | masks[i].program));
        assert(entry_mode("tool") == (S_IFREG | masks[i].program));
        assert(!unlink("fresh") && !rmdir("sub") && !unlink("tool"));
    }
    umask(0100);
    Outcome unusable = hirsel_core_host_dir_entry(ctx, 84, dir, &tool, NULL, 0);
    assert(unusable.error == 2 && unusable.written == 1 && !unlink("tool"));
    umask(0002);
    file = ok(hirsel_core_host_dir_entry(ctx, 84, programs, &tool, NULL, 0));
    assert(entry_mode("tool") == (S_IFREG | 0775));
    Buffer text = {"abc", 3, 0};
    Outcome wrote = hirsel_core_host_op(ctx, 2, file, &text, 0, 0);
    assert(!ok(wrote) && wrote.written == 3);
    denied(hirsel_core_host_dir_entry(ctx, 82, file, NULL, NULL, 0));
    ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
    assert(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0).error == 4);
    assert(hirsel_core_host_dir_entry(ctx, 84, dir, &tool, NULL, 0).error == 3);
    file = ok(hirsel_core_host_dir_entry(ctx, 81, dir, &tool, NULL, 0));
    assert(ok(hirsel_core_host_dir_entry(ctx, 82, file, NULL, NULL, 0)) == 1);
    hirsel_core_hostfile_drop(ctx, file);

    ok(hirsel_core_host_dir_entry(ctx, 85, links, &link, &away, 0));
    assert(hirsel_core_host_dir_entry(ctx, 85, links, &link, &away, 0).error == 3);
    assert(ok(hirsel_core_host_dir_entry(ctx, 83, dir, &link, &buf, 0)) == 10);
    assert(buf.len == 10 && !memcmp(bytes, "../outside", 10));
    denied(hirsel_core_host_dir_entry(ctx, 83, links, &link, &buf, 0));

    // Rename moves the link entry and never follows its target. A plain view may replace
    // a destination link, while moving a source link still requires CreateLink.
    Buffer target = {"rename-target", 13, 0}, source_link = {"source-link", 11, 0};
    Buffer moved_link = {"moved-link", 10, 0}, file_over = {"file-over", 9, 0};
    Buffer dest_link = {"dest-link", 9, 0}, source_file = {"source-file", 11, 0};
    Buffer dest_file = {"dest-file", 9, 0}, source_two = {"source-two", 10, 0};
    Buffer dest_two = {"dest-two", 8, 0}, dangling = {"dangling-link", 13, 0};
    Buffer folder = {"link-folder", 11, 0}, folder_link = {"folder-link", 11, 0};
    Buffer same_link = {"same-link", 9, 0}, unchanged = {"unchanged", 9, 0};
    Buffer target_bytes = {"target-bytes", 12, 0};
    Word target_file = ok(hirsel_core_host_op(ctx, 0, dir, &target, 4, 0));
    ok(hirsel_core_host_op(ctx, 2, target_file, &target_bytes, 0, 0));
    ok(hirsel_core_host_op(ctx, 3, target_file, NULL, 0, 0));
    ok(hirsel_core_host_dir_entry(ctx, 85, links, &source_link, &target, 0));
    ok(hirsel_core_host_dir_entry(ctx, 14, links, &source_link, &moved_link, 0));
    assert(!entry_mode("source-link") && (entry_mode("moved-link") & S_IFMT) == S_IFLNK);
    ok(hirsel_core_host_dir_entry(ctx, 85, links, &dest_link, &target, 0));
    Word regular = ok(hirsel_core_host_op(ctx, 0, plain, &file_over, 4, 0));
    ok(hirsel_core_host_op(ctx, 3, regular, NULL, 0, 0));
    ok(hirsel_core_host_dir_entry(ctx, 14, plain, &file_over, &dest_link, 0));
    assert(!entry_mode("file-over") && (entry_mode("dest-link") & S_IFMT) == S_IFREG);
    regular = ok(hirsel_core_host_op(ctx, 0, plain, &dest_file, 4, 0));
    ok(hirsel_core_host_op(ctx, 3, regular, NULL, 0, 0));
    ok(hirsel_core_host_dir_entry(ctx, 85, links, &source_file, &target, 0));
    ok(hirsel_core_host_dir_entry(ctx, 14, links, &source_file, &dest_file, 0));
    assert((entry_mode("dest-file") & S_IFMT) == S_IFLNK);
    ok(hirsel_core_host_dir_entry(ctx, 85, links, &source_two, &target, 0));
    ok(hirsel_core_host_dir_entry(ctx, 85, links, &dest_two, &unchanged, 0));
    ok(hirsel_core_host_dir_entry(ctx, 14, links, &source_two, &dest_two, 0));
    assert((entry_mode("dest-two") & S_IFMT) == S_IFLNK && !entry_mode("source-two"));
    ok(hirsel_core_host_dir_entry(ctx, 85, links, &dangling, &unchanged, 0));
    ok(hirsel_core_host_dir_entry(ctx, 14, links, &dangling, &same_link, 0));
    assert((entry_mode("same-link") & S_IFMT) == S_IFLNK && !entry_mode("dangling-link"));
    ok(hirsel_core_host_op(ctx, 6, dir, &folder, 0, 0));
    ok(hirsel_core_host_dir_entry(ctx, 85, links, &folder_link, &folder, 0));
    ok(hirsel_core_host_dir_entry(ctx, 14, links, &folder_link, &source_link, 0));
    assert((entry_mode("source-link") & S_IFMT) == S_IFLNK && entry_mode("link-folder") == (S_IFDIR | 0775));
    ok(hirsel_core_host_dir_entry(ctx, 14, links, &source_link, &source_link, 0));
    assert((entry_mode("source-link") & S_IFMT) == S_IFLNK);
    denied(hirsel_core_host_dir_entry(ctx, 14, plain, &source_link, &moved_link, 0));
    Word check = ok(hirsel_core_host_op(ctx, 0, dir, &target, 0, 0));
    buf.len = 0;
    assert(ok(hirsel_core_host_op(ctx, 1, check, &buf, 0, 0)) == 12 && !memcmp(bytes, "target-bytes", 12));
    ok(hirsel_core_host_op(ctx, 3, check, NULL, 0, 0));

    // Raw byte directory paths keep non-UTF-8 names and use the text path validator.
    char raw_v[] = {'v', (char)0xe9, 0};
    char raw_in[] = {'i', (char)0xe9, 0};
    char raw_to[] = {'i', (char)0xe9, '/', 'v', (char)0xe9, 0};
    char raw_item[] = {'i', (char)0xe9, '/', 'v', (char)0xe9, '/', 'x', 0};
    assert(!mkdir(raw_v, 0700) && !mkdir(raw_in, 0700));
    int raw_fd = open("v\351/x", O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(raw_fd >= 0 && write(raw_fd, "raw-bytes", 9) == 9 && !close(raw_fd));
    Buffer raw_from = {raw_v, 2, 0}, raw_dest = {raw_to, 5, 0};
    ok(hirsel_core_host_dir_entry(ctx, 214, dir, &raw_from, &raw_dest, 0));
    assert(!entry_mode(raw_v) && (entry_mode(raw_to) & S_IFMT) == S_IFDIR);
    int raw_check = open(raw_item, O_RDONLY);
    char raw_bytes[10] = {0};
    assert(raw_check >= 0 && read(raw_check, raw_bytes, 9) == 9 && !close(raw_check));
    assert(!memcmp(raw_bytes, "raw-bytes", 9));
    Buffer dot = {".", 1, 0}, dotdot = {"..", 2, 0}, empty = {"", 0, 0};
    char raw_nul[] = {'v', (char)0xe9, 0, 'x'};
    char raw_abs[] = {'/', 'v', (char)0xe9, 0};
    Buffer nul = {raw_nul, 4, 0}, absolute = {raw_abs, 3, 0};
    assert(hirsel_core_host_dir_entry(ctx, 214, dir, &raw_dest, &raw_dest, 0).error == 3);
    denied(hirsel_core_host_dir_entry(ctx, 214, dir, &dot, &raw_dest, 0));
    denied(hirsel_core_host_dir_entry(ctx, 214, dir, &dotdot, &raw_dest, 0));
    denied(hirsel_core_host_dir_entry(ctx, 214, dir, &empty, &raw_dest, 0));
    denied(hirsel_core_host_dir_entry(ctx, 214, dir, &nul, &raw_dest, 0));
    denied(hirsel_core_host_dir_entry(ctx, 214, dir, &absolute, &raw_dest, 0));

    ok(hirsel_core_host_op(ctx, 6, plain, &sub, 0, 0));
    ok(hirsel_core_host_op(ctx, 6, dir, &deep, 0, 0));
    assert(entry_mode("sub/deep") == (S_IFDIR | 0775));
    assert(hirsel_core_host_op(ctx, 6, dir, &sub, 0, 0).error == 3);
    denied(hirsel_core_host_op(ctx, 6, dir, &through, 0, 0));
    denied(hirsel_core_host_op(ctx, 6, dir, &away, 0, 0));
    assert(hirsel_core_host_dir_entry(ctx, 214, dir, &deep, &full, 0).error == 3);
    ok(hirsel_core_host_dir_entry(ctx, 214, dir, &deep, &moved, 0));
    ok(hirsel_core_host_dir_entry(ctx, 14, dir, &tool, &kept, 0));
    assert(entry_mode("kept") == (S_IFREG | 0775) && !entry_mode("tool") && entry_mode("sub/moved"));
    denied(hirsel_core_host_dir_entry(ctx, 14, dir, &kept, &through, 0));

    umask(0);
    file = ok(hirsel_core_host_op(ctx, 119, dir, &tmp, 0, 0));
    assert(tmp.len == 35 && entry_mode(name) == (S_IFREG | 0600));
    hirsel_core_hostfile_drop(ctx, file);
    ok(hirsel_core_host_op(ctx, 8, dir, &tmp, 0, 0));
    assert(!entry_mode(name));
    tmp.len = 3;
    Word child = ok(hirsel_core_host_op(ctx, 7, dir, &tmp, 0, 0));
    assert(tmp.len == 35 && entry_mode(name) == (S_IFDIR | 0700));
    umask(0002);
    file = ok(hirsel_core_host_dir_entry(ctx, 84, child, &tool, NULL, 0));
    hirsel_core_hostfile_drop(ctx, file);
    assert(hirsel_core_host_op(ctx, 8, dir, &tmp, 0, 0).error == (5 | ((Word)ENOTEMPTY << 32)));
    assert(entry_mode(name) == (S_IFDIR | 0700));
    ok(hirsel_core_host_op(ctx, 9, dir, &tmp, 0, 0));
    assert(!entry_mode(name));

    // Removal unlinks a symlink and never enters it.
    child = ok(hirsel_core_host_op(ctx, 43, dir, &full, 0, 0));
    ok(hirsel_core_host_dir_entry(ctx, 85, child, &link, &(Buffer){"../../outside", 13, 0}, 0));
    ok(hirsel_core_host_op(ctx, 8, child, &link, 0, 0));
    assert(!entry_mode("full/link") && entry_mode("../outside/safe"));
    ok(hirsel_core_host_dir_entry(ctx, 85, child, &link, &(Buffer){"../../outside", 13, 0}, 0));
    ok(hirsel_core_host_op(ctx, 6, child, &sub, 0, 0));
    ok(hirsel_core_host_op(ctx, 6, child, &deep, 0, 0));
    ok(hirsel_core_host_op(ctx, 8, child, &deep, 0, 0));
    assert(!entry_mode("full/sub/deep"));
    ok(hirsel_core_host_op(ctx, 8, child, &sub, 0, 0));
    assert(!entry_mode("full/sub"));
    ok(hirsel_core_host_op(ctx, 6, child, &sub, 0, 0));
    ok(hirsel_core_host_op(ctx, 6, child, &deep, 0, 0));
    ok(hirsel_core_host_op(ctx, 9, dir, &full, 0, 0));
    assert(!entry_mode("full") && entry_mode("../outside/safe"));
    ok(hirsel_core_host_op(ctx, 17, dir, NULL, 0, 0));

    Word many = ok(hirsel_core_host_op(ctx, 44, dir, &(Buffer){"many", 4, 0}, 0, 0));
    bool seen[300] = {0};
    Word total = 0, n;
    do {
        buf.len = 0;
        buf.cap = 1100;
        n = ok(hirsel_core_host_op(ctx, 45, many, &buf, 0, 0));
        Word at = 0;
        for (Word i = 0; i < n; ++i) {
            assert(at + 7 <= buf.len && bytes[at] == 0 && bytes[at + 1] == 4 && !bytes[at + 2]);
            char digits[5] = {0};
            memcpy(digits, bytes + at + 3, 4);
            Word index = strtoul(digits, NULL, 10);
            assert(index < 300 && !seen[index]);
            seen[index] = true;
            at += 7;
        }
        assert(at == buf.len);
        total += n;
    } while (n);
    assert(total == 300);
    buf.cap = buf.len + 1025;
    assert(hirsel_core_host_op(ctx, 45, many, &buf, 0, 0).error == (5 | (22UL << 32)));
    hirsel_core_hostfile_drop(ctx, many);
    assert(hirsel_core_host_op(ctx, 45, many, &buf, 0, 0).error == 4);
    denied(hirsel_core_host_op(ctx, 44, dir, &(Buffer){"door", 4, 0}, 0, 0));
    cancelled_files(ctx, dir);
    // The restricted views and the two child directories stay open.
    assert(count_open_fds() == fds + 4);
    return 0;
}

static void launch_writable_views(void) {
    char tmp[] = "writable-view-XXXXXX", rel[16];
    assert(mkdtemp(tmp) && !chdir(tmp) && !mkdir("outside", 0700) && !mkdir("root", 0700) && !chdir("root"));
    const char *files[] = {"kept", "full/inner", "../outside/safe"};
    assert(!mkdir("full", 0700) && !mkdir("many", 0700) && !symlink("../outside", "door"));
    for (unsigned i = 0; i < 3; ++i) assert(!close(open(files[i], O_CREAT | O_EXCL | O_WRONLY, 0600)));
    for (unsigned i = 0; i < 300; ++i) {
        assert(snprintf(rel, sizeof rel, "many/%04u", i) == 9);
        assert(!close(open(rel, O_CREAT | O_EXCL | O_WRONLY, 0600)));
    }
    Word params[] = {0, 0, 0, 1, 0, 2};
#define SLOT(s) (Word)(s), sizeof(s) - 1
    Word dirs[] = {SLOT("\0view:rw:read_link_data,classify_executable,create_executable,create_link:."),
                   SLOT("."), SLOT("\0view:ro:read_link_data,classify_executable:.")};
#undef SLOT
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = 3, [7] = (Word)params, [8] = 3};
    assert(!hirsel_core_os_run(input, 0, writable_views));
    for (unsigned i = 0; i < 300; ++i) {
        assert(snprintf(rel, sizeof rel, "many/%04u", i) == 9);
        assert(!unlink(rel));
    }
    assert(!rmdir("many") && !unlink("door") && !unlink("link") && !unlink("kept"));
    assert(!unlink("rename-target") && !unlink("moved-link") && !unlink("dest-link") &&
           !unlink("dest-file") && !unlink("dest-two") && !unlink("same-link") &&
           !unlink("source-link") && !rmdir("link-folder"));
    char raw_in[] = {'i', (char)0xe9, 0};
    char raw_to[] = {'i', (char)0xe9, '/', 'v', (char)0xe9, 0};
    char raw_item[] = {'i', (char)0xe9, '/', 'v', (char)0xe9, '/', 'x', 0};
    assert(!unlink(raw_item) && !rmdir(raw_to) && !rmdir(raw_in));
    assert(!rmdir("sub/moved") && !rmdir("sub") && !chdir("..") && !rmdir("root"));
    assert(!unlink("outside/safe") && !rmdir("outside") && !chdir("..") && !rmdir(tmp));
}

static uint8_t private_creates(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    Buffer row = {"row", 3, 0}, sub = {"sub", 3, 0}, tool = {"tool", 4, 0};
    ok(hirsel_core_host_op(ctx, 3, ok(hirsel_core_host_op(ctx, 0, dir, &row, 4, 0)), NULL, 0, 0));
    ok(hirsel_core_host_op(ctx, 6, dir, &sub, 0, 0));
    ok(hirsel_core_host_op(ctx, 3, ok(hirsel_core_host_dir_entry(ctx, 84, dir, &tool, NULL, 0)), NULL, 0, 0));
    assert(entry_mode("row") == (S_IFREG | 0600) && entry_mode("sub") == (S_IFDIR | 0700));
    assert(entry_mode("tool") == (S_IFREG | 0700));
    return 0;
}

// Mask bit 60 marks a program that links the Store.
static void launch_private(void) {
    char tmp[] = "private-XXXXXX";
    assert(mkdtemp(tmp) && !chdir(tmp));
    static const char slot[] = "\0view:rw:create_executable:.";
    Word params[] = {0, 0}, dirs[] = {(Word)slot, sizeof slot - 1};
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = 1, [5] = 1UL << 60, [7] = (Word)params, [8] = 1};
    umask(0);
    assert(!hirsel_core_os_run(input, 0, private_creates));
    assert(umask(0002) == 0077);
    assert(!unlink("row") && !rmdir("sub") && !unlink("tool") && !chdir("..") && !rmdir(tmp));
}

// APFS refuses a name that is not UTF-8.
#ifdef __APPLE__
#define LEAF "\xc3\xa9"
#else
#define LEAF "b\xff"
#endif

static void cwd_is(Word ctx, Word dir, const char *want, Word n) {
    char bytes[4096];
    memset(bytes, '#', sizeof bytes);
    if (n) {
        assert(ok(hirsel_core_host_dir_cwd_relative(ctx, dir, bytes, n - 1, 0)) == n);
        assert(bytes[0] == '#' && !memcmp(bytes, bytes + 1, sizeof bytes - 1));
    }
    assert(ok(hirsel_core_host_dir_cwd_relative(ctx, dir, bytes, n, 0)) == n);
    assert(!memcmp(bytes, want, n) && bytes[n] == '#');
}

static void cwd_denied(Word ctx, Word dir) {
    char bytes[4096];
    memset(bytes, '#', sizeof bytes);
    Outcome r = hirsel_core_host_dir_cwd_relative(ctx, dir, bytes, sizeof bytes, 0);
    denied(r);
    assert(!r.value && !r.written);
    assert(bytes[0] == '#' && !memcmp(bytes, bytes + 1, sizeof bytes - 1));
}

static void cwd_from_root(Word ctx, Word dir) {
    char want[4096];
    assert(realpath(".", want));
    Word n = strlen(want);
    for (Word i = 0; i < n; ++i)
        if (want[i] == '/') want[i] = 0;
    cwd_is(ctx, dir, want + 1, n - 1);
}

static uint8_t cwd_relative(Word ctx, Word cfg, Word out) {
    (void)out;
    Word ro = 1UL << 62;
    Word top = hirsel_core_entry_grant(cfg, 0, 0), dir = hirsel_core_entry_grant(cfg, 0, 1);
    Word view = hirsel_core_entry_grant(cfg, 0, 3);
    Word child = ok(hirsel_core_host_op(ctx, 43, dir, &(Buffer){"a", 1, 0}, 0, 0));
    Word kept = ok(hirsel_core_host_dir_restrict(ctx, dir, 16, 0));
    Word none = ok(hirsel_core_host_dir_restrict(ctx, dir, 0, 0));
    denied(hirsel_core_host_dir_restrict(ctx, dir, 32, 0));
    denied(hirsel_core_host_dir_restrict(ctx, dir | ro, 16, 0));
    denied(hirsel_core_host_dir_restrict(ctx, none, 16, 0));

    cwd_is(ctx, dir, "", 0);
    cwd_from_root(ctx, top);
    cwd_denied(ctx, child);

    assert(!chdir("a/" LEAF));
    cwd_is(ctx, dir, "a\0" LEAF, 4);
    cwd_is(ctx, child, LEAF, 2);
    cwd_is(ctx, kept, "a\0" LEAF, 4);
    cwd_is(ctx, kept | ro, "a\0" LEAF, 4);
    cwd_is(ctx, view, "a\0" LEAF, 4);
    cwd_from_root(ctx, top);
    Word refused[] = {none, dir | ro, hirsel_core_entry_grant(cfg, 0, 2), hirsel_core_entry_grant(cfg, 0, 4)};
    for (unsigned i = 0; i < sizeof refused / sizeof *refused; ++i) cwd_denied(ctx, refused[i]);

    // The name of the granted directory plays no part.
    assert(!rename("../../../root", "../../../moved"));
    cwd_is(ctx, dir, "a\0" LEAF, 4);
    assert(!rename("../../../moved", "../../../root"));

    assert(!chdir("../../link"));
    cwd_is(ctx, dir, "a", 1);
    assert(!chdir("../door"));
    cwd_denied(ctx, dir);
    cwd_from_root(ctx, top);
    assert(!chdir("../root-2"));
    cwd_denied(ctx, dir);
    assert(!chdir(".."));
    cwd_denied(ctx, dir);

    assert(!chdir("root/a/" LEAF) && !rename("../" LEAF, "../../../outside/b"));
    cwd_denied(ctx, dir);
    assert(!rmdir("../b"));
    cwd_denied(ctx, dir);
    cwd_denied(ctx, top);
    return 0;
}

static void launch_cwd_relative(void) {
    char tmp[] = "cwd-relative-XXXXXX";
    int home = open(".", O_RDONLY | O_DIRECTORY);
    assert(home >= 0 && mkdtemp(tmp) && !chdir(tmp) && !mkdir("outside", 0700) && !mkdir("root-2", 0700));
    assert(!mkdir("root", 0700) && !chdir("root") && !mkdir("a", 0700) && !mkdir("a/" LEAF, 0700));
    assert(!symlink("a", "link") && !symlink("../outside", "door"));
    Word params[] = {0, 0, 0, 1, 0, 2, 0, 3, 0, 4};
#define SLOT(s) (Word)(s), sizeof(s) - 1
    // Enough parents reach the root. QEMU maps the path / into its sysroot.
#define UP "../../../../../../../../"
    Word dirs[] = {SLOT(UP UP UP UP), SLOT("."), SLOT("\0ro:."), SLOT("\0view:ro:discover_cwd:."),
                   SLOT("\0view:rw:read_link_data:.")};
#undef UP
#undef SLOT
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = 5, [7] = (Word)params, [8] = 5};
    assert(!hirsel_core_os_run(input, 0, cwd_relative));
    assert(!fchdir(home) && !chdir(tmp) && !unlink("root/link") && !unlink("root/door"));
    assert(!rmdir("root/a") && !rmdir("root") && !rmdir("root-2") && !rmdir("outside"));
    assert(!fchdir(home) && !close(home) && !rmdir(tmp));
}

static char granted[4096], slots[2][4200];

static Outcome root_of(Word ctx, Word dir, char *out, Word room) {
    Word operand[] = {(Word)out, room};
    return hirsel_core_host_io(ctx, 209, dir, (Buffer *)operand, 0, 0);
}

static void root_is(Word ctx, Word dir) {
    char bytes[4096];
    Word n = strlen(granted);
    memset(bytes, '#', sizeof bytes);
    assert(ok(root_of(ctx, dir, bytes, n - 1)) == n && bytes[0] == '#');
    assert(ok(root_of(ctx, dir, bytes, n)) == n);
    assert(!memcmp(bytes, granted, n) && bytes[n] == '#');
}

static uint8_t read_root(Word ctx, Word cfg, Word out) {
    (void)out;
    Word ro = 1UL << 62;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0), view = hirsel_core_entry_grant(cfg, 0, 1);
    Word kept = ok(hirsel_core_host_dir_restrict(ctx, dir, 48, 0));
    Word none = ok(hirsel_core_host_dir_restrict(ctx, dir, 16, 0));
    Word child = ok(hirsel_core_host_op(ctx, 43, dir, &(Buffer){"a", 1, 0}, 0, 0));
    Word file = ok(hirsel_core_host_op(ctx, 0, dir, &(Buffer){"f", 1, 0}, 4, 0));
    // The launcher may free its input once the program has started.
    memset(slots, '#', sizeof slots);
    root_is(ctx, dir);
    root_is(ctx, dir | ro);
    root_is(ctx, view);
    root_is(ctx, kept);
    root_is(ctx, ok(hirsel_core_host_dir_restrict(ctx, kept, 32, 0)));
    denied(hirsel_core_host_dir_restrict(ctx, none, 32, 0));
    denied(hirsel_core_host_dir_restrict(ctx, child, 32, 0));
    denied(hirsel_core_host_dir_restrict(ctx, dir, 64, 0));
    Word refused[] = {none, child, file, hirsel_core_entry_grant(cfg, 0, 2), hirsel_core_entry_grant(cfg, 0, 3)};
    char bytes[4096];
    for (unsigned i = 0; i < sizeof refused / sizeof *refused; ++i)
        denied(root_of(ctx, refused[i], bytes, sizeof bytes));
    return 0;
}

static uint8_t started(Word ctx, Word cfg, Word out) {
    (void)ctx; (void)cfg; (void)out;
    return 0;
}

static uint8_t read_root_moved(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    root_is(ctx, dir);
    assert(!rename("../root", "../moved"));
    // The root is resolved once at start and does not change if moved afterwards.
    root_is(ctx, dir);
    return 0;
}

static uint8_t read_root_single(Word ctx, Word cfg, Word out) {
    (void)out;
    root_is(ctx, hirsel_core_entry_grant(cfg, 0, 0));
    return 0;
}

// The path is the text the grant names for absolute grants, and the physical path resolved
// once at start from the open descriptor for relative grants.
static void launch_read_root(void) {
    char tmp[] = "read-root-XXXXXX";
    assert(mkdtemp(tmp) && !chdir(tmp) && !mkdir("root", 0700) && !mkdir("root/a", 0700) && !symlink(".", "link"));
    assert(realpath(".", granted) && strlen(granted) < 4000);
    strcat(granted, "/link/root");
#define VIEW(i, rights) memcpy(slots[i], "\0view:" rights ":", sizeof(rights) + 7)
#define VIEWED(i, rights) (Word)slots[i], sizeof(rights) + 6 + strlen(granted)
    VIEW(0, "rw:discover_cwd,read_root");
    VIEW(1, "ro:read_root");
    strcpy(slots[0] + sizeof("rw:discover_cwd,read_root") + 6, granted);
    strcpy(slots[1] + sizeof("ro:read_root") + 6, granted);
    Word params[] = {0, 0, 0, 1, 0, 2, 0, 3};
    Word dirs[] = {VIEWED(0, "rw:discover_cwd,read_root"), VIEWED(1, "ro:read_root"),
                   (Word)"root", 4, (Word)"\0view:rw:discover_cwd:root", 26};
#undef VIEWED
#undef VIEW
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = 4, [7] = (Word)params, [8] = 4};
    assert(!hirsel_core_os_run(input, 0, read_root));
    assert(!unlink("root/f"));

    // Relative grants resolve the real physical path from the open fd, ignoring PWD and symlinks.
    assert(realpath("root", granted) && strlen(granted) < 4000);
    assert(!symlink("root", "to-root"));
    int base = open(".", O_RDONLY | O_DIRECTORY);
    assert(base >= 0);
    // Relative through symlink parent: link/root -> physical .../root.
    {
        char rel_rw[] = "\0view:rw:discover_cwd,read_root:link/root";
        char rel_ro[] = "\0view:ro:read_root:link/root";
        Word rdirs[] = {(Word)rel_rw, sizeof(rel_rw) - 1, (Word)rel_ro, sizeof(rel_ro) - 1,
                        (Word)"root", 4, (Word)"\0view:rw:discover_cwd:root", 26};
        Word rinput[40] = {1048576, [3] = (Word)rdirs, [4] = 4, [7] = (Word)params, [8] = 4};
        assert(!hirsel_core_os_run(rinput, 0, read_root));
        assert(!unlink("root/f"));
    }
    // Relative `.` entered through a symlink with a stale PWD -> physical .../root, even if moved.
    assert(!chdir("to-root") && !setenv("PWD", "/nonexistent/wrong-pwd", 1));
    {
        char dot_rw[] = "\0view:rw:discover_cwd,read_root:.";
        char dot_ro[] = "\0view:ro:read_root:.";
        Word ddirs[] = {(Word)dot_rw, sizeof(dot_rw) - 1, (Word)dot_ro, sizeof(dot_ro) - 1,
                        (Word)".", 1, (Word)"\0view:rw:discover_cwd:.", 23};
        Word dinput[40] = {1048576, [3] = (Word)ddirs, [4] = 4, [7] = (Word)params, [8] = 4};
        assert(!hirsel_core_os_run(dinput, 0, read_root));
        assert(!unlink("f"));
        Word one[] = {0, 0}, at[] = {(Word)dot_rw, sizeof(dot_rw) - 1};
        Word minput[40] = {1048576, [3] = (Word)at, [4] = 1, [7] = (Word)one, [8] = 1};
        assert(!hirsel_core_os_run(minput, 0, read_root_moved));
    }
    assert(!fchdir(base) && !rename("moved", "root") && !unlink("to-root"));
    // Writable missing relative dir is created on pass 2 and resolves its physical path.
    {
        char fresh[] = "\0view:rw:read_root:created";
        Word one[] = {0, 0}, at[] = {(Word)fresh, sizeof(fresh) - 1};
        Word cinput[40] = {1048576, [3] = (Word)at, [4] = 1, [7] = (Word)one, [8] = 1};
        assert(realpath(".", granted) && strlen(granted) < 4000);
        strcat(granted, "/created");
        assert(!hirsel_core_os_run(cinput, 0, read_root_single));
        assert(!rmdir("created"));
    }
#ifndef __APPLE__
    // Non-UTF-8 directory path on Linux is preserved verbatim at the host_io layer.
    {
        const char bad[] = "bad-\xff\xfe";
        assert(!mkdir(bad, 0700));
        assert(realpath(".", granted) && strlen(granted) < 4000);
        strcat(granted, "/");
        strcat(granted, bad);
        char slot[64] = "\0view:ro:read_root:";
        memcpy(slot + 19, bad, sizeof(bad) - 1);
        Word one[] = {0, 0}, at[] = {(Word)slot, 19 + sizeof(bad) - 1};
        Word binput[40] = {1048576, [3] = (Word)at, [4] = 1, [7] = (Word)one, [8] = 1};
        assert(!hirsel_core_os_run(binput, 0, read_root_single));
        assert(!rmdir(bad));
    }
#endif
    assert(!close(base) && !rmdir("root/a") && !rmdir("root") && !unlink("link") && !chdir("..") && !rmdir(tmp));
    // Non-plain absolute paths could name a second spelling of the same directory.
    static const char *const refused[] = {"/tmp/", "//tmp", "/tmp/.", "/tmp/../tmp"};
    for (unsigned i = 0; i <= sizeof refused / sizeof *refused; ++i) {
        const char *path = i ? refused[i - 1] : "/";
        char slot[64] = "\0view:ro:read_root:";
        strcpy(slot + 19, path);
        Word one[] = {0, 0}, at[] = {(Word)slot, 19 + strlen(path)};
        Word start[40] = {1048576, [3] = (Word)at, [4] = 1, [7] = (Word)one, [8] = 1};
        assert(hirsel_core_os_run(start, 0, started) == (i ? 103 : 0));
    }
}

#ifdef __APPLE__
#define st_mtim st_mtimespec
#define st_ctim st_ctimespec
#endif

static Outcome described(Word ctx, Word dir, const char *name, Word out[7]) {
    return hirsel_core_host_dir_entry(ctx, 87, dir, &(Buffer){(char *)name, strlen(name), 0}, (Buffer *)out, 0);
}

static Word nanoseconds(struct timespec t) {
    return (Word)t.tv_sec * 1000000000 + (Word)t.tv_nsec;
}

static Word device_number(struct stat st) {
#ifdef __APPLE__
    return (uint32_t)st.st_dev;
#else
    return st.st_dev;
#endif
}

static void matches(const Word out[7], struct stat want) {
    Word kind = S_ISREG(want.st_mode) ? 0 : S_ISDIR(want.st_mode) ? 1 : S_ISLNK(want.st_mode) ? 2 : 3;
    assert(out[0] == (want.st_uid | (Word)(want.st_mode & 07777) << 32 | kind << 48));
    assert(out[1] == (Word)want.st_size && out[2] == nanoseconds(want.st_mtim) && out[3] == nanoseconds(want.st_ctim));
    assert(out[4] == want.st_ino && out[5] == device_number(want) && out[6] == want.st_gid);
}

// Each answer is the probe's own lstat below root. Returns the change time.
static Word describes(Word ctx, Word dir, const char *name) {
    char path[64];
    struct stat want;
    Word out[8] = {[7] = 35};
    assert(snprintf(path, sizeof path, "root/%s", name) < (int)sizeof path && !lstat(path, &want));
    assert(!ok(described(ctx, dir, name, out)) && out[7] == 35);
    matches(out, want);
    return out[3];
}

static Word opens(Word ctx, Word dir, const char *name, uint8_t mode) {
    return ok(hirsel_core_host_op(ctx, 0, dir, &(Buffer){(char *)name, strlen(name), 0}, mode, 0));
}

static Outcome file_described(Word ctx, Word file, Word out[7]) {
    return hirsel_core_host_dir_entry(ctx, 88, file, NULL, (Buffer *)out, 0);
}

// The answer is the fstat of the probe's own descriptor for the same file.
static void file_describes(Word ctx, Word file, int held) {
    struct stat want;
    Word out[8] = {[7] = 35};
    assert(!fstat(held, &want) && !ok(file_described(ctx, file, out)) && out[7] == 35);
    matches(out, want);
}

static void open_file_metadata(Word ctx, const Word dirs[8]) {
    Word words[7], dir = dirs[0], ro = 1UL << 62;
    Word made = opens(ctx, dir, "g", 3);
    int held = open("root/g", O_RDWR);
    assert(held >= 0);
    Word files[] = {made, opens(ctx, dir, "g", 0), opens(ctx, dirs[1], "g", 0), opens(ctx, dir | ro, "g", 0),
                    opens(ctx, dirs[2], "g", 0),
                    opens(ctx, ok(hirsel_core_host_dir_restrict(ctx, dir, 64, 0)), "g", 0)};
    Word none = ok(hirsel_core_host_dir_restrict(ctx, dir, 0, 0));
    Word refused[] = {opens(ctx, none, "g", 0), opens(ctx, dirs[3], "g", 0),
                      opens(ctx, dirs[4], "g", 0), opens(ctx, dirs[5], "g", 0),
                      opens(ctx, ok(hirsel_core_host_dir_restrict(ctx, dir, 2, 0)), "g", 0)};
    assert(write(held, "four", 4) == 4 && !fchmod(held, 04751));
    // Unchanged, then replaced by a file that differs, then with no name at all.
    for (unsigned step = 0; step < 3; ++step) {
        if (step == 1) {
            int other = open("root/h", O_CREAT | O_EXCL | O_WRONLY, 0600);
            assert(other >= 0 && !close(other) && !rename("root/h", "root/g"));
        } else if (step == 2) {
            assert(!unlink("root/g"));
        }
        for (unsigned i = 0; i < sizeof files / sizeof *files; ++i) file_describes(ctx, files[i], held);
        for (unsigned i = 0; i < sizeof refused / sizeof *refused; ++i) {
            memset(words, '#', sizeof words);
            denied(file_described(ctx, refused[i], words));
            for (unsigned j = 0; j < 7; ++j) assert(words[j] == 0x2323232323232323);
        }
    }
    for (unsigned i = 0; i < sizeof files / sizeof *files; ++i) ok(hirsel_core_host_op(ctx, 3, files[i], NULL, 0, 0));
    for (unsigned i = 0; i < sizeof refused / sizeof *refused; ++i) ok(hirsel_core_host_op(ctx, 3, refused[i], NULL, 0, 0));
    assert(!close(held));
}

static Outcome effective_uid(Word ctx, Word dir) {
    return hirsel_core_host_dir_entry(ctx, 89, dir, NULL, NULL, 0);
}

static void process_owner(Word ctx, const Word dirs[8]) {
    Word dir = dirs[6], ro = 1UL << 62;
    Word child = ok(hirsel_core_host_op(ctx, 43, dir, &(Buffer){"a", 1, 0}, 0, 0));
    Word allowed[] = {dir, dir | ro, dirs[7], child, ok(hirsel_core_host_dir_restrict(ctx, dir, 128, 0))};
    for (unsigned i = 0; i < sizeof allowed / sizeof *allowed; ++i) assert(ok(effective_uid(ctx, allowed[i])) == geteuid());
    for (unsigned i = 0; i < 6; ++i) {
        denied(effective_uid(ctx, dirs[i]));
        denied(hirsel_core_host_dir_restrict(ctx, dirs[i], 128, 0));
    }
    denied(effective_uid(ctx, ok(hirsel_core_host_dir_restrict(ctx, dir, 0, 0))));
    denied(effective_uid(ctx, ok(hirsel_core_host_dir_restrict(ctx, dir, 2, 0))));
}

static Outcome creates(Word ctx, Word dir, const char *name, Word mode) {
    return hirsel_core_host_dir_entry(ctx, 90, dir, &(Buffer){(char *)name, strlen(name), 0}, (Buffer *)mode, 0);
}

static Outcome mkdir_mode(Word ctx, Word dir, const char *path, Word mode) {
    return hirsel_core_host_dir_entry(ctx, 97, dir, &(Buffer){(char *)path, strlen(path), 0}, (Buffer *)mode, 0);
}

static Outcome sets(Word ctx, Word file, Word mode) {
    return hirsel_core_host_dir_entry(ctx, 91, file, NULL, (Buffer *)mode, 0);
}

static void has_mode(const char *path, mode_t mode) {
    struct stat got;
    assert(!lstat(path, &got) && got.st_mode == (S_IFREG | mode));
}

static uint8_t chosen_modes(Word ctx, Word cfg, Word out) {
    (void)out;
    Word ro = 1UL << 62, dirs[7];
    for (unsigned i = 0; i < 7; ++i) dirs[i] = hirsel_core_entry_grant(cfg, 0, i);
    Word dir = dirs[0], plain = dirs[1];
    umask(0027);

    // Creation loses the umask's bits. set_mode does not.
    static const struct { Word asked; mode_t made; } modes[] = {
        {0, 0}, {0666, 0640}, {0777, 0750}, {0444, 0440}, {0111, 0110}, {0007, 0}};
    for (unsigned i = 0; i < sizeof modes / sizeof *modes; ++i) {
        Word file = ok(creates(ctx, dir, "new", modes[i].asked));
        has_mode("root/new", modes[i].made);
        Outcome wrote = hirsel_core_host_op(ctx, 2, file, &(Buffer){"abc", 3, 0}, 0, 0);
        assert(!ok(wrote) && wrote.written == 3);
        for (unsigned j = 0; j < sizeof modes / sizeof *modes; ++j) {
            assert(!ok(sets(ctx, file, modes[j].asked)));
            has_mode("root/new", modes[j].asked);
        }
        static const Word special[] = {01000, 02000, 04000, 04755, 07777, 0100644, 1UL << 32};
        for (unsigned j = 0; j < sizeof special / sizeof *special; ++j) {
            denied(sets(ctx, file, special[j]));
            denied(creates(ctx, dir, "special", special[j]));
        }
        has_mode("root/new", 0007);
        assert(access("root/special", F_OK) && errno == ENOENT);
        ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
        assert(sets(ctx, file, 0600).error);
        assert(!unlink("root/new"));
    }

    // An occupied name keeps its file, and a dangling link gains no target.
    assert(creates(ctx, dir, "f", 0666).error == 3 && creates(ctx, dir, "dangling", 0666).error == 3);
    has_mode("root/f", 0600);
    assert(access("root/nowhere", F_OK) && errno == ENOENT);
    Word nested_file = ok(creates(ctx, dir, "a/new", 0600));
    has_mode("root/a/new", 0600);
    ok(hirsel_core_host_op(ctx, 3, nested_file, NULL, 0, 0));
    assert(!unlink("root/a/new"));
    assert(creates(ctx, dir, "missing/new", 0600).error == 1);
    denied(creates(ctx, dir, "dangling/new", 0600));
    denied(creates(ctx, dir, "alias/new", 0600));
    denied(creates(ctx, dir, "a/../new", 0600));
    denied(creates(ctx, dir, "../new", 0600));
    denied(creates(ctx, dir, "..", 0600));
    denied(creates(ctx, dir, "", 0600));
    assert(access("root/a/new", F_OK) && errno == ENOENT);

    // Neither right gives what the other one allows, and a read-only view gives nothing.
    Word modes_only = ok(hirsel_core_host_dir_restrict(ctx, dir, 256, 0));
    Word programs = ok(hirsel_core_host_dir_restrict(ctx, dir, 4, 0));
    Word none = ok(hirsel_core_host_dir_restrict(ctx, dir, 0, 0));
    Word without[] = {programs, none, plain, dirs[2], dirs[3], dirs[4], dir | ro, dirs[5] | ro};
    for (unsigned i = 0; i < sizeof without / sizeof *without; ++i) {
        denied(creates(ctx, without[i], "new", 0600));
        denied(mkdir_mode(ctx, without[i], "a/chosen", 0700));
        denied(hirsel_core_host_dir_restrict(ctx, without[i], 256, 0));
    }
    denied(hirsel_core_host_dir_restrict(ctx, dir, 512, 0));
    denied(hirsel_core_host_dir_restrict(ctx, modes_only, 260, 0));
    assert(access("root/new", F_OK) && errno == ENOENT);
    denied(mkdir_mode(ctx, modes_only, "a/chosen", 04000));
    denied(mkdir_mode(ctx, modes_only, "a/chosen", 04755));
    denied(mkdir_mode(ctx, modes_only, "alias/chosen", 0700));
    assert(mkdir_mode(ctx, modes_only, "dangling", 0700).error == 3);
    assert(mkdir_mode(ctx, modes_only, "f", 0700).error == 3);
    has_mode("root/f", 0600);
    assert(access("root/a/chosen", F_OK) && errno == ENOENT);
    static const mode_t masks[] = {0022, 0077}, requested[] = {02775, 0700, 03777, 0};
    for (unsigned i = 0; i < sizeof masks / sizeof *masks; ++i) {
        umask(masks[i]);
        for (unsigned j = 0; j < sizeof requested / sizeof *requested; ++j) {
            assert(!ok(mkdir_mode(ctx, modes_only, "a/chosen", requested[j])));
            assert(mkdir_mode(ctx, modes_only, "a/chosen", 0755).error == 3);
            struct stat st;
            assert(!lstat("root/a/chosen", &st) && st.st_mode == (S_IFDIR | requested[j]));
            assert(!rmdir("root/a/chosen"));
        }
    }
    umask(0027);
    Word narrow[] = {modes_only, dirs[5]};
    for (unsigned i = 0; i < 2; ++i) {
        denied(creates(ctx, narrow[i], "new", 0700));
        denied(creates(ctx, narrow[i], "new", 0601));
        assert(access("root/new", F_OK) && errno == ENOENT);
        Word file = ok(creates(ctx, narrow[i], "new", 0600));
        denied(sets(ctx, file, 0610));
        assert(!ok(sets(ctx, file, 0666)));
        has_mode("root/new", 0666);
        ok(hirsel_core_host_op(ctx, 3, file, NULL, 0, 0));
        assert(!unlink("root/new"));
    }

    // Only an exclusive creation gives the file to the program: not a truncation, an append
    // or a read and write open, even when that open made the file.
    for (uint8_t mode = 0; mode < 6; ++mode) {
        if (mode == 3) continue;
        Word named = opens(ctx, dir, "f", mode);
        denied(sets(ctx, named, 0600));
        ok(hirsel_core_host_op(ctx, 3, named, NULL, 0, 0));
        if (mode == 0) continue;
        Word made = opens(ctx, dir, "new", mode);
        denied(sets(ctx, made, 0600));
        ok(hirsel_core_host_op(ctx, 3, made, NULL, 0, 0));
        assert(!unlink("root/new"));
    }
    has_mode("root/f", 0600);
    Word created = ok(creates(ctx, dir, "new", 0600)), again = opens(ctx, dir, "new", 4);
    denied(sets(ctx, again, 0644));
    denied(sets(ctx, dir, 0644));
    ok(hirsel_core_host_op(ctx, 3, again, NULL, 0, 0));

    // The open file is the one that changes, whatever its name means by then.
    int held = open("root/new", O_RDONLY);
    struct stat got;
    assert(held >= 0 && !rename("root/f", "root/new"));
    assert(!ok(sets(ctx, created, 0755)));
    assert(!fstat(held, &got) && got.st_mode == (S_IFREG | 0755));
    has_mode("root/new", 0600);
    assert(!close(held) && !rename("root/new", "root/f"));
    ok(hirsel_core_host_op(ctx, 3, created, NULL, 0, 0));

    // The rights are those at the creation, also for the older exclusive creations.
    Word below = ok(hirsel_core_host_op(ctx, 43, dir, &(Buffer){"a", 1, 0}, 0, 0));
    created = opens(ctx, below, "new", 3);
    has_mode("root/a/new", 0640);
    assert(!ok(sets(ctx, created, 0751)));
    has_mode("root/a/new", 0751);
    ok(hirsel_core_host_op(ctx, 3, created, NULL, 0, 0));
    assert(!unlink("root/a/new"));
    created = ok(hirsel_core_host_dir_entry(ctx, 84, dir, &(Buffer){"new", 3, 0}, NULL, 0));
    assert(!ok(sets(ctx, created, 0644)));
    has_mode("root/new", 0644);
    ok(hirsel_core_host_op(ctx, 3, created, NULL, 0, 0));
    assert(!unlink("root/new"));
    Word lacking[] = {none, programs, plain, dirs[3]};
    for (unsigned i = 0; i < sizeof lacking / sizeof *lacking; ++i) {
        created = opens(ctx, lacking[i], "new", 3);
        denied(sets(ctx, created, 0600));
        has_mode("root/new", 0640);
        ok(hirsel_core_host_op(ctx, 3, created, NULL, 0, 0));
        assert(!unlink("root/new"));
    }

    char name[64] = "root/";
    Buffer tmp = {name + 5, 0, sizeof name - 6};
    created = ok(hirsel_core_host_op(ctx, 119, dir, &tmp, 0, 0));
    static const Word wider[] = {0601, 0610, 0604, 0640, 0644, 0700, 0777};
    has_mode(name, 0600);
    for (unsigned i = 0; i < sizeof wider / sizeof *wider; ++i) {
        assert(!ok(sets(ctx, created, wider[i])));
        has_mode(name, wider[i]);
    }
    assert(!ok(sets(ctx, created, 0400)));
    has_mode(name, 0400);
    denied(sets(ctx, created, 04755));
    ok(hirsel_core_host_op(ctx, 3, created, NULL, 0, 0));
    assert(!unlink(name));
    umask(0002);
    return 0;
}

static void launch_chosen_modes(void) {
    char tmp[] = "chosen-modes-XXXXXX";
    assert(mkdtemp(tmp) && !chdir(tmp) && !mkdir("root", 0700) && !mkdir("root/a", 0750));
    assert(!symlink("nowhere", "root/dangling") && !symlink("a", "root/alias"));
    int file = open("root/f", O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(file >= 0 && !close(file));
#define SLOT(s) (Word)(s), sizeof(s) - 1
    Word params[] = {0, 0, 0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6};
    Word dirs[] = {SLOT("\0view:rw:create_executable,set_mode:root"), SLOT("root"), SLOT("\0ro:root"),
                   SLOT("\0view:rw:create_executable,classify_executable,read_posix_metadata:root"),
                   SLOT("\0view:ro:classify_executable:root"), SLOT("\0view:rw:set_mode:root"), SLOT("root")};
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = 7, [7] = (Word)params, [8] = 7};
    assert(!hirsel_core_os_run(input, 0, chosen_modes));
    Word fixed[] = {SLOT("\0view:ro:set_mode:root")};
#undef SLOT
    Word refused[40] = {1048576, [3] = (Word)fixed, [4] = 1, [7] = (Word)params, [8] = 1};
    assert(hirsel_core_os_run(refused, 0, chosen_modes) == 103);
    assert(!unlink("root/f") && !unlink("root/dangling") && !unlink("root/alias") && !rmdir("root/a") && !rmdir("root"));
    assert(!chdir("..") && !rmdir(tmp));
}

static void rewritten(const char *text) {
    int file = open("root/f", O_WRONLY);
    assert(file >= 0 && write(file, text, 4) == 4 && !close(file));
}

static void no_posix_listing(Word ctx, Word h) {
    char row[1076] = {35};
    Buffer buf = {row, 0, sizeof row};
    denied(hirsel_core_host_dir_entry(ctx, 255, h, &buf, NULL, 0));
    assert(!buf.len && row[0] == 35);
    assert(ok(hirsel_core_host_dir_entry(ctx, 253, h, &buf, NULL, 0)) == 1);
    hirsel_core_hostfile_drop(ctx, h);
}

static void restricted_metadata(Word ctx, Word root) {
    Buffer a = {"a", 1, 0}, sub = {"sub", 3, 0}, file = {"file", 4, 0};
    int fd = open("root/a/sub/file", O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(fd >= 0 && !close(fd));
    Word rights[] = {2, 0};
    for (unsigned i = 0; i < 2; ++i) {
        Word restricted = ok(hirsel_core_host_dir_restrict(ctx, root, rights[i], 0));
        Word dir = ok(hirsel_core_host_dir_entry(ctx, 247, restricted, &a, NULL, 0));
        Word child = ok(hirsel_core_host_dir_entry(ctx, 248, dir, &sub, NULL, 0));
        Word words[7] = {0};
        denied(hirsel_core_host_dir_entry(ctx, 254, dir, &sub, (Buffer *)words, 0));
        denied(hirsel_core_host_dir_entry(ctx, 254, child, &file, (Buffer *)words, 0));
        Word h = ok(hirsel_core_host_dir_entry(ctx, 250, child, NULL, NULL, 0));
        hirsel_core_hostfile_drop(ctx, child);
        hirsel_core_hostfile_drop(ctx, dir);
        no_posix_listing(ctx, h);
        no_posix_listing(ctx, ok(hirsel_core_host_op(ctx, 44, restricted, &(Buffer){"a/sub", 5, 0}, 0, 0)));
    }
    Word metadata = ok(hirsel_core_host_dir_restrict(ctx, root, 64, 0));
    Word nested = ok(hirsel_core_host_dir_entry(ctx, 247, metadata, &(Buffer){"a/sub", 5, 0}, NULL, 0));
    Word words[7];
    struct stat expected;
    assert(!lstat("root/a/sub/file", &expected));
    ok(hirsel_core_host_dir_entry(ctx, 254, nested, &file, (Buffer *)words, 0));
    matches(words, expected);
    Word listing = ok(hirsel_core_host_dir_entry(ctx, 250, nested, NULL, NULL, 0));
    hirsel_core_hostfile_drop(ctx, nested);
    char row[1076];
    Buffer buf = {row, 0, sizeof row};
    assert(ok(hirsel_core_host_dir_entry(ctx, 255, listing, &buf, NULL, 0)) == 1);
    assert(buf.len == 57 && !memcmp(row + 53, "file", 4));
    hirsel_core_hostfile_drop(ctx, listing);
    assert(!unlink("root/a/sub/file"));
}

static void scoped_metadata(Word ctx, Word root) {
    int file = open("root/a/plain", O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(file >= 0 && write(file, "data", 4) == 4 && !close(file));
    assert(!link("root/a/plain", "root/a/alias"));
    assert(!mkdir("root/a/sub", 0700) && !symlink("../..", "root/a/out"));
    file = open("root/a/empty", O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(file >= 0 && !close(file));

    Buffer a = {"a", 1, 0}, out = {"out", 3, 0}, link_path = {"f/pipe", 6, 0};
    Word single[6];
    denied(hirsel_core_host_dir_entry(ctx, 247, root, &(Buffer){"f", 1, 0}, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 251, root, &link_path, (Buffer *)single, 0));
    unsigned before = count_open_fds();
    for (unsigned i = 0; i < 300; ++i) {
        Word h = ok(hirsel_core_host_dir_entry(ctx, 247, root, &a, NULL, 0));
        assert(count_open_fds() == before + 1);
        hirsel_core_hostfile_drop(ctx, h);
        assert(count_open_fds() == before);
    }
    Word dir = ok(hirsel_core_host_dir_entry(ctx, 247, root, &a, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 248, dir, &out, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 249, dir, &out, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 250, dir, &out, NULL, 0));
    denied(hirsel_core_host_dir_entry(ctx, 252, dir, &(Buffer){"out/root", 8, 0}, (Buffer *)single, 0));
    Word listing = ok(hirsel_core_host_dir_entry(ctx, 250, dir, NULL, NULL, 0));
    char rows[1066];
    Buffer buf = {rows, 0, sizeof rows};
    const char *names[] = {"plain", "alias", "empty", "sub", "out", "pipe"};
    Word ids[2][2];
    unsigned seen = 0;
    assert(ok(hirsel_core_host_dir_entry(ctx, 253, listing, &buf, NULL, 0)) == 6);
    Word at = 0;
    for (unsigned j = 0; j < 6; ++j) {
        assert(at + 43 <= buf.len);
        char *row = rows + at;
        unsigned n = (uint8_t)row[1] | (uint8_t)row[2] << 8;
        at += 43 + n;
        assert(n && at <= buf.len);
        Buffer name = {row + 43, n, 0};
        unsigned i = 0;
        while (i < 6 && (strlen(names[i]) != n || memcmp(name.data, names[i], n))) ++i;
        assert(i < 6 && !(seen & (1u << i)));
        seen |= 1u << i;
        char path[64];
        int len = snprintf(path, sizeof path, "root/a/%s", names[i]);
        assert(len > 0 && (size_t)len < sizeof path);
        struct stat st;
        assert(!lstat(path, &st));
        Word kind = S_ISREG(st.st_mode) ? 0 : S_ISDIR(st.st_mode) ? 1 : S_ISLNK(st.st_mode) ? 2 : 3;
        Word want[] = {kind, st.st_size, st.st_blocks, st.st_ino, device_number(st), nanoseconds(st.st_mtim)};
        ok(hirsel_core_host_dir_entry(ctx, 252, dir, &name, (Buffer *)single, 0));
        assert(!memcmp(single, want, sizeof want));
        assert((Word)row[0] == kind && !memcmp(row + 3, want + 1, 5 * sizeof(Word)));
        if (i < 2) memcpy(ids[i], single + 3, sizeof ids[i]);
    }
    assert(at == buf.len);
    buf.len = 0;
    assert(!ok(hirsel_core_host_dir_entry(ctx, 253, listing, &buf, NULL, 0)));
    assert(seen == 63 && !memcmp(ids[0], ids[1], sizeof ids[0]));
    hirsel_core_hostfile_drop(ctx, listing);
    hirsel_core_hostfile_drop(ctx, dir);
    assert(count_open_fds() == before);
    restricted_metadata(ctx, root);
    assert(!unlink("root/a/plain") && !unlink("root/a/alias") && !unlink("root/a/empty"));
    assert(!unlink("root/a/out") && !rmdir("root/a/sub"));
}

static uint8_t posix_metadata(Word ctx, Word cfg, Word out) {
    (void)out;
    Word ro = 1UL << 62, words[7], dirs[8];
    for (unsigned i = 0; i < 8; ++i) dirs[i] = hirsel_core_entry_grant(cfg, 0, i);
    Word dir = dirs[0];
    struct stat before, after;
    Word first = describes(ctx, dir, "f");
    describes(ctx, dirs[2], "f");
    Word metadata_file = opens(ctx, dirs[2], "f", 0);
    denied(hirsel_core_host_dir_entry(ctx, 82, metadata_file, NULL, NULL, 0));
    ok(hirsel_core_host_op(ctx, 3, metadata_file, NULL, 0, 0));
    describes(ctx, dirs[1], "f");
    describes(ctx, dir | ro, "f");
    describes(ctx, dir, "a");
    describes(ctx, dir, "a/pipe");
    describes(ctx, dir, "dangling");

    // A coarse kernel clock can give two changes one time; retry until ctime advances.
    assert(!lstat("root/f", &before));
    struct timespec deadline;
    assert(!clock_gettime(CLOCK_MONOTONIC, &deadline));
    deadline.tv_sec += 2;
    for (;;) {
        rewritten("two\n");
        assert(!utimensat(AT_FDCWD, "root/f", (struct timespec[]){{.tv_nsec = UTIME_OMIT}, before.st_mtim}, 0));
        assert(!lstat("root/f", &after));
        if (nanoseconds(after.st_ctim) != nanoseconds(before.st_ctim)) break;
        struct timespec now;
        assert(!clock_gettime(CLOCK_MONOTONIC, &now));
        assert(now.tv_sec < deadline.tv_sec
            || (now.tv_sec == deadline.tv_sec && now.tv_nsec < deadline.tv_nsec));
        nanosleep(&(struct timespec){.tv_nsec = 1000000}, NULL);
    }
    assert(after.st_size == before.st_size);
    assert(nanoseconds(after.st_mtim) == nanoseconds(before.st_mtim));
    assert(describes(ctx, dir, "f") != first);

    static const mode_t modes[] = {0, 0400, 0755, 01644, 02755, 04711, 07777};
    for (unsigned i = 0; i < sizeof modes / sizeof *modes; ++i) {
        assert(!chmod("root/f", modes[i]));
        describes(ctx, dir, "f");
    }
    assert(!unlink("root/f") && !symlink("a", "root/f"));
    describes(ctx, dir, "f");
    describes(ctx, dir, "f/pipe");
    assert(described(ctx, dir, "missing", words).error == 1);

    denied(described(ctx, dir, "../root", words));
    Word child = ok(hirsel_core_host_op(ctx, 43, dir, &(Buffer){"a", 1, 0}, 0, 0));
    Word kept = ok(hirsel_core_host_dir_restrict(ctx, dir, 64, 0));
    describes(ctx, kept, "a/pipe");
    assert(!ok(described(ctx, child, "pipe", words)));
    Word refused[] = {dirs[3], dirs[4], dirs[5], ok(hirsel_core_host_dir_restrict(ctx, dir, 2, 0)),
                      ok(hirsel_core_host_dir_restrict(ctx, child, 2, 0))};
    for (unsigned i = 0; i < sizeof refused / sizeof *refused; ++i) {
        memset(words, '#', sizeof words);
        denied(described(ctx, refused[i], i == 4 ? "pipe" : "a", words));
        for (unsigned j = 0; j < 7; ++j) assert(words[j] == 0x2323232323232323);
    }
    denied(hirsel_core_host_dir_restrict(ctx, refused[3], 64, 0));
    denied(hirsel_core_host_dir_restrict(ctx, dirs[4], 64, 0));
    scoped_metadata(ctx, dir);
    open_file_metadata(ctx, dirs);
    process_owner(ctx, dirs);
    return 0;
}

static void launch_posix_metadata(void) {
    char tmp[] = "posix-metadata-XXXXXX";
    assert(mkdtemp(tmp) && !chdir(tmp) && !mkdir("root", 0700) && !mkdir("root/a", 0750));
    assert(!mkfifo("root/a/pipe", 0640) && !symlink("nowhere", "root/dangling"));
    int file = open("root/f", O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(file >= 0 && write(file, "one\n", 4) == 4 && !close(file));
#define SLOT(s) (Word)(s), sizeof(s) - 1
    Word params[] = {0, 0, 0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7};
    Word dirs[] = {SLOT("\0view:rw:classify_executable,read_posix_metadata:root"),
                   SLOT("\0view:ro:classify_executable,read_posix_metadata:root"),
                   SLOT("\0view:ro:read_posix_metadata:root"), SLOT("\0view:rw:classify_executable:root"),
                   SLOT("root"), SLOT("\0ro:root"),
                   SLOT("\0view:rw:classify_executable,read_effective_uid:root"),
                   SLOT("\0view:ro:read_effective_uid:root")};
#undef SLOT
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = 8, [7] = (Word)params, [8] = 8};
    assert(!hirsel_core_os_run(input, 0, posix_metadata));
    assert(!unlink("root/f") && !unlink("root/dangling") && !unlink("root/a/pipe") && !rmdir("root/a"));
    assert(!rmdir("root") && !chdir("..") && !rmdir(tmp));
}

#ifdef __x86_64__
static uint8_t begun(Word ctx, Word cfg, Word out) {
    (void)ctx; (void)cfg; (void)out;
    return 0;
}

// Runs from a directory below `..` where openat2 answers with code. Only a grant that
// needs the call to find that directory is refused. UNAME26 makes the kernel report 2.6.
static void launch_without_openat2(void) {
    char tmp[] = "without-openat2-XXXXXX";
    assert(mkdtemp(tmp) && !chdir(tmp));
#define SLOT(s) (s), sizeof(s) - 1
#define KERNEL "not started: directory grant `..`: needs Linux 5.6 or later (openat2)\n"
#define BLOCKED "not started: directory grant `..`: needs openat2, which is blocked here, for example by a container\n"
    static const struct { const char *slot; Word size; unsigned code; unsigned long persona; const char *text; } cases[] = {
        {SLOT("\0view:ro:discover_cwd:.."), ENOSYS, UNAME26, KERNEL},
        {SLOT("\0view:rw:discover_cwd,read_link_data:.."), EPERM, UNAME26, KERNEL},
        {SLOT("\0view:ro:discover_cwd:.."), ENOSYS, 0, BLOCKED},
        {SLOT("\0view:ro:discover_cwd:.."), EPERM, 0, BLOCKED},
        {SLOT("\0view:ro:discover_cwd:."), ENOSYS, UNAME26, ""},
        {SLOT("\0view:rw:read_link_data:.."), ENOSYS, UNAME26, ""},
        {SLOT("\0ro:.."), ENOSYS, UNAME26, ""},
        {SLOT(".."), ENOSYS, UNAME26, ""}};
#undef BLOCKED
#undef KERNEL
#undef SLOT
    for (unsigned i = 0; i < sizeof cases / sizeof *cases; ++i) {
        int text[2], status;
        assert(!pipe(text));
        pid_t child = fork();
        assert(child >= 0);
        if (!child) {
            Word params[] = {0, 0}, dirs[] = {(Word)cases[i].slot, cases[i].size};
            Word input[40] = {1048576, [3] = (Word)dirs, [4] = 1, [7] = (Word)params, [8] = 1};
            assert(dup2(text[1], 2) == 2 && personality(cases[i].persona) != -1);
            refuse(SYS_openat2, cases[i].code);
            _exit(hirsel_core_os_run(input, 0, begun));
        }
        close(text[1]);
        char line[160];
        size_t got = 0;
        for (ssize_t rc; (rc = read(text[0], line + got, sizeof line - got)) > 0;) got += rc;
        assert(waitpid(child, &status, 0) == child && WIFEXITED(status));
        assert(WEXITSTATUS(status) == (*cases[i].text ? 103 : 0));
        assert(got == strlen(cases[i].text) && !memcmp(line, cases[i].text, got));
        close(text[0]);
    }
    assert(!chdir("..") && !rmdir(tmp));
}
#endif

static Word open_listing(Word ctx, Word dir, char *path) {
    Buffer name = {path, path ? strlen(path) : 0, 0};
    return ok(hirsel_core_host_op(ctx, 44, dir, path ? &name : NULL, 0, 0));
}

static void long_name(char *name, unsigned len) {
    memset(name, 0xff, len);
    name[len - 1] = 1;
    name[len] = 0;
}

static void check_listing(Word ctx, Word listing, uint8_t op, unsigned kind, unsigned first,
                          unsigned count, unsigned width, Word room) {
    Word header = op == 45 ? 3 : op == 253 ? 43 : 53;
    bool seen[256] = {false};
    char bytes[4096], name[256];
    assert(count <= sizeof seen / sizeof *seen && room <= sizeof bytes);
    unsigned total = 0;
    for (;;) {
        Buffer buf = {bytes, 0, room};
        Word n = ok(op == 45 ? hirsel_core_host_op(ctx, 45, listing, &buf, 0, 0)
                             : hirsel_core_host_dir_entry(ctx, op, listing, &buf, NULL, 0));
        assert(buf.len <= room);
        if (total + n < count) assert(n >= room / (header + 255));
        Word pos = 0;
        for (Word i = 0; i < n; ++i) {
            assert(pos + header <= buf.len && (unsigned char)bytes[pos] == kind);
            uint16_t len;
            memcpy(&len, bytes + pos + 1, 2);
            pos += header;
            assert(len && len < sizeof name && pos + len <= buf.len);
            unsigned long id;
            if (width) {
                memcpy(name, bytes + pos, len);
                name[len] = 0;
                char *end;
                id = strtoul(name, &end, 16);
                assert(end == name + len && len == width);
                assert(snprintf(name, sizeof name, "%0*lx", (int)width, id) == len);
            } else {
                id = len;
                long_name(name, len);
            }
            assert(id >= first && id - first < count && !seen[id - first]);
            assert(!memcmp(name, bytes + pos, len));
            seen[id - first] = true;
            ++total;
            pos += len;
        }
        assert(pos == buf.len);
        if (!n) break;
        if (op != 45 && total < count) {
            // A refused call between batches must leave the pending entry intact.
            Buffer short_buf = {bytes, 0, header + 1022};
            assert(hirsel_core_host_dir_entry(ctx, op, listing, &short_buf, NULL, 0).error == (5 | (22UL << 32)));
        }
    }
    assert(total == count);
}

static void make_empty_file(const char *path) {
    int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, 0600);
    assert(fd >= 0 && !close(fd));
}

static uint8_t listing_body(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    Word empty = open_listing(ctx, dir, NULL);
    char bytes[2048];
    Buffer buf = {bytes, 0, sizeof bytes};
    assert(!ok(hirsel_core_host_op(ctx, 45, empty, &buf, 0, 0)) && !buf.len);
    make_empty_file("old");
    Word small = open_listing(ctx, dir, NULL);
    assert(ok(hirsel_core_host_op(ctx, 45, small, &buf, 0, 0)) == 1);
    assert(buf.len == 6 && !memcmp(bytes, "\0\3\0old", 6));
    assert(!unlink("old"));
    char name[256];
    for (unsigned i = 1; i <= 255; ++i) {
        long_name(name, i);
        make_empty_file(name);
    }
    Word many = open_listing(ctx, dir, NULL);
    check_listing(ctx, many, 45, 0, 1, 255, 0, 1026);
    for (unsigned op = 253; op <= 255; op += 2) {
        Word listing = open_listing(ctx, dir, NULL);
        check_listing(ctx, listing, op, 0, 1, 255, 0, op == 253 ? 1066 : 1076);
        hirsel_core_hostfile_drop(ctx, listing);
    }
    Word fresh = open_listing(ctx, dir, NULL);
#ifdef __x86_64__
    refuse(SYS_getdents64, EIO);
#endif
    Word exhausted[] = {empty, small, many};
    for (unsigned i = 0; i < 3; ++i) {
        for (unsigned j = 0; j < 3; ++j) {
            assert(!ok(hirsel_core_host_op(ctx, 45, exhausted[i], &buf, 0, 0)));
            assert(buf.len == 6 && !memcmp(bytes, "\0\3\0old", 6));
        }
        hirsel_core_hostfile_drop(ctx, exhausted[i]);
    }
#ifdef __x86_64__
    for (unsigned i = 0; i < 2; ++i) {
        Outcome failed = hirsel_core_host_op(ctx, 45, fresh, &buf, 0, 0);
        assert(!failed.status && failed.error == (((Word)EIO << 32) | 5) && buf.len == 6);
    }
#endif
    hirsel_core_hostfile_drop(ctx, fresh);
    for (unsigned i = 1; i <= 255; ++i) {
        long_name(name, i);
        assert(!unlink(name));
    }
    return 0;
}

static uint8_t fanout_body(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    char bucket[3], path[42];
    for (unsigned i = 0; i < 256; ++i) {
        snprintf(bucket, sizeof bucket, "%02x", i);
        assert(!mkdir(bucket, 0700));
        for (unsigned j = 0; j < 16; ++j) {
            snprintf(path, sizeof path, "%s/%038x", bucket, 16 * i + j);
            make_empty_file(path);
        }
    }
    Word root = open_listing(ctx, dir, NULL);
    check_listing(ctx, root, 45, 1, 0, 256, 2, 4096);
    hirsel_core_hostfile_drop(ctx, root);
    for (unsigned i = 0; i < 256; ++i) {
        snprintf(bucket, sizeof bucket, "%02x", i);
        Word entries = open_listing(ctx, dir, bucket);
        check_listing(ctx, entries, 45, 0, 16 * i, 16, 38, 4096);
        hirsel_core_hostfile_drop(ctx, entries);
        for (unsigned j = 0; j < 16; ++j) {
            snprintf(path, sizeof path, "%s/%038x", bucket, 16 * i + j);
            assert(!unlink(path));
        }
        assert(!rmdir(bucket));
    }
    return 0;
}

static void launch_listing(Entry body) {
    char tmp[] = "listing-XXXXXX";
    assert(mkdtemp(tmp) && !chdir(tmp));
    Word params[] = {0, 0}, dirs[] = {(Word)".", 1};
    if (body == listing_body) {
        static const char view[] = "\0view:rw:classify_executable,read_posix_metadata:.";
        dirs[0] = (Word)view;
        dirs[1] = sizeof view - 1;
    }
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = 1, [7] = (Word)params, [8] = 1};
#ifdef __x86_64__
    if (body == listing_body) {
        pid_t child = fork();
        assert(child >= 0);
        if (!child) _exit(hirsel_core_os_run(input, 0, body));
        int status;
        assert(waitpid(child, &status, 0) == child && WIFEXITED(status) && !WEXITSTATUS(status));
    } else
#endif
    {
        assert(!hirsel_core_os_run(input, 0, body));
    }
    assert(!chdir("..") && !rmdir(tmp));
}

enum { ScopeRounds = 20000 };
static struct { Word id, inode; } scopes[ScopeRounds];
static Word scopes_opened, scope_calls;

static Outcome in_scope(Word ctx, Word dir, Word out[6]) {
    return hirsel_core_host_dir_entry(ctx, 252, dir, &(Buffer){"x", 1, 0}, (Buffer *)out, 0);
}

static uint8_t scope_client(Word ctx, Word *result, Word *input) {
    (void)input;
    Word answers = 0, words[6];
    for (Word n; (n = __atomic_load_n(&scopes_opened, __ATOMIC_ACQUIRE)) <= ScopeRounds;) {
        __atomic_fetch_add(&scope_calls, 1, __ATOMIC_RELEASE);
        if (!n) continue;
        Outcome r = in_scope(ctx, scopes[n - 1].id, words);
        if (r.error) denied(r);
        else assert(!r.status && words[3] == scopes[n - 1].inode && ++answers);
    }
    *result = answers;
    return 0;
}

// One unit asks for metadata in a scoped directory while another closes it and
// opens the next, which takes the same slot and descriptor number. A call gets
// the entry of the directory it named or a refusal, never another directory's.
static uint8_t raced_scopes(Word ctx, Word cfg, Word out) {
    (void)out;
    Word root = hirsel_core_entry_grant(cfg, 0, 0), words[6], answers = 0;
    struct stat st[2];
    assert(!lstat("a/x", &st[0]) && !lstat("b/x", &st[1]));
    unsigned before = count_open_fds();
    Buffer names[] = {{"a", 1, 0}, {"b", 1, 0}};
    Word forged = ok(hirsel_core_host_dir_entry(ctx, 247, root, names, NULL, 0));
    ok(in_scope(ctx, forged, words));
    for (unsigned bit = 0; bit < 64; ++bit) {
        if (bit != 62) denied(in_scope(ctx, forged ^ 1UL << bit, words));
    }
    denied(in_scope(ctx, root ^ 1UL << 58, words));
    hirsel_core_hostfile_drop(ctx, forged);
    denied(in_scope(ctx, forged, words));

    Word task = helper(ctx, 0, scope_client);
    for (Word i = 0; i < ScopeRounds; ++i) {
        Word dir = ok(hirsel_core_host_dir_entry(ctx, 247, root, &names[i & 1], NULL, 0));
        scopes[i].id = dir;
        scopes[i].inode = st[i & 1].st_ino;
        Word calls = __atomic_load_n(&scope_calls, __ATOMIC_ACQUIRE);
        __atomic_store_n(&scopes_opened, i + 1, __ATOMIC_RELEASE);
        while (__atomic_load_n(&scope_calls, __ATOMIC_ACQUIRE) < calls + 2);
        hirsel_core_hostfile_drop(ctx, dir);
    }
    __atomic_store_n(&scopes_opened, ScopeRounds + 1, __ATOMIC_RELEASE);
    Join j = hirsel_core_join(ctx, task, &answers, 1);
    assert(!j.status && !j.kind && answers);
    assert(count_open_fds() == before);
    return 0;
}

static void launch_raced_scopes(void) {
    char tmp[] = "raced-scopes-XXXXXX";
    static const char view[] = "\0view:rw:classify_executable,read_posix_metadata:.";
    assert(mkdtemp(tmp) && !chdir(tmp) && !mkdir("a", 0700) && !mkdir("b", 0700));
    make_empty_file("a/x");
    make_empty_file("b/x");
    Word params[] = {0, 0}, dirs[] = {(Word)view, sizeof view - 1};
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = 1, [5] = 1UL << 9, [7] = (Word)params, [8] = 1};
    assert(!hirsel_core_os_run(input, 0, raced_scopes));
    assert(!unlink("a/x") && !unlink("b/x") && !rmdir("a") && !rmdir("b") && !chdir("..") && !rmdir(tmp));
}

int main(int argc, char **argv) {
    umask(0002);
    launch_listing(fanout_body);
    if (argc == 2 && !strcmp(argv[1], "--fanout")) return 0;
    launch_listing(listing_body);
    assert(!missing_openat2() && "set QEMU_AARCH64_STATIC to the pinned QEMU");
    launch_views();
    launch_missing();
    launch_sync_dir_at();
    launch_writable_views();
    launch_private();
    launch_cwd_relative();
    launch_read_root();
    launch_posix_metadata();
    launch_raced_scopes();
    launch_chosen_modes();
#ifdef __x86_64__
    launch_without_openat2();
#endif
    Word params[] = {9, 0, 0, 0, 0, 1}, dirs[] = {(Word)"/dev/shm", 8, (Word)".", 1};
    Word input[40] = {1048576, [3] = (Word)dirs, [4] = 2, [5] = 1UL << 9, [7] = (Word)params, [8] = 3};
    assert(!hirsel_core_os_run(input, 0, run));
    puts("Dir volume flags, positional I/O, served views, nested handles, locks, links, fills, rename, stat, listing, release, errors, preempted clients and cross-unit quiescence passed");
}
