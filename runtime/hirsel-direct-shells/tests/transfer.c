#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include <stdio.h>
#include <sys/wait.h>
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
extern Allocation hirsel_core_alloc(Word, Word, Word, Word, Word, bool, uint8_t);
extern void hirsel_core_free_value(Word, Word, Word);
extern void hirsel_core_refunds_drain(Word);
extern Allocation hirsel_core_admit_lent_frame(Word, Word, Word, Word, bool);
extern Allocation hirsel_core_alloc_private_bytes(Word, Word, Word, bool);
extern Allocation hirsel_core_alloc_file_buffer(Word, Word, Word, bool);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern Word hirsel_core_channel_depth(Word);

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

static void compact(Word ctx) {
    crossing_bounds(ctx);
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

int main(void) {
    Word params[] = {9, 0, 23, 0};
    Word input[40] = {1 << 22, [5]=(1 << 9) | (1 << 23), [7]=(Word)params, [8]=2, [35]=2, [38]=2};
    sum_tags(input);
    // A mapping of its own, then the largest and smallest adoptable slab blocks.
    const Word sizes[] = {65536, 4096, 520};
    for (unsigned i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
        N = sizes[i];
        assert(!hirsel_core_os_run(input, 0, crossing));
    }
    assert(!hirsel_core_os_run(input, 0, exclusions));
    puts("Direct connection, pool and dedicated ownership transfers passed");
}
