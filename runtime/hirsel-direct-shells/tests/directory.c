#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Outcome outcome; Word inode; } StatOutcome;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { char *data; Word len, cap; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);
extern Outcome hirsel_core_provide_dir(Word, Word, Word);
extern Outcome hirsel_core_host_op(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern StatOutcome hirsel_core_host_stat(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_host_dir_entry(Word, uint8_t, Word, Buffer *, Buffer *, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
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

static Word spawn(Word ctx, Word port, Body body) {
    Value word = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port, body, (Layout){word, word}, 1);
    assert(s.task && !s.status);
    return s.task;
}

static uint8_t stat_waiter(Word ctx, Word *result, Word *input) {
    (void)result;
    Buffer name = {"save", 4, 0};
    StatOutcome r = hirsel_core_host_stat(ctx, 46, *input, &name, 0, 0);
    assert(r.outcome.status == 1 && !r.outcome.error && !r.outcome.value && !r.inode);
    return r.outcome.status;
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

static uint8_t invalid_server(Word ctx, Word *result, Word *input) {
    (void)result;
    Word port = *input;
    Word call = request(ctx, port, 0, 0, 4, 0);
    Word tag = 6, value = 42;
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
    Outcome r = hirsel_core_host_op(ctx, 0, port.value, target, 0, 0);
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

static uint8_t run(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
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
    assert(hirsel_core_host_op(ctx, 3, f, NULL, 0, 0).error == 4);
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
    hirsel_core_hostfile_drop(ctx, dir);
    for (fault = 0; fault <= 4; fault++) rejected(ctx, &target);
    return 0;
}

int main(void) {
    Word params[] = {9, 0};
    Word input[40] = {1048576, [5] = 1UL << 9, [7] = (Word)params, [8] = 1};
    assert(!hirsel_core_os_run(input, 0, run));
    puts("Served Dir fields, file lifecycle, fills, rename, stat, listing, release and errors passed");
}
