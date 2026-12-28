// PACK-17: a program's adopted tables, their typed calls and their release.
#include <assert.h>
#include <sched.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

typedef uintptr_t Word;
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
extern Word hirsel_core_context_new(Word);
extern void hirsel_core_context_free(Word);
extern void hirsel_core_task_bind(Word);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern void hirsel_core_release_bindings(Word, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);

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

typedef struct { Word base, id, tail[3]; } Table;
typedef struct { Word identity[4], size, align, release; } Shape;
typedef struct { Word out, row, a, b, dispatcher, identity[4]; } Request;

static unsigned dropped[8];
static Word self, nested;
static bool closing;

static void refused(Word ctx, uint8_t status) {
    assert(status == 1);
    Word *cause = (Word *)hirsel_core_causes_take(ctx);
    assert(cause && cause[1] == 7 && !memcmp((void *)cause[0], "NoEntry", 7) && !cause[4]);
    hirsel_core_causes_drop((Word)cause);
}

static Outcome io(Word ctx, uint8_t op, Word handle, Word operand) {
    Outcome result = hirsel_core_host_io(ctx, op, handle, operand, 0, 0);
    assert(!result.error && !result.kind && !result.written);
    return result;
}

static bool drop(Word ctx, Table *t, Word *cursor, Word *work) {
    assert(ctx && !*cursor && work && t->tail[2] == t->base + 9);
    dropped[t->id]++;
    memset(t, 0xee, sizeof *t);
    return true;
}

static uint8_t dispatch(Word ctx, Word *out, Table *t, Word row, Word a, Word b) {
    assert(ctx && t->tail[2] == t->base + 9);
    if (row == 3) return 5;
    if (closing) {
        // Released while it runs: refuse a new call, keep the table for this one.
        closing = false;
        hirsel_core_release_bindings(ctx, self);
        Request *again = (Request *)nested;
        refused(ctx, io(ctx, 116, self, nested).status);
        assert(again->row == row && !dropped[t->id]);
    }
    *out = t->base + 100 * row + 10 * a + b;
    return 0;
}

static Word dispatcher;
static Word first[4] = {0x11, 0x12, 0x13, 0x14};

static Word adopt(Word ctx, Word id, Word base) {
    Table t = {base, id, {0, 0, base + 9}};
    Shape s = {{0}, sizeof t, 8, (Word)drop};
    memcpy(s.identity, first, sizeof first);
    Outcome r = io(ctx, 128, (Word)&t, (Word)&s);
    memset(&t, 0xee, sizeof t);
    assert(!r.status && (r.value >> 63));
    return r.value;
}

static Request request(Word *out, Word row, Word a, Word b) {
    Request r = {(Word)out, row, a, b, (Word)&dispatcher, {0}};
    memcpy(r.identity, first, sizeof first);
    return r;
}

static void balanced(Word ctx, Word before) {
    Word *payer = *(Word **)ctx;
    assert(payer[0] == before && !payer[1] && !hirsel_core_causes_take(ctx));
}

static Word entered;

static uint8_t caller(Word ctx, Word *out, Word *input) {
    Word got;
    Request r = request(&got, 0, 0, 0);
    for (Word n = 0; n < input[1]; n++) {
        got = 777;
        uint8_t status = io(ctx, 116, input[0], (Word)&r).status;
        if (status) {
            refused(ctx, status);
            break;
        }
        assert(got == 6000);
        if (!n) __atomic_fetch_add(&entered, 1, __ATOMIC_RELEASE);
    }
    *out = 0;
    return 0;
}

static Word call_from_unit(Word ctx, Word handle, Word limit) {
    static const Unit unit = {.bridge = caller, .layout = {{16, 8, 16, 0}, {8, 8, 8, 0}},
                              .input = {16}, .output = {8}};
    Word input[] = {handle, limit};
    UnitSpawn s = hirsel_core_spawn_unit(ctx, 10, 4096, input, &unit, 0);
    assert(s.task && !s.status);
    return s.task;
}

static void join(Word ctx, Word task) {
    Word result;
    Join j = hirsel_core_join(ctx, task, &result, 0);
    assert(!j.kind && !j.status && !j.causes);
}

// Units on other threads call a table over and over while it is released. No call may see a
// dropped table, and every table is dropped once. Units that called a table and ended leave
// nothing for its release to touch.
static uint8_t released_elsewhere(Word ctx, Word config, Word out) {
    (void)config;
    (void)out;
    dropped[6] = 0;
    for (unsigned round = 0; round < 500; round++) {
        Word table = adopt(ctx, 6, 6000), tasks[3];
        for (unsigned i = 0; i < 3; i++) join(ctx, call_from_unit(ctx, table, 1));
        entered = 0;
        for (unsigned i = 0; i < 3; i++) tasks[i] = call_from_unit(ctx, table, UINTPTR_MAX);
        while (__atomic_load_n(&entered, __ATOMIC_ACQUIRE) != 3) sched_yield();
        assert(dropped[6] == round);
        hirsel_core_release_bindings(ctx, table);
        for (unsigned i = 0; i < 3; i++) join(ctx, tasks[i]);
        assert(dropped[6] == round + 1);
    }
    return 0;
}

int main(void) {
    Word ctx = hirsel_core_context_new(65536), out = 777;
    hirsel_core_task_bind(ctx);
    Word before = **(Word **)ctx;
    dispatcher = (Word)dispatch - (Word)&dispatcher;

    // A table that can't be stored is still released, once.
    Table lost = {1, 1, {0, 0, 10}};
    Shape big = {{0}, UINTPTR_MAX, 8, (Word)drop};
    assert(io(ctx, 128, (Word)&lost, (Word)&big).status == 1 && dropped[1] == 1);
    Word *cause = (Word *)hirsel_core_causes_take(ctx);
    assert(cause && cause[2] == 0x8000000000000006ULL);
    hirsel_core_causes_drop((Word)cause);
    balanced(ctx, before);

    Word other_table = adopt(ctx, 2, 2000), id = adopt(ctx, 3, 3000);
    assert(id != other_table && **(Word **)ctx < before);
    for (unsigned op = 116; op <= 124; op++) {
        Request r = request(&out, op - 116 == 3 ? 4 : op - 116, 7, 5);
        assert(!io(ctx, op, id, (Word)&r).status && out == 3000 + 100 * r.row + 75);
    }
    Request r = request(&out, 3, 0, 0);
    out = 777;
    assert(io(ctx, 118, id, (Word)&r).status == 5);
    r = request(&out, 0, 0, 0);
    for (unsigned i = 0; i < 4; i++) {
        r.identity[i] ^= 1;
        refused(ctx, io(ctx, 116, id, (Word)&r).status);
        r.identity[i] ^= 1;
    }
    refused(ctx, io(ctx, 116, 1, (Word)&r).status);
    refused(ctx, io(ctx, 116, id, 0).status);
    refused(ctx, hirsel_core_host_io(ctx, 116, id, (Word)&r, 1, 0).status);
    r.dispatcher = 0;
    refused(ctx, io(ctx, 116, id, (Word)&r).status);
    r.dispatcher = (Word)&dispatcher;
    assert(out == 777);

    // Another root neither calls nor releases it.
    Word other = hirsel_core_context_new(65536);
    hirsel_core_task_bind(other);
    hirsel_core_release_bindings(ctx, id);
    refused(other, io(other, 116, id, (Word)&r).status);
    hirsel_core_release_bindings(other, id);
    Word left = adopt(other, 4, 4000);
    assert(left != id && !dropped[4]);
    hirsel_core_context_free(other); // The root end releases what is left.
    assert(dropped[4] == 1);
    hirsel_core_task_bind(ctx);
    assert(!io(ctx, 116, id, (Word)&r).status && out == 3000 && !dropped[3]);

    assert(!io(ctx, 129, other_table, 0).status && dropped[2] == 1); // Not the list's head.
    refused(ctx, io(ctx, 116, other_table, (Word)&r).status);
    self = id, nested = (Word)&r, closing = true;
    out = 0;
    assert(!io(ctx, 116, id, (Word)&r).status && out == 3000 && dropped[3] == 1);
    refused(ctx, io(ctx, 116, id, (Word)&r).status);
    assert(!io(ctx, 129, id, 0).status && dropped[3] == 1);
    balanced(ctx, before);
    Word next = adopt(ctx, 5, 5000);
    assert(next != id && next != other_table);
    refused(ctx, io(ctx, 116, id, (Word)&r).status);
    hirsel_core_release_bindings(ctx, next);
    assert(dropped[5] == 1);
    balanced(ctx, before);
    hirsel_core_context_free(ctx);

    Word params[] = {9, 0};
    Word input[40] = {1 << 20, [5] = 1 << 9, [7] = (Word)params, [8] = 1, [35] = 4};
    assert(!hirsel_core_os_run(input, 0, released_elsewhere));
    return 0;
}
