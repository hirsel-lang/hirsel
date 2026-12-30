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

// A finalizer keeps seven words in its caller's frame from its begin to its end.
static Word begin(Word ctx, Word p, Word slot[7]) {
    return call(ctx, 2, (Word[]){p, (Word)slot});
}

static Word end(Word ctx, Word p, Word slot[7]) {
    return call(ctx, 3, (Word[]){p, (Word)slot});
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
    Word slot[7];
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
    assert(!begin(ctx, p, slot));
    room(ctx, 64);
    assert(((uint8_t *)p)[15] == 42);
    assert(!end(ctx, p, slot));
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
    Word slot[7];
    Word small[] = {24, 8, 24, 0};
    Word aligned[] = {16, 64, 24, 0};
    Word large[] = {200, 8, 200, 0};

    assert(hirsel_core_limit_enter(ctx, 512).ptr);
    Grant outer_before = hirsel_core_byte_grant(ctx, 0);
    Word p = call(ctx, 0, small);
    assert(p && !(p & 7));
    memset((void *)p, 77, 24);
    room(ctx, 512 - 56);
    assert(!begin(ctx, p, slot));
    room(ctx, 0);
    Grant inner = hirsel_core_byte_grant(ctx, 1);
    Grant outer_inside = hirsel_core_byte_grant(ctx, 0);
    assert(inner.kind == 2 && inner.limit == 0);
    assert(outer_inside.kind == outer_before.kind && outer_inside.limit == outer_before.limit);
    assert(hirsel_core_limit_enter(ctx, 0).ptr);
    room(ctx, 0);
    hirsel_core_limit_exit(ctx);
    assert(((uint8_t *)p)[23] == 77);
    assert(!end(ctx, p, slot));
    room(ctx, 512 - 56);
    assert(!call(ctx, 1, (Word[]){p, 24}));
    room(ctx, 512);

    p = call(ctx, 0, aligned);
    assert(p && !(p & 63));
    assert(!begin(ctx, p, slot));
    room(ctx, 0);
    assert(!end(ctx, p, slot));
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
    Word slot[7];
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
    assert(!begin(ctx, p0, slot) && !end(ctx, p0, slot) && !call(ctx, 1, (Word[]){p0, 24}));
    assert(!begin(ctx, p1, slot) && !end(ctx, p1, slot) && !call(ctx, 1, (Word[]){p1, 24}));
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
    assert(!begin(ctx, p0, slot) && !end(ctx, p0, slot) && !call(ctx, 1, (Word[]){p0, 24}));
    assert(!begin(ctx, p1, slot) && !end(ctx, p1, slot) && !call(ctx, 1, (Word[]){p1, 24}));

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

extern Word hirsel_core_try_send_many(Word, Buffer *, Word);
extern Word hirsel_core_try_receive_many(Word, Buffer *, Word);
extern Word hirsel_core_try_relay(Word, Word, Word);
extern Word hirsel_core_channel_sender(Word);
extern Word hirsel_core_channel_depth(Word);
extern void hirsel_core_receiver_close(Word);
extern void hirsel_core_cancel(Word, Word);
extern _Bool hirsel_core_direct_yield(Word);

typedef struct { Channel ch; Word other, capacity, n, fifo[16]; } Queue;
static unsigned char released[32768];
static Word issued;

static void release_once(Word id) {
    assert(id && id <= issued && !released[id]);
    released[id] = 1;
}

static _Bool clean_item(Word ctx, Word *item, Word state, Word work) {
    (void)ctx; (void)state; (void)work;
    release_once(*item);
    return 1;
}

static Queue queue(Word ctx, Word capacity) {
    Channel ch = hirsel_core_channel_new(ctx, capacity, (Value){8,8,8,(Word)clean_item}, 7);
    assert(ch.sender && !ch.status);
    return (Queue){ch, hirsel_core_channel_sender(ch.sender), capacity, 0, {0}};
}

static void drop_queue(Word ctx, Queue *q) {
    hirsel_core_sender_drop(q->other);
    hirsel_core_sender_drop(q->ch.sender);
    assert(!hirsel_core_receiver_drop(ctx, q->ch.receiver));
    for (Word i = 0; i < q->n; i++) assert(released[q->fifo[i]]);
}

static Word smaller(Word a, Word b) { return a < b ? a : b; }

static void shift(Queue *q, Word n) {
    q->n -= n;
    memmove(q->fifo, q->fifo + n, q->n * sizeof(Word));
}

static void differential(Word ctx, Word ca, Word cb) {
    Word room_before = available_room(ctx);
    Queue qs[] = {queue(ctx, ca), queue(ctx, cb)};
    Word seed = 997*ca + cb;
    issued = 0;
    memset(released, 0, sizeof released);
    for (unsigned step = 0; step < 2048; step++) {
        seed = seed * 6364136223846793005ULL + 1;
        Queue *a = qs + (seed >> 63), *b = qs + 1 - (seed >> 63);
        Word count = (seed >> 28) % 20, v[21] = {UINTPTR_MAX};
        Word tx = (seed & 2) ? a->other : a->ch.sender;
        switch ((seed >> 40) % 5) {
        case 0: {
            Word n = smaller(count, a->capacity - a->n), start = issued + 1;
            for (Word j = 0; j < count; j++) v[j] = ++issued;
            Buffer buf = {v, count, 21};
            assert(hirsel_core_try_send_many(tx, &buf, 8) == n);
            assert(buf.len == count - n && buf.data == v && buf.cap == 21);
            for (Word j = 0; j < n; j++) a->fifo[a->n++] = start + j;
            for (Word j = 0; j < buf.len; j++) {
                assert(v[j] == start + n + j);
                release_once(v[j]);
            }
            break;
        }
        case 1: {
            Word n = smaller(count, a->n);
            Buffer buf = {v, 1, 1 + count};
            assert(hirsel_core_try_receive_many(a->ch.receiver, &buf, 8) == n);
            assert(buf.len == 1 + n && v[0] == UINTPTR_MAX);
            for (Word j = 0; j < n; j++) {
                assert(v[j+1] == a->fifo[j]);
                release_once(v[j+1]);
            }
            shift(a, n);
            break;
        }
        case 2: {
            Word n = smaller(count, smaller(a->n, b->capacity - b->n));
            assert(!hirsel_core_try_relay(a->ch.receiver, tx, count));
            assert(hirsel_core_try_relay(a->ch.receiver, b->other, count) == n);
            memcpy(b->fifo + b->n, a->fifo, n * sizeof(Word));
            b->n += n;
            shift(a, n);
            break;
        }
        case 3:
            v[0] = ++issued;
            assert(hirsel_core_try_send(tx, v) == (a->n == a->capacity));
            if (a->n < a->capacity) a->fifo[a->n++] = v[0];
            else release_once(v[0]);
            break;
        default:
            assert(hirsel_core_try_receive(a->ch.receiver, v) == !a->n);
            if (a->n) {
                assert(v[0] == a->fifo[0]);
                release_once(v[0]);
                shift(a, 1);
            }
        }
        assert(hirsel_core_channel_depth(a->ch.receiver) == a->n);
        assert(hirsel_core_channel_depth(b->ch.receiver) == b->n);
    }
    drop_queue(ctx, qs);
    drop_queue(ctx, qs + 1);
    for (Word id = 1; id <= issued; id++) assert(released[id]);
    assert(available_room(ctx) == room_before);
}

typedef struct { Word task, parent, src, dst; } RelayJob;
static RelayJob relay_job;

static uint8_t cancel_relay(Word ctx, Word *out, Word *in) {
    (void)ctx;
    if (*in) hirsel_core_cancel(relay_job.parent, relay_job.task);
    *out = hirsel_core_try_relay(relay_job.src, relay_job.dst, 2);
    if (!*in) hirsel_core_cancel(relay_job.parent, relay_job.task);
    return 0;
}

static void relay_edges(Word ctx) {
    Value word = {8,8,8,0};
    Channel a = hirsel_core_channel_new(ctx, 3, word, 7);
    Channel b = hirsel_core_channel_new(ctx, 1, word, 7);
    Word input[] = {11,12,13}, value = 99;
    Buffer buf = {input, 3, 3};
    assert(hirsel_core_try_send_many(a.sender, &buf, 8) == 3);
    hirsel_core_sender_drop(a.sender);
    assert(!hirsel_core_try_send(b.sender, &value));
    assert(!hirsel_core_try_relay(a.receiver, b.sender, 2));
    assert(!hirsel_core_try_receive(b.receiver, &value) && value == 99);
    for (Word early = 1;; early--) {
        Word moved = 9;
        Spawn s = hirsel_core_spawn(ctx, 10, 4096, &early, cancel_relay, (Layout){word,word}, 7);
        assert(!s.status && s.task);
        relay_job = (RelayJob){s.task, ctx, a.receiver, b.sender};
        assert(!hirsel_core_join(ctx, s.task, &moved, 7).status);
        assert(moved == 1 - early && hirsel_core_channel_depth(a.receiver) == 2 + early);
        if (!early) break;
    }
    assert(!hirsel_core_try_receive(b.receiver, &value) && value == 11);
    hirsel_core_receiver_close(b.receiver);
    assert(!hirsel_core_try_relay(a.receiver, b.sender, 2));
    buf.len = 1;
    assert(!hirsel_core_try_send_many(b.sender, &buf, 8) && buf.len == 1);
    buf.len = 0;
    assert(hirsel_core_try_receive_many(a.receiver, &buf, 8) == 2);
    assert(input[0] == 12 && input[1] == 13 && hirsel_core_try_receive(a.receiver, &value) == 2);
    hirsel_core_sender_drop(b.sender);
    assert(!hirsel_core_receiver_drop(ctx, a.receiver));
    assert(!hirsel_core_receiver_drop(ctx, b.receiver));
}

static uint8_t parked_sender(Word ctx, Word *out, Word *in) {
    Word v = 33;
    Transfer sent = hirsel_core_send(ctx, *in, &v, 7);
    assert(sent.kind == 1 && !sent.status);
    *out = v;
    return 0;
}

static uint8_t parked_receiver(Word ctx, Word *out, Word *in) {
    Transfer got = hirsel_core_receive(ctx, *in, out, 7);
    assert(got.kind == 1 && !got.status);
    return 0;
}

static void relay_waiters(Word ctx) {
    Value word = {8,8,8,0};
    Channel a = hirsel_core_channel_new(ctx, 1, word, 7);
    Channel b = hirsel_core_channel_new(ctx, 1, word, 7);
    Word value = 22;
    assert(!hirsel_core_try_send(a.sender, &value));
    Spawn s = hirsel_core_spawn(ctx, 10, 4096, &a.sender, parked_sender, (Layout){word,word}, 7);
    Spawn r = hirsel_core_spawn(ctx, 10, 4096, &b.receiver, parked_receiver, (Layout){word,word}, 7);
    assert(!r.status && !s.status && s.task && r.task);
    hirsel_core_direct_yield(ctx);
    hirsel_core_direct_yield(ctx);
    assert(hirsel_core_try_relay(a.receiver, b.sender, 1) == 1);
    assert(!hirsel_core_join(ctx, r.task, &value, 7).status && value == 22);
    assert(!hirsel_core_join(ctx, s.task, &value, 7).status && value == 33);
    assert(!hirsel_core_try_receive(a.receiver, &value) && value == 33);
    hirsel_core_sender_drop(a.sender);
    hirsel_core_sender_drop(b.sender);
    assert(!hirsel_core_receiver_drop(ctx, a.receiver));
    assert(!hirsel_core_receiver_drop(ctx, b.receiver));
}

static void packed(Word ctx) {
    Channel a = hirsel_core_channel_new(ctx, 3, (Value){8,8,1,0}, 7);
    uint8_t bytes[] = {7, 128, 255, 17};
    Buffer buf = {bytes, 4, 4};
    assert(hirsel_core_try_send_many(a.sender, &buf, 1) == 3 && buf.len == 1 && bytes[0] == 17);
    Word v = 0;
    assert(!hirsel_core_try_receive(a.receiver, &v) && v == 7);
    assert(hirsel_core_try_send_many(a.sender, &buf, 1) == 1);
    assert(hirsel_core_try_receive_many(a.receiver, &buf, 1) == 3);
    assert(!memcmp(bytes, (uint8_t[]){128,255,17}, 3));
    hirsel_core_sender_drop(a.sender);
    assert(!hirsel_core_receiver_drop(ctx, a.receiver));
}

static void batches(Word ctx) {
    Word caps[] = {1,2,3,7,16};
    for (unsigned i = 0; i < 5; i++)
        for (unsigned j = 0; j < 5; j++) differential(ctx, caps[i], caps[j]);
    relay_edges(ctx);
    relay_waiters(ctx);
    packed(ctx);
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
    batches(ctx);
    runs++;
    return 0;
}

int main(void) {
    Word input[40] = {65536, [5]=512};
    assert(!hirsel_core_os_run(input, 0, exercise) && runs == 1);
    puts("Direct resource admission, finalizer grants, refunds, checks, sender ownership and refusals passed");
    return 0;
}
