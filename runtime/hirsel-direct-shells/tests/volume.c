#define _GNU_SOURCE
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
extern uint8_t hirsel_core_os_run(Word *, Word, uint8_t (*)(Word, Word, Word));
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_op(Word, uint8_t, Word, void *, uint8_t, Word);

// Supply Linux metadata at the platform boundary. The grant, host_op
// dispatch, parser and response encoding are the production implementations.
static Word magic;
static const char *record;

Word __wrap_hirsel_core_host_fstatfs(Word fd, Word *out) {
    assert(fd <= INT32_MAX);
    *out = magic;
    return magic ? 0 : (Word)-5;
}

Word __wrap_hirsel_core_host_statx(Word fd, char *name, Word flags, Word mask, uint32_t *out) {
    assert(fd <= INT32_MAX && !*name && flags == 4096 && (mask & 4096));
    out[0] = 4096;
    out[34] = 8;
    out[35] = 17;
    out[36] = 92;
    return 0;
}

FILE *__wrap_fopen(const char *path, const char *mode) {
    assert(!strcmp(mode, "r"));
    const char *data = record;
    if (!strcmp(path, "/proc/partitions"))
        data = "major minor  #blocks  name\n\n   8    7   10 sda7\n   8   17   12 sdb1\n";
    else assert(!strcmp(path, "/proc/fs/ext4/sdb1/options") || !strcmp(path, "/proc/self/mountinfo"));
    return data ? fmemopen((void *)data, strlen(data), mode) : NULL;
}

static void check(Word ctx, Word dir, uint8_t op, const char *text, Word expected) {
    record = text;
    Outcome r = hirsel_core_host_op(ctx, op, dir, NULL, 0, 0);
    assert(!r.status && !r.kind && !r.written && !r.error && r.value == expected);
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    assert(dir);
    magic = 0xef53;
    check(ctx, dir, 124, "rw\ndata=ordered\n", 1);
    check(ctx, dir, 124, "data=journal\n", 1);
    check(ctx, dir, 124, "data=writeback\n", 0);
    check(ctx, dir, 124, NULL, 0);
    check(ctx, dir, 215, NULL, 0);
    magic = 0x01021997;
    check(ctx, dir, 124, NULL, 0);
    check(ctx, dir, 215, "91 1 0:1 / /c rw - drvfs C rw\n92 1 0:2 / /d rw - 9p d rw\n", 0);
    check(ctx, dir, 215, "92 1 0:2 / /d rw - drvfs D rw\n", 1);
    check(ctx, dir, 215, "92 1 0:2 / /d rw shared:4 - 9p D rw,aname=drvfs;path=D:\n", 1);
    check(ctx, dir, 215, "92 1 0:2 / /d rw - virtiofs drvfsaD rw\n", 1);
    check(ctx, dir, 215, "92 1 0:2 / /d rw - virtiofs other rw\n", 0);
    check(ctx, dir, 215, NULL, 0);
    magic = 0;
    assert(hirsel_core_host_op(ctx, 215, dir, NULL, 0, 0).error == (5 | (5UL << 32)));
    return 0;
}

int main(void) {
    Word params[] = {0, 0}, root[] = {(Word)".", 1};
    Word input[40] = {1048576, [3]=(Word)root, [4]=1, [7]=(Word)params, [8]=1};
    assert(!hirsel_core_os_run(input, 0, exercise));
    puts("Direct ext4 zero extension and WSL mount classification passed");
}
