#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Outcome outcome; Word inode; } Stat;
typedef struct { char *data; Word len, cap; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Buffer *hirsel_core_args_get(Word, Word, Word);
extern Word hirsel_core_args_len(Word, Word);
extern Outcome hirsel_core_host_op(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_host_at(Word, uint8_t, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_host_dir_entry(Word, uint8_t, Word, Buffer *, Buffer *, Word);
extern Stat hirsel_core_host_stat(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Word hirsel_core_ready_arm(Word, bool, bool);
extern void hirsel_core_ready(Word);
extern bool hirsel_core_ready_take(Word, Word, bool);
extern void hirsel_core_hostfile_drop(Word, Word);

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static int is(Buffer *b, const char *s) {
    return b && b->len == strlen(s) && !memcmp(b->data, s, b->len);
}

static uint8_t entry(Word ctx, Word cfg, Word out) {
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    Word args = hirsel_core_entry_grant(cfg, 10, 0);
    Word stream = hirsel_core_entry_grant(cfg, 4, 0);
    Buffer *phase = hirsel_core_args_get(ctx, args, 0);
    Buffer temp = {"MANIFEST.tmp", 12, 0}, slot = {"MANIFEST.a", 10, 0};
    Buffer data = {"abc", 3, 0}, done = {"DONE", 4, 0};
    char bytes[512];
    Buffer buf = {bytes, 0, sizeof bytes};
    assert(dir && args && stream);
    Word token = hirsel_core_ready_arm(ctx, false, false);
    assert(!hirsel_core_ready_take(ctx, token, false));
    hirsel_core_ready(token);
    assert(hirsel_core_ready_take(ctx, token, false));
    assert(!hirsel_core_ready_take(ctx, token, false));
    if (is(phase, "journal")) {
        bool stdio = hirsel_core_args_len(ctx, args) == 2
            && is(hirsel_core_args_get(ctx, args, 1), "stdio");
        assert(stdio || hirsel_core_args_len(ctx, args) == 1);
        if (stdio) {
            Word input = hirsel_core_entry_grant(cfg, 6, 0);
            assert(ok(hirsel_core_host_io(ctx, 32, input, &buf, 0, 0)) == 1 && is(&buf, "x"));
            buf.len = 0;
        }
        Buffer ignored = {"j-bad", 5, 0}, journal = {"j-17", 4, 0};
        Word bad = ok(hirsel_core_host_op(ctx, 0, dir, &ignored, 1, 0));
        ok(hirsel_core_host_at(ctx, 38, bad, 0, &data, 0));
        ok(hirsel_core_host_op(ctx, 16, bad, 0, 0, 0));
        hirsel_core_hostfile_drop(ctx, bad);
        Word f = ok(hirsel_core_host_op(ctx, 0, dir, &journal, 1, 0));
        ok(hirsel_core_host_at(ctx, 38, f, 0, &data, 0));
        ok(hirsel_core_host_at(ctx, 38, f, 4095, &data, 0));
        ok(hirsel_core_host_at(ctx, 38, f, 4096, &data, 0));
        ok(hirsel_core_host_op(ctx, 16, f, 0, 0, 0));
        hirsel_core_hostfile_drop(ctx, f);
        if (stdio) ok(hirsel_core_host_io(ctx, 12, stream, &done, 0, 0));
        return 0;
    }
    if (is(phase, "pack")) {
        bool stdio = hirsel_core_args_len(ctx, args) == 2
            && is(hirsel_core_args_get(ctx, args, 1), "stdio");
        assert(stdio || hirsel_core_args_len(ctx, args) == 1);
        if (stdio) {
            Word input = hirsel_core_entry_grant(cfg, 6, 0);
            assert(ok(hirsel_core_host_io(ctx, 32, input, &buf, 0, 0)) == 1 && is(&buf, "x"));
            buf.len = 0;
        }
        Buffer ignored = {"p001", 4, 0}, pack = {"p-001", 5, 0}, edge = {"p-", 2, 0};
        Word bad = ok(hirsel_core_host_op(ctx, 0, dir, &ignored, 1, 0));
        ok(hirsel_core_host_at(ctx, 38, bad, 0, &data, 0));
        ok(hirsel_core_host_op(ctx, 16, bad, 0, 0, 0));
        hirsel_core_hostfile_drop(ctx, bad);
        Word f = ok(hirsel_core_host_op(ctx, 0, dir, &pack, 1, 0));
        ok(hirsel_core_host_at(ctx, 38, f, 0, &data, 0));
        ok(hirsel_core_host_op(ctx, 16, f, 0, 0, 0));
        hirsel_core_hostfile_drop(ctx, f);
        Word g = ok(hirsel_core_host_op(ctx, 0, dir, &edge, 1, 0));
        ok(hirsel_core_host_at(ctx, 38, g, 0, &data, 0));
        ok(hirsel_core_host_op(ctx, 16, g, 0, 0, 0));
        hirsel_core_hostfile_drop(ctx, g);
        ok(hirsel_core_host_io(ctx, 12, stream, &done, 0, 0));
        return 0;
    }
    int disk = is(phase, "disk");
    if (disk) {
        assert(hirsel_core_args_len(ctx, args) == 1);
        Word input = hirsel_core_entry_grant(cfg, 6, 0);
        assert(ok(hirsel_core_host_io(ctx, 32, input, &buf, 0, 0)) == 1 && is(&buf, "x"));
        buf.len = 0;
    }
    else {
        assert(hirsel_core_args_len(ctx, args) == 4);
        int genesis = is(hirsel_core_args_get(ctx, args, 1), "genesis");
        assert(genesis || is(hirsel_core_args_get(ctx, args, 1), "probe"));
        if (genesis && is(phase, "read") && is(hirsel_core_args_get(ctx, args, 2), "new")) {
            assert(hirsel_core_host_stat(ctx, 46, dir, &slot, 0, 0).outcome.error == 1);
            ((uint8_t *)out)[0] = 2;
            ((uint8_t *)out)[1] = 33;
            return 0;
        }
        if (is(phase, "init")) return 0;
        if (is(phase, "read") && is(hirsel_core_args_get(ctx, args, 2), "prefix")) {
            assert(hirsel_core_host_stat(ctx, 46, dir, &slot, 0, 0).outcome.error == 1);
            return 0;
        }
    }
    if (disk || is(phase, "write")) {
        Outcome opened = hirsel_core_host_op(ctx, 0, dir, &temp, 1, 0);
        if (!disk && opened.error == ((Word)125 << 32 | 5)) return 0;
        Word f = ok(opened);
        Outcome write = hirsel_core_host_at(ctx, 38, f, 0, &data, 0);
        ok(write);
        assert(write.written == 3);
        ok(hirsel_core_host_op(ctx, 16, f, 0, 0, 0));
        hirsel_core_hostfile_drop(ctx, f);
        ok(hirsel_core_host_dir_entry(ctx, 14, dir, &temp, &slot, 0));
        ok(hirsel_core_host_op(ctx, 17, dir, 0, 0, 0));
        ok(hirsel_core_host_io(ctx, 12, stream, &done, 0, 0));
        if (!disk) return 0;
    }
    assert(disk || (is(phase, "read") && is(hirsel_core_args_get(ctx, args, 2), "new")));
    Stat st = hirsel_core_host_stat(ctx, 46, dir, &slot, 0, 0);
    assert((disk ? st.inode != 0 : st.inode == 0) && ok(st.outcome) == 3);
    Word f = ok(hirsel_core_host_op(ctx, 0, dir, &slot, 0, 0));
    assert(ok(hirsel_core_host_op(ctx, 1, f, &buf, 0, 0)) == 3 && is(&buf, "abc"));
    hirsel_core_hostfile_drop(ctx, f);
    Word cursor = ok(hirsel_core_host_op(ctx, 44, dir, 0, 0, 0));
    buf.len = 0;
    assert(ok(hirsel_core_host_op(ctx, 45, cursor, &buf, 0, 0)) == 1 && buf.len == 13);
    assert(!memcmp(bytes, "\0\012\0MANIFEST.a", 13));
    hirsel_core_hostfile_drop(ctx, cursor);
    return 0;
}

int main(int argc, char **argv) {
    Word views[8], root[] = {(Word)".", 1}, params[] = {0, 0, 10, 0, 4, 0, 6, 0};
    assert(argc <= 5);
    for (int i = 1; i < argc; ++i) {
        views[2*i-2] = (Word)argv[i];
        views[2*i-1] = strlen(argv[i]);
    }
    Word input[40] = {1<<26, (Word)views, argc-1, (Word)root, 1, 80, ((Word)2<<32)|1, (Word)params, 4};
    return hirsel_core_os_run(input, 0, entry);
}
