#include "tls_api.h"

typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
typedef struct { uint8_t kind, status; } Transfer;
typedef struct { Word kind, limit; } Grant;
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Grant hirsel_core_byte_grant(Word, Word);
extern Channel hirsel_core_channel_new(Word, Word, Value, Word);
extern uint8_t hirsel_core_try_send(Word, Word *);
extern uint8_t hirsel_core_try_receive(Word, Word *);
extern Transfer hirsel_core_send(Word, Word, Word *, Word);
extern Transfer hirsel_core_receive(Word, Word, Word *, Word);
extern void hirsel_core_sender_drop(Word);
extern uint8_t hirsel_core_receiver_drop(Word, Word);
extern Word hirsel_core_test_sweep_begin(Word, Word);
extern Word hirsel_core_test_sweep_end(void);

static Word call(Word ctx, uint8_t mode, Word *args) {
    Outcome r = hirsel_core_host_io(ctx, 239, 0, args, mode, 7);
    assert(!r.error && !r.written && !r.status && !r.kind);
    return r.value;
}

static void denied(Word ctx, Word handle, uint8_t mode, Word *args) {
    Outcome r = hirsel_core_host_io(ctx, 239, handle, args, mode, 7);
    assert(r.error == 1 && !r.value && !r.written && !r.status && !r.kind);
}

static void room(Word ctx, Word n) {
    Allocation a = hirsel_core_limit_enter(ctx, n + 1);
    assert(!a.ptr && a.requested == n + 1 && a.available == n);
}

static void resource(Word ctx) {
    Word args[] = {16, 64, 24, 64};
    assert(hirsel_core_limit_enter(ctx, 119).ptr);
    Outcome r = hirsel_core_host_io(ctx, 239, 0, args, 0, 7);
    assert(r.error == 2 && r.value == 120 && r.written == 119 && !r.status && !r.kind);
    room(ctx, 119);
    hirsel_core_limit_exit(ctx);

    assert(hirsel_core_limit_enter(ctx, 128).ptr);
    Word p = call(ctx, 0, args);
    assert(p && !(p & 63));
    memset((void *)p, 42, 16);
    room(ctx, 8);
    assert(!call(ctx, 2, &p));
    room(ctx, 64);
    assert(((uint8_t *)p)[15] == 42);
    assert(!call(ctx, 3, &p));
    room(ctx, 72);
    assert(!call(ctx, 1, (Word[]){p, 24}));
    room(ctx, 128);

    // Freeing before finalization must also refund the unused grant.
    p = call(ctx, 0, args);
    assert(!call(ctx, 1, (Word[]){p, 24}));
    room(ctx, 128);
    hirsel_core_limit_exit(ctx);
}

static void zero_grant_lifecycle(Word ctx) {
    Word small[] = {24, 8, 24, 0};
    Word aligned[] = {16, 64, 24, 0};
    Word large[] = {200, 8, 200, 0};

    assert(hirsel_core_limit_enter(ctx, 512).ptr);
    Grant outer_before = hirsel_core_byte_grant(ctx, 0);
    Word p = call(ctx, 0, small);
    assert(p && !(p & 7));
    memset((void *)p, 77, 24);
    room(ctx, 512 - 56);
    assert(!call(ctx, 2, &p));
    room(ctx, 0);
    Grant inner = hirsel_core_byte_grant(ctx, 1);
    Grant outer_inside = hirsel_core_byte_grant(ctx, 0);
    assert(inner.kind == 2 && inner.limit == 0);
    assert(outer_inside.kind == outer_before.kind && outer_inside.limit == outer_before.limit);
    assert(hirsel_core_limit_enter(ctx, 0).ptr);
    room(ctx, 0);
    hirsel_core_limit_exit(ctx);
    assert(((uint8_t *)p)[23] == 77);
    assert(!call(ctx, 3, &p));
    room(ctx, 512 - 56);
    assert(!call(ctx, 1, (Word[]){p, 24}));
    room(ctx, 512);

    p = call(ctx, 0, aligned);
    assert(p && !(p & 63));
    assert(!call(ctx, 2, &p));
    room(ctx, 0);
    assert(!call(ctx, 3, &p));
    assert(!call(ctx, 1, (Word[]){p, 24}));
    room(ctx, 512);

    p = call(ctx, 0, large);
    assert(p && !(p & 7));
    assert(!call(ctx, 1, (Word[]){p, 200}));
    room(ctx, 512);
    hirsel_core_limit_exit(ctx);
}

typedef struct { Word out_tx, gate_rx; } ChildArgs;

static Word available_room(Word ctx) {
    Allocation a = hirsel_core_limit_enter(ctx, UINT64_MAX);
    assert(!a.ptr && a.requested == UINT64_MAX);
    return a.available;
}

static uint8_t produce_and_wait(Word ctx, Word *out, Word *in) {
    ChildArgs *a = (ChildArgs *)in;
    Word before = available_room(ctx);
    Word zero_args[] = {24, 8, 24, 0};
    Word funded_args[] = {24, 8, 24, 64};
    Word p0 = call(ctx, 0, zero_args);
    Word p1 = call(ctx, 0, funded_args);
    Transfer s0 = hirsel_core_send(ctx, a->out_tx, &p0, 7);
    Transfer s1 = hirsel_core_send(ctx, a->out_tx, &p1, 7);
    assert(s0.kind == 1 && !s0.status && s1.kind == 1 && !s1.status);
    Word token = 0;
    if (a->gate_rx) {
        Transfer r = hirsel_core_receive(ctx, a->gate_rx, &token, 7);
        assert(r.kind == 1 && !r.status && token == 99);
        room(ctx, before);
    }
    *out = 1;
    return 0;
}

static void cross_fiber_refunds(Word ctx) {
    assert(hirsel_core_limit_enter(ctx, 16384).ptr);
    Channel ch = hirsel_core_channel_new(ctx, 4, (Value){8, 8, 8, 0}, 7);
    Channel gate = hirsel_core_channel_new(ctx, 1, (Value){8, 8, 8, 0}, 7);
    assert(!ch.status && !gate.status);
    Layout layout = {{16, 8, 16, 0}, {8, 8, 8, 0}};

    // Producer stays alive on the same unit: consumer frees hit the open-payer unit fast path.
    Word alive_args[2] = {ch.sender, gate.receiver};
    Spawn s1 = hirsel_core_spawn(ctx, 10, 8192, alive_args, produce_and_wait, layout, 7);
    assert(s1.task && !s1.status);
    Word p0 = 0, p1 = 0, res = 0, go = 99;
    Transfer r0 = hirsel_core_receive(ctx, ch.receiver, &p0, 7);
    Transfer r1 = hirsel_core_receive(ctx, ch.receiver, &p1, 7);
    assert(r0.kind == 1 && !r0.status && r1.kind == 1 && !r1.status);
    assert(!call(ctx, 2, &p0) && !call(ctx, 3, &p0) && !call(ctx, 1, (Word[]){p0, 24}));
    assert(!call(ctx, 2, &p1) && !call(ctx, 3, &p1) && !call(ctx, 1, (Word[]){p1, 24}));
    Transfer g = hirsel_core_send(ctx, gate.sender, &go, 7);
    assert(g.kind == 1 && !g.status);
    Join j1 = hirsel_core_join(ctx, s1.task, &res, 7);
    assert(!j1.status && !j1.kind && res == 1);

    // Producer exits before consumer drops: payer is sealed and refunds must forward to parent.
    Word early_args[2] = {ch.sender, 0};
    Spawn s2 = hirsel_core_spawn(ctx, 10, 8192, early_args, produce_and_wait, layout, 7);
    assert(s2.task && !s2.status);
    Join j2 = hirsel_core_join(ctx, s2.task, &res, 7);
    assert(!j2.status && !j2.kind && res == 1);
    r0 = hirsel_core_receive(ctx, ch.receiver, &p0, 7);
    r1 = hirsel_core_receive(ctx, ch.receiver, &p1, 7);
    assert(r0.kind == 1 && !r0.status && r1.kind == 1 && !r1.status);
    assert(!call(ctx, 2, &p0) && !call(ctx, 3, &p0) && !call(ctx, 1, (Word[]){p0, 24}));
    assert(!call(ctx, 2, &p1) && !call(ctx, 3, &p1) && !call(ctx, 1, (Word[]){p1, 24}));

    hirsel_core_sender_drop(ch.sender);
    assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
    hirsel_core_sender_drop(gate.sender);
    assert(!hirsel_core_receiver_drop(ctx, gate.receiver));
    room(ctx, 16384);
    hirsel_core_limit_exit(ctx);
}

static void check(Word ctx) {
    Word args[] = {16, 8, 24, 8}, size = 4096;
    assert(hirsel_core_limit_enter(ctx, 128).ptr);
    hirsel_core_test_sweep_begin(1, 0);
    Word state = call(ctx, 5, &size);
    assert(state > 1 && call(ctx, 5, &size) == 1);
    room(ctx, 4096);
    Word p = call(ctx, 0, args);
    assert(p && !call(ctx, 1, (Word[]){p, 24}));
    assert(!call(ctx, 6, &state));
    Outcome r = hirsel_core_host_io(ctx, 239, 0, args, 0, 7);
    assert(r.error == 2 && r.written == 128);
    assert(hirsel_core_test_sweep_end() == 1);
    room(ctx, 128);
    hirsel_core_limit_exit(ctx);
}

static void sender(Word ctx) {
    Channel c = hirsel_core_channel_new(ctx, 1, (Value){8, 8, 8, 0}, 7);
    assert(!c.status && c.sender && c.receiver);
    Word copy = call(ctx, 4, &c.sender), sent = 99, received = 0;
    assert(copy == c.sender);
    hirsel_core_sender_drop(c.sender);
    assert(hirsel_core_try_receive(c.receiver, &received) == 1);
    assert(!hirsel_core_try_send(copy, &sent));
    assert(!hirsel_core_try_receive(c.receiver, &received) && received == sent);
    hirsel_core_sender_drop(copy);
    assert(hirsel_core_try_receive(c.receiver, &received) == 2);
    assert(!hirsel_core_receiver_drop(ctx, c.receiver));
}

static unsigned runs;
static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Word args[] = {16, 8, 24, 64};
    denied(ctx, 1, 0, args);
    denied(ctx, 0, 7, args);
    denied(ctx, 0, 0, (Word[]){16, 3, 24, 64});
    for (unsigned mode = 0; mode <= 6; mode++) {
        denied(ctx, 0, mode, NULL);
        if (mode) denied(ctx, 0, mode, (Word[]){0});
    }
    resource(ctx);
    zero_grant_lifecycle(ctx);
    cross_fiber_refunds(ctx);
    check(ctx);
    sender(ctx);
    runs++;
    return 0;
}

int main(void) {
    Word input[40] = {65536, [5]=512};
    assert(!hirsel_core_os_run(input, 0, exercise) && runs == 1);
    puts("Direct resource admission, finalizer grants, refunds, checks, sender ownership and refusals passed");
    return 0;
}
