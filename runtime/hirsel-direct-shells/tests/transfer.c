#define _GNU_SOURCE
#include <assert.h>
#include <sched.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include <stdio.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
typedef struct { Word ptr, requested, available; } Allocation;
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern UnitSpawn hirsel_core_spawn_unit_on(Word, Word, Word, Word, Word *, const Unit *, Word);
extern uint32_t hirsel_core_cores_available(Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
typedef struct { uint8_t kind, status; } Transfer;
typedef struct { Word first, second; } Pair;
extern Channel hirsel_core_conn_new(Word, Word, Word, Word *, Word, Word);
extern Transfer hirsel_core_conn_send(Word, Word, Word *, Word, bool);
extern Pair hirsel_core_conn_receive(Word, Word, Word *, Word, bool);
extern void hirsel_core_client_drop(Word, Word);
extern uint8_t hirsel_core_inbox_drop(Word, Word);
typedef struct { Word task, available; uint8_t status; } Spawn;
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Channel hirsel_core_channel_new(Word, Word, Value, Word);
extern Word hirsel_core_channel_sender(Word);
typedef struct { Word *data; Word len, cap; } Batch;
extern Word hirsel_core_try_send_many(Word, Batch *, Word);
extern Word hirsel_core_try_receive_many(Word, Batch *, Word);
extern Word hirsel_core_try_relay(Word, Word, Word);
extern Transfer hirsel_core_send(Word, Word, Word *, Word);
extern Transfer hirsel_core_receive(Word, Word, Word *, Word);
extern void hirsel_core_sender_drop(Word);
extern uint8_t hirsel_core_receiver_drop(Word, Word);
extern Allocation hirsel_core_alloc(Word, Word, Word, Word, Word, bool, uint8_t);
extern void hirsel_core_free_value(Word, Word, Word);
extern void hirsel_core_refunds_drain(Word);
extern Allocation hirsel_core_admit_lent_frame(Word, Word, Word, Word, bool);
extern Allocation hirsel_core_alloc_private_bytes(Word, Word, Word, bool);
extern Allocation hirsel_core_alloc_file_buffer(Word, Word, Word, bool);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern Word hirsel_core_channel_depth(Word);
extern Word hirsel_core_conn_client(Word);
extern void hirsel_core_cancel(Word, Word);
extern uint8_t hirsel_core_check_cancel(Word, Word);
extern uint8_t hirsel_core_cancel_visible(Word);
extern uint8_t hirsel_core_task_drop(Word, Word);
extern const char *hirsel_core_memory_report(Word *);
extern Word hirsel_core_shared_local(Word, Word, Word, Word);
extern void hirsel_core_shared_pending(Word);

static Word N;
static Word bytes[] = {0, 0, 1, 1};
static Word seq[] = {24, (Word)bytes, 1};

static Word available(Word ctx) {
    Allocation a = hirsel_core_limit_enter(ctx, UINT64_MAX);
    assert(!a.ptr && a.requested == UINT64_MAX);
    return a.available;
}

static Word allocate(Word ctx, Word n, Word charge) {
    Allocation a = hirsel_core_alloc(ctx, 0, n, 8, charge, false, 0);
    assert(a.ptr);
    return a.ptr;
}

static void post(Word ctx, Channel c, Word *value) {
    Transfer t = hirsel_core_conn_send(ctx, c.sender, value, 0, false);
    assert(!t.status && !t.kind);
}

static void receive(Word ctx, Channel c, Word *value) {
    Pair r = hirsel_core_conn_receive(ctx, c.receiver, value, 0, false);
    assert(!r.first && !r.second);
}

static void close_pair(Word ctx, Channel c) {
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
}

static void refuse(Word ctx, Channel c, Word cost) {
    assert(hirsel_core_limit_enter(ctx, cost - 1).ptr);
    Word dest[3] = {23, 24, 25};
    Pair r = hirsel_core_conn_receive(ctx, c.receiver, dest, 0, false);
    assert(r.first == (2 | (cost << 16)) && r.second == cost - 1);
    assert(dest[0] == 23 && dest[1] == 24 && dest[2] == 25);
    assert(hirsel_core_channel_depth(c.receiver) == 1 && available(ctx) == cost - 1);
    hirsel_core_limit_exit(ctx);
}

static uint8_t produce(Word ctx, Word *out, Word *input) {
    Word buf[] = {allocate(ctx, N, N), N, N};
    for (Word i = 0; i < N; ++i) ((uint8_t *)buf[0])[i] = (uint8_t)(i * 31);
    *out = buf[0]; // Identity only. No access through the old owner after publication.
    assert(available(ctx) == 0);
    Transfer t = hirsel_core_conn_send(ctx, *input, buf, 0, true);
    assert(!t.kind && !t.status && available(ctx) == N);
    hirsel_core_client_drop(ctx, *input);
    return 0;
}

static uint8_t edit(Word ctx, Word *out, Word *input) {
    assert(input[1] == N && input[2] == N && available(ctx) == 0);
    assert(input[0] == input[3]);
    ((uint8_t *)input[0])[99]++;
    memcpy(out, input, 32);
    return 0;
}

static void join_value(Word ctx, UnitSpawn s, Word *dest) {
    assert(s.task && !s.status);
    Join j = hirsel_core_join(ctx, s.task, dest, 0);
    assert(!j.kind && !j.status && !j.causes);
}

static uint8_t crossing(Word ctx, Word config, Word out) {
    (void)out;
    Word cores = hirsel_core_entry_grant(config, 23, 0);
    Word initial = available(ctx), client[] = {0, 1, 0, 0};
    Channel first = hirsel_core_conn_new(ctx, 1, N, seq, 24, 0);
    Channel next = hirsel_core_conn_new(ctx, 1, N, seq, 24, 0);
    Unit sender = {.bridge=produce, .layout={{8,8,8,0},{8,8,8,0}},
                   .input={8,(Word)client,1}, .output={8}};
    Word original, buf[4];
    join_value(ctx, hirsel_core_spawn_unit(ctx, 10, N, &first.sender, &sender, 0), &original);
    refuse(ctx, first, N);
    assert(hirsel_core_limit_enter(ctx, N).ptr);
    receive(ctx, first, buf);
    assert(buf[0] == original && buf[1] == N && buf[2] == N && !available(ctx));
    ((uint8_t *)buf[0])[31] ^= 0xee;
    post(ctx, next, buf);
    assert(available(ctx) == N);
    hirsel_core_limit_exit(ctx);
    assert(!hirsel_core_inbox_drop(ctx, first.receiver));
    receive(ctx, next, buf);
    close_pair(ctx, next);
    assert(buf[0] == original);
    buf[3] = original;
    Unit helper = {.bridge=edit, .layout={{32,8,32,0},{32,8,32,0}},
                   .input={32,(Word)bytes,1}, .output={32,(Word)bytes,1}};
    Word balance = available(ctx);
    UnitSpawn r = hirsel_core_spawn_unit_on(ctx, 10, cores, N-1, buf, &helper, 0);
    assert(!r.task && !r.status && r.requested == N && r.available == N-1);
    assert(available(ctx) == balance && hirsel_core_cores_available(cores) == 1);
    enum { handoffs = 64 };
    for (int i = 0; i < handoffs; ++i) {
        r = i == handoffs / 2 ? hirsel_core_spawn_unit_on(ctx, 10, cores, N, buf, &helper, 0)
                              : hirsel_core_spawn_unit(ctx, 10, N, buf, &helper, 0);
        join_value(ctx, r, buf);
        assert(buf[0] == original && buf[1] == N && buf[2] == N);
        assert(((uint8_t *)buf[0])[99] == (uint8_t)(99 * 31 + i + 1));
        hirsel_core_refunds_drain(ctx);
        assert(available(ctx) == balance);
        assert(hirsel_core_cores_available(cores) == 1);
    }
    for (Word i = 0; i < N; ++i) {
        uint8_t want = (uint8_t)(i * 31);
        if (i == 31) want ^= 0xee;
        if (i == 99) want += handoffs;
        assert(((uint8_t *)buf[0])[i] == want);
    }
    hirsel_core_free_value(ctx, buf[0], N);
    hirsel_core_refunds_drain(ctx);
    assert(available(ctx) == initial);
    return 0;
}

static void crossing_bounds(Word ctx) {
    // Both the product and the final header addition can overflow.
    assert(!hirsel_core_conn_new(ctx, 4, 0, seq, 1UL << 62, 0).sender);
    assert(!hirsel_core_conn_new(ctx, 3, 0, seq, UINT64_MAX / 3, 0).sender);
}

// A fixed envelope can carry a client. Receiving it transfers the handle,
// while closing over an unread copy must still release that copy's hold.
static void fixed_envelope(Word ctx) {
    Word initial = available(ctx);
    Word client[] = {8, 1, 0, 0};
    Channel ask = hirsel_core_conn_new(ctx, 2, 0, (Word[]){16, (Word)client, 1}, 16, 0);
    Channel reply = hirsel_core_conn_new(ctx, 1, 0, (Word[]){8, 0, 0}, 8, 0);
    assert(ask.sender && reply.sender);
    for (Word i = 1; i <= 2; ++i) {
        Word request[] = {i, hirsel_core_conn_client(reply.sender)};
        post(ctx, ask, request);
    }
    Word got[2] = {0};
    receive(ctx, ask, got);
    assert(got[0] == 1 && got[1] == reply.sender);
    close_pair(ctx, ask);
    hirsel_core_client_drop(ctx, reply.sender);
    Transfer sent = hirsel_core_conn_send(ctx, got[1], &got[0], 0, false);
    assert(!sent.status && !sent.kind);
    hirsel_core_client_drop(ctx, got[1]);
    Word answer = 0;
    receive(ctx, reply, &answer);
    assert(answer == 1);
    assert(hirsel_core_conn_receive(ctx, reply.receiver, &answer, 0, false).first == 1);
    assert(!hirsel_core_inbox_drop(ctx, reply.receiver));
    assert(available(ctx) == initial);
}

static void compact(Word ctx) {
    crossing_bounds(ctx);
    fixed_envelope(ctx);
    Channel narrow = hirsel_core_conn_new(ctx, 1, 15, seq, 24, 0);
    Channel fit = hirsel_core_conn_new(ctx, 1, 16, seq, 24, 0);
    Word original = allocate(ctx, N, N), buf[] = {original, 9, N};
    memcpy((void *)original, "abcdefghi", 9);
    Transfer t = hirsel_core_conn_send(ctx, narrow.sender, buf, 42, false);
    assert(t.status == 1 && !hirsel_core_channel_depth(narrow.receiver));
    Word cause = hirsel_core_causes_take(ctx);
    assert(cause && ((Word *)cause)[2] == (1UL << 63) + 1 && ((Word *)cause)[3] == 42);
    hirsel_core_causes_drop(cause);
    close_pair(ctx, narrow);
    post(ctx, fit, buf);
    refuse(ctx, fit, 16);
    assert(hirsel_core_limit_enter(ctx, 16).ptr);
    receive(ctx, fit, buf);
    assert(buf[0] != original && buf[1] == 9 && buf[2] == 9 && !available(ctx));
    assert(!memcmp((void *)buf[0], "abcdefghi", 9));
    buf[1] = 4;
    post(ctx, fit, buf);
    assert(available(ctx) == 16);
    receive(ctx, fit, buf);
    assert(buf[1] == 4 && buf[2] == 4 && available(ctx) == 8);
    buf[1] = 0;
    post(ctx, fit, buf);
    receive(ctx, fit, buf);
    assert(!buf[0] && !buf[1] && !buf[2] && available(ctx) == 16);
    hirsel_core_limit_exit(ctx);
    close_pair(ctx, fit);
}

static uint8_t exclusions(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word initial = available(ctx);
    compact(ctx);
    Channel c = hirsel_core_conn_new(ctx, 1, 8192, seq, 24, 0);
    uint8_t frame[8192];
    for (unsigned i = 0; i < 6; ++i) {
        Word n = i == 2 ? 512 : 8192;
        Word data = i == 0 ? (Word)frame :
                    i == 1 ? hirsel_core_admit_lent_frame(ctx, (Word)frame, n, n, false).ptr :
                    i == 3 ? hirsel_core_alloc_private_bytes(ctx, n, n, false).ptr :
                    i == 4 ? hirsel_core_alloc_file_buffer(ctx, n, n, false).ptr :
                             allocate(ctx, n + (i == 5), n);
        assert(data);
        memset((void *)data, 0xab, n);
        Word buf[] = {data, n, i == 0 ? 0 : n};
        post(ctx, c, buf);
        receive(ctx, c, buf);
        assert(buf[0] != data && buf[1] == n && buf[2] == n);
        for (Word j = 0; j < n; ++j) assert(((uint8_t *)buf[0])[j] == 0xab);
        hirsel_core_free_value(ctx, buf[0], n);
    }
    Word pending[] = {allocate(ctx, 8192, 8192), 8192, 8192};
    post(ctx, c, pending);
    Word back[] = {allocate(ctx, 8192, 8192), 8192, 8192};
    memset((void *)back[0], 17, 8192);
    assert(hirsel_core_conn_send(ctx, c.sender, back, 0, false).kind == 2);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    assert(hirsel_core_conn_send(ctx, c.sender, back, 0, false).kind == 1);
    assert(back[1] == 8192 && back[2] == 8192 && *(uint8_t *)back[0] == 17);
    hirsel_core_free_value(ctx, back[0], 8192);
    hirsel_core_client_drop(ctx, c.sender);

    // One live arm holds a padded list and fixed text. Its inactive arm
    // overlaps neither and carries an invalid pointer that must stay inert.
    Word rows[] = {0, 8, 64, 0, 8, 0, 8, 3, 32, 32UL << 32, 1, 1, 56, 0, 1, 1};
    Word p = allocate(ctx, 4104, 1544);
    memset((void *)p, 41, 4104);
    Word item[] = {1, p, 513, 513, (Word)"hi", 2, 0, 1, N, N};
    c = hirsel_core_conn_new(ctx, 1, 1552, (Word[]){sizeof item, (Word)rows, 4}, 80, 0);
    post(ctx, c, item);
    refuse(ctx, c, 1552);
    receive(ctx, c, item);
    assert(item[1] == p && item[3] == 513 && ((uint8_t *)p)[4103] == 41);
    assert(item[6] == 2 && !memcmp((void *)item[4], "hi", 2));
    hirsel_core_free_value(ctx, p, 1544);
    hirsel_core_free_value(ctx, item[4], 8);
    close_pair(ctx, c);
    assert(available(ctx) == initial);
    return 0;
}

// Three variants, of which only the last owns its list. The fourth skip is spare.
static Word tag_count, bad_tag;

static Channel tagged(Word ctx) {
    Word rows[] = {0, 8 | tag_count << 32, 32 | 32UL << 32, 32UL << 32, 8, 0, 1, 1};
    Channel c = hirsel_core_conn_new(ctx, 1, 512, (Word[]){32, (Word)rows, 2}, 32, 0);
    assert(!c.status && c.sender && c.receiver);
    return c;
}

static uint8_t valid_tags(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word initial = available(ctx);
    Channel c = tagged(ctx);
    for (Word tag = 0; tag < 3; ++tag) {
        Word p = tag == 2 ? allocate(ctx, 512, 512) : 1;
        if (tag == 2) memset((void *)p, 41, 512);
        Word item[] = {tag, p, 512, 512};
        post(ctx, c, item);
        memset(item, 0, sizeof item);
        receive(ctx, c, item);
        assert(item[0] == tag && item[2] == 512 && item[3] == 512);
        if (tag != 2) assert(item[1] == p);
        else {
            for (Word i = 0; i < 512; ++i) assert(((uint8_t *)item[1])[i] == 41);
            hirsel_core_free_value(ctx, item[1], 512);
        }
    }
    close_pair(ctx, c);
    assert(available(ctx) == initial);
    return 0;
}

static uint8_t invalid_tag(Word ctx, Word config, Word out) {
    (void)config; (void)out;
    Word item[] = {bad_tag, 0, 0, 0};
    hirsel_core_conn_send(ctx, tagged(ctx).sender, item, 0, false);
    return 0;
}

static void sum_tags(Word *input) {
    // The second tag has a valid low half, and four times it wraps to a valid skip.
    const Word tags[] = {3, 1UL << 62 | 2};
    tag_count = 3;
    for (int i = 0; i < 2; ++i) {
        bad_tag = tags[i];
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) _exit(hirsel_core_os_run(input, 0, invalid_tag));
        int status;
        assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 102);
    }
    assert(!hirsel_core_os_run(input, 0, valid_tags));
    tag_count = 0;
    assert(!hirsel_core_os_run(input, 0, valid_tags));
}

// Multi-unit backpressure, shared watch, room-reservation, and sender-cancel
// stress: exercises deferred wake_room / wake_watch / release_channel /
// receiver_close / shared_local op=23 across concurrent pool workers.
typedef struct {
    Word sender;
    Word id;
    Word rounds;
    Word payload;
} StressSender;

static uint8_t backpressure_sender(Word ctx, Word *out, Word *input) {
    StressSender args;
    memcpy(&args, input, sizeof args);
    Word sent = 0;
    for (Word i = 0; i < args.rounds; ++i) {
        Word p = allocate(ctx, args.payload, args.payload);
        memset((void *)p, (int)((args.id * 37 + i) & 0xff), args.payload);
        ((Word *)p)[0] = args.id;
        ((Word *)p)[1] = i;
        Word buf[] = {p, args.payload, args.payload};
        Transfer t = hirsel_core_conn_send(ctx, args.sender, buf, 0, true);
        assert(!t.status);
        if (t.kind == 1) {
            hirsel_core_free_value(ctx, p, args.payload);
            break;
        }
        assert(t.kind == 0);
        ++sent;
    }
    hirsel_core_client_drop(ctx, args.sender);
    *out = sent;
    return 0;
}

static Word cancel_started, cancel_first;

static uint8_t backpressure_cancel_sender(Word ctx, Word *out, Word *input) {
    Word client = input[0];
    Word payload = input[1];
    Word p = allocate(ctx, payload, payload);
    memset((void *)p, 0xcd, payload);
    Word buf[] = {p, payload, payload};
    __atomic_fetch_add(&cancel_started, 1, __ATOMIC_RELEASE);
    Transfer t = hirsel_core_conn_send(ctx, client, buf, 0, true);
    if (t.status == 1 || t.kind != 0) {
        if (t.status == 1) {
            Word cause = hirsel_core_causes_take(ctx);
            if (cause) hirsel_core_causes_drop(cause);
        }
        hirsel_core_free_value(ctx, p, payload);
        *out = 1;
    } else {
        *out = 0;
    }
    hirsel_core_client_drop(ctx, client);
    return 0;
}

static Word plain_row[] = {8, 0, 0};

static uint8_t plain_sender(Word ctx, Word *out, Word *input) {
    Word sent = 0;
    __atomic_fetch_add(&cancel_started, 1, __ATOMIC_RELEASE);
    while (cancel_first && !hirsel_core_cancel_visible(ctx)) sched_yield();
    for (; sent < input[2]; ++sent) {
        Word value = input[1] << 32 | sent;
        Transfer t = hirsel_core_conn_send(ctx, input[0], &value, 0, true);
        if (t.status) hirsel_core_causes_drop(hirsel_core_causes_take(ctx));
        if (t.status || t.kind) break;
    }
    hirsel_core_client_drop(ctx, input[0]);
    *out = sent;
    return 0;
}

static UnitSpawn plain_send(Word ctx, Channel c, Word id, Word rounds) {
    static Word row[] = {0, 1, 0, 0};
    static Unit u = {
        .bridge = plain_sender,
        .layout = {{24, 8, 24, 0}, {8, 8, 8, 0}},
        .input = {24, (Word)row, 1},
        .output = {8},
    };
    Word input[] = {hirsel_core_conn_client(c.sender), id, rounds};
    UnitSpawn s = hirsel_core_spawn_unit(ctx, 10, 4096, input, &u, 0);
    assert(s.task && !s.status);
    return s;
}

// Items without content can be taken from a blocked sender's own frame. A
// send reports success exactly when its item arrives, each sender's items
// arrive in order, and a waiting send cancelled before the slot frees is not
// accepted.
static uint8_t plain_backpressure(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    enum { SENDERS = 6, ROUNDS = 3000, CANCELS = 48 };
    Word initial = available(ctx), expected[SENDERS] = {0}, value, done;
    Channel c = hirsel_core_conn_new(ctx, 2, 4096, plain_row, 8, 0);
    assert(c.sender && !c.status);
    UnitSpawn spawned[SENDERS];
    for (Word s = 0; s < SENDERS; ++s) spawned[s] = plain_send(ctx, c, s, ROUNDS);
    for (Word got = 0; got < SENDERS * ROUNDS; ++got) {
        Pair r = hirsel_core_conn_receive(ctx, c.receiver, &value, 0, true);
        assert(!r.first && value >> 32 < SENDERS);
        assert((uint32_t)value == expected[value >> 32]++);
    }
    for (Word s = 0; s < SENDERS; ++s) {
        join_value(ctx, spawned[s], &done);
        assert(done == ROUNDS);
    }
    close_pair(ctx, c);

    Word late = 0;
    for (Word round = 0; round < CANCELS; ++round) {
        c = hirsel_core_conn_new(ctx, 1, 4096, plain_row, 8, 0);
        assert(c.sender && !c.status);
        value = 7;
        post(ctx, c, &value);
        __atomic_store_n(&cancel_started, 0, __ATOMIC_RELAXED);
        UnitSpawn u[2] = {plain_send(ctx, c, 0, 1), plain_send(ctx, c, 1, 1)};
        Word arrived[2] = {0, 0};
        while (__atomic_load_n(&cancel_started, __ATOMIC_ACQUIRE) < 2) sched_yield();
        struct timespec settle = {0, 1000000};
        nanosleep(&settle, NULL);
        if (round % 3 == 0) hirsel_core_cancel(ctx, u[0].task);
        if (round % 3 != 2) {
            receive(ctx, c, &value);
            assert(value == 7);
            if (round % 3 == 1) hirsel_core_cancel(ctx, u[0].task);
            hirsel_core_client_drop(ctx, c.sender);
            while (!hirsel_core_conn_receive(ctx, c.receiver, &value, 0, true).first) {
                assert(value == 0 || value == 1UL << 32);
                ++arrived[value >> 32];
            }
            assert(arrived[1] == 1);
            if (round % 3 == 0) late += arrived[0];
            assert(!hirsel_core_inbox_drop(ctx, c.receiver));
        } else {
            assert(!hirsel_core_inbox_drop(ctx, c.receiver));
            hirsel_core_client_drop(ctx, c.sender);
        }
        for (Word s = 0; s < 2; ++s) {
            join_value(ctx, u[s], &done);
            assert(done == arrived[s]);
        }
    }
    // A sender slower than the settling time may still pass its check first.
    assert(late < CANCELS / 6);
    hirsel_core_refunds_drain(ctx);
    assert(available(ctx) == initial);
    return 0;
}

static uint8_t plain_receiver(Word ctx, Word *out, Word *input) {
    Word value = 0;
    __atomic_fetch_add(&cancel_started, 1, __ATOMIC_RELEASE);
    while (cancel_first && !hirsel_core_cancel_visible(ctx)) sched_yield();
    Pair r = hirsel_core_conn_receive(ctx, input[0], &value, 0, true);
    if (r.first == 256) hirsel_core_causes_drop(hirsel_core_causes_take(ctx));
    assert(r.first == 0 || r.first == 1 || r.first == 256);
    *out = r.first ? 0 : value;
    return 0;
}

// An item sent while another unit waits for it goes to that receive or stays in
// the queue, never both or neither, wherever a cancellation falls. A waiting
// receive cancelled before the send does not take the item. A send or receive that
// starts out cancelled moves nothing, even with an item and a free slot at hand.
static uint8_t waiting_receives(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    enum { ROUNDS = 64 };
    static Unit u = {
        .bridge = plain_receiver,
        .layout = {{8, 8, 8, 0}, {8, 8, 8, 0}},
        .input = {8},
        .output = {8},
    };
    Word initial = available(ctx), late = 0;
    for (Word round = 0; round < ROUNDS; ++round) {
        Channel c = hirsel_core_conn_new(ctx, 2, 4096, plain_row, 8, 0);
        assert(c.sender && !c.status);
        __atomic_store_n(&cancel_started, 0, __ATOMIC_RELAXED);
        UnitSpawn r[2];
        Word got[2], left = 0, sent = 0;
        for (Word i = 0; i < 2; ++i) {
            r[i] = hirsel_core_spawn_unit(ctx, 10, 4096, &c.receiver, &u, 0);
            assert(r[i].task && !r[i].status);
        }
        while (__atomic_load_n(&cancel_started, __ATOMIC_ACQUIRE) < 2) sched_yield();
        struct timespec settle = {0, 1000000};
        nanosleep(&settle, NULL);
        if (round % 4 == 0) hirsel_core_cancel(ctx, r[0].task);
        for (Word i = 0; i < 1 + round % 2; ++i, ++sent) post(ctx, c, &(Word){i + 1});
        if (round % 4 >= 2) hirsel_core_cancel(ctx, r[round / 4 % 2].task);
        // With one item the other receive waits until the last client goes.
        hirsel_core_client_drop(ctx, c.sender);
        for (Word i = 0; i < 2; ++i) join_value(ctx, r[i], &got[i]);
        if (round % 4 == 0) late += got[0] != 0;
        Word sum = got[0] + got[1];
        while (!hirsel_core_conn_receive(ctx, c.receiver, &left, 0, false).first) sum += left;
        assert(sum == sent * (sent + 1) / 2);
        assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    }
    // A receive slower than the settling time may still pass its check first.
    assert(late < ROUNDS / 8);

    Channel c = hirsel_core_conn_new(ctx, 2, 4096, plain_row, 8, 0);
    assert(c.sender && !c.status);
    post(ctx, c, &(Word){1});
    cancel_first = 1;
    UnitSpawn both[2] = {
        hirsel_core_spawn_unit(ctx, 10, 4096, &c.receiver, &u, 0),
        plain_send(ctx, c, 7, 1),
    };
    Word moved[2], left;
    for (Word i = 0; i < 2; ++i) {
        assert(both[i].task && !both[i].status);
        hirsel_core_cancel(ctx, both[i].task);
        join_value(ctx, both[i], &moved[i]);
        assert(!moved[i]);
    }
    cancel_first = 0;
    receive(ctx, c, &left);
    assert(left == 1);
    assert(hirsel_core_conn_receive(ctx, c.receiver, &left, 0, false).first == 3);
    close_pair(ctx, c);
    hirsel_core_refunds_drain(ctx);
    assert(available(ctx) == initial);
    return 0;
}

static uint8_t backpressure_stress(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Word initial = available(ctx);
    enum { SENDERS = 4, ROUNDS = 80, PAYLOAD = 1024 };
    // Tight capacity (2 slots) and tight room (2 * PAYLOAD) force sustained
    // wake_room backpressure and wake_watch notifications across worker threads.
    Channel c = hirsel_core_conn_new(ctx, 2, 2 * PAYLOAD, seq, 24, 0);
    assert(c.sender && !c.status);
    Word watch = hirsel_core_shared_local(ctx, 21, c.receiver, 0);
    assert(watch);
    Word client_row[] = {0, 1, 0, 0};
    Unit sender_unit = {
        .bridge = backpressure_sender,
        .layout = {{sizeof(StressSender), 8, sizeof(StressSender), 0}, {8, 8, 8, 0}},
        .input = {sizeof(StressSender), (Word)client_row, 1},
        .output = {8},
    };
    UnitSpawn spawned[SENDERS];
    for (Word s = 0; s < SENDERS; ++s) {
        Word cli = hirsel_core_conn_client(c.sender);
        StressSender arg = {cli, s, ROUNDS, PAYLOAD};
        spawned[s] = hirsel_core_spawn_unit(ctx, 10, 4 * PAYLOAD, (Word *)&arg, &sender_unit, 0);
        assert(spawned[s].task && !spawned[s].status);
    }
    // Also exercise shared_local room reservation (op 22) + cancel unlink (op 23 -> wake_room).
    Word got = 0, expected[SENDERS] = {0};
    while (got < SENDERS * ROUNDS) {
        if ((got & 15) == 0) {
            Word res = hirsel_core_shared_local(ctx, 22, c.sender, PAYLOAD);
            assert(res);
            (void)hirsel_core_shared_local(ctx, 23, res, 0);
        }
        Word buf[3] = {0, 0, 0};
        Pair r = hirsel_core_conn_receive(ctx, c.receiver, buf, 0, true);
        assert(r.first == 0 && buf[1] == PAYLOAD && buf[2] == PAYLOAD);
        Word *record = (Word *)buf[0], sender = record[0];
        assert(sender < SENDERS && record[1] == expected[sender]);
        assert(((uint8_t *)record)[PAYLOAD - 1] == (uint8_t)(sender * 37 + record[1]));
        ++expected[sender];
        hirsel_core_free_value(ctx, buf[0], PAYLOAD);
        ++got;
    }
    Word total_sent = 0;
    for (Word s = 0; s < SENDERS; ++s) {
        assert(expected[s] == ROUNDS);
        Word done = 0;
        join_value(ctx, spawned[s], &done);
        total_sent += done;
    }
    assert(total_sent == SENDERS * ROUNDS);
    assert(hirsel_core_shared_local(ctx, 20, watch, 0) == 1);
    assert(hirsel_core_shared_local(ctx, 23, watch, 0) == 0);
    close_pair(ctx, c);

    // Exercise cancelled blocked sender (conn_send cancellation cleanup -> wake_room)
    // and receiver_close waking both watched inbox and blocked room waiters.
    Channel tight = hirsel_core_conn_new(ctx, 1, PAYLOAD, seq, 24, 0);
    assert(tight.sender && !tight.status);
    Word hold_p = allocate(ctx, PAYLOAD, PAYLOAD);
    Word hold_buf[] = {hold_p, PAYLOAD, PAYLOAD};
    post(ctx, tight, hold_buf);
    Word watch2 = hirsel_core_shared_local(ctx, 21, tight.receiver, 0);
    assert(watch2);
    Unit cancel_unit = {
        .bridge = backpressure_cancel_sender,
        .layout = {{16, 8, 16, 0}, {8, 8, 8, 0}},
        .input = {16, (Word)client_row, 1},
        .output = {8},
    };
    __atomic_store_n(&cancel_started, 0, __ATOMIC_RELAXED);
    Word arg1[2] = {hirsel_core_conn_client(tight.sender), PAYLOAD};
    Word arg2[2] = {hirsel_core_conn_client(tight.sender), PAYLOAD};
    UnitSpawn u1 = hirsel_core_spawn_unit(ctx, 10, 4 * PAYLOAD, arg1, &cancel_unit, 0);
    UnitSpawn u2 = hirsel_core_spawn_unit(ctx, 10, 4 * PAYLOAD, arg2, &cancel_unit, 0);
    assert(u1.task && !u1.status && u2.task && !u2.status);
    while (__atomic_load_n(&cancel_started, __ATOMIC_ACQUIRE) < 2) {
        struct timespec ts = {0, 100000};
        nanosleep(&ts, NULL);
    }
    struct timespec settle = {0, 2000000};
    nanosleep(&settle, NULL);
    hirsel_core_cancel(ctx, u1.task);
    Word r1 = 99, r2 = 99;
    join_value(ctx, u1, &r1);
    assert(r1 == 1);
    assert(!hirsel_core_inbox_drop(ctx, tight.receiver));
    join_value(ctx, u2, &r2);
    assert(r2 == 1);
    assert(hirsel_core_shared_local(ctx, 23, watch2, 0) == 2);
    hirsel_core_client_drop(ctx, tight.sender);
    hirsel_core_refunds_drain(ctx);
    assert(available(ctx) == initial);
    return 0;
}

typedef struct {
    Word sender;
    Word ready;
    Word value;
} CascadeArg;

static uint8_t cascade_sender(Word ctx, Word *out, Word *input) {
    CascadeArg a;
    memcpy(&a, input, sizeof a);
    Word ping = a.value;
    Transfer r = hirsel_core_send(ctx, a.ready, &ping, 0);
    assert(r.kind == 1 && !r.status);
    hirsel_core_sender_drop(a.ready);
    Transfer t = hirsel_core_send(ctx, a.sender, &a.value, 0);
    if (t.status == 1) {
        Word cause = hirsel_core_causes_take(ctx);
        if (cause) hirsel_core_causes_drop(cause);
        *out = 0;
    } else {
        assert(t.kind == 1);
        *out = a.value;
    }
    hirsel_core_sender_drop(a.sender);
    return 0;
}

typedef struct {
    Word sender;
    Word id;
    Word rounds;
} RaceArg;

static uint8_t release_race_sender(Word ctx, Word *out, Word *input) {
    RaceArg a;
    memcpy(&a, input, sizeof a);
    Word sent = 0;
    for (Word i = 0; i < a.rounds; ++i) {
        Word extra1 = hirsel_core_channel_sender(a.sender);
        Word extra2 = hirsel_core_channel_sender(a.sender);
        hirsel_core_sender_drop(extra1);
        Word v = (a.id + 1) * 10000 + i + 1;
        Transfer t = hirsel_core_send(ctx, a.sender, &v, 0);
        hirsel_core_sender_drop(extra2);
        assert(!t.status);
        if (!t.kind) break;
        sent += v;
    }
    hirsel_core_sender_drop(a.sender);
    *out = sent;
    return 0;
}

static uint8_t release_race_receiver(Word ctx, Word *out, Word *input) {
    Word rx = input[0];
    Word sum = 0;
    for (;;) {
        Word v = 0;
        Transfer t = hirsel_core_receive(ctx, rx, &v, 0);
        assert(!t.status);
        if (!t.kind) break;
        sum += v;
    }
    assert(!hirsel_core_receiver_drop(ctx, rx));
    *out = sum;
    return 0;
}

static uint8_t reverse_traffic(Word ctx, Word *out, Word *in) {
    (void)ctx;
    Word moved = 0;
    for (unsigned i = 0; i < 4096; i++)
        moved += hirsel_core_try_relay(in[0], in[1], 3);
    *out = moved;
    return 0;
}

static void opposing_relays(Word ctx) {
    Value word = {8, 8, 8, 0};
    Channel a = hirsel_core_channel_new(ctx, 7, word, 0);
    Channel b = hirsel_core_channel_new(ctx, 7, word, 0);
    Word ids[] = {0,1,2,3,4,5,6};
    assert(hirsel_core_try_send_many(a.sender, &(Batch){ids,3,3}, 8) == 3);
    assert(hirsel_core_try_send_many(b.sender, &(Batch){ids + 3,4,4}, 8) == 4);
    Unit other = {
        .bridge = reverse_traffic,
        .layout = {{16, 8, 16, 0}, word},
        .input = {16}, .output = {8},
    };
    Word endpoints[] = {b.receiver, a.sender};
    UnitSpawn r = hirsel_core_spawn_unit(ctx, 10, 32768, endpoints, &other, 0);
    assert(r.task && !r.status);
    Word sent = 0, back = 0;
    for (unsigned i = 0; i < 4096; i++)
        sent += hirsel_core_try_relay(a.receiver, b.sender, 2);
    join_value(ctx, r, &back);
    assert(hirsel_core_channel_depth(a.receiver) == 3 + back - sent);
    Batch all = {ids, 0, 7};
    Word n = hirsel_core_try_receive_many(a.receiver, &all, 8);
    assert(hirsel_core_try_receive_many(b.receiver, &all, 8) == 7 - n);
    assert(all.len == 7);
    for (Word i = 0; i < 7; i++) assert(ids[i] == (sent + i) % 7);
    hirsel_core_sender_drop(a.sender);
    hirsel_core_sender_drop(b.sender);
    assert(!hirsel_core_receiver_drop(ctx, a.receiver));
    assert(!hirsel_core_receiver_drop(ctx, b.receiver));
}

#if defined __x86_64__ && !defined __SANITIZE_THREAD__
static struct { Word ctx, at, steps; Channel c; bool sent; } closing;

// Runs after each instruction of a try. At the chosen one the last client sends its last
// item and goes, as another core could. With the ring lock held it could not.
static void close_between(int signal) {
    (void)signal;
    if (closing.sent || closing.steps++ < closing.at) return;
    if (__atomic_load_n((Word *)(closing.c.sender + 64), __ATOMIC_ACQUIRE)) return;
    closing.sent = true;
    post(closing.ctx, closing.c, (Word[]){77});
    hirsel_core_client_drop(closing.ctx, closing.c.sender);
}

// Closed means that no item is left, wherever the last send and drop fall in the try.
// ThreadSanitizer cannot be entered again between two instructions of its own.
static void closed_after_last_item(Word ctx) {
    struct sigaction step = {.sa_handler = close_between}, old;
    assert(!sigaction(SIGTRAP, &step, &old));
    Word at = 0;
    do {
        closing.ctx = ctx, closing.at = at++, closing.steps = 0, closing.sent = false;
        closing.c = hirsel_core_conn_new(ctx, 1, 0, (Word[]){8, 0, 0}, 8, 0);
        assert(closing.c.sender);
        Word got = 0;
        __asm__ volatile("pushfq; orl $256, (%%rsp); popfq" ::: "cc", "memory");
        Pair r = hirsel_core_conn_receive(ctx, closing.c.receiver, &got, 0, false);
        __asm__ volatile("pushfq; andl $-257, (%%rsp); popfq" ::: "cc", "memory");
        if (closing.sent) {
            assert(r.first == 0 || r.first == 3);
            if (r.first) receive(ctx, closing.c, &got);
            assert(got == 77);
            r = hirsel_core_conn_receive(ctx, closing.c.receiver, &got, 0, false);
            assert(r.first == 1);
        } else {
            assert(r.first == 3);
            hirsel_core_client_drop(ctx, closing.c.sender);
        }
        assert(!hirsel_core_inbox_drop(ctx, closing.c.receiver));
    } while (closing.sent);
    assert(at > 8 && !sigaction(SIGTRAP, &old, NULL));
}

static struct { Word ctx, at, steps, locks, second; Channel c; bool held, freed; } freeing;

// Runs after each instruction of a send that waits for room. A note to its unit ends every
// wait early. At the chosen step two slots come free, as another core could free them.
static void free_between(int signal) {
    (void)signal;
    if (freeing.freed) return;
    bool held = __atomic_load_n((Word *)(freeing.c.sender + 64), __ATOMIC_ACQUIRE);
    if (held && !freeing.held && ++freeing.locks == 2) freeing.second = freeing.steps;
    freeing.held = held;
    if (held) return;
    hirsel_core_shared_pending(freeing.ctx);
    if (freeing.steps++ < freeing.at && freeing.locks < 3) return;
    freeing.freed = true;
    for (Word i = 1, got; i < 3; ++i) {
        receive(freeing.ctx, freeing.c, &got);
        assert(got == i);
    }
}

// The item of a waiting send arrives once, wherever the room comes free between a wait that
// ended early and the next. The send takes the ring lock to queue, after a wait, and to queue
// again. The first round finds the second lock, and the others start a little ahead of it.
static void freed_between_waits(Word ctx) {
    struct sigaction step = {.sa_handler = free_between}, old;
    assert(!sigaction(SIGTRAP, &step, &old));
    Word at = UINT64_MAX, rounds = 0;
    do {
        memset(&freeing, 0, sizeof freeing);
        freeing.ctx = ctx, freeing.at = at;
        freeing.c = hirsel_core_conn_new(ctx, 2, 0, plain_row, 8, 0);
        assert(freeing.c.sender);
        for (Word i = 1; i < 3; ++i) post(ctx, freeing.c, &i);
        __asm__ volatile("pushfq; orl $256, (%%rsp); popfq" ::: "cc", "memory");
        Transfer t = hirsel_core_conn_send(ctx, freeing.c.sender, (Word[]){3}, 0, true);
        __asm__ volatile("pushfq; andl $-257, (%%rsp); popfq" ::: "cc", "memory");
        assert(freeing.freed && !t.kind && !t.status);
        Word got = 0;
        receive(ctx, freeing.c, &got);
        assert(got == 3);
        assert(hirsel_core_conn_receive(ctx, freeing.c.receiver, &got, 0, false).first == 3);
        close_pair(ctx, freeing.c);
        at = rounds++ ? at + 1 : freeing.second - 64;
    } while (rounds == 1 || freeing.locks < 3);
    assert(rounds > 65 && !sigaction(SIGTRAP, &old, NULL));
}
#endif

static uint8_t channel_wake_and_release_laws(Word ctx, Word config, Word out) {
#if defined __x86_64__ && !defined __SANITIZE_THREAD__
    closed_after_last_item(ctx);
    freed_between_waits(ctx);
#endif
    (void)config;
    (void)out;
    Word initial = available(ctx);
    Value word = {8, 8, 8, 0};

    opposing_relays(ctx);
    const Word caps[] = {1, 2, 3, 4, 7, 8, 16};
    for (unsigned ci = 0; ci < sizeof caps / sizeof *caps; ++ci) {
        Word cap = caps[ci];
        Word total_p = cap + 4;
        Channel ch = hirsel_core_channel_new(ctx, cap, word, 0);
        assert(ch.sender && !ch.status);
        for (Word i = 0; i < cap; ++i) {
            Word v = 100 + i;
            Transfer t = hirsel_core_send(ctx, ch.sender, &v, 0);
            assert(t.kind == 1 && !t.status);
        }
        Spawn spawned[20];
        for (Word p = 0; p < total_p; ++p) {
            Channel ready = hirsel_core_channel_new(ctx, 1, word, 0);
            assert(ready.sender && !ready.status);
            CascadeArg arg = {
                hirsel_core_channel_sender(ch.sender),
                ready.sender,
                1000 + p,
            };
            Layout lay = {{sizeof(CascadeArg), 8, sizeof(CascadeArg), 0}, word};
            spawned[p] = hirsel_core_spawn(ctx, 10, 16384, (Word *)&arg, cascade_sender, lay, 0);
            assert(spawned[p].task && !spawned[p].status);
            Word ack = 0;
            Transfer tr = hirsel_core_receive(ctx, ready.receiver, &ack, 0);
            assert(tr.kind == 1 && !tr.status && ack == 1000 + p);
            assert(!hirsel_core_receiver_drop(ctx, ready.receiver));
        }
        hirsel_core_sender_drop(ch.sender);
        Word sum = 0;
        Word first[16];
        Batch fill = {first, 0, cap};
        assert(hirsel_core_try_receive_many(ch.receiver, &fill, 8) == cap);
        for (Word i = 0; i < cap; ++i) assert(first[i] == 100 + i);
        for (Word p = 0; p < cap; ++p) {
            Word r = 0;
            Join j = hirsel_core_join(ctx, spawned[p].task, &r, 0);
            assert(!j.kind && !j.status && !j.causes && r == 1000 + p);
        }
        Word got = 0;
        Word first_after = 0;
        Transfer t1 = hirsel_core_receive(ctx, ch.receiver, &first_after, 0);
        assert(t1.kind == 1 && !t1.status);
        sum += first_after;
        ++got;
        hirsel_core_cancel(ctx, spawned[cap].task);
        Word rc = 99;
        Join jc = hirsel_core_join(ctx, spawned[cap].task, &rc, 0);
        assert(!jc.kind && !jc.status && !jc.causes && rc == 0);
        Word relayed = 0;
        Join jr = hirsel_core_join(ctx, spawned[cap + 1].task, &relayed, 0);
        assert(!jr.kind && !jr.status && !jr.causes && relayed == 1000 + cap + 1);
        for (;;) {
            Word v = 0;
            Transfer tr = hirsel_core_receive(ctx, ch.receiver, &v, 0);
            assert(!tr.status);
            if (!tr.kind) break;
            sum += v;
            ++got;
        }
        for (Word p = cap + 2; p < total_p; ++p) {
            Word r = 0;
            Join j = hirsel_core_join(ctx, spawned[p].task, &r, 0);
            assert(!j.kind && !j.status && !j.causes && r == 1000 + p);
        }
        Word expected = 0;
        for (Word p = 0; p < total_p; ++p) {
            if (p != cap) expected += 1000 + p;
        }
        assert(got == total_p - 1 && sum == expected);
        assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
    }

    enum { UNITS = 4, RACE_ROUNDS = 48, PER_UNIT = 64 };
    Unit sender_u = {
        .bridge = release_race_sender,
        .layout = {{sizeof(RaceArg), 8, sizeof(RaceArg), 0}, word},
        .input = {sizeof(RaceArg)},
        .output = {8},
    };
    Unit recv_u = {
        .bridge = release_race_receiver,
        .layout = {word, word},
        .input = {8},
        .output = {8},
    };
    for (Word round = 0; round < RACE_ROUNDS; ++round) {
        Channel ch = hirsel_core_channel_new(ctx, 4, word, 0);
        assert(ch.sender && !ch.status);
        UnitSpawn rx_u = {0};
        if ((round & 1) == 0) {
            rx_u = hirsel_core_spawn_unit(ctx, 10, 32768, &ch.receiver, &recv_u, 0);
            assert(rx_u.task && !rx_u.status);
        }
        UnitSpawn prod[UNITS];
        for (Word u = 0; u < UNITS; ++u) {
            RaceArg arg = {hirsel_core_channel_sender(ch.sender), u, PER_UNIT};
            prod[u] = hirsel_core_spawn_unit(ctx, 10, 32768, (Word *)&arg, &sender_u, 0);
            assert(prod[u].task && !prod[u].status);
        }
        hirsel_core_sender_drop(ch.sender);
        if ((round & 1) == 1) {
            for (Word i = 0; i < 4; ++i) {
                Word v = 0;
                Transfer t = hirsel_core_receive(ctx, ch.receiver, &v, 0);
                assert(!t.status);
                if (!t.kind) break;
            }
            assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
            for (Word u = 0; u < UNITS; ++u) {
                Word s = 0;
                join_value(ctx, prod[u], &s);
            }
        } else {
            Word sent_sum = 0;
            for (Word u = 0; u < UNITS; ++u) {
                Word s = 0;
                join_value(ctx, prod[u], &s);
                sent_sum += s;
            }
            Word recv_sum = 0;
            join_value(ctx, rx_u, &recv_sum);
            assert(recv_sum == sent_sum);
        }
    }
    hirsel_core_refunds_drain(ctx);
    assert(available(ctx) == initial);
    return 0;
}

static Word parse_report_u64(const char *report, Word len, const char *key) {
    size_t klen = strlen(key);
    for (Word i = 0; i + klen < len; ++i) {
        if (!memcmp(report + i, key, klen)) {
            Word v = 0;
            Word j = i + klen;
            assert(j < len && report[j] >= '0' && report[j] <= '9');
            while (j < len && report[j] >= '0' && report[j] <= '9') {
                v = v * 10 + (Word)(report[j] - '0');
                ++j;
            }
            return v;
        }
    }
    assert(!"missing report key");
    return 0;
}

typedef struct {
    Word size;
    Word seed;
    Word *done_flag;
} EmptyRowsArg;

static uint8_t empty_rows_body(Word ctx, Word *out, Word *input) {
    (void)ctx;
    EmptyRowsArg a;
    memcpy(&a, input, sizeof a);
    uint8_t *dst = (uint8_t *)out;
    for (Word i = 0; i < a.size; ++i) {
        dst[i] = (uint8_t)((a.seed * 73 + i * 29 + 11) & 0xff);
    }
    if (a.done_flag) {
        __atomic_store_n(a.done_flag, 1, __ATOMIC_RELEASE);
    }
    return 0;
}

static uint8_t empty_rows_cancel_body(Word ctx, Word *out, Word *input) {
    Word *started = (Word *)input[0];
    Word size = input[1];
    uint8_t *dst = (uint8_t *)out;
    for (Word i = 0; i < size; ++i) dst[i] = 0x5c;
    __atomic_store_n(started, 1, __ATOMIC_RELEASE);
    while (!hirsel_core_check_cancel(ctx, 0)) {
        struct timespec ts = {0, 100000};
        nanosleep(&ts, NULL);
    }
    return 1;
}

static uint8_t empty_rows_units(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Word initial = available(ctx);
    const Word sizes[] = {0, 8, 16, 64, 256};
    const Word aligns[] = {1, 8, 16, 16, 8};

    for (unsigned si = 0; si < sizeof sizes / sizeof *sizes; ++si) {
        Word sz = sizes[si];
        Word al = aligns[si];
        Unit u = {
            .bridge = empty_rows_body,
            .layout = {{sizeof(EmptyRowsArg), 8, sizeof(EmptyRowsArg), 0}, {sz, al, sz, 0}},
            .input = {sizeof(EmptyRowsArg)},
            .output = {sz},
        };
        // Joined empty_rows units across multiple iterations.
        for (Word iter = 0; iter < 16; ++iter) {
            EmptyRowsArg arg = {sz, si * 100 + iter + 1, NULL};
            UnitSpawn s = hirsel_core_spawn_unit(ctx, 10, 4096, (Word *)&arg, &u, 0);
            uint8_t guarded[320];
            memset(guarded, 0xa5, sizeof guarded);
            join_value(ctx, s, (Word *)(guarded + 32));
            for (Word i = 0; i < 32; ++i) assert(guarded[i] == 0xa5);
            for (Word i = 0; i < sz; ++i) {
                uint8_t want = (uint8_t)((arg.seed * 73 + i * 29 + 11) & 0xff);
                assert(guarded[32 + i] == want);
            }
            for (Word i = 32 + sz; i < sizeof guarded; ++i) assert(guarded[i] == 0xa5);
        }

        // Completed unit dropped without join.
        Word done = 0;
        EmptyRowsArg darg = {sz, si * 100 + 99, &done};
        UnitSpawn ds = hirsel_core_spawn_unit(ctx, 10, 4096, (Word *)&darg, &u, 0);
        assert(ds.task && !ds.status);
        while (!__atomic_load_n(&done, __ATOMIC_ACQUIRE)) {
            struct timespec ts = {0, 100000};
            nanosleep(&ts, NULL);
        }
        struct timespec settle = {0, 1000000};
        nanosleep(&settle, NULL);
        assert(!hirsel_core_task_drop(ctx, ds.task));

        // Running unit cancelled and joined (kind == 2).
        Unit cu = {
            .bridge = empty_rows_cancel_body,
            .layout = {{16, 8, 16, 0}, {sz, al, sz, 0}},
            .input = {16},
            .output = {sz},
        };
        Word started = 0;
        Word carg[2] = {(Word)&started, sz};
        UnitSpawn cs = hirsel_core_spawn_unit(ctx, 10, 4096, carg, &cu, 0);
        assert(cs.task && !cs.status);
        while (!__atomic_load_n(&started, __ATOMIC_ACQUIRE)) {
            struct timespec ts = {0, 100000};
            nanosleep(&ts, NULL);
        }
        hirsel_core_cancel(ctx, cs.task);
        uint8_t untouched[320];
        memset(untouched, 0x3c, sizeof untouched);
        Join cj = hirsel_core_join(ctx, cs.task, (Word *)(untouched + 32), 0);
        assert(cj.kind == 2 && !cj.status);
        if (cj.causes) hirsel_core_causes_drop(cj.causes);
        for (Word i = 0; i < sizeof untouched; ++i) assert(untouched[i] == 0x3c);

        // Running unit cancelled via task_drop.
        started = 0;
        UnitSpawn cdrop = hirsel_core_spawn_unit(ctx, 10, 4096, carg, &cu, 0);
        assert(cdrop.task && !cdrop.status);
        while (!__atomic_load_n(&started, __ATOMIC_ACQUIRE)) {
            struct timespec ts = {0, 100000};
            nanosleep(&ts, NULL);
        }
        assert(!hirsel_core_task_drop(ctx, cdrop.task));
    }

    hirsel_core_refunds_drain(ctx);
    assert(available(ctx) == initial);
    return 0;
}

typedef struct {
    Word buf_ptr, buf_len, buf_cap;
    Word compact_ptr, compact_len, compact_cap;
    Word fixed_ptr, fixed_len, fixed_cap;
    Word expected_orig;
} MultiSeqOut;

static uint8_t multi_seq_unit_body(Word ctx, Word *out, Word *input) {
    Word n = input[0];
    Word orig = allocate(ctx, n, n);
    for (Word i = 0; i < n; ++i) ((uint8_t *)orig)[i] = (uint8_t)(i * 19 + 3);
    Word big = allocate(ctx, 512, 512);
    for (Word i = 0; i < 37; ++i) ((uint8_t *)big)[i] = (uint8_t)(0x80 + i);
    MultiSeqOut res = {
        .buf_ptr = orig, .buf_len = n, .buf_cap = n,
        .compact_ptr = big, .compact_len = 37, .compact_cap = 512,
        .fixed_ptr = (Word)"hello", .fixed_len = 5, .fixed_cap = 0,
        .expected_orig = orig,
    };
    memcpy(out, &res, sizeof res);
    return 0;
}

static uint8_t return_client_unit_body(Word ctx, Word *out, Word *input) {
    (void)ctx;
    *out = *input;
    return 0;
}

static uint8_t tagged_enum_unit_body(Word ctx, Word *out, Word *input) {
    Word tag = input[0];
    Word client = input[1];
    Word n = input[2];
    Word res[6] = {tag, 0xdeadbeefUL, 0xdeadbeefUL, 0xdeadbeefUL, 0xdeadbeefUL, 0x1122334455667788UL};
    if (tag == 0) {
        Word p = allocate(ctx, n, n);
        memset((void *)p, 0x7a, n);
        res[1] = p;
        res[2] = n;
        res[3] = n;
        res[5] = p;
        hirsel_core_client_drop(ctx, client);
    } else {
        res[4] = client;
    }
    memcpy(out, res, sizeof res);
    return 0;
}

static uint8_t nonempty_rows_unit_controls(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Word initial = available(ctx);

    // Control A: adoptable + compacting + fixed kind-0 sequences returned from unit.
    Word multi_rows[] = {
        0, 0, 1, 1,
        24, 0, 1, 1,
        48, 0, 1, 1,
    };
    Unit multi_u = {
        .bridge = multi_seq_unit_body,
        .layout = {{8, 8, 8, 0}, {sizeof(MultiSeqOut), 8, sizeof(MultiSeqOut), 0}},
        .input = {8},
        .output = {sizeof(MultiSeqOut), (Word)multi_rows, 3},
    };
    Word req_n = 1024;
    MultiSeqOut got = {0};
    UnitSpawn ms = hirsel_core_spawn_unit(ctx, 10, 4096, &req_n, &multi_u, 0);
    join_value(ctx, ms, (Word *)&got);
    assert(got.buf_ptr == got.expected_orig && got.buf_len == req_n && got.buf_cap == req_n);
    for (Word i = 0; i < req_n; ++i) {
        assert(((uint8_t *)got.buf_ptr)[i] == (uint8_t)(i * 19 + 3));
    }
    assert(got.compact_ptr && got.compact_len == 37 && got.compact_cap == 37);
    for (Word i = 0; i < 37; ++i) {
        assert(((uint8_t *)got.compact_ptr)[i] == (uint8_t)(0x80 + i));
    }
    assert(got.fixed_ptr && got.fixed_len == 5 && got.fixed_cap == 5);
    assert(!memcmp((void *)got.fixed_ptr, "hello", 5));
    hirsel_core_refunds_drain(ctx);
    // Exact logical charge: req_n + aligned(37, 8)=40 + aligned(5, 8)=8.
    assert(available(ctx) == initial - (req_n + 40 + 8));
    hirsel_core_free_value(ctx, got.buf_ptr, req_n);
    hirsel_core_free_value(ctx, got.compact_ptr, 40);
    hirsel_core_free_value(ctx, got.fixed_ptr, 8);
    hirsel_core_refunds_drain(ctx);
    assert(available(ctx) == initial);

    // Control B: client handle (kind 1) returned from unit.
    Channel ch = hirsel_core_conn_new(ctx, 1, 520, seq, 24, 0);
    assert(ch.sender && !ch.status);
    Word client_row[] = {0, 1, 0, 0};
    Unit cli_u = {
        .bridge = return_client_unit_body,
        .layout = {{8, 8, 8, 0}, {8, 8, 8, 0}},
        .input = {8, (Word)client_row, 1},
        .output = {8, (Word)client_row, 1},
    };
    Word returned_client = 0;
    UnitSpawn cs = hirsel_core_spawn_unit(ctx, 10, 4096, &ch.sender, &cli_u, 0);
    join_value(ctx, cs, &returned_client);
    assert(returned_client);
    ch.sender = returned_client;
    Word msg_p = allocate(ctx, 520, 520);
    memset((void *)msg_p, 0x42, 520);
    Word msg[] = {msg_p, 520, 520};
    post(ctx, ch, msg);
    Word rec[3] = {0, 0, 0};
    receive(ctx, ch, rec);
    assert(rec[0] == msg_p && rec[1] == 520 && rec[2] == 520 && *(uint8_t *)rec[0] == 0x42);
    hirsel_core_free_value(ctx, rec[0], 520);
    close_pair(ctx, ch);
    hirsel_core_refunds_drain(ctx);
    assert(available(ctx) == initial);

    // Control C: tagged union (kind 8 + kind 64 zeroing + kind 0 list + kind 1 client).
    Word in_rows[] = {8, 1, 0, 0};
    Word out_rows[] = {
        0, 8 | (2UL << 32), 0UL | (64UL << 32), 0,
        8, 0, 1, 1,
        32, 64 | (64UL << 32), 8, 0,
        8, 64, 24, 0,
        32, 1, 0, 0,
    };
    Unit enum_u = {
        .bridge = tagged_enum_unit_body,
        .layout = {{24, 8, 24, 0}, {48, 8, 48, 0}},
        .input = {24, (Word)in_rows, 1},
        .output = {48, (Word)out_rows, 5},
    };
    for (Word tag = 0; tag < 2; ++tag) {
        Channel ec = hirsel_core_conn_new(ctx, 1, 520, seq, 24, 0);
        assert(ec.sender && !ec.status);
        Word ein[3] = {tag, ec.sender, 520};
        Word eout[6] = {0};
        UnitSpawn es = hirsel_core_spawn_unit(ctx, 10, 4096, ein, &enum_u, 0);
        join_value(ctx, es, eout);
        assert(eout[0] == tag);
        if (tag == 0) {
            assert(eout[1] == eout[5] && eout[2] == 520 && eout[3] == 520);
            assert(eout[4] == 0);
            for (Word i = 0; i < 520; ++i) assert(((uint8_t *)eout[1])[i] == 0x7a);
            hirsel_core_free_value(ctx, eout[1], 520);
            assert(!hirsel_core_inbox_drop(ctx, ec.receiver));
        } else {
            assert(eout[1] == 0 && eout[2] == 0 && eout[3] == 0);
            assert(eout[4] != 0 && eout[5] == 0x1122334455667788UL);
            ec.sender = eout[4];
            Word mp = allocate(ctx, 520, 520);
            memset((void *)mp, 0x99, 520);
            Word mb[] = {mp, 520, 520};
            post(ctx, ec, mb);
            Word rb[3] = {0, 0, 0};
            receive(ctx, ec, rb);
            assert(rb[0] == mp && rb[1] == 520 && *(uint8_t *)rb[0] == 0x99);
            hirsel_core_free_value(ctx, rb[0], 520);
            close_pair(ctx, ec);
        }
    }

    hirsel_core_refunds_drain(ctx);
    assert(available(ctx) == initial);
    return 0;
}

static uint8_t empty_rows_zero_alloc_leaf(Word ctx, Word *out, Word *input) {
    (void)ctx;
    Word v = input[0];
    for (Word i = 0; i < 8; ++i) out[i] = v * 17 + i;
    return 0;
}

static uint8_t empty_rows_zero_child_slabs(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    Word initial = available(ctx);
    Unit u = {
        .bridge = empty_rows_zero_alloc_leaf,
        .layout = {{8, 8, 8, 0}, {64, 16, 64, 0}},
        .input = {8},
        .output = {64},
    };
    for (Word i = 0; i < 64; ++i) {
        UnitSpawn s = hirsel_core_spawn_unit(ctx, 10, 4096, &i, &u, 0);
        Word res[8] = {0};
        join_value(ctx, s, res);
        for (Word j = 0; j < 8; ++j) assert(res[j] == i * 17 + j);
    }
    hirsel_core_refunds_drain(ctx);
    assert(available(ctx) == initial);
    return 0;
}

int main(void) {
    Word params[] = {9, 0, 23, 0};
    Word input[40] = {1 << 22, [5]=(1 << 9) | (1 << 23), [7]=(Word)params, [8]=2, [35]=2, [38]=2};
    sum_tags(input);
    // Two mappings, the first of a size the run may reuse, then the largest and smallest
    // adoptable slab blocks.
    const Word sizes[] = {3000000, 65536, 4096, 520};
    for (unsigned i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
        N = sizes[i];
        input[0] = N < 1 << 20 ? 1 << 22 : 1 << 24;
        assert(!hirsel_core_os_run(input, 0, crossing));
    }
    assert(!hirsel_core_os_run(input, 0, exclusions));
    input[35] = 4;
    assert(!hirsel_core_os_run(input, 0, backpressure_stress));
    assert(!hirsel_core_os_run(input, 0, plain_backpressure));
    assert(!hirsel_core_os_run(input, 0, waiting_receives));
    assert(!hirsel_core_os_run(input, 0, channel_wake_and_release_laws));
    assert(!hirsel_core_os_run(input, 0, nonempty_rows_unit_controls));
    Word observed_input[64] = {
        1 << 22,
        [5] = (1 << 9) | (1UL << 63),
        [7] = (Word)params,
        [8] = 1,
        [35] = 2,
        [39] = (Word)"/dev/null",
    };
    assert(!hirsel_core_os_run(observed_input, 0, empty_rows_units));
    Word report_len = 0;
    const char *report = hirsel_core_memory_report(&report_len);
    assert(report && report_len > 0);
    Word retained = parse_report_u64(report, report_len, "\"retained_bytes\":");
    Word slab_opens = parse_report_u64(report, report_len, "\"slab_opens\":");
    Word slab_closes = parse_report_u64(report, report_len, "\"slab_closes\":");
    assert(retained == 0 && slab_opens == slab_closes);

    // 64 zero-alloc empty_rows units must keep the parent result block in place
    // and open zero child slabs (only the parent's own slabs, <= 4).
    assert(!hirsel_core_os_run(observed_input, 0, empty_rows_zero_child_slabs));
    report = hirsel_core_memory_report(&report_len);
    assert(report && report_len > 0);
    retained = parse_report_u64(report, report_len, "\"retained_bytes\":");
    slab_opens = parse_report_u64(report, report_len, "\"slab_opens\":");
    slab_closes = parse_report_u64(report, report_len, "\"slab_closes\":");
    assert(retained == 0 && slab_opens == slab_closes && slab_opens <= 4);
    puts("Direct connection, pool and dedicated ownership transfers passed");
}
