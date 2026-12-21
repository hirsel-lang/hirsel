// Independent consumer of the private ABI. No link-time kernel references.
#include <assert.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

typedef uint64_t W;
typedef uint8_t Byte;
typedef struct { W value, fault; } Reply;
typedef Reply (*Slot)();
typedef struct { W task, requested, available; Byte status; } Spawn;
typedef struct { W ptr, requested, available; } Allocation;
typedef struct { Byte kind; W causes; Byte status; } Join;
typedef struct { W kind, causes; } Try;
typedef struct { W number, view, file; } Input;
typedef struct { W size, align, logical, clean; } Layout;
typedef struct {
    Byte (*bridge)(W, W *, Input *);
    W adapter;
    Layout input, result;
    W cross[10];
} Entry;
typedef struct {
    Spawn (*spawn_unit_on)(W, W, W, W, const Input *, const Entry *, W);
    Join (*join)(W, W, W *, W);
    Try (*try_join)(W, W, W *);
    void (*cancel)(W, W);
    Byte (*drop)(W, W);
    Byte (*check_cancel)(W, W);
    uint32_t (*available)(W);
    Allocation (*split)(W, W, uint32_t);
    void (*cores_drop)(W, W);
    void (*raise_builtin)(W, Byte, W);
    W *(*cause_value)(W);
    void (*causes_drop)(W);
} Ops;
typedef Byte (*Root)(W, W, W, Input *, const Ops *);
typedef Byte (*Run)(W, W, Root, Input *);
extern Byte hirsel_core_compute_law(W, W *, Input *);

static Run run;
static const Ops *ops;
static pthread_barrier_t barrier;
static pthread_t owner, workers[2];
static pthread_key_t key;
static atomic_int exits, cancellations;
static int cleaned;

static void retired(void *token) {
    assert(token == &key);
    atomic_fetch_add(&exits, 1);
}

static Byte compute(W ctx, W *dst, Input *src) {
    assert(!pthread_equal(owner, pthread_self()));
    workers[src->number - 10000] = pthread_self();
    assert(!pthread_setspecific(key, &key));
    int rc = pthread_barrier_wait(&barrier);
    assert(!rc || rc == PTHREAD_BARRIER_SERIAL_THREAD);
    return hirsel_core_compute_law(ctx, dst, src);
}

static Byte fail(W ctx, W *dst, Input *src) {
    (void)dst;
    ops->raise_builtin(ctx, 3, src->number);
    return 1;
}

static Byte until_cancel(W ctx, W *dst, Input *src) {
    (void)dst;
    while (!ops->check_cancel(ctx, src->number)) sched_yield();
    atomic_fetch_add(&cancellations, 1);
    return 1;
}

static Byte ready(W ctx, W *dst, Input *src) {
    (void)ctx;
    *dst = src->number;
    return 0;
}

static Byte rest(W ctx, W *dst, Input *src) {
    usleep(src->number);
    *dst = src->number;
    return ops->check_cancel(ctx, 12);
}

static Byte brief(W ctx, W *dst, Input *src) {
    for (volatile W i=0; i<src->number; i++) {}
    *dst = src->number;
    return ops->check_cancel(ctx, 13);
}

static W cpu_ns(void) {
    struct timespec t;
    assert(!clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t));
    return t.tv_sec * 1000000000ull + t.tv_nsec;
}

// Mode 0 joins, 1 cancels then joins, and 2 drops.
static void settle(W ctx, W task, W number, int mode) {
    if (mode == 2) {
        assert(!ops->drop(ctx,task));
        return;
    }
    W x = 0;
    if (mode) ops->cancel(ctx,task);
    Join j = ops->join(ctx,task,&x,14);
    assert(!j.status && (j.kind ? mode && j.kind == 2 : x == number));
    if (j.causes) ops->causes_drop(j.causes);
}

static void waits(W ctx, W tasks, W cores, Input *data, Entry *e) {
    Input arg = *data;
    for (int mode=0; mode<3; mode++) {
        e->bridge = rest;
        arg.number = 200000;
        Spawn s = ops->spawn_unit_on(ctx,tasks,cores,8192,&arg,e,15);
        assert(s.task && !s.status);
        W before = cpu_ns();
        settle(ctx,s.task,arg.number,mode);
        assert(cpu_ns() - before < 20000000);
    }
    // A lost wake leaves the root parked until the alarm.
    e->bridge = brief;
    for (int i=0; i<6000; i++) {
        arg.number = (i * 37 % 64) * 64;
        Spawn s = ops->spawn_unit_on(ctx,tasks,cores,8192,&arg,e,16);
        assert(s.task && !s.status);
        settle(ctx,s.task,arg.number,i%3);
    }
    assert(ops->available(cores) == 2);
}

static bool clean(W ctx, W *value, W *cursor, W *work) {
    (void)ctx; (void)cursor; (void)work;
    assert(pthread_equal(owner, pthread_self()) && *value == 10001);
    cleaned++;
    return true;
}

static Byte count_cores(W ctx, W tasks, W cores, Input *data, const Ops *api) {
    assert(ctx && tasks && api->available(cores) == data->number);
    return 17;
}

static Byte root(W ctx, W tasks, W cores, Input *data, const Ops *api) {
    ops = api;
    assert(pthread_equal(owner, pthread_self()) && tasks && ops->available(cores) == 2);
    assert(run(1048576, 2, root, data) == 103);
    Entry e = {compute, 0, {24,8,24,0}, {8,8,8,0}, {24,0,0,0,0,8}};
    Spawn s = ops->spawn_unit_on(ctx,tasks,cores,1048576,data,&e,1);
    assert(!s.task && !s.status && s.requested == 1048576+296 && s.available < s.requested);
    assert(ops->available(cores) == 2);
    Allocation loan = ops->split(ctx,cores,1);
    assert(loan.ptr && ops->available(cores) == 1);
    Spawn a = ops->spawn_unit_on(ctx,tasks,loan.ptr,8192,data,&e,2);
    assert(a.task && !a.status && !ops->available(loan.ptr));
    ops->cores_drop(ctx,loan.ptr);
    W x = 0, y = 0;
    assert(ops->try_join(ctx,a.task,&x).kind == 3);
    data->number++;
    Spawn b = ops->spawn_unit_on(ctx,tasks,cores,8192,data,&e,3);
    assert(b.task && !b.status && !ops->available(cores));
    s = ops->spawn_unit_on(ctx,tasks,cores,8192,data,&e,4);
    assert(!s.task && !s.status && s.requested == 1 && !s.available);
    Join j = ops->join(ctx,b.task,&y,5);
    assert(!j.kind && !j.status && y == 50015001);
    j = ops->join(ctx,a.task,&x,6);
    assert(!j.kind && !j.status && x == 50005000);
    assert(!pthread_equal(workers[0],workers[1]) && ops->available(cores) == 2);

    for (int cancel=0; cancel<2; cancel++) {
        e.bridge = cancel ? until_cancel : fail;
        s = ops->spawn_unit_on(ctx,tasks,cores,8192,data,&e,7);
        assert(s.task && !s.status);
        if (cancel) ops->cancel(ctx,s.task);
        j = ops->join(ctx,s.task,&x,8);
        assert(!j.status && j.kind == 1+cancel && j.causes && x == 50005000);
        assert(ops->cause_value(j.causes)[3] == data->number);
        ops->causes_drop(j.causes);
    }
    s = ops->spawn_unit_on(ctx,tasks,cores,8192,data,&e,9);
    assert(s.task && !ops->drop(ctx,s.task) && ops->available(cores) == 2);
    waits(ctx,tasks,cores,data,&e);
    e.bridge = until_cancel;
    // Early return with one running task and one unclaimed result.
    assert(ops->spawn_unit_on(ctx,tasks,cores,8192,data,&e,10).task);
    e.bridge = ready;
    e.result.clean = (W)clean;
    assert(ops->spawn_unit_on(ctx,tasks,cores,8192,data,&e,11).task);
    return 42;
}

void launcher_unit_laws(Slot *slots, W cpus, W view, W file) {
    W words[4] = {0}, out[3] = {0};
    memcpy(words,"HIRSEL_UNITS_V01",16);
    W buf[] = {(W)words,32,32}, *p = buf;
    Reply desc = slots[26](out,&p);
    assert(!desc.fault && !out[0] && out[1] == 32 && words[2] == cpus && words[3]);
    run = (Run)words[3];
    Input automatic = {cpus,view,file};
    assert(run(352,0,count_cores,&automatic) == 17);
    assert(cpus >= 2 && !pthread_key_create(&key,retired));
    owner = pthread_self();
    assert(!pthread_barrier_init(&barrier,NULL,2));
    alarm(30);
    for (int i=1;i<=2;i++) {
        Input data = {10000,view,file};
        assert(run(1048576,cpus+1,root,&data) == 103);
        assert(run(351,2,root,&data) == 103);
        assert(run(1048576,2,root,&data) == 42);
        assert(exits == 2*i && cancellations == 3*i && cleaned == i);
    }
    alarm(0);
    assert(!pthread_barrier_destroy(&barrier) && !pthread_key_delete(key));
    puts("two concurrent kernel units, loans, join, failure, cancellation, isolation and teardown passed");
}
