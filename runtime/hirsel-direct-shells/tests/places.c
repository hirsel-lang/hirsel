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

extern Outcome hirsel_core_places_call(Word, Word, const Bytes *, Bytes *, Word);
static void word(void *p, Word n) { memcpy(p, &n, 8); }
static Word get(const void *p) { Word n; memcpy(&n, p, 8); return n; }

static void answer(const void *p, Word n) {
    assert(write(channel[1], &n, 8) == 8);
    assert(write(channel[1], p, n) == (ssize_t)n);
}

static void request(unsigned char *dst, Word n) {
    Word size;
    assert(recv(channel[1], &size, 8, MSG_WAITALL) == 8 && size == n);
    assert(recv(channel[1], dst, n, MSG_WAITALL) == (ssize_t)n);
}

static void management(Word ctx, Places *root, Places *unbound, Places *a, Places *empty) {
    unsigned char stage[12] = {14}, response[96] = {0}, frame[128] = {0};
    word(stage + 1, 3);
    memcpy(stage + 9, "abc", 3);
    Bytes input = {stage, sizeof stage, 0}, output = {response, 0, sizeof response};
    Word args[] = {(Word)&input, (Word)&output};
    assert(hirsel_core_places_call(ctx, UINTPTR_MAX, &input, &output, 0).value == 4);
    assert(hirsel_core_places_call(ctx, (Word)unbound, &input, &output, 0).value == 4);
    assert(hirsel_core_places_call(ctx, (Word)empty, &input, &output, 0).value == 4);
    word(stage + 1, UINT64_MAX);
    assert(hirsel_core_places_call(ctx, (Word)root, &input, &output, 0).value == 4);
    word(stage + 1, 3);
    assert(recv(channel[1], frame, 1, MSG_DONTWAIT) < 0 && errno == EAGAIN);
    unsigned char payload[92] = {0, 7};
    payload[91] = 123;
    answer(payload, sizeof payload);
    Outcome r = hirsel_core_host_io(ctx, 250, (Word)root, (Word)args, 2, 0);
    assert(!r.value && !r.status && !r.error && output.len == 91 && !memcmp(response, payload + 1, 91));
    request(frame, 37);
    assert(!memcmp(frame, stage, 12) && !memcmp(frame + 12, (char[25]){0}, 25));

    unsigned char ensure[20] = {1};
    word(ensure + 1, 3);
    memcpy(ensure + 9, "a\0x", 3);
    input = (Bytes){ensure, sizeof ensure, 0};
    output.len = 0;
    assert(hirsel_core_places_call(ctx, (Word)a, &input, &output, 0).value == 4);
    ensure[11] = 'b';
    answer("\004", 1);
    r = hirsel_core_places_call(ctx, (Word)empty, &input, &output, 0);
    assert(r.value == 4 && !r.error && !r.status && !output.len);
    request(frame, 73);
    assert(!memcmp(frame, ensure, 20) && !get(frame + 20) && get(frame + 28) == 3);
    assert(get(frame + 36) == 3 && !memcmp(frame + 44, "a\0b", 3));
    assert(get(frame + 47) == 1 && frame[55] == 'a' && !get(frame + 56) && !get(frame + 64) && !frame[72]);
    stage[0] = 5;
    input = (Bytes){stage, sizeof stage, 0};
    answer("\000bad", 4);
    assert(hirsel_core_places_call(ctx, (Word)root, &input, &output, 0).value == 25);
    request(frame, 37);
    assert(hirsel_core_places_call(ctx, (Word)root, &input, &output, 0).value == 5);
}

static uint8_t delegated(Word ctx, Word cfg, Word out) {
    (void)out;
    Word handle = hirsel_core_entry_grant(cfg, 17, 0);
    unsigned char req[61] = {1}, reply[32] = {128}, frame[160], data[40];
    word(req + 1, 44);
    req[9] = 41;
    memset(req + 10, 'c', 41);
    req[51] = 2;
    req[52] = 'k';
    Bytes input = {req, sizeof req, 0}, output = {data, 0, sizeof data};
    assert(hirsel_core_places_call(ctx, handle, &input, &output, 0).value == 4);
    req[51] = 1;
    word(reply + 1, 1);
    reply[22] = 1;
    reply[26] = 'x';
    reply[27] = 1;
    reply[31] = 'y';
    answer(reply, sizeof reply);
    Outcome r = hirsel_core_places_call(ctx, handle, &input, &output, 0);
    assert(!r.value && !r.error && !r.status && output.len == 19);
    assert(data[0] == 1 && get(data + 1) == 1 && data[9] == 'x' && get(data + 10) == 1 && data[18] == 'y');
    request(frame, 135);
    assert(frame[0] == 9 && get(frame + 1) == 1 && !get(frame + 9) && get(frame + 21) == 106);
    assert(frame[29] == 42 && !memcmp(frame + 33, req + 9, 42));
    assert(!get(frame + 75) && frame[83] == 44 && !memcmp(frame + 87, req + 9, 44));
    return 0;
}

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
    management(ctx, root, unbound, a, empty);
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
    char caller[] = "--hirsel-caller=ccccccccccccccccccccccccccccccccccccccccc";
    Word args[] = {(Word)caller, strlen(caller)};
    input[1] = (Word)args;
    input[2] = 1;
    input[7] = (Word)(params + 2);
    input[8] = 1;
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
    snprintf(fd, sizeof fd, "%d", channel[0]);
    assert(!setenv("HIRSEL_PLACES", fd, 1));
    assert(!hirsel_core_os_run(input, 0, delegated));
    assert(!close(channel[1]));
    puts("Places manager and called prefixes, provider retention, refusals and capacity passed");
}
