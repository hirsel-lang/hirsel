#define _GNU_SOURCE
#include <assert.h>
#include <setjmp.h>
#include <signal.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uint64_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { bool caught; Word site; } Catch;
typedef struct { Word data, length, capacity; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern uint8_t hirsel_core_os_run_without_digest(Word *, Word, Word, Entry);
extern Word hirsel_core_args_len(Word, Word);
extern Word *hirsel_core_args_get(Word, Word, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern bool hirsel_core_direct_yield(Word);
extern void hirsel_core_cancel(Word, Word);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern bool hirsel_core_step_enter(Word, Word, Word);
extern void hirsel_core_step_leave(Word);
extern Catch hirsel_core_step_catch(Word);
extern Word hirsel_core_step_remaining(Word);
extern uint8_t hirsel_core_work_steps(Word, Word, Word, Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern void hirsel_core_free(Word, Word);
extern void hirsel_core_resource_free(Word, Word);
extern void hirsel_core_foreign_cleanup(Word, Word *, Word *, Word);
extern uint8_t hirsel_core_contained_call_v4(Word, const void *, Word, const Word *, Word *, Word *, Word);
extern uint8_t hirsel_core_contained_instantiate_v4(Word, const void *, Word *, Word);
extern uint8_t hirsel_core_contained_drop_v4(Word, const void *, const Word *, Word);
extern Word hirsel_core_contained_own_v4(Word, const void *, const Word *, Word);
extern uint8_t hirsel_core_guest_size(Word, Word, Word *, Word);
extern uint8_t hirsel_core_guest_read(Word, Word, uint32_t, uint32_t, Buffer *, Word);
extern uint8_t hirsel_core_guest_read_into(Word, Word, uint32_t, Buffer *, Word);
extern uint8_t hirsel_core_guest_write(Word, Word, uint32_t, Buffer *, Word);
extern uint8_t hirsel_core_load_u32(Word, Word, uint32_t, uint32_t *, Word);
extern uint8_t hirsel_core_store_u64(Word, Word, uint32_t, uint64_t, Word);

typedef struct Vm {
    uint8_t *memory;
    Word size;
    int64_t fuel;
    Word stack, reserved[4];
    void (*trap)(struct Vm *, Word) __attribute__((noreturn));
    void (*checkpoint)(struct Vm *);
    Word (*memory_grow)(struct Vm *, Word);
    Word (*table_grow)(struct Vm *, Word, Word, Word);
    void (*memory_fill)(struct Vm *, Word, Word, Word);
    void (*memory_copy)(struct Vm *, Word, Word, Word);
    void (*memory_init)(struct Vm *, Word, Word, Word, Word);
    void (*data_drop)(struct Vm *, Word);
    void (*table_fill)(struct Vm *, Word, Word, Word, Word);
    void (*table_copy)(struct Vm *, Word, Word, Word, Word, Word);
    void (*table_init)(struct Vm *, Word, Word, Word, Word, Word);
    void (*elem_drop)(struct Vm *, Word);
    void (*import)(struct Vm *, Word, Word *);
    Word spare[11];
    Word globals[1];
    struct { Word *slots, length; } table[2];
} Vm;
_Static_assert(offsetof(Vm, trap) == 64 && offsetof(Vm, import) == 160 && offsetof(Vm, globals) == 256, "context");

typedef struct {
    Word version, text, text_end, memories, memory_min, memory_max;
    Word globals, global_count, tables, table_count, elements, element_count;
    Word segments, segment_count, exports, export_count, start;
} Image;
typedef struct {
    Word version, struct_size, convention;
    Word artifact, length, area, area_length, imports, import_count;
    Word initialize, initialize_length;
    Word allocator_slot, allocator_base, allocator_start, allocator_end, allocator_alignment, allocator_place, allocator_grow;
} Module;
_Static_assert(sizeof(Module) == 144, "GuestModule size");
_Static_assert(offsetof(Module, version) == 0 && offsetof(Module, struct_size) == 8 && offsetof(Module, convention) == 16, "GuestModule header");
_Static_assert(offsetof(Module, artifact) == 24 && offsetof(Module, area) == 40 && offsetof(Module, imports) == 56 &&
    offsetof(Module, import_count) == 64 && offsetof(Module, initialize) == 72, "GuestModule image");
_Static_assert(offsetof(Module, allocator_slot) == 88 && offsetof(Module, allocator_base) == 96 &&
    offsetof(Module, allocator_place) == 128 && offsetof(Module, allocator_grow) == 136, "GuestModule allocator");
enum { TASK = 1, TASK_CALLBACKS, PER_CALL, PER_CALL_CALLBACKS, OWNED, OWNED_CALLBACKS };
typedef struct { Word module, name, name_length, parameters, types, count, kind; uint8_t result, release, zero[6]; } Call;
_Static_assert(sizeof(Call) == 64 && offsetof(Call, result) == 56 && offsetof(Call, release) == 57, "GuestCall flags");

#define GUEST __attribute__((section("guest"), noinline)) static
#define TRAP_WORD 0xffffffffffffffffUL
extern char __start_guest[], __stop_guest[];

GUEST void burn(Vm *vm, Word units) {
    vm->fuel += (int64_t)units;
    if (vm->fuel >= 0) vm->checkpoint(vm);
}

// Generated code's prologue: a fixed frame charge against the allowance.
GUEST Word descend(Vm *vm, Word depth) {
    if (vm->stack < 4096) vm->trap(vm, 8);
    vm->stack -= 4096;
    Word n = depth ? descend(vm, depth - 1) + 1 : 1;
    vm->stack += 4096;
    return n;
}

enum { RAISE, LOAD, DESCEND, BURN, BURN_TRAP, GROW, BULK, TABLES, OUTSIDE, CALLBACK, COUNT, IMPORT, BUS };
GUEST void act(Vm *vm, Word *words) {
    Word a = words[1], b = words[2];
    switch (words[0]) {
    case RAISE: vm->trap(vm, a);
    case BUS:
        // A mapping beyond EOF faults with SIGBUS inside the guest reservation.
        assert(mmap(vm->memory, vm->size, PROT_READ, MAP_PRIVATE | MAP_FIXED, (int)a, 0) == vm->memory);
        words[0] = *(volatile uint8_t *)vm->memory;
        break;
    case LOAD: words[0] = ((volatile uint8_t *)vm->memory)[a + b]; break;
    case DESCEND: words[0] = descend(vm, a); break;
    case BURN:
        while (a--) burn(vm, 1);
        burn(vm, b);
        break;
    case BURN_TRAP: burn(vm, a); vm->trap(vm, 0);
    case GROW:
        words[0] = vm->memory_grow(vm, a);
        if (b) vm->memory[vm->size - 1] += 1, words[0] = vm->memory[vm->size - 1];
        break;
    case BULK:
        for (Word i = 0; i < 20000; i++) vm->memory[i] = (uint8_t)(i * 7 + (i >> 8));
        vm->memory_copy(vm, 5000, 0, 15000);
        for (Word i = 0; i < 15000; i++) if (vm->memory[5000 + i] != (uint8_t)(i * 7 + (i >> 8))) vm->trap(vm, 0);
        vm->memory_copy(vm, 100, 5000, 15000);
        for (Word i = 0; i < 15000; i++) if (vm->memory[100 + i] != (uint8_t)(i * 7 + (i >> 8))) vm->trap(vm, 0);
        vm->memory_fill(vm, 7, 0x1a5, 3001);
        for (Word i = 7; i < 3008; i++) if (vm->memory[i] != 0xa5) vm->trap(vm, 0);
        if (vm->memory[6] == 0xa5 || vm->memory[3008] == 0xa5) vm->trap(vm, 0);
        vm->memory_init(vm, 1, 64, 1, 2);
        words[0] = vm->memory[64] | (Word)vm->memory[65] << 8;
        vm->data_drop(vm, 1);
        vm->memory_init(vm, 1, vm->size, 0, 0);
        break;
    case TABLES:
        if (vm->table_grow(vm, 1, 77, 3)) vm->trap(vm, 0);
        words[0] = vm->table_grow(vm, 1, 0, 3);
        vm->table_copy(vm, 1, 0, 0, 1, 2);
        if (vm->table[1].slots[0] != 12 || vm->table[1].slots[1] != 13 || vm->table[1].slots[2] != 77) vm->trap(vm, 0);
        vm->table_copy(vm, 1, 1, 1, 0, 2);
        if (vm->table[1].slots[1] != 12 || vm->table[1].slots[2] != 13) vm->trap(vm, 0);
        vm->table_fill(vm, 1, 3, 0, 0);
        break;
    case OUTSIDE:
        if (a == 0) vm->memory_fill(vm, vm->size - 1, 0, 2);
        if (a == 1) vm->memory_copy(vm, 0, vm->size, 1);
        if (a == 2) vm->data_drop(vm, 1), vm->memory_init(vm, 1, 0, 0, 1);
        if (a == 3) vm->table_fill(vm, 0, 4, 9, 1);
        if (a == 4) vm->elem_drop(vm, 1), vm->table_init(vm, 0, 1, 0, 0, 1);
        if (a == 5) vm->table_copy(vm, 0, 0, 0, 3, 2);
        break;
    case CALLBACK: {
        Word lanes[] = {0xffffffff00000005UL, 0xfffffffffffffff9UL, 0x7f800001, 0xfff0000000000001UL};
        burn(vm, a);
        vm->import(vm, 0, lanes);
        words[0] = lanes[0];
        burn(vm, b);
        break;
    }
    case COUNT: words[0] = ++vm->globals[0]; break;
    case IMPORT: {
        Word lanes[] = {b};
        vm->import(vm, a, lanes);
        words[0] = lanes[0];
    }
    }
}

GUEST void started(Vm *vm, Word *words) { (void)words; vm->globals[0] += vm->memory[8]; }
GUEST void initialize(Vm *vm, Word *words) { (void)words; vm->globals[0] *= 10; }
GUEST void area(Vm *vm, Word *words) { words[0] = vm->memory[0] ? 0 : 4096; }

// Exported signature: (u8, i8, i16, i64, f32, f64, view u8, mut f32) -> f64.
GUEST void mixed(Vm *vm, Word *words) {
    static const Word expected[] = {0x85, 0xffffff85, 0xffff8001, 0x8000000000000001UL, 0x7fc00000,
        0x7ff8000000000000UL, 4096, 3, 4104, 2};
    for (unsigned i = 0; i < 10; i++) if (words[i] != expected[i]) vm->trap(vm, 0);
    if (memcmp(vm->memory + 4096, "abc", 3)) vm->trap(vm, 0);
    uint32_t bits[2] = {0xffc12345, 0x3f800000};
    memcpy(vm->memory + 4104, bits, 8);
    words[0] = 0xfff8000000000001UL;
}

GUEST void lengths(Vm *vm, Word *words) { (void)vm; words[0] = words[1] + words[3]; }
GUEST void make(Vm *vm, Word *words) { (void)vm; words[0] &= 0xffffffff; }
GUEST void use(Vm *vm, Word *words) {
    if (words[0] == 666) vm->trap(vm, 0);
    words[0] += words[1];
}
GUEST void release(Vm *vm, Word *words) {
    vm->globals[0] += words[0];
    vm->memory[200] = (uint8_t)words[0];
}

#define NAME(s) (Word)(s), sizeof(s) - 1
#define ROW(s, f) {NAME(s), 0, (Word)(f)}
static const Word exports[][4] = {ROW("act", act), ROW("area", area), ROW("mixed", mixed), ROW("lengths", lengths),
    ROW("make", make), ROW("use", use), ROW("release", release), ROW("_initialize", initialize)};
static const Word globals[] = {1}, tables[][2] = {{4, 4}, {0, 5}};
static const Word items[] = {11, 12, 13};
static const Word elements[][4] = {{0, 0, (Word)items, 3}, {TRAP_WORD, 0, (Word)items, 3}};
static const Word segments[][3] = {{8, (Word)"\5", 1}, {TRAP_WORD, (Word)"xyz", 3}};
static const Word astray[][3] = {{65536, (Word)"\5", 1}};
#define IMAGE(data, n) {1, (Word)__start_guest, (Word)__stop_guest, 1, 1, 2000, (Word)globals, 1, (Word)tables, 2, \
    (Word)elements, 2, (Word)(data), n, (Word)exports, 8, (Word)started}
static const Image image = IMAGE(segments, 2), broken = IMAGE(astray, 1);

static Word state_seen, token_seen, context;
static unsigned callbacks;
static volatile sig_atomic_t faults;
static volatile Word hole = 16;
static Word fetch(Word ctx) { return *(Word *)*(Word *)ctx; }

static bool said(Word ctx, const char *text, Word site) {
    Word *cause = (Word *)hirsel_core_causes_take(ctx);
    bool same = cause && !cause[4] && cause[3] == site && cause[1] == strlen(text) && !memcmp((void *)cause[0], text, cause[1]);
    if (!same && cause) fprintf(stderr, "cause %.*s\n", (int)(cause[2] >> 63 ? 0 : cause[1]), (char *)cause[0]);
    hirsel_core_causes_drop((Word)cause);
    return same;
}

typedef uint8_t Wrapper(Word, Word, Word, Word *, Word *, Word);
static uint8_t reply(Word ctx, Word state, Word token, Word *words, Word *out, Word site) {
    assert(words[0] == 5 && words[1] == 0xfffffffffffffff9UL && words[2] == 0x7fc00000 && words[3] == 0x7ff8000000000000UL);
    assert(!*out && site == 9);
    state_seen = state;
    token_seen = token;
    ++callbacks;
    if (hirsel_core_work_steps(ctx, 0, 0, 1, site)) return 1;
    *out = 0xffffffff00000007UL;
    return 0;
}
static uint8_t request(Word ctx, Word state, Word token, Word *words, Word *out, Word site) {
    (void)ctx, (void)state, (void)token, (void)site;
    assert(*out == TRAP_WORD);
    *out = words[0];
    return 2;
}
static uint8_t memory(Word ctx, Word state, Word token, Word *words, Word *out, Word site) {
    (void)state;
    Word size, before = fetch(ctx);
    uint32_t word;
    Buffer read, source = {(Word)"hello", 5, 5};
    assert(!hirsel_core_guest_size(ctx, token, &size, site) && size == 65536);
    if (words[0] >= 2) {
        Buffer null = {0, 1, 1};
        switch (words[0]) {
        case 2: assert(hirsel_core_guest_write(ctx, token, 0, &null, site) == 1); break;
        case 3: assert(hirsel_core_guest_read_into(ctx, token, 0, NULL, site) == 1); break;
        case 4: assert(hirsel_core_guest_read(ctx, token, 0, 1, NULL, site) == 1); break;
        case 5: assert(hirsel_core_load_u32(ctx, token, 0, NULL, site) == 1); break;
        case 6: assert(hirsel_core_guest_size(ctx, token, NULL, site) == 1); break;
        }
        assert(hirsel_core_guest_size(ctx, token, &size, site) == 1);
        return 0;
    }
    Buffer empty = {0};
    assert(!hirsel_core_guest_write(ctx, token, 65536, &empty, site));
    assert(!hirsel_core_guest_read_into(ctx, token, 65536, &empty, site));
    assert(!hirsel_core_guest_write(ctx, token, 65531, &source, site));
    assert(!hirsel_core_guest_read(ctx, token, 65531, 5, &read, site));
    assert(read.length == 5 && read.capacity == 5 && !memcmp((void *)read.data, "hello", 5) && fetch(ctx) == before - 8);
    hirsel_core_free(read.data, 8);
    assert(!hirsel_core_store_u64(ctx, token, 65528, 0x0807060504030201UL, site));
    assert(!hirsel_core_load_u32(ctx, token, 65532, &word, site) && word == 0x08070605);
    if (words[0]) {
        assert(hirsel_core_load_u32(ctx, token, 65533, &word, site) == 1);
        // The refusal latches: a later valid access fails and records nothing.
        assert(hirsel_core_load_u32(ctx, token, 0, &word, site) == 1 && !((Word *)ctx)[25]);
    }
    *out = 1;
    return 0;
}
static uint8_t again(Word, Word, Word, Word *, Word *, Word);
static uint8_t silent(Word ctx, Word state, Word token, Word *words, Word *out, Word site) {
    (void)ctx, (void)state, (void)token, (void)words, (void)out, (void)site;
    return 1;
}
static const uint8_t lanes[] = {1, 3, 5, 6}, wide[] = {3};
#define IMPORT_ROW(l, n, result, requesting, f) {NAME("env"), NAME("f"), (Word)(l), n, (result) | (requesting) << 8, (Word)(f)}
static const Word imports[][8] = {IMPORT_ROW(lanes, 4, 1, 0, reply), IMPORT_ROW(wide, 1, 0, 1, request),
    IMPORT_ROW(wide, 1, 1, 0, memory), IMPORT_ROW(wide, 1, 1, 0, again), IMPORT_ROW(wide, 1, 1, 0, silent)};
#define MODULE(image, convention) {5, sizeof(Module), convention, (Word)&(image), sizeof(Image), NAME("area"), \
    (Word)imports, 5, NAME("_initialize"), UINT64_MAX, 0, 0, 0, 0, 0, 0}
static const Module task = MODULE(image, TASK), per_call = MODULE(image, PER_CALL), owned = MODULE(image, OWNED), stray = MODULE(broken, OWNED);

static const uint8_t act_types[] = {3, 0, 3, 0, 7, 0};
static const uint8_t mixed_types[] = {1, 0, 4, 0, 5, 0, 7, 0, 8, 0, 9, 0, 10, 1, 11, 8};
static const uint8_t length_types[] = {10, 1, 11, 3}, handle_types[] = {12, 0, 12, 0}, make_types[] = {3, 0};
extern const Call release_call;
static const Word kind[] = {0, 2, (Word)&release_call}, other[] = {0, 2, 0};
static const Word none[8][2], handles[][2] = {{(Word)kind, 0}, {(Word)kind, 0}}, foreign[][2] = {{(Word)other, 0}, {(Word)other, 0}};
#define CALL(module, name, parameters, types, n, kind, result, release) \
    {(Word)&(module), NAME(name), (Word)(parameters), (Word)(types), n, (Word)(kind), result, release, {0}}
static const Call act_task = CALL(task, "act", none, act_types, 3, 0, 2, 0), act_once = CALL(per_call, "act", none, act_types, 3, 0, 2, 0),
    act_owned = CALL(owned, "act", none, act_types, 3, 0, 2, 0), mix = CALL(owned, "mixed", none, mixed_types, 8, 0, 4, 0),
    measure = CALL(task, "lengths", none, length_types, 2, 0, 1, 0), make_call = CALL(owned, "make", none, make_types, 1, kind, 5, 0),
    use_two = CALL(owned, "use", handles, handle_types, 2, 0, 1, 0), use_other = CALL(owned, "use", foreign, handle_types, 2, 0, 1, 0),
    make_once = CALL(per_call, "make", none, make_types, 1, kind, 5, 0);
const Call release_call = CALL(owned, "release", handles, handle_types, 1, 0, 0, 1);

static uint8_t run(Word ctx, const Call *call, const Word *instance, Word *out, Word op, Word a, Word b) {
    Word args[][2] = {{op, 0}, {a, 0}, {b, 0}};
    *out = 0x5a5a;
    return hirsel_core_contained_call_v4(ctx, call, context, instance, args[0], out, 9);
}
static uint8_t again(Word ctx, Word state, Word token, Word *words, Word *out, Word site) {
    (void)state, (void)token, (void)words, (void)site;
    return run(ctx, &act_once, 0, out, COUNT, 0, 0);
}

// A typed stop: status 2 with the packed word and no cause.
static bool stops(Word ctx, Word op, Word a, Word b, Word packed) {
    Word out;
    uint8_t status = run(ctx, &act_once, 0, &out, op, a, b);
    if (status == 2 && out == packed && !((Word *)ctx)[25]) return true;
    fprintf(stderr, "stop %lu %lu: %u %lx\n", (unsigned long)op, (unsigned long)a, status, (unsigned long)out);
    return false;
}

// Steps left of `steps` after the call, or all ones once they ran out.
static Word spend(Word ctx, Word steps, uint8_t expected, Word op, Word a, Word b) {
    Word out;
    Word bound1[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound1, steps));
    uint8_t status = run(ctx, &act_task, 0, &out, op, a, b);
    Word left = hirsel_core_step_remaining(ctx);
    Catch caught = hirsel_core_step_catch(ctx);
    assert(!((Word *)ctx)[25]);
    if (caught.caught) {
        assert(status == 1 && !left && caught.site == 9);
        return TRAP_WORD;
    }
    assert(status == expected);
    return left;
}

static sigjmp_buf outside;
static void prior(int sig) { ++faults; siglongjmp(outside, sig); }

static uint8_t forever(Word ctx, Word *result, Word *input) {
    Word out;
    (void)result;
    *input = 1;
    return run(ctx, &act_task, 0, &out, BURN, TRAP_WORD, 0);
}

static void stop_cases(Word ctx) {
    for (Word tag = 0; tag < 9; tag++) assert(stops(ctx, RAISE, tag, 0, tag));
    assert(stops(ctx, LOAD, 65536, 0, 1) && stops(ctx, LOAD, 0xffffffff, (32 << 20) - 1, 1));
    assert(stops(ctx, OUTSIDE, 0, 0, 1) && stops(ctx, OUTSIDE, 1, 0, 1) && stops(ctx, OUTSIDE, 2, 0, 1));
    assert(stops(ctx, OUTSIDE, 3, 0, 2) && stops(ctx, OUTSIDE, 4, 0, 2) && stops(ctx, OUTSIDE, 5, 0, 2));
    assert(stops(ctx, DESCEND, 256, 0, 8));
    assert(stops(ctx, IMPORT, 1, 9 | 0x80000001UL << 32, 9 | 0x80000001UL << 32) && stops(ctx, IMPORT, 1, 10, 10));
    assert(stops(ctx, IMPORT, 2, 1, 1));
    Word out;
    // One MiB holds exactly 256 frames of 4 KiB.
    assert(!run(ctx, &act_once, 0, &out, DESCEND, 255, 0) && out == 256);
    assert(!run(ctx, &act_once, 0, &out, LOAD, 65535, 0) && !out);
    assert(!run(ctx, &act_once, 0, &out, IMPORT, 2, 0) && out == 1);
    assert(run(ctx, &act_once, 0, &out, IMPORT, 1, 10 | 1UL << 32) == 1 && said(ctx, "invalid contained import request", 9));
    assert(run(ctx, &act_once, 0, &out, IMPORT, 3, 0) == 1 && said(ctx, "contained trap: reentrant guest call", 9));
    assert(run(ctx, &act_once, 0, &out, IMPORT, 4, 0) == 1 && said(ctx, "contained trap: host import failed", 9));
    assert(run(ctx, &act_once, 0, &out, IMPORT, 5, 0) == 1 && said(ctx, "contained trap: host import", 9));
    uint32_t word;
    assert(hirsel_core_load_u32(ctx, token_seen, 0, &word, 4) == 1 && said(ctx, "invalid contained guest memory", 4));
    int sig = sigsetjmp(outside, 1);
    if (!sig) *(volatile int *)hole = 1;
    assert(sig == SIGSEGV && faults == 1);
}

static void refusal_cases(Word ctx) {
    const char *invalid = "invalid contained descriptor";
    Word before = fetch(ctx), key[2] = {23, 42}, out = 0x5a5a;
    Module bad = owned;
    bad.artifact = 0;
    assert(hirsel_core_contained_instantiate_v4(ctx, &bad, key, 9) == 1 && said(ctx, invalid, 9));
    assert(hirsel_core_contained_instantiate_v4(ctx, NULL, key, 9) == 1 && said(ctx, invalid, 9));
    assert(hirsel_core_contained_instantiate_v4(ctx, &owned, NULL, 9) == 1 && said(ctx, invalid, 9));
    assert(hirsel_core_contained_drop_v4(ctx, &owned, NULL, 9) == 1 && said(ctx, invalid, 9));
    assert(!hirsel_core_contained_own_v4(ctx, &owned, NULL, 9) && said(ctx, invalid, 9));
    assert(run(ctx, NULL, NULL, &out, COUNT, 0, 0) == 1 && said(ctx, invalid, 9));
    assert(hirsel_core_contained_call_v4(ctx, &act_once, 0, NULL, NULL, &out, 9) == 1 && said(ctx, invalid, 9));
    assert(key[0] == 23 && key[1] == 42 && out == 0x5a5a && fetch(ctx) == before);

    Call loans = measure;
    loans.module = (Word)&bad;
    Word args[4] = {0};
    for (unsigned i = 0; i < 2; ++i) {
        bad = owned;
        bad.allocator_place = 1;
        if (i) bad.allocator_slot = bad.import_count;
        assert(hirsel_core_contained_instantiate_v4(ctx, &bad, key, 9) == 1 && said(ctx, invalid, 9));
        bad.convention = PER_CALL;
        assert(hirsel_core_contained_call_v4(ctx, &loans, 0, NULL, args, &out, 9) == 1 && said(ctx, invalid, 9));
        assert(key[0] == 23 && key[1] == 42 && out == 0x5a5a && fetch(ctx) == before);
    }
    bad = per_call;
    bad.area = (Word)"gone";
    assert(hirsel_core_contained_call_v4(ctx, &loans, 0, NULL, args, &out, 9) == 1 && said(ctx, invalid, 9));
    // Nothing ran in the guest, so an owned instance stays usable.
    Word live[2];
    bad = owned;
    bad.area = (Word)"gone";
    Call count = act_owned;
    count.module = (Word)&bad;
    assert(!hirsel_core_contained_instantiate_v4(ctx, &bad, live, 9));
    assert(hirsel_core_contained_call_v4(ctx, &loans, 0, live, args, &out, 9) == 1 && said(ctx, invalid, 9) && out == 0x5a5a);
    assert(!run(ctx, &count, live, &out, COUNT, 0, 0));
    assert(!hirsel_core_contained_drop_v4(ctx, &bad, live, 9) && fetch(ctx) == before);
    out = 0x5a5a;
    bad = per_call;
    Word row[8] = {0};
    bad.imports = (Word)row;
    bad.import_count = 1;
    Call callback = act_once;
    callback.module = (Word)&bad;
    assert(run(ctx, &callback, NULL, &out, IMPORT, 0, 0) == 1 && said(ctx, "invalid contained import row", 9));
    for (Word i = 2; i <= 6; ++i) {
        assert(run(ctx, &act_once, NULL, &out, IMPORT, 2, i) == 1 && said(ctx, "invalid contained guest memory", 9));
        assert(out == 0x5a5a && fetch(ctx) == before);
    }
}

// Every entry refuses a descriptor of another layout or convention, and the
// instance made under the valid one stays usable.
static void descriptor_cases(Word ctx) {
    const char *invalid = "invalid contained descriptor";
    const struct { Word version, size, convention; } bad[] = {
        {0, 144, OWNED}, {4, 144, OWNED}, {6, 144, OWNED}, {(Word)&image, 144, OWNED}, {5, 0, OWNED}, {5, 136, OWNED},
        {5, 152, OWNED}, {5, 144, 0}, {5, 144, 7}, {5, 144, OWNED | 256}, {5, 144, OWNED | 1UL << 32}, {5, 144, TRAP_WORD}};
    Word before = fetch(ctx), live[2], key[2] = {23, 42}, out;
    Module module = owned;
    Call call = act_owned;
    call.module = (Word)&module;
    assert(!hirsel_core_contained_instantiate_v4(ctx, &module, live, 9));
    Word held = fetch(ctx);
    for (unsigned i = 0; i < sizeof(bad) / sizeof(bad[0]); ++i) {
        module.version = bad[i].version;
        module.struct_size = bad[i].size;
        module.convention = bad[i].convention;
        assert(hirsel_core_contained_instantiate_v4(ctx, &module, key, 9) == 1 && said(ctx, invalid, 9));
        assert(run(ctx, &call, live, &out, COUNT, 0, 0) == 1 && said(ctx, invalid, 9) && out == 0x5a5a);
        assert(run(ctx, &call, NULL, &out, COUNT, 0, 0) == 1 && said(ctx, invalid, 9) && out == 0x5a5a);
        assert(!hirsel_core_contained_own_v4(ctx, &module, live, 9) && said(ctx, invalid, 9));
        assert(hirsel_core_contained_drop_v4(ctx, &module, live, 9) == 1 && said(ctx, invalid, 9));
        assert(key[0] == 23 && key[1] == 42 && fetch(ctx) == held);
    }
    module = owned;
    for (unsigned i = 0; i < 2; ++i) {
        call.zero[i] = 1;
        assert(run(ctx, &call, live, &out, COUNT, 0, 0) == 1 && said(ctx, invalid, 9) && out == 0x5a5a);
        call.zero[i] = 0;
    }
    assert(!run(ctx, &call, live, &out, COUNT, 0, 0) && out == 61);
    assert(!hirsel_core_contained_drop_v4(ctx, &module, live, 9) && fetch(ctx) == before);
}

static void scalar_cases(Word ctx) {
    Word before = fetch(ctx), args[4] = {0};
    uint8_t scalar[] = {0, 0}, loans[] = {10, 1, 11, 1};
    Call value = CALL(per_call, "make", none, scalar, 1, 0, 1, 0);
    Call lengths = CALL(per_call, "lengths", none, loans, 2, 0, 1, 0);
    for (unsigned field = 0; field < 3; ++field) {
        uint8_t *tag = field ? &loans[2 * field - 1] : scalar;
        for (unsigned n = 0; n <= UINT8_MAX; ++n) {
            *tag = n;
            Word out = 0x5a5a;
            uint8_t status = hirsel_core_contained_call_v4(ctx, field ? &lengths : &value, 0, NULL, args, &out, 9);
            if (n >= 1 && n <= 9) {
                assert(!status && out == 0);
            } else {
                assert(status == 1 && said(ctx, "invalid contained descriptor", 9) && out == 0x5a5a);
            }
            assert(fetch(ctx) == before);
        }
        *tag = 1;
    }
}

static void fault_cleanup(Word ctx) {
    Word before = fetch(ctx), key[2], out;
    FILE *empty = tmpfile();
    assert(empty);
    for (unsigned i = 0; i < 2; ++i) {
        assert(!hirsel_core_contained_instantiate_v4(ctx, &owned, key, 9));
        assert(run(ctx, &act_owned, key, &out, i ? BUS : LOAD, i ? fileno(empty) : 65536, 0) == 2);
        assert(out == 1 && !((Word *)ctx)[25] && fetch(ctx) == before);
        assert(!hirsel_core_contained_drop_v4(ctx, &owned, key, 9) && fetch(ctx) == before);
        assert(run(ctx, &act_owned, key, &out, COUNT, 0, 0) == 1 && said(ctx, "foreign instance discarded", 9));
        assert(!run(ctx, &act_once, NULL, &out, COUNT, 0, 0) && out == 61 && fetch(ctx) == before);
    }
    assert(!fclose(empty));
}

static void fuel_cases(Word ctx) {
    // Steps are ceil(units / 16), however the units arrive.
    assert(spend(ctx, 9, 0, BURN, 0, 0) == 9 && spend(ctx, 9, 0, BURN, 1, 0) == 8);
    assert(spend(ctx, 9, 0, BURN, 16, 0) == 8 && spend(ctx, 9, 0, BURN, 17, 0) == 7);
    assert(spend(ctx, 9, 0, BURN, 144, 0) == 0 && spend(ctx, 9, 0, BURN, 145, 0) == TRAP_WORD);
    assert(spend(ctx, 2500, 0, BURN, 40000, 0) == 0 && spend(ctx, 2500, 0, BURN, 40001, 0) == TRAP_WORD);
    assert(spend(ctx, 6250, 0, BURN, 0, 100000) == 0 && spend(ctx, 6250, 0, BURN, 0, 100001) == TRAP_WORD);
    // Seven units, the dispatch and the body's step leave two steps. The
    // nine units left of the first step are free.
    assert(spend(ctx, 5, 0, CALLBACK, 7, 9) == 2 && spend(ctx, 5, 0, CALLBACK, 7, 10) == 1);
    assert(spend(ctx, 5, 0, CALLBACK, 7, 41) == 0 && spend(ctx, 5, 0, CALLBACK, 7, 42) == TRAP_WORD);
    assert(spend(ctx, 1, 0, CALLBACK, 0, 0) == TRAP_WORD && spend(ctx, 2, 0, CALLBACK, 0, 0) == 0);
    // A trap adds 16,384 units once, is clamped to what is left, and loses
    // to exhaustion. A stop raised by a callback adds nothing.
    assert(spend(ctx, 2000, 2, BURN_TRAP, 7, 0) == 975 && spend(ctx, 1000, 2, BURN_TRAP, 7, 0) == 0);
    assert(spend(ctx, 1, 2, BURN_TRAP, 16, 0) == 0 && spend(ctx, 1, 2, BURN_TRAP, 17, 0) == TRAP_WORD);
    assert(spend(ctx, 2000, 2, LOAD, 65536, 0) == 976);
    assert(spend(ctx, 2000, 2, IMPORT, 1, 10) == 1999);
}

static void memory_cases(Word ctx) {
    Word out, key[2], start = fetch(ctx);
    assert(!hirsel_core_contained_instantiate_v4(ctx, &owned, key, 9) && fetch(ctx) == start - 65536 - 32);
    // The start function adds the active segment's byte to the global and
    // `_initialize` multiplies by ten.
    assert(!run(ctx, &act_owned, key, &out, COUNT, 0, 0) && out == 61);
    assert(!run(ctx, &act_owned, key, &out, COUNT, 0, 0) && out == 62);
    Word held = fetch(ctx);
    assert(!run(ctx, &act_owned, key, &out, GROW, 2000, 0) && out == 0xffffffff && fetch(ctx) == held);
    assert(!run(ctx, &act_owned, key, &out, GROW, 0, 0) && out == 1);
    assert(hirsel_core_limit_enter(ctx, 100000).ptr);
    assert(!run(ctx, &act_owned, key, &out, GROW, 2, 0) && out == 0xffffffff && fetch(ctx) == 100000);
    assert(!run(ctx, &act_owned, key, &out, GROW, 1, 1) && out == 1 && fetch(ctx) == 100000 - 65536);
    hirsel_core_limit_exit(ctx);
    assert(fetch(ctx) == held - 65536);
    assert(!run(ctx, &act_owned, key, &out, BULK, 0, 0) && out == ('y' | 'z' << 8));
    assert(!run(ctx, &act_owned, key, &out, TABLES, 0, 0) && out == 0xffffffff && fetch(ctx) == held - 65536 - 24);
    assert(!hirsel_core_contained_drop_v4(ctx, &owned, key, 9) && fetch(ctx) == start);
    assert(run(ctx, &act_owned, key, &out, COUNT, 0, 0) == 1 && said(ctx, "foreign instance discarded", 9));
    // A recycled reservation starts out zero.
    assert(!run(ctx, &act_once, 0, &out, GROW, 1, 1) && out == 1 && fetch(ctx) == start);
    assert(!run(ctx, &act_once, 0, &out, COUNT, 0, 0) && out == 61 && !run(ctx, &act_once, 0, &out, COUNT, 0, 0) && out == 61);
    assert(hirsel_core_limit_enter(ctx, 1000).ptr);
    assert(run(ctx, &act_once, 0, &out, COUNT, 0, 0) == 1 && out == 0x5a5a);
    Word *cause = (Word *)hirsel_core_causes_take(ctx);
    assert(cause[0] == 65568 && cause[1] == 1000 && cause[2] == 0x8000000000000006UL && cause[3] == 9);
    hirsel_core_causes_drop((Word)cause);
    hirsel_core_limit_exit(ctx);
    assert(hirsel_core_contained_instantiate_v4(ctx, &stray, key, 9) == 2 && key[0] == 1 && fetch(ctx) == start);
    assert(hirsel_core_contained_instantiate_v4(ctx, &task, key, 9) == 1 && said(ctx, "contained instance mode mismatch", 9));

    fflush(0);
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        struct rlimit limit = {1 << 20, 1 << 20};
        if (setrlimit(RLIMIT_DATA, &limit)) _exit(1);
        if (mmap(0, 64 << 20, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0) != MAP_FAILED) _exit(77);
        run(ctx, &act_once, 0, &out, GROW, 1000, 0);
        _exit(1);
    }
    int status;
    assert(waitpid(child, &status, 0) == child && WIFEXITED(status));
    if (WEXITSTATUS(status) == 77) puts("contained: RLIMIT_DATA is not enforced here, HostMemory not run");
    else assert(WEXITSTATUS(status) == 102);
}

static void loan_cases(Word ctx) {
    static uint8_t big[20000];
    Word out, key[2], blocked[2];
    uint32_t floats[2] = {0x7f800001, 0};
    Word args[][2] = {{0x85, 0}, {0x85, 0}, {0x8001, 0}, {0x8000000000000001UL, 0}, {0xffc00001, 0}, {0xfff0000000000001UL, 0},
        {(Word)"abc", 3}, {(Word)floats, 2}};
    assert(!hirsel_core_contained_instantiate_v4(ctx, &owned, key, 9));
    assert(!hirsel_core_contained_call_v4(ctx, &mix, 0, key, args[0], &out, 9) && out == 0x7ff8000000000000UL);
    assert(floats[0] == 0x7fc00000 && floats[1] == 0x3f800000);
    args[6][1] = 70000;
    assert(hirsel_core_contained_call_v4(ctx, &mix, 0, key, args[0], &out, 9) == 1 && said(ctx, "contained loan area out of bounds", 9));
    args[6][1] = 0xfffffff8;
    assert(hirsel_core_contained_call_v4(ctx, &mix, 0, key, args[0], &out, 9) == 1 && said(ctx, "contained loans exceed linear memory", 9));
    args[6][1] = 3;
    assert(!hirsel_core_contained_call_v4(ctx, &mix, 0, key, args[0], &out, 9));
    // An owned call without a key reads it from the generated frame. The
    // instance stays usable after a loan-area refusal, as args are not state.
    Word framed_args[8 * 2 + 1 + 5 + 1] = {0};
    memcpy(framed_args, args, sizeof(args));
    framed_args[8 * 2 + 1 + 5] = (Word)key;
    framed_args[6 * 2 + 1] = 70000;
    assert(hirsel_core_contained_call_v4(ctx, &mix, 0, NULL, framed_args, &out, 9) == 1 && said(ctx, "contained loan area out of bounds", 9));
    assert(!run(ctx, &act_owned, key, &out, COUNT, 0, 0) && out == 61);
    framed_args[6 * 2 + 1] = 3;
    floats[0] = 0x7f800001;
    floats[1] = 0;
    assert(!hirsel_core_contained_call_v4(ctx, &mix, 0, NULL, framed_args, &out, 9) && out == 0x7ff8000000000000UL);
    assert(floats[0] == 0x7fc00000 && floats[1] == 0x3f800000);
    // With a callback state the same refusal discards the instance.
    args[6][1] = 70000;
    assert(hirsel_core_contained_call_v4(ctx, &mix, 1, key, args[0], &out, 9) == 1 && said(ctx, "contained loan area out of bounds", 9));
    assert(run(ctx, &act_owned, key, blocked, COUNT, 0, 0) == 1 && said(ctx, "foreign instance discarded", 9));
    // 20,000 bytes are two granules in, and two more back when exclusive.
    Word sizes[][2] = {{(Word)big, 20000}, {(Word)big, 5000}};
    Word bound2[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound2, 100));
    assert(!hirsel_core_contained_call_v4(ctx, &measure, 0, 0, sizes[0], &out, 9) && out == 25000 && hirsel_core_step_remaining(ctx) == 94);
    hirsel_core_step_leave(ctx);
}

static void handle_cases(Word ctx) {
    Word out, key[2], twin[2], first, second, path[] = {0, 0};
    Word args[2][2] = {{100, 0}};
    assert(!hirsel_core_contained_instantiate_v4(ctx, &owned, key, 9) && !hirsel_core_contained_instantiate_v4(ctx, &owned, twin, 9));
    assert(key[0] != twin[0]);
    assert(!hirsel_core_contained_call_v4(ctx, &make_call, 0, key, args[0], &first, 9) && first);
    out = 0x5a5a;
    assert(hirsel_core_contained_call_v4(ctx, &make_call, 0, key, args[0], &out, 9) == 1 && out == 0x5a5a && said(ctx, "foreign pointer already held", 9));
    assert(!hirsel_core_contained_call_v4(ctx, &make_call, 0, twin, args[0], &out, 9) && out != first);
    Word cousin = out;
    args[0][0] = 0;
    assert(!hirsel_core_contained_call_v4(ctx, &make_call, 0, key, args[0], &out, 9) && !out);
    args[0][0] = 50;
    assert(!hirsel_core_contained_call_v4(ctx, &make_call, 0, key, args[0], &second, 9) && second != first);
    struct { const Call *call; Word a, b; const char *text; } refusals[] = {
        {&use_two, first, first, "foreign handle in use"}, {&use_two, first, 999, "foreign handle released"},
        {&use_other, first, second, "foreign handle of another kind"}, {&use_two, first, cousin, "foreign handle of another instance"}};
    for (unsigned i = 0; i < 4; i++) {
        Word pair[][2] = {{refusals[i].a, 0}, {refusals[i].b, 0}};
        assert(hirsel_core_contained_call_v4(ctx, refusals[i].call, 0, key, pair[0], &out, 9) == 1 && said(ctx, refusals[i].text, 9));
    }
    Word pair[][2] = {{first, 0}, {second, 0}};
    assert(!hirsel_core_contained_call_v4(ctx, &use_two, 0, key, pair[0], &out, 9) && out == 150);
    Word third;
    args[0][0] = 25;
    assert(!hirsel_core_contained_call_v4(ctx, &make_call, 0, key, args[0], &third, 9));
    const Word params[][2] = {{(Word)kind, 0}, {0, 0}, {(Word)kind, 0}, {(Word)kind, 0}};
    const uint8_t types[] = {12, 0, 3, 0, 12, 0, 12, 0};
    const Call release_many = CALL(owned, "release", params, types, 4, 0, 0, 1);
    Word many[][2] = {{first, 0}, {0, 0}, {second, 0}, {third, 0}};
    assert(!hirsel_core_contained_call_v4(ctx, &release_many, 0, key, many[0], &out, 9));
    assert(hirsel_core_contained_call_v4(ctx, &use_two, 0, key, pair[0], &out, 9) == 1 && said(ctx, "foreign handle released", 9));
    assert(!hirsel_core_contained_call_v4(ctx, &use_two, 0, key, many[2], &out, 9) && out == 75);
    assert(!hirsel_core_contained_call_v4(ctx, &release_call, 0, key, many[3], &out, 9));
    hirsel_core_foreign_cleanup(ctx, &second, path, 2);
    assert(!run(ctx, &act_owned, key, &out, COUNT, 0, 0) && out == 60 + 100 + 25 + 50 + 1);
    // The released pointer can be held again. A trap then orphans it.
    args[0][0] = 666;
    assert(!hirsel_core_contained_call_v4(ctx, &make_call, 0, key, args[0], &first, 9));
    args[0][0] = 100;
    assert(!hirsel_core_contained_call_v4(ctx, &make_call, 0, key, args[0], &second, 9));
    pair[0][0] = first, pair[1][0] = second;
    assert(hirsel_core_contained_call_v4(ctx, &use_two, 0, key, pair[0], &out, 9) == 2 && !out);
    assert(hirsel_core_contained_call_v4(ctx, &use_two, 0, twin, pair[0], &out, 9) == 1 && said(ctx, "foreign instance discarded", 9));
    hirsel_core_foreign_cleanup(ctx, &first, path, 2);
    assert(hirsel_core_contained_call_v4(ctx, &use_two, 0, twin, pair[0], &out, 9) == 1 && said(ctx, "foreign handle released", 9));
    assert(hirsel_core_contained_call_v4(ctx, &make_once, 0, 0, args[0], &out, 9) == 1 && said(ctx, "contained handle requires an owned instance", 9));
    Word start = fetch(ctx), resource = hirsel_core_contained_own_v4(ctx, &owned, twin, 9);
    assert(((Word *)resource)[0] == twin[0] && ((Word *)resource)[1] == twin[1]);
    hirsel_core_resource_free(resource, 16);
    assert(hirsel_core_limit_enter(ctx, 8).ptr);
    assert(!hirsel_core_contained_own_v4(ctx, &owned, twin, 9) && ((Word *)ctx)[25]);
    hirsel_core_causes_drop(hirsel_core_causes_take(ctx));
    hirsel_core_limit_exit(ctx);
    assert(fetch(ctx) == start + 65536 + 32);
}

static uint8_t exercise(Word ctx, Word config, Word out) {
    (void)config, (void)out;
    context = 0x1234;
    struct sigaction action = {.sa_handler = prior};
    assert(!sigaction(SIGSEGV, &action, 0) && !sigaction(SIGBUS, &action, 0));
    fuel_cases(ctx);
    assert(callbacks == 6 && state_seen == 0x1234);
    stop_cases(ctx);
    refusal_cases(ctx);
    descriptor_cases(ctx);
    scalar_cases(ctx);
    fault_cleanup(ctx);
    memory_cases(ctx);
    loan_cases(ctx);
    handle_cases(ctx);

    // Checkpoints let the parent run and observe cancellation.
    Value word = {8, 8, 8, 0};
    Word input = 0, result;
    Spawn child = hirsel_core_spawn(ctx, 10, 1 << 20, &input, forever, (Layout){word, word}, 0);
    assert(child.task && !child.status);
    for (unsigned i = 0; i < 4; i++) assert(hirsel_core_direct_yield(ctx));
    hirsel_core_cancel(ctx, child.task);
    Join join = hirsel_core_join(ctx, child.task, &result, 72);
    assert(!join.status && join.kind == 2 && ((Word *)join.causes)[3] == 9);
    hirsel_core_causes_drop(join.causes);
    Word value;
    assert(!run(ctx, &act_task, 0, &value, COUNT, 0, 0));
    return 0;
}

// 64 KiB holds exactly 16 frames of 4 KiB.
static uint8_t small_stack(Word ctx, Word config, Word out) {
    (void)config, (void)out;
    Word depth;
    assert(!run(ctx, &act_once, 0, &depth, DESCEND, 15, 0) && depth == 16);
    assert(stops(ctx, DESCEND, 16, 0, 8));
    Word *arg = hirsel_core_args_get(ctx, 0, 0);
    assert(hirsel_core_args_len(ctx, 0) == 1 && arg[1] == 5 && !memcmp((void *)arg[0], "input", 5));
    return 0;
}

static uint8_t unreachable(Word ctx, Word config, Word out) {
    (void)ctx, (void)config, (void)out;
    abort();
}

static void settings(void) {
    const char set[] = "--hirsel-set=host.foreign.wasm_stack=65536";
    const char over[] = "--hirsel-set=host.foreign.wasm_stack=1048577";
    Word argv[] = {(Word)set, sizeof set - 1, (Word)"input", 5};
    Word input[40] = {64 << 20, (Word)argv, 2};
    assert(!hirsel_core_os_run(input, 0, small_stack));
    assert(!hirsel_core_os_run_without_digest(input, 0, 0, small_stack));
    argv[0] = (Word)over;
    argv[1] = sizeof over - 1;
    assert(hirsel_core_os_run_without_digest(input, 0, 0, unreachable) == 103);
}

int main(void) {
    Word input[40] = {64 << 20};
    assert(!hirsel_core_os_run(input, 0, exercise));
    settings();
    puts("contained: ok");
    return 0;
}
