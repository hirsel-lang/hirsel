// PACK-17: model the linked Runner's borrowed BoundTable and PROG-9 descriptors.
#include <assert.h>
#include <stdint.h>
#include <string.h>

typedef uintptr_t Word;
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
extern Word hirsel_core_context_new(Word);
extern void hirsel_core_context_free(Word);
extern void hirsel_core_task_bind(Word);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern uint8_t hirsel_core_adopt_bindings(Word, Word *, Word, Word);
extern void hirsel_core_release_bindings(Word, Word);
extern uint8_t hirsel_core_runner_compute(Word, Word *, Word, Word, Word);
extern uint8_t hirsel_core_runner_transact_resume(Word, Word *, Word, Word, Word, Word, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);

typedef struct {
    Word refusal, count, kind[5], descriptor[9], capture[5], declarations, fail_field;
} Table;

static uint8_t fact(Word ctx, Word *out, Table *t, Word row, Word field) {
    assert(ctx && row < 5);
    if (row == 2 && field == t->fail_field) return 3;
    switch (field) {
    case 0: *out = t->refusal; break;
    case 1: *out = t->count; break;
    case 2: *out = t->kind[row]; break;
    case 3: *out = (Word)&t->descriptor[row < 3 ? row : row + 4]; break;
    case 4: *out = (Word)&t->capture[row]; break;
    case 8: *out = row == 3 ? t->declarations : 0; break;
    default:
        assert(row == 2 && field >= 10 && field <= 13);
        *out = (Word)&t->descriptor[field - 7];
    }
    return 0;
}

static uint8_t compute(Word ctx, Word *out, Word *capture, Word input) {
    assert(ctx);
    if (input == UINTPTR_MAX) return 2;
    *out = *capture + input;
    return 0;
}

static uint8_t query(Word ctx, Word *out, Word *capture, Word declarations, Word input) {
    assert(declarations);
    return compute(ctx, out, capture, input);
}

#define WRITE(name, offset) \
    static uint8_t name(Word ctx, Word *out, Word *capture, Word draft, Word indexes, Word call) { \
        assert(draft == 11 && indexes == 12 && call == 13); \
        return compute(ctx, out, capture, offset); \
    }
WRITE(local, 0)
WRITE(serve, 1)
WRITE(resume, 2)
WRITE(trigger, 3)
WRITE(attempt, 4)
WRITE(fenced, 5)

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

static void balanced(Word ctx, Word before) {
    Word *payer = *(Word **)ctx;
    assert(payer[0] == before && !payer[1] && !hirsel_core_causes_take(ctx));
}

int main(void) {
    Word ctx = hirsel_core_context_new(65536);
    hirsel_core_task_bind(ctx);
    Word before = **(Word **)ctx;
    Table t = {.count = 5, .kind = {0, 1, 2, 3, 4}, .capture = {10, 20, 30, 40, 50}};
    t.declarations = (Word)&t;
    Word targets[] = {(Word)compute, (Word)compute, (Word)local, (Word)serve, (Word)resume,
                      (Word)trigger, (Word)attempt, (Word)query, (Word)fenced};
    for (unsigned i = 0; i < 9; i++) t.descriptor[i] = targets[i] - (Word)&t.descriptor[i];
    Word descriptor = (Word)fact - (Word)&descriptor;
    Word table = (Word)&t, code = (Word)&descriptor, out = 777;

    refused(ctx, hirsel_core_adopt_bindings(ctx, &out, table, 0));
    refused(ctx, io(ctx, 128, 0, code).status);
    refused(ctx, hirsel_core_host_io(ctx, 128, table, code, 1, 0).status);
    t.refusal = 1;
    refused(ctx, hirsel_core_adopt_bindings(ctx, &out, table, code));
    t.refusal = 0;
    t.fail_field = 13;
    assert(hirsel_core_adopt_bindings(ctx, &out, table, code) == 3);
    t.fail_field = 0;
    t.kind[4] = 9;
    refused(ctx, io(ctx, 128, table, code).status);
    t.kind[4] = 4;
    t.descriptor[6] = 0;
    refused(ctx, io(ctx, 128, table, code).status);
    t.descriptor[6] = targets[6] - (Word)&t.descriptor[6];
    t.count = UINTPTR_MAX;
    assert(io(ctx, 128, table, code).status == 1);
    Word *cause = (Word *)hirsel_core_causes_take(ctx);
    assert(cause && cause[2] == 0x8000000000000006ULL);
    hirsel_core_causes_drop((Word)cause);
    assert(out == 777);
    balanced(ctx, before);

    t.count = 0;
    Word empty;
    assert(!hirsel_core_adopt_bindings(ctx, &empty, table, code));
    refused(ctx, hirsel_core_runner_compute(ctx, &out, empty, 0, 1));
    t.count = 5;
    Outcome adopted = io(ctx, 128, table, code);
    Word id = adopted.value;
    assert(!adopted.status && (id >> 63) && id != empty && **(Word **)ctx < before);
    hirsel_core_release_bindings(ctx, empty); // Unlink a non-head directory.
    t.capture[0] = 17;
    t.fail_field = 2; // The directory must never re-read facts during dispatch.
    assert(!hirsel_core_runner_compute(ctx, &out, id, 0, 7) && out == 24);
    Word failed[] = {(Word)&out, 0, UINTPTR_MAX};
    assert(io(ctx, 116, id, (Word)failed).status == 2 && out == 24);
    Word args[] = {(Word)&out, 1, 11, 12, 13};
    assert(!io(ctx, 117, id, (Word)args).status && out == 31);
    args[1] = 2;
    for (unsigned i = 0; i < 5; i++) {
        assert(!io(ctx, 118 + i, id, (Word)args).status && out == 30 + i);
    }
    assert(!hirsel_core_runner_transact_resume(ctx, &out, id, 2, 11, 12, 13) && out == 32);
    args[1] = 4;
    assert(!io(ctx, 124, id, (Word)args).status && out == 55);
    args[1] = 3;
    refused(ctx, io(ctx, 123, id, (Word)args).status);
    args[2] = t.declarations;
    assert(!io(ctx, 123, id, (Word)args).status && out == 52);
    refused(ctx, io(ctx, 116, id, (Word)args).status);
    refused(ctx, hirsel_core_runner_compute(ctx, &out, id, 5, 0));
    refused(ctx, hirsel_core_runner_compute(ctx, &out, 1, 0, 0));
    assert(out == 52);

    Word other = hirsel_core_context_new(65536);
    hirsel_core_task_bind(other);
    hirsel_core_release_bindings(ctx, id); // Inactive context.
    refused(other, hirsel_core_runner_compute(other, &out, id, 0, 1));
    hirsel_core_release_bindings(other, id);
    hirsel_core_context_free(other);
    hirsel_core_task_bind(ctx);
    assert(!hirsel_core_runner_compute(ctx, &out, id, 0, 7) && out == 24);
    assert(!io(ctx, 129, id, 0).status);
    hirsel_core_release_bindings(ctx, id);
    balanced(ctx, before);
    t.fail_field = 0;
    Word next;
    assert(!hirsel_core_adopt_bindings(ctx, &next, table, code) && next != id);
    refused(ctx, hirsel_core_runner_compute(ctx, &out, id, 0, 1));
    hirsel_core_release_bindings(ctx, next);
    balanced(ctx, before);
    hirsel_core_context_free(ctx);
    return 0;
}
