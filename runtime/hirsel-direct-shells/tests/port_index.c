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
typedef struct { void *data; Word len, cap; } Buffer;
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_call_payload(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_call_payload_prefix(Word, Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_fill(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_provide_clock(Word, Word, Word, Word);
extern Outcome hirsel_core_clock_advance_to(Word, Word, Word, Word);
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

typedef struct { Word port, clock, profile, chain; } Handshake;

static uint8_t handshake_caller(Word ctx, Word *result, Word *input) {
    Handshake h = *(Handshake *)input;
    Buffer name = {"alpha", 5, 0}, alpn = {"h2", 2, 0}, chain = {"cert", h.chain, 0};
    Word words[9] = {6, 77, name.len, alpn.len, 1, chain.len, h.profile};
    Word fields[] = {(Word)&name, (Word)&alpn, 0, 1, (Word)&chain}, reply[7] = {0};
    uint8_t status = hirsel_core_serve(ctx, h.port, 6, words, (Word)fields, reply, h.clock, 20, 0);
    if (h.clock) assert(status == 3);
    else assert(status == 0 && reply[0] == 1 && reply[1] == 7);
    *result = 1;
    return 0;
}

static void withdraw_handshakes(Word ctx, Word port, Value word) {
    Value input = {sizeof(Handshake), 8, sizeof(Handshake), 0};
    for (unsigned i = 0; i < 8; ++i) {
        Outcome clock = hirsel_core_provide_clock(ctx, 10, 0, 0);
        Handshake h = {port, i & 1 ? ok(clock) : 0, i & 2 ? 0x100 : 0, i & 4 ? 4 : 0};
        Spawn s = hirsel_core_spawn(ctx, 10, 65536, (Word *)&h, handshake_caller, (Layout){input, word}, 0);
        assert(s.task && !s.status);
        Word call = ok(hirsel_core_port_next(ctx, port, 0));
        Word expected[11] = {h.chain ? 30 : 6, 77, 5, 2, 1, h.chain, h.profile};
        for (Word k = 0; k < 11; ++k)
            assert(ok(hirsel_core_call_word(ctx, call, k, 0)) == expected[k]);
        char data[8] = {0};
        Buffer out = {data, 0, sizeof data};
        assert(ok(hirsel_core_call_payload_prefix(ctx, call, 1, 2, &out, 0)) == 3);
        assert(out.len == 2 && data[0] == 'a' && data[1] == 'l');
        if (h.chain) {
            assert(!ok(hirsel_core_call_payload(ctx, call, 4, &out, 0)));
            assert(out.len == 6 && data[2] == 'c' && data[5] == 't');
        }
        if (h.clock) ok(hirsel_core_clock_advance_to(ctx, clock.written, 20, 0));
        else hirsel_core_cancel(ctx, s.task);
        Word result = 0;
        Join j = hirsel_core_join(ctx, s.task, &result, 0);
        assert(!j.status && !j.kind && result == 1);
        for (Word k = 0; k < 11; ++k)
            assert(ok(hirsel_core_call_word(ctx, call, k, 0)) == expected[k]);
        out.len = 0;
        for (Word field = 0; field <= 4; ++field)
            assert(!ok(hirsel_core_call_payload(ctx, call, field, &out, 0)) && out.len == 0);
        out.len = sizeof data;
        assert(!ok(hirsel_core_port_fill(ctx, port, call, &out, 0)));
        assert(ok(hirsel_core_port_reply(ctx, port, call, 11, 0, 0, 0, 0, 0, 0, 0)) == 1);
        refused(ctx, hirsel_core_call_word(ctx, call, 0, 0));
        hirsel_core_hostfile_drop(ctx, clock.written);
    }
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

static void gone(Outcome r) {
    assert(!r.status && !r.value && r.error == 5 && !r.written);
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
    withdraw_handshakes(ctx, ports[0], word);
    assert(ok(hirsel_core_port_reply(ctx, ports[1], calls[2], 0, 0, 0, 0, 0, 0, 0, 0)) == 1);
    refused(ctx, hirsel_core_call_word(ctx, calls[2], 0, 0));
    refused(ctx, hirsel_core_poll_port(ctx, UINT64_MAX, 0));
    char byte;
    Buffer room = {&byte, 0, 1};
    for (Word k = 0; k < count; ++k) {
        Word i = (k * 37) % count;
        if (i != 1 && i != 3) hirsel_core_drop_call(ctx, calls[i]);
        hirsel_core_socket_drop(ctx, sockets[i]);
        gone(hirsel_core_host_recv_bounded(ctx, sockets[i], &room, 1, 0, 0, 0, 0));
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
