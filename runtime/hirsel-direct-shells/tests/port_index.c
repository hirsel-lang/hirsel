#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <time.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { Word ptr, requested, available; } Allocation;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_cancel(Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern Outcome hirsel_core_provide_net(Word, Word, Word);
extern uint8_t hirsel_core_serve(Word, Word, Word, Word *, Word, Word *, Word, Word, Word);
extern Outcome hirsel_core_poll_port(Word, Word, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
extern Outcome hirsel_core_call_word(Word, Word, Word, Word);
extern Outcome hirsel_core_port_reply(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);
extern void hirsel_core_drop_call(Word, Word);
extern Outcome hirsel_core_host_connect(Word, Word, uint8_t, Word, Word, uint16_t, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_split(Word, Word, Word);
extern Outcome hirsel_core_net_join(Word, Word, Word, Word);
extern void hirsel_core_socket_drop(Word, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern Outcome hirsel_core_secret_ticket_key(Word, Word, Word);
extern Word hirsel_core_secret_share(Word, Word);
extern void hirsel_core_secret_drop(Word, Word);

typedef struct { Word count, probes; } Cost;
extern Cost hirsel_core_test_index_probes(Word, Word);

static void check_cost(Word ctx, Word which, Word expected) {
    Cost cost = hirsel_core_test_index_probes(ctx, which);
    assert(cost.count == expected && cost.probes >= expected && cost.probes <= 3 * expected);
}

enum { Count = 512 };
static Word ports[Count], calls[Count], keys[Count], sockets[Count];

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static void refused(Word ctx, Outcome r) {
    Word causes = hirsel_core_causes_take(ctx);
    assert(r.status == 1 && causes);
    hirsel_core_causes_drop(causes);
}

static uint8_t serve(Word ctx, Word *result, Word *input) {
    for (Word i = 0; i < *input; ++i) {
        Word call = ok(hirsel_core_port_next(ctx, ports[i], 0));
        assert(ok(hirsel_core_call_word(ctx, call, 0, 0)) == 0);
        assert(!ok(hirsel_core_port_reply(ctx, ports[i], call, 9, i + 1, 0, 0, 0, 0, 0, 0)));
    }
    *result = *input;
    return 0;
}

static uint8_t connect_peer(Word ctx, Word *result, Word *input) {
    Outcome r = hirsel_core_host_connect(ctx, *input, 0, 0, 0x7f000001, 443, 0, 0, 0, 0);
    *result = r.error;
    return r.status;
}

static void withdraw_caller(Word ctx, Word port, Value word) {
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port, connect_peer, (Layout){word, word}, 0);
    assert(s.task && !s.status);
    Word call = ok(hirsel_core_port_next(ctx, port, 0)), result;
    hirsel_core_cancel(ctx, s.task);
    Join j = hirsel_core_join(ctx, s.task, &result, 0);
    // CONC-7: a socket call cancelled after issue returns Aborted.
    assert(!j.status && !j.kind && result == 7);
    // The withdrawn call now owns a copy. Its successor must be reachable
    // through that copy even after the caller's stack has been retired.
    assert(ok(hirsel_core_call_word(ctx, call, 4, 0)) == 443);
    assert(ok(hirsel_core_call_word(ctx, calls[Count - 2], 1, 0)) == Count - 1);
    assert(ok(hirsel_core_port_reply(ctx, port, call, 9, 999, 0, 0, 0, 0, 0, 0)) == 1);
    refused(ctx, hirsel_core_call_word(ctx, call, 0, 0));
}

static void gone(Word ctx, Outcome r) {
    Word causes = hirsel_core_causes_take(ctx);
    assert(r.status == 1 && !r.value && !r.error && !r.written && causes);
    hirsel_core_causes_drop(causes);
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Word count = Count;
    assert(hirsel_core_limit_enter(ctx, 1 << 20).ptr);
    for (Word i = 0; i < count; ++i) {
        ports[i] = ok(hirsel_core_provide_net(ctx, 64, 0));
        keys[i] = ok(hirsel_core_secret_ticket_key(ctx, 4, 0));
        assert(ports[i] && keys[i]);
    }
    Value word = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &count, serve, (Layout){word, word}, 0);
    assert(s.task && !s.status);
    for (Word i = 0; i < count; ++i)
        sockets[i] = ok(hirsel_core_host_connect(ctx, ports[i], 0, 0, 0x7f000001, 443, 0, 0, 0, 0));
    Word served;
    Join j = hirsel_core_join(ctx, s.task, &served, 0);
    assert(!j.kind && !j.status && served == count);

    // Keep a long held list on one port as well as many separate lists.
    for (Word i = 0; i < count; ++i) {
        Word port = i % 2 ? ports[i] : ports[0];
        Word notice[] = {8, i + 1, 0}, reply[7];
        assert(!hirsel_core_serve(ctx, port, 6, notice, 0, reply, 0, 0, 0));
        calls[i] = ok(hirsel_core_poll_port(ctx, port, 0));
        assert(calls[i]);
    }
    for (Word i = 0; i < 4; ++i) check_cost(ctx, i, count);
    clock_t start = clock();
    for (Word k = 0; k < count * 64; ++k) {
        Word i = (k * 73) % count;
        assert(ok(hirsel_core_call_word(ctx, calls[i], 1, 0)) == i + 1);
        assert(hirsel_core_secret_share(ctx, keys[i]) == keys[i]);
        hirsel_core_secret_drop(ctx, keys[i]);
        Outcome halves = hirsel_core_net_split(ctx, sockets[i], 0);
        assert(ok(hirsel_core_net_join(ctx, ok(halves), halves.written, 0)) == sockets[i]);
    }
    printf("%d indexed handle rounds in %.3f ms CPU\n", Count * 64,
           1000.0 * (clock() - start) / CLOCKS_PER_SEC);
    withdraw_caller(ctx, ports[0], word);
    assert(ok(hirsel_core_port_reply(ctx, ports[1], calls[2], 0, 0, 0, 0, 0, 0, 0, 0)) == 1);
    refused(ctx, hirsel_core_call_word(ctx, calls[2], 0, 0));
    refused(ctx, hirsel_core_poll_port(ctx, UINT64_MAX, 0));
    for (Word k = 0; k < count; ++k) {
        Word i = (k * 37) % count;
        if (i != 1 && i != 3) hirsel_core_drop_call(ctx, calls[i]);
        hirsel_core_socket_drop(ctx, sockets[i]);
        gone(ctx, hirsel_core_net_split(ctx, sockets[i], 0));
        Word notice = ok(hirsel_core_port_next(ctx, ports[i], 0));
        assert(ok(hirsel_core_call_word(ctx, notice, 1, 0)) == i + 1);
        hirsel_core_drop_call(ctx, notice);
        hirsel_core_secret_drop(ctx, keys[i]);
        assert(!hirsel_core_secret_share(ctx, keys[i]));
    }
    check_cost(ctx, 1, 2);
    check_cost(ctx, 2, 0);
    check_cost(ctx, 3, 0);
    hirsel_core_hostfile_drop(ctx, ports[1]);
    refused(ctx, hirsel_core_call_word(ctx, calls[1], 0, 0));
    assert(ok(hirsel_core_call_word(ctx, calls[3], 1, 0)) == 4);
    hirsel_core_limit_exit(ctx);
    refused(ctx, hirsel_core_call_word(ctx, calls[3], 0, 0));
    refused(ctx, hirsel_core_port_next(ctx, ports[3], 0));
    return 0;
}

int main(void) {
    Word grants[] = {3, 0, 9, 0};
    Word input[40] = {2 << 20, [5]=520, [7]=(Word)grants, [8]=2};
    assert(!hirsel_core_os_run(input, 0, exercise));
}
