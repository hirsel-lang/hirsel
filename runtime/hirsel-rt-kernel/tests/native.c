#define _GNU_SOURCE
#include <sys/wait.h>
#include <unistd.h>
#ifdef __aarch64__
static inline unsigned long fp_state(void) {
    unsigned long v;
    __asm__ volatile ("mrs %0, fpcr" : "=r"(v));
    return v;
}
static inline void set_fp(unsigned long v) {
    __asm__ volatile ("msr fpcr, %0" :: "r"(v));
}
#define FP_DEFAULT 0
#define FP_DOWN (2UL << 22)
#define FP_ZERO (3UL << 22)
#else
#include <xmmintrin.h>
#define fp_state _mm_getcsr
#define set_fp _mm_setcsr
#define FP_DEFAULT 0x1f80
#define FP_DOWN 0x3f80
#define FP_ZERO 0x7f80
#endif
#include "hirsel_core_rt.h"
#include <assert.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

typedef HirselCoreContext Context;
typedef HirselCoreValueLayout Layout;
typedef struct { uint64_t bytes; void *rows; uint64_t count, at, len; } Cross;
typedef struct { HirselCoreTaskBody bridge; uintptr_t adapter; HirselCoreTaskLayout layout; Cross x, r; } Entry;
extern HirselCoreSpawnUnit hirsel_core_spawn_unit(Context *, uint64_t, uint64_t, void *, const Entry *, uint64_t);
extern uint8_t hirsel_core_check_cancel(Context *, uint64_t);
extern HirselCoreCores *hirsel_core_test_cores_root_new(uint32_t);
extern void hirsel_core_test_cores_root_drop(HirselCoreCores *);
extern HirselCoreSharedNew hirsel_core_held_new(Context *, const void *, const void *, uint64_t, const Layout *);
extern bool hirsel_core_held_take(void *, const void *, void *);
extern HirselCoreChannelNew hirsel_core_conn_new(Context *, uint64_t, uint64_t, const Cross *, uint64_t, uint64_t);
extern uint16_t hirsel_core_conn_send(Context *, void *, void *, uint64_t, bool);
extern HirselCoreResize hirsel_core_conn_receive(Context *, void *, void *, uint64_t, bool);
extern void hirsel_core_client_drop(Context *, void *);
extern uint8_t hirsel_core_inbox_drop(Context *, void *);
extern const uint8_t hirsel_core_logical_source_table_v1;
static const Layout word = {8, 8, 8, NULL};
static const Cross flat = {.bytes = 8};
static uint64_t room(Context *ctx) { return **(uint64_t **)ctx; }
extern uint64_t hirsel_core_test_sweep_begin(uint64_t, uint64_t);
extern uint64_t hirsel_core_test_sweep_end(void);
extern bool hirsel_core_test_probe_admission(Context *, uint64_t);
static void sweep(Context *ctx) {
    uint64_t before = room(ctx);
    assert(hirsel_core_test_sweep_begin(2, 0) == before);
    assert(hirsel_core_test_probe_admission(ctx, before + 1));
    assert(hirsel_core_test_probe_admission(ctx, 32));
    assert(!hirsel_core_alloc(ctx, NULL, 16, 8, 16, false, 0).pointer);
    assert(hirsel_core_test_probe_admission(ctx, 32));
    assert(hirsel_core_test_sweep_end() == 1 && room(ctx) == before);
}
static void compact(Context *ctx) {
    uint64_t before = room(ctx);
    HirselCoreRegion *region = NULL;
    uint8_t input[] = {2,0, 7,0, 1,0,'a', 2,0,'b','c'};
    uint64_t src[8] = {(uintptr_t)input, sizeof input, 0, 2};
    const uint64_t plan[] = {0, 3, 3, 3, 1, 1};
    const uint8_t *table = (const uint8_t *)plan;
    uint64_t out[4], clone[4], cursor = 0;
    assert(!hirsel_core_locator_element(ctx, out, src, 1, table, sizeof plan, 1));
    assert(out[0] == (uintptr_t)(input+7) && out[1] == 4 && !out[2] && out[3] == 2);
    assert(!hirsel_core_clone_locator(ctx, clone, &region, out, table+8, sizeof plan-8, 2));
    assert(clone[0] != out[0] && clone[1] == 4 && !memcmp((void *)clone[0], input+7, 4));
    assert(!hirsel_core_locator_step(ctx, out, src, &cursor, table, sizeof plan, 3) && cursor == 3);
    assert(!hirsel_core_locator_step(ctx, out, src, &cursor, table, sizeof plan, 4) && cursor == 7);
    assert(!hirsel_core_sequence_offsets(ctx, src+4, &region, src, table+8, sizeof plan-8, 5));
    assert(!hirsel_core_seq_index_element(ctx, out, src, 1, table, sizeof plan, 6));
    assert(out[0] == (uintptr_t)(input+7) && out[1] == 4);
    uint64_t projection[] = {32,32,32,72, 0,0,0,7,0, 3,3,3,1,1};
    assert(!hirsel_core_locator_field(ctx, out, src, (uint8_t *)projection, sizeof projection, 7));
    assert(out[0] == (uintptr_t)(input+7) && out[1] == 4);
    assert(hirsel_core_isolate_enter(ctx).entered);
    input[7] = 8;
    assert(hirsel_core_locator_element(ctx, out, src, 1, table, sizeof plan, 8));
    HirselCoreIsolateCatch caught = hirsel_core_isolate_catch(ctx);
    assert(!caught.status && hirsel_core_cause_value(caught.causes)->site == 8);
    hirsel_core_causes_drop(caught.causes);
    hirsel_core_region_close(region);
    assert(room(ctx) == before);
}
static uint64_t now(void) {
    struct timespec ts;
    assert(!clock_gettime(CLOCK_MONOTONIC, &ts));
    return ts.tv_sec * UINT64_C(1000000000) + ts.tv_nsec;
}
static void allocation(Context *ctx) {
    uint64_t before = room(ctx);
    void *blocks[1024];
    for (size_t round = 0; round < 64; ++round) {
        for (size_t i = 0; i < 1024; ++i) {
            uint64_t n = 1 + i % 223;
            blocks[i] = hirsel_core_alloc(ctx, NULL, n, 16, n, false, 0).pointer;
            assert(blocks[i] && !((uintptr_t)blocks[i] & 15));
            memset(blocks[i], i, n);
        }
        for (size_t i = 0; i < 1024; ++i) {
            assert(((uint8_t *)blocks[i])[i % 223] == (uint8_t)i);
            hirsel_core_free_value(ctx, blocks[i], 1 + i % 223);
        }
        assert(room(ctx) == before);
    }
    assert(hirsel_core_limit_enter(ctx, 4096).pointer);
    HirselCoreAllocation a = hirsel_core_alloc(ctx, NULL, 4000, 4096, 4000, false, 0);
    assert(a.pointer && !((uintptr_t)a.pointer & 4095));
    HirselCoreAllocation b = hirsel_core_alloc(ctx, NULL, 128, 8, 128, false, 0);
    assert(!b.pointer && b.capacity.requested == 128 && b.capacity.available == 96);
    hirsel_core_limit_exit(ctx);
    assert(room(ctx) == before - 4000);
    hirsel_core_free(a.pointer, 4000);
    assert(room(ctx) == before);
    HirselCoreRegion *region = NULL;
    assert(hirsel_core_region_slot_alloc(ctx, &region, 9, 8, 16, false).pointer);
    assert(hirsel_core_limit_enter(ctx, 64).pointer);
    assert(hirsel_core_region_alloc(ctx, region, 17, 16, 24, false).pointer);
    hirsel_core_limit_exit(ctx);
    hirsel_core_region_lower_charge(region, 0, 16, 8);
    assert(room(ctx) == before - 32);
    hirsel_core_region_close(region);
    assert(room(ctx) == before);
}
static void causes(Context *ctx) {
    uint64_t before = room(ctx);
    assert(hirsel_core_isolate_enter(ctx).entered);
    hirsel_core_raise_capacity(ctx, 112, 256, 64);
    HirselCoreIsolateCatch r = hirsel_core_isolate_catch(ctx);
    assert(!r.status && r.causes && !hirsel_core_cause_next(r.causes));
    const HirselCoreCause *c = hirsel_core_cause_value(r.causes);
    assert(hirsel_core_cause_kind(c) == 6 && c->site == 112 && c->message.len == 64);
    hirsel_core_causes_drop(r.causes);
    uint64_t bounds[2][6];
    assert(hirsel_core_step_enter(ctx, bounds[0], 200000));
    assert(hirsel_core_step_enter(ctx, bounds[1], 130000));
    HirselWorkCursor work;
    assert(!hirsel_core_work_begin(ctx, &work, 100000, 0, 1, 21));
    // One fixed step leaves 65,535 bulk steps in the first turn.
    assert(work.end == 65535 && !hirsel_core_work_next(ctx, &work, 0));
    assert(work.end == 100000 && hirsel_core_step_remaining(ctx) == 29999);
    assert(!hirsel_core_work_next(ctx, &work, 0));
    assert(hirsel_core_work_steps(ctx, 30000, 0, 0, 22) == 1);
    HirselStepCatch caught = hirsel_core_step_catch(ctx);
    assert(caught.caught && caught.site == 22 && hirsel_core_step_remaining(ctx) == 99999);
    hirsel_core_step_leave(ctx);
    assert(room(ctx) == before);
}
static bool release(Context *ctx, void *p, uint64_t *cursor, HirselCoreWorklist *w) {
    (void)cursor; (void)w;
    hirsel_core_shared_release(ctx, *(void **)p);
    return true;
}
static void *node(Context *ctx, uint64_t x) {
    void *p = hirsel_core_shared_new(ctx, &x, &flat, 48).node;
    assert(p && ((uint64_t *)p)[1] == x);
    return p;
}
static void cells(Context *ctx) {
    uint64_t before = room(ctx), value = 42, result = 0;
    HirselCorePostedNew r = hirsel_core_posted_new(ctx, node(ctx, 55));
    HirselCorePostedSnapshot old = hirsel_core_posted_read(r.reader);
    assert(old.version == 1 && !hirsel_core_posted_read_if_newer(r.reader, 1).node);
    assert(hirsel_core_posted_publish(ctx, r.publisher, node(ctx, 66)) == 2);
    hirsel_core_posted_publisher_drop(ctx, r.publisher);
    HirselCorePostedSnapshot cur = hirsel_core_posted_read_if_newer(r.reader, 1);
    hirsel_core_posted_reader_drop(ctx, r.reader);
    assert(cur.version == 2 && ((uint64_t *)cur.node)[1] == 66 && ((uint64_t *)old.node)[1] == 55);
    hirsel_core_shared_release(ctx, cur.node);
    hirsel_core_shared_release(ctx, old.node);
    HirselCoreLatest *latest = hirsel_core_latest_new(ctx, node(ctx, 77), release).latest;
    void *held = hirsel_core_latest_read(latest);
    hirsel_core_latest_publish(ctx, latest, node(ctx, 99));
    hirsel_core_latest_drop(ctx, latest);
    assert(((uint64_t *)held)[1] == 77);
    hirsel_core_shared_release(ctx, held);
    uint8_t witness[32] = {0};
    held = hirsel_core_held_new(ctx, &value, witness, 8, &word).node;
    witness[31] = 1;
    assert(!hirsel_core_held_take(held, witness, &result) && result == 0);
    witness[31] = 0;
    assert(hirsel_core_held_take(held, witness, &result) && result == 42);
    assert(room(ctx) == before);
}
static void messages(Context *ctx) {
    uint64_t before = room(ctx), x = 33, out = 0;
    HirselCoreChannelNew ch = hirsel_core_channel_new(ctx, 1, word, 0);
    assert(ch.sender && !ch.status && room(ctx) == before - 72);
    assert(hirsel_core_try_send(ch.sender, &x) == 0 && hirsel_core_try_send(ch.sender, &x) == 1);
    assert(hirsel_core_try_receive(ch.receiver, &out) == 0 && out == 33);
    uint64_t deadline = now() + 2000000;
    HirselCoreReceiveUntil r = hirsel_core_receive_until(ctx, ch.receiver, &out, 1, 0, deadline, 1);
    assert(!r.status && r.kind == 1 && now() >= deadline);
    hirsel_core_sender_drop(ch.sender);
    assert(hirsel_core_try_receive(ch.receiver, &out) == 2);
    assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
    ch = hirsel_core_conn_new(ctx, 1, 16, &flat, 8, 4);
    assert(ch.sender && room(ctx) == before - 88);
    assert(hirsel_core_conn_send(ctx, ch.sender, &x, 0, false) == 0);
    assert(hirsel_core_conn_send(ctx, ch.sender, &x, 0, false) == 2);
    out = 0;
    assert(hirsel_core_conn_receive(ctx, ch.receiver, &out, 0, false).admitted == 0 && out == x);
    hirsel_core_client_drop(ctx, ch.sender);
    assert(!hirsel_core_inbox_drop(ctx, ch.receiver) && room(ctx) == before);
}
extern void hirsel_core_test_step_observe(Context *, bool, uint64_t);
extern uint64_t hirsel_core_test_step_report(Context *, uint64_t *);
static uint8_t metered(Context *ctx, void *dst, void *src) {
    *(uint64_t *)dst = hirsel_core_step_remaining(ctx);
    return hirsel_core_work_steps(ctx, *(uint64_t *)src, 0, 0, 85);
}
static void grants(Context *ctx) {
    uint64_t before = room(ctx), arg = 7, out = 0, slots[2][6], refusal;
    Entry entry = {metered, 0, {word, word}, flat, flat};
    assert(hirsel_core_step_enter(ctx, slots[0], 100));
    HirselCoreSpawnUnit u = hirsel_core_spawn_unit(ctx, 1, 0, &arg, &entry, 0);
    assert(u.task && hirsel_core_step_remaining(ctx) == 50);
    assert(!hirsel_core_join(ctx, u.task, &out, 0).kind && out == 50);
    assert(hirsel_core_step_remaining(ctx) == 93);
    HirselCoreSpawn t = hirsel_core_spawn(ctx, 1, 0, &arg, metered, entry.layout, 0);
    assert(t.task && !hirsel_core_join(ctx, t.task, &out, 0).kind && out == 93);
    assert(hirsel_core_step_remaining(ctx) == 86);
    assert(hirsel_core_step_enter(ctx, slots[1], 40));
    u = hirsel_core_spawn_unit(ctx, 1, 0, &arg, &entry, 0);
    assert(u.task && hirsel_core_step_remaining(ctx) == 20);
    hirsel_core_step_leave(ctx);
    assert(hirsel_core_step_remaining(ctx) == 46);
    assert(!hirsel_core_join(ctx, u.task, &out, 0).kind && out == 20);
    assert(hirsel_core_step_remaining(ctx) == 79);
    assert(hirsel_core_step_enter(ctx, slots[1], 0));
    u = hirsel_core_spawn_unit(ctx, 1, 0, &arg, &entry, 0);
    assert(u.task);
    hirsel_core_step_leave(ctx);
    HirselCoreJoin j = hirsel_core_join(ctx, u.task, &out, 0);
    assert(j.kind == 1 && hirsel_core_cause_kind(hirsel_core_cause_value(j.causes)) == 7);
    assert(hirsel_core_cause_value(j.causes)->site == 85);
    hirsel_core_causes_drop(j.causes);
    assert(hirsel_core_step_remaining(ctx) == 79);
    hirsel_core_step_leave(ctx);
    hirsel_core_test_step_observe(ctx, true, 10);
    assert(hirsel_core_step_enter(ctx, slots[0], 100));
    assert(!hirsel_core_work_steps(ctx, 7, 0, 0, 86));
    assert(hirsel_core_work_steps(ctx, 4, 0, 0, 87));
    assert(hirsel_core_step_catch(ctx).caught);
    assert(hirsel_core_test_step_report(ctx, &refusal) == 7 && refusal == 87);
    assert(room(ctx) == before);
}
static pthread_barrier_t barrier;
static uint8_t worker(Context *ctx, void *dst, void *src) {
    assert(room(ctx) == 8192);
    uint64_t stack = (uintptr_t)&stack;
    assert(stack > ((uintptr_t *)ctx)[3] && stack - ((uintptr_t *)ctx)[3] < 7864320);
    assert(*(uint64_t *)src == 37);
    pthread_barrier_wait(&barrier);
    *(uintptr_t *)dst = (uintptr_t)pthread_self();
    return 0;
}
static uint8_t cancelled(Context *ctx, void *dst, void *src) {
    (void)dst; (void)src;
    return hirsel_core_check_cancel(ctx, 99);
}
static atomic_int fiber_ran;
static uint8_t fiber(Context *ctx, void *dst, void *src) {
    (void)ctx; (void)dst; (void)src;
    atomic_store(&fiber_ran, 1);
    return 0;
}
static uint8_t after_fiber(Context *ctx, void *dst, void *src) {
    (void)ctx; (void)src;
    while (!atomic_load(&fiber_ran)) usleep(100);
    *(uint64_t *)dst = 1;
    return 0;
}
// The unit cannot finish until the waiting root has run its own fiber.
static void queued_fiber(Context *ctx) {
    uint64_t arg = 0, out = 0;
    Entry entry = {after_fiber, 0, {word, word}, flat, flat};
    atomic_store(&fiber_ran, 0);
    HirselCoreSpawnUnit u = hirsel_core_spawn_unit(ctx, 1, 8192, &arg, &entry, 0);
    HirselCoreSpawn s = hirsel_core_spawn(ctx, 1, 16, &arg, fiber, entry.layout, 0);
    assert(u.task && s.task);
    assert(!hirsel_core_join(ctx, u.task, &out, 0).kind && out == 1);
    assert(!hirsel_core_join(ctx, s.task, &out, 0).kind);
}
static void tasks(Context *ctx) {
    uint64_t before = room(ctx), arg = 37, a = 0, b = 0;
    Entry entry = {worker, 0, {word, word}, flat, flat};
    HirselCoreSpawn s = hirsel_core_spawn(ctx, 0, 16, &arg, cancelled, entry.layout, 1);
    assert(s.task && !s.status && hirsel_core_try_join(ctx, s.task, &a).kind == 3);
    assert(hirsel_core_widen(ctx, s.task, 32).admitted);
    hirsel_core_cancel(ctx, s.task);
    HirselCoreJoin j = hirsel_core_join(ctx, s.task, &a, 2);
    assert(j.kind == 2 && hirsel_core_cause_value(j.causes)->site == 99);
    hirsel_core_causes_drop(j.causes);
    assert(!pthread_barrier_init(&barrier, NULL, 2));
    HirselCoreCores *root = hirsel_core_test_cores_root_new(1);
    HirselCoreCores *loan = hirsel_core_cores_split(ctx, root, 1).cores;
    assert(loan && !hirsel_core_cores_available(root));
    HirselCoreSpawnUnit u = hirsel_core_spawn_unit_on(ctx, 1, loan, 8192, &arg, &entry, 0);
    assert(u.task && !hirsel_core_cores_available(loan));
    hirsel_core_cores_drop(ctx, loan);
    HirselCoreSpawnUnit v = hirsel_core_spawn_unit(ctx, 1, 8192, &arg, &entry, 0);
    assert(v.task && !hirsel_core_join(ctx, u.task, &a, 0).kind);
    assert(!hirsel_core_join(ctx, v.task, &b, 0).kind && a && b && a != b);
    assert(hirsel_core_cores_available(root) == 1);
    hirsel_core_test_cores_root_drop(root);
    pthread_barrier_destroy(&barrier);
    queued_fiber(ctx);
    assert(room(ctx) == before);
}
extern void *hirsel_core_code_bind(const void *);
extern void *hirsel_core_code_share(void *);
extern void hirsel_core_code_drop(void *);
extern void hirsel_core_code_identity(void *, uint64_t *);
extern uint8_t hirsel_core_code_revision(void *, uint64_t *);
static void descriptors(void) {
    uint64_t d[] = {0, 3, 32, 0x636261, 2, 0x4544}, view[3];
    assert(!hirsel_core_code_bind(NULL));
    void *h = hirsel_core_code_bind(d);
    assert((uintptr_t)h == ((uintptr_t)d | 1) && hirsel_core_code_share(h) == h);
    hirsel_core_code_identity(h, view);
    assert(view[0] == (uintptr_t)(d+3) && view[1] == 3 && !view[2]);
    assert(hirsel_core_code_revision(h, view));
    assert(view[0] == (uintptr_t)(d+5) && view[1] == 2 && !view[2]);
    d[4] = 0;
    assert(!hirsel_core_code_revision(h, view));
    hirsel_core_code_drop(h);
    hirsel_core_code_drop(h);
}
typedef uint64_t (*Thunk)(uint64_t *);
typedef struct { Thunk release; bool waits; uint32_t interface; void *contained; } Kind;
typedef struct { const Kind *kind; bool dir; } Parameter;
typedef struct {
    Thunk thunk; const Parameter *params; uint64_t count; const Kind *kind;
    uint8_t tag; bool waits, release; uint32_t interface;
} Call;
extern uint64_t hirsel_core_foreign_stack(Thunk, uint64_t *, uint8_t);
extern uint8_t hirsel_core_foreign_wait(Context *, Thunk, uint64_t *, uint8_t, uint64_t *, uint64_t);
extern uint8_t hirsel_core_foreign_call(Context *, const Call *, uint64_t *, uint64_t *, uint64_t);
extern void hirsel_core_foreign_cleanup(Context *, const void *, const uint64_t *, size_t);
static uint64_t dirty(uint64_t *a) {
    uintptr_t here = (uintptr_t)&a;
    assert((here > a[1] ? here-a[1] : a[1]-here) > (1 << 20));
    assert(fp_state() == FP_DEFAULT);
    set_fp(FP_ZERO);
    return a[0];
}
static uint64_t make_handle(uint64_t *a) { return a[0]; }
static uint64_t borrow_handle(uint64_t *a) { return a[1] + 1; }
static uint64_t releases;
static uint64_t drop_handle(uint64_t *a) { releases = releases * 10 + a[1]; return 0; }
static const Kind kind = {.release=drop_handle, .waits=true};
static uint64_t foreign_after_fiber(uint64_t *a) {
    while (!atomic_load(&fiber_ran)) usleep(100);
    return a[0];
}
static uint64_t foreign_sleep(uint64_t *a) { usleep(200000); return a[0]; }
static void foreign_waits(Context *ctx) {
    uint64_t arg = 9, out = 0;
    atomic_store(&fiber_ran, 0);
    HirselCoreSpawn s = hirsel_core_spawn(ctx, 1, 16, &arg, fiber, (HirselCoreTaskLayout){word, word}, 0);
    assert(s.task && !hirsel_core_foreign_wait(ctx, foreign_after_fiber, &arg, 0, &out, 1) && out == 9);
    assert(!hirsel_core_join(ctx, s.task, &out, 0).kind);
    struct timespec a, b;
    assert(!clock_gettime(CLOCK_THREAD_CPUTIME_ID, &a));
    assert(!hirsel_core_foreign_wait(ctx, foreign_sleep, &arg, 0, &out, 1) && out == 9);
    assert(!clock_gettime(CLOCK_THREAD_CPUTIME_ID, &b));
    assert((b.tv_sec-a.tv_sec)*1000000000ll + b.tv_nsec-a.tv_nsec < 20000000);
}
static void foreign(Context *ctx) {
    uint64_t args[] = {0xff800001, (uintptr_t)&args}, out = 0;
    set_fp(FP_DOWN);
    assert(hirsel_core_foreign_stack(dirty, args, 1) == 0x7fc00000 && fp_state() == FP_DEFAULT);
    args[0] = 0x7ff0000000000001;
    assert(!hirsel_core_foreign_wait(ctx, dirty, args, 2, &out, 1) && out == 0x7ff8000000000000);
    Parameter scalar = {0}, owner = {.kind=&kind};
    Call make = {.thunk=make_handle, .params=&scalar, .count=1, .kind=&kind};
    Call use = {.thunk=borrow_handle, .params=&owner, .count=1, .waits=true};
    uint64_t payload[4] = {0};
    for (uint64_t i = 0; i < 4; i++) {
        args[0] = i+5;
        assert(!hirsel_core_foreign_call(ctx,&make,args,&payload[i],2));
        assert(payload[i] == i+1);
    }
    assert(hirsel_core_isolate_enter(ctx).entered);
    assert(hirsel_core_foreign_call(ctx,&make,args,&out,3) && out == 0x7ff8000000000000);
    HirselCoreIsolateCatch caught = hirsel_core_isolate_catch(ctx);
    const HirselCoreCause *c = hirsel_core_cause_value(caught.causes);
    assert(c->site == 3 && c->message.len == 28 && !memcmp(c->message.data,"foreign pointer already held",28));
    hirsel_core_causes_drop(caught.causes);
    args[0] = payload[1];
    assert(!hirsel_core_foreign_call(ctx,&use,args,&out,4) && out == 7);
    Call drop = {.thunk=drop_handle,.params=&owner,.count=1,.release=true};
    assert(!hirsel_core_foreign_call(ctx,&drop,args,&out,5) && releases == 6);
    uint64_t paths[] = {0,0, 16,1, 0,1,1,UINT64_MAX,0,0,0, 24,1, 0,1,0,UINT64_MAX,0,0,0};
    hirsel_core_foreign_cleanup(ctx,payload,paths,sizeof paths / sizeof *paths);
    assert(releases == 675);
    foreign_waits(ctx);
}
static uint8_t zero_steps(Context *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)cfg;
    uint64_t slot[6], arg = 1, dst = 0;
    assert(hirsel_core_step_enter(ctx, slot, 0));
    assert(hirsel_core_work_steps(ctx, 1, 0, 0, 68));
    HirselStepCatch caught = hirsel_core_step_catch(ctx);
    assert(caught.caught && caught.site == 68);
    assert(hirsel_core_step_enter(ctx, slot, 1));
    assert(!hirsel_core_work_steps(ctx, 1, 0, 0, 69));
    Entry e = {metered, 0, {word, word}, flat, flat};
    HirselCoreSpawnUnit u = hirsel_core_spawn_unit(ctx, 1, 0, &arg, &e, 69);
    assert(u.task);
    hirsel_core_step_leave(ctx);
    HirselCoreJoin j = hirsel_core_join(ctx, u.task, &dst, 69);
    assert(j.kind == 1 && hirsel_core_cause_kind(hirsel_core_cause_value(j.causes)) == 7);
    assert(hirsel_core_cause_value(j.causes)->site == 85);
    hirsel_core_causes_drop(j.causes);
    out->kind = 2;
    out->exit = 69;
    return 0;
}

static void expect_exit(int code) {
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        if (code == 73) {
            uint64_t count = UINT64_MAX;
            hirsel_core_shared_share(&count);
            _exit(74);
        }
        HirselCoreProcessConfig cfg = {.root_limit = 65536};
        _exit(hirsel_core_run(&cfg, zero_steps));
    }
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == code);
    printf("%s exit %d\n", code == 73 ? "overflow" : "zero steps", code);
}

extern void *hirsel_core_reserve_new(Context *);
extern HirselCoreIsolateEnter hirsel_core_reserve_refill(Context *, void *);
extern void hirsel_core_reserve_drop(Context *, void *);

static void containment(Context *ctx) {
    uint64_t slots[2][6], before = room(ctx);
    void *reserve = hirsel_core_reserve_new(ctx);
    assert(!hirsel_core_contain_enter(ctx, slots[0], 2, (uintptr_t)reserve, 8, 0).layers);
    assert(hirsel_core_reserve_refill(ctx, reserve).entered);
    assert(hirsel_core_contain_enter(ctx, slots[0], 2, (uintptr_t)reserve, 8, 0).layers == 2);
    hirsel_core_contain_leave(ctx, 0x42);
    hirsel_core_reserve_drop(ctx, reserve);
    assert(room(ctx) == before);
    assert(hirsel_core_contain_enter(ctx, slots[0], 0, 256, 8, 1).layers == 2);
    HirselCoreEntered r = hirsel_core_contain_enter(ctx, slots[1], 1, 257, 4, 2);
    assert(r.layers == 1 && r.room == 256 && hirsel_core_step_remaining(ctx) == 4);
    hirsel_core_contain_leave(ctx, 2);
    assert(hirsel_core_step_remaining(ctx) == 8);
    r = hirsel_core_contain_enter(ctx, slots[1], 0, 128, 9, 3);
    assert(r.layers == 1 && !r.room && room(ctx) == 128);
    hirsel_core_contain_leave(ctx, 1);
    assert(room(ctx) == 256 && hirsel_core_step_remaining(ctx) == 8);
    assert(hirsel_core_isolate_enter(ctx).entered);
    hirsel_core_contain_leave(ctx, 0x123);
    assert(room(ctx) == before && hirsel_core_step_remaining(ctx) == UINT64_MAX);
}

void kernel_tests(void) {
    expect_exit(73);
    expect_exit(69);
    assert(hirsel_core_logical_source_table_v1 == 255);
    Context *ctx = hirsel_core_context_new(1 << 20);
    hirsel_core_task_bind(ctx);
    assert(hirsel_core_task_start(ctx).pointer);
    containment(ctx);
    allocation(ctx);
    sweep(ctx);
    causes(ctx);
    compact(ctx);
    cells(ctx);
    messages(ctx);
    tasks(ctx);
    grants(ctx);
    descriptors();
    foreign(ctx);
    hirsel_core_context_free(ctx);
    assert(releases == 6758);
    puts("kernel ABI passed");
}
