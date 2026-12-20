#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { const void *data; Word len, cap; } Bytes;
// Inspect the private registry without adding a guest operation for tests.
typedef struct Places {
    Word next, family, lock, provider, param;
    struct Places *parent;
    Word operations, closed, length;
    struct Places *strongest;
    unsigned char prefix[];
} Places;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_places_bind(Word, Word, Word, bool, const void *);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);

static int channel[2];
static unsigned runs;

static Places *within(Word ctx, Places *parent, const void *data, size_t n) {
    Bytes b = {data, n, n};
    Outcome r = hirsel_core_host_io(ctx, 231, (Word)parent, (Word)&b, 0, 7);
    assert(!r.status && !r.error && r.value && !r.written);
    Places *p = (Places *)r.value;
    assert(p != parent && p->parent == parent && p->param == parent->param);
    assert(p->provider == parent->provider && p->length == n);
    assert(!n || !memcmp(p->prefix, data, n));
    return p;
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)out;
    ++runs;
    assert(!getenv("HIRSEL_PLACES"));
    Places *root = (Places *)hirsel_core_entry_grant(cfg, 17, 0);
    Places *unbound = (Places *)hirsel_core_entry_grant(cfg, 17, 1);
    assert(root && root->param == 0 && root->provider == (Word)channel[0] && root->operations == 4095);
    assert(unbound && unbound->param == 1 && !within(ctx, unbound, NULL, 0)->operations);

    unsigned char raw[] = {'a', 0, 'b'};
    Places *a = within(ctx, root, raw, sizeof raw);
    memset(raw, 'z', sizeof raw);
    assert(!memcmp(a->prefix, "a\0b", 3));
    Places *wider = within(ctx, a, "a", 1);
    Places *empty = within(ctx, wider, NULL, 0);
    assert(empty->strongest == a && empty->operations == root->operations);
    Places *deep = within(ctx, empty, "a\0bc", 4);
    assert(deep->strongest == deep && deep->operations == root->operations);
    Places *disjoint = within(ctx, empty, "a\0d", 3);
    assert(!disjoint->operations && !within(ctx, disjoint, "a\0b", 3)->operations);
    assert(within(ctx, root, "z", 1)->operations == 4095 && a->operations == 4095);

    unsigned char birth[43] = {41};
    memset(birth + 1, 'c', 41);
    Outcome grant = hirsel_core_places_bind(ctx, root->provider, 2, true, birth);
    assert(grant.value && !grant.error);
    Places *called = (Places *)grant.value;
    birth[42] = 1;
    assert(within(ctx, called, birth, sizeof birth)->operations == 63);
    birth[2] = 'd';
    assert(!within(ctx, within(ctx, called, birth, 2), birth, 42)->operations);
    assert(called->operations == 63 && called->prefix[2] == 'c');

    Bytes b = {"a", 1, 1};
    Word other = hirsel_core_host_io(ctx, 230, 0, 0, 0, 7).value;
    assert(other);
    assert(hirsel_core_host_io(ctx, 231, other, (Word)&b, 0, 7).error == 1);
    assert(hirsel_core_host_io(ctx, 231, 0, (Word)&b, 0, 7).error == 1);
    assert(hirsel_core_host_io(ctx, 231, UINTPTR_MAX, (Word)&b, 0, 7).error == 1);
    assert(hirsel_core_host_io(ctx, 231, (Word)a, 0, 0, 7).error == 1);
    assert(hirsel_core_host_io(ctx, 231, (Word)a, (Word)&b, 1, 7).error == 1);
    assert(hirsel_core_limit_enter(ctx, 32).ptr);
    Outcome full = hirsel_core_host_io(ctx, 231, (Word)a, (Word)&b, 0, 7);
    assert(!full.status && full.error == 2 && full.value == 33 && full.written == 32);
    hirsel_core_limit_exit(ctx);
    assert(within(ctx, a, NULL, 0)->operations == 4095);
    return 0;
}

int main(void) {
    Word params[] = {17, 0, 17, (Word)1 << 63};
    Word input[40] = {[0]=65536, [5]=1 << 17, [7]=(Word)params, [8]=2};
    assert(!unsetenv("HIRSEL_PLACES"));
    assert(hirsel_core_os_run(input, 0, exercise) == 103 && !runs);
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
    char fd[32];
    snprintf(fd, sizeof fd, "%d", channel[0]);
    assert(!setenv("HIRSEL_PLACES", fd, 1));
    assert(!hirsel_core_os_run(input, 0, exercise) && runs == 1);
    assert(fcntl(channel[0], F_GETFD) == -1 && errno == EBADF);
    assert(read(channel[1], fd, 1) == 0);
    assert(!close(channel[1]));
    puts("Places manager and called prefixes, provider retention, refusals and capacity passed");
}
