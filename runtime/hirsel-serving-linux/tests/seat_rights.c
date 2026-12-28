// The shell reads every seat's rights as the launcher wrote them. Input is the output of
// `laws 2`. The expected numbers are those of launch.md "Journal slot right".
#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { unsigned char *data; Word len, cap; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, uint8_t (*)(Word, Word, Word));
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_net_split(Word, Word, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);

enum { ROOT = 1048576, SPARE = 65536 };
static const int streams[] = {10, 11, 14};
static int peers[3], seat, ran;

static Word claim(Word ctx, Word index, Word role, uint8_t mode) {
    Outcome r = hirsel_core_host_io(ctx, 242, index, role, mode, 0);
    assert(!r.status && !r.error && !r.written);
    return r.value;
}

static uint8_t read_back(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    const char *texts[] = {"ep", "reg", "bkt", seat < 3 ? "pfx" : "", "", "", "", "", ""};
    for (Word i = 0; i < 9; ++i) {
        const char *want = seat ? texts[i] : "";
        size_t n = strlen(want);
        assert(hirsel_core_host_io(ctx, 243, 35, i, 1, 0).value == n);
        for (size_t j = 0; j < n; ++j)
            assert(hirsel_core_host_io(ctx, 243, 36, i << 32 | j, 1, 0).value == (Word)want[j]);
    }
    for (Word i = 0; i < 3; ++i) {
        Word s = claim(ctx, 0, 8 + i, 2);
        assert(!s == !seat);
        if (!s) continue;
        Buffer byte = {(unsigned char *)"dco" + i, 1, 0}, empty = {0};
        Outcome halves = hirsel_core_net_split(ctx, s, 0);
        Outcome r = hirsel_core_host_send_pair(ctx, halves.written, &byte, &empty, 0, 0, 0, 0);
        char got;
        assert(!r.status && !r.error && read(peers[i], &got, 1) == 1 && got == "dco"[i]);
    }
    assert(!claim(ctx, 0, 11, 2) && !claim(ctx, 0, 12, 2) && !claim(ctx, (Word)3 << 32 | 16, 0, 8));
    int limited = seat && !(seat & 1);
    assert(claim(ctx, SPARE + 1, 0, 9) == (limited ? SPARE + 2 : 0));
    assert(claim(ctx, SPARE, 0, 9) == (Word)limited);
    ran = 1;
    return 0;
}

// The rights of the helpers, which hold bucket right 7:1. Only the journal helper signs, and
// only on a host with custody.
static uint8_t helper(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    int signs = seat == 5;
    const char *texts[] = {"deployment", "caf\xc3\xa9",
        "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"};
    assert(claim(ctx, (Word)7 << 32 | 1, 1, 8));
    assert(!claim(ctx, (Word)3 << 32 | 16, 0, 8) == !signs);
    for (Word i = 0; i < 9; ++i) {
        const char *want = signs && i > 5 ? texts[i - 6] : "";
        size_t n = strlen(want);
        assert(hirsel_core_host_io(ctx, 243, 35, i, 1, 0).value == n);
        for (size_t j = 0; j < n; ++j)
            assert(hirsel_core_host_io(ctx, 243, 36, i << 32 | j, 1, 0).value == (unsigned char)want[j]);
    }
    ran = 1;
    return 0;
}

int main(void) {
    for (seat = 0; seat < 8; ++seat) {
        uint64_t n;
        unsigned char wire[4096];
        assert(fread(&n, 8, 1, stdin) == 1 && n <= sizeof wire && fread(wire, 1, n, stdin) == n);
        assert(!n == !seat);
        for (int i = 0; i < 3 && n && seat < 5; ++i) {
            int pair[2];
            assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
            int own = fcntl(pair[0], F_DUPFD, 20);
            peers[i] = fcntl(pair[1], F_DUPFD, 20);
            assert(own > 0 && peers[i] > 0 && !close(pair[0]) && !close(pair[1]));
            assert(dup2(own, streams[i]) == streams[i] && !close(own));
        }
        if (n) {
            int pair[2];
            char env[64];
            assert(!pipe(pair) && write(pair[1], wire, n) == (ssize_t)n && !close(pair[1]));
            snprintf(env, sizeof env, "%d:%d", getppid(), pair[0]);
            assert(!setenv("HIRSEL_SECRET_RIGHTS", env, 1));
        }
        Word flag[] = {(Word)"--hirsel-wake", 13};
        Word input[40] = {ROOT, [1] = (Word)flag, [2] = 1};
        ran = 0;
        int status = hirsel_core_os_run(input, 0, seat < 5 ? read_back : helper);
        if (status || !ran) {
            fprintf(stderr, "seat %d: the shell refused the launcher's rights (%d)\n", seat, status);
            return 1;
        }
        for (int i = 0; i < 3 && n && seat < 5; ++i) close(peers[i]);
    }
    assert(getchar() == EOF);
    return 0;
}
