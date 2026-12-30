#include <errno.h>
#include <sched.h>
#include <stdatomic.h>
#include <time.h>

extern W hirsel_core_alloc_admitted(W,W,W,W,B), hirsel_core_block_payer(W);
extern void hirsel_core_free(W,W), hirsel_core_refunds_drain(W);
extern void hirsel_core_share(W,bool);
extern W hirsel_core_shared_share(W);
extern B hirsel_core_work_steps(W,W,W,W,W);
typedef struct { bool caught; W site; } StepCatch;
typedef struct { Value input, result; } TaskLayout;
typedef struct { W task, available; B status; } TaskSpawn;
typedef struct { bool transferred; B status; } Transfer;
extern bool hirsel_core_step_enter(W,W,W);
extern bool hirsel_core_step_enter_at(W,W,W,W);
extern void hirsel_core_step_leave(W);
extern W hirsel_core_step_remaining(W);
extern B hirsel_core_step_out(W,W);
extern StepCatch hirsel_core_step_catch(W);
extern void hirsel_core_isolate_leave(W);
extern TaskSpawn hirsel_core_spawn(W,W,W,void *,UnitBody,TaskLayout,W);
extern Transfer hirsel_core_send(W,W,void *,W);
extern Transfer hirsel_core_receive(W,W,void *,W);
typedef struct { W sender, receiver, available; B status; } Channel;
typedef struct { B kind, status; } Receive;
extern Channel hirsel_core_channel_new(W,W,Value,W);
extern Receive hirsel_core_receive_until(W,W,W *,B,W,W,W);
extern void hirsel_core_sender_drop(W);
extern B hirsel_core_receiver_drop(W,W);

static W nanos(void) {
    struct timespec ts;
    assert(!clock_gettime(CLOCK_MONOTONIC,&ts));
    return (W)ts.tv_sec*1000000000+ts.tv_nsec;
}

static void check_room(W ctx, W left) {
    hirsel_core_refunds_drain(ctx);
    Allocation fail = hirsel_core_limit_enter(ctx, left+1);
    assert(!fail.pointer && fail.requested == left+1 && fail.available == left);
}

enum { RETURNS = 4, SLOTS = 255, BLOCKS = SLOTS*3, PRICE = 256 };
struct ReturnBatch { pthread_barrier_t *start; W *slots; int offset; };

static void *return_batch(void *arg) {
    struct ReturnBatch *batch = arg;
    pthread_barrier_wait(batch->start);
    for (int i = batch->offset; i < BLOCKS; i += RETURNS) {
        W *block = (W *)batch->slots[i];
        assert(block[0] == (W)i+1 && block[27] == ~(W)i);
        hirsel_core_free((W)block, PRICE);
    }
    return NULL;
}

static W take_block(W ctx, W stamp) {
    static const B zero[224];
    W p = hirsel_core_alloc(ctx,0,224,32,PRICE,false,0).pointer;
    assert(p && !(p & 31) && !memcmp((void *)p,zero,sizeof zero));
    ((W *)p)[0] = stamp+1;
    ((W *)p)[27] = ~stamp;
    return p;
}

static bool mapped(W address) {
    unsigned char resident;
    if (!mincore((void *)(address & -(W)getpagesize()),1,&resident)) return true;
    assert(errno == ENOMEM);
    return false;
}

static void slab_returns(void) {
    W room = PRICE*(BLOCKS+SLOTS), slots[BLOCKS], extra[SLOTS];
    for (int round = 0; round < 16; ++round) {
        W ctx = hirsel_core_context_new(room);
        hirsel_core_task_bind(ctx);
        assert(hirsel_core_limit_enter(ctx,PRICE*BLOCKS).pointer);
        for (int i = 0; i < BLOCKS; ++i) slots[i] = take_block(ctx,i);
        check_room(ctx,0);
        W payer = hirsel_core_block_payer(slots[0]);
        pthread_barrier_t start;
        pthread_t threads[RETURNS];
        struct ReturnBatch batches[RETURNS];
        assert(!pthread_barrier_init(&start,NULL,RETURNS+1));
        for (int i = 0; i < RETURNS; ++i) {
            batches[i] = (struct ReturnBatch){&start,slots,i};
            assert(!pthread_create(&threads[i],NULL,return_batch,&batches[i]));
        }
        if (round & 1) hirsel_core_limit_exit(ctx);
        pthread_barrier_wait(&start);
        if (!(round & 1)) hirsel_core_limit_exit(ctx);
        for (int i = 0; i < SLOTS; ++i) extra[i] = take_block(ctx,i);
        for (int i = 0; i < SLOTS; ++i) {
            assert(*(W *)extra[i] == (W)i+1);
            hirsel_core_free(extra[i],PRICE);
        }
        for (int i = 0; i < RETURNS; ++i) assert(!pthread_join(threads[i],NULL));
        assert(!pthread_barrier_destroy(&start));
        check_room(ctx,room);
        W last = take_block(ctx,42);
        hirsel_core_context_free(ctx);
        assert(*(W *)last == 43);
        hirsel_core_free(last,PRICE);
        assert(!mapped(last) && !mapped(payer));
    }
}

enum { FANOUT = 64 };
static pthread_barrier_t workers_ready;
static atomic_uint progress[FANOUT];
static W width, batches, turns;
static W first_slab[FANOUT], first_payer[FANOUT];
static bool trace_pages;
static atomic_uint allocated;
static pthread_barrier_t pages_ready;

static B fan_leaf(W ctx, W *out, W *in) {
    W id = *in;
    assert(id < FANOUT && !atomic_fetch_add(&progress[id],1));
    if (id < width) pthread_barrier_wait(&workers_ready);
    W p = take_block(ctx,id);
    if (trace_pages) {
        first_slab[id] = p;
        first_payer[id] = hirsel_core_block_payer(p);
        if (atomic_fetch_add(&allocated,1)+1 == FANOUT)
            pthread_barrier_wait(&pages_ready);
        Channel c = hirsel_core_channel_new(ctx,1,(Value){8,8,8,0},0);
        assert(!c.status && c.sender && c.receiver);
        W item, deadline = nanos()+500000*(1+id%4);
        Receive r = hirsel_core_receive_until(ctx,c.receiver,&item,1,0,deadline,0);
        assert(!r.status && r.kind == 1 && nanos() >= deadline);
        hirsel_core_sender_drop(c.sender);
        assert(!hirsel_core_receiver_drop(ctx,c.receiver));
    }
    for (W i = 1; i <= turns; ++i) {
        assert(!hirsel_core_work_steps(ctx,65536,0,0,0));
        assert(atomic_fetch_add(&progress[id],1) == i);
    }
    assert(*(W *)p == id+1);
    hirsel_core_free(p,PRICE);
    *out = 17*id+3;
    return 0;
}

static W start_unit(W ctx, UnitBody body, W id, W grant) {
    static const Value word = {8,8,8,0};
    Unit unit = {.bridge=body,.input=word,.result=word,.inputs={8},.outputs={8}};
    UnitSpawn spawned = hirsel_core_spawn_unit(ctx,10,grant,&id,&unit,0);
    assert(spawned.task && !spawned.status);
    return spawned.task;
}

static void join_unit(W ctx, W task, W id) {
    W result = 0;
    Join joined = hirsel_core_join(ctx,task,&result,0);
    assert(!joined.status && !joined.kind && !joined.causes && result == 17*id+3);
}

static B fan_parent(W ctx, W *out, W *in) {
    join_unit(ctx,start_unit(ctx,fan_leaf,*in,4096),*in);
    *out = 17*(*in)+3;
    return 0;
}

static B fan_units(W ctx, W cfg, B *out) {
    (void)cfg;
    (void)out;
    W tasks[FANOUT];
    for (W batch = 0; batch < batches; ++batch) {
        for (W i = 0; i < FANOUT; ++i) {
            atomic_store(&progress[i],0);
            tasks[i] = start_unit(ctx,batch & 1 ? fan_parent : fan_leaf,i,8192);
        }
        if (trace_pages) pthread_barrier_wait(&pages_ready);
        for (W i = FANOUT; i > 0; --i) {
            join_unit(ctx,tasks[i-1],i-1);
            assert(atomic_load(&progress[i-1]) == turns+1);
        }
        if (trace_pages) {
            W slabs = 0, payers = 0;
            for (W i = 0; i < FANOUT; ++i) {
                slabs += mapped(first_slab[i]);
                payers += mapped(first_payer[i]);
            }
            assert(slabs == 8 && payers == 32);
            trace_pages = false;
        }
    }
    return 0;
}

static void fanout(W workers, W count, W checkpoints) {
    W tasks[2] = {9,0};
    W input[64] = {1<<24, [5]=1<<9, [7]=(W)tasks, [8]=1, [280/8]=workers};
    width = workers;
    batches = count;
    turns = checkpoints;
    assert(!pthread_barrier_init(&workers_ready,NULL,width));
    assert(!hirsel_core_os_run_with_sources(input,0,0,fan_units));
    assert(!pthread_barrier_destroy(&workers_ready));
}

struct ShareRace { pthread_barrier_t *start; uint64_t *count; };

static void *share_race_worker(void *arg) {
    struct ShareRace *race = arg;
    pthread_barrier_wait(race->start);
    hirsel_core_share((W)race->count, true);
    return NULL;
}

static void share_saturation(void) {
    uint64_t *shared = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    assert(shared != MAP_FAILED);
    for (int mode = 0; mode < 4; ++mode) {
        *shared = mode == 3 ? UINT64_MAX - 1 : UINT64_MAX;
        pid_t child = fork();
        assert(child >= 0);
        if (!child) {
            alarm(10);
            if (mode == 0) hirsel_core_share((W)shared, true);
            else if (mode == 1) hirsel_core_share((W)shared, false);
            else if (mode == 2) (void)hirsel_core_shared_share((W)shared);
            else {
                pthread_barrier_t start;
                pthread_t other;
                struct ShareRace race = {&start, shared};
                assert(!pthread_barrier_init(&start, NULL, 2));
                assert(!pthread_create(&other, NULL, share_race_worker, &race));
                pthread_barrier_wait(&start);
                hirsel_core_share((W)shared, true);
                assert(!pthread_join(other, NULL));
            }
            _exit(0);
        }
        int status = 0;
        assert(waitpid(child, &status, 0) == child);
        assert(WIFEXITED(status) && WEXITSTATUS(status) == 73);
        assert(*shared == UINT64_MAX);
    }
    assert(!munmap(shared, 4096));
}

enum { SHELF_SLABS = 6, SHELF_BLOCKS = SLOTS * SHELF_SLABS, SHELF_EXTRA = SLOTS * 4 };
struct ShelvedSlot { _Atomic W ptr; W stamp; };
static struct ShelvedSlot shelf_wave1[SHELF_BLOCKS];
static struct ShelvedSlot shelf_wave2[SHELF_EXTRA / 2];

static void free_published(struct ShelvedSlot *slot) {
    W p;
    while (!(p = atomic_load_explicit(&slot->ptr, memory_order_acquire))) sched_yield();
    W stamp = slot->stamp;
    W *block = (W *)p;
    assert(block[0] == stamp + 1 && block[27] == ~stamp);
    hirsel_core_free(p, PRICE);
}

static void *shelf_worker(void *arg) {
    int id = (int)(intptr_t)arg;
    // Free all slots of even slabs and the first half of odd slabs concurrently with allocation.
    for (int i = id; i < SHELF_BLOCKS; i += RETURNS) {
        int slab = i / SLOTS, slot = i % SLOTS;
        if ((slab & 1) == 0 || slot < 128) free_published(&shelf_wave1[i]);
    }
    // Drain the remaining slots of odd slabs while the owner reopens and refills slabs.
    for (int i = id; i < SHELF_BLOCKS; i += RETURNS) {
        int slab = i / SLOTS, slot = i % SLOTS;
        if ((slab & 1) != 0 && slot >= 128) free_published(&shelf_wave1[i]);
    }
    for (int i = id; i < SHELF_EXTRA / 2; i += RETURNS) free_published(&shelf_wave2[i]);
    return NULL;
}

static void slab_shelving_stress(void) {
    W room = PRICE * (SHELF_BLOCKS + SHELF_EXTRA + SLOTS);
    W local[SHELF_EXTRA / 2];
    for (int round = 0; round < 8; ++round) {
        for (int i = 0; i < SHELF_BLOCKS; ++i) {
            shelf_wave1[i].stamp = (W)round * 10000 + (W)i;
            atomic_store_explicit(&shelf_wave1[i].ptr, 0, memory_order_relaxed);
        }
        for (int i = 0; i < SHELF_EXTRA / 2; ++i) {
            shelf_wave2[i].stamp = (W)round * 10000 + SHELF_BLOCKS + (W)i;
            atomic_store_explicit(&shelf_wave2[i].ptr, 0, memory_order_relaxed);
        }
        W ctx = hirsel_core_context_new(room);
        hirsel_core_task_bind(ctx);
        pthread_t threads[RETURNS];
        for (int t = 0; t < RETURNS; ++t)
            assert(!pthread_create(&threads[t], NULL, shelf_worker, (void *)(intptr_t)t));
        for (int i = 0; i < SHELF_BLOCKS; ++i) {
            W p = take_block(ctx, shelf_wave1[i].stamp);
            atomic_store_explicit(&shelf_wave1[i].ptr, p, memory_order_release);
        }
        int local_n = 0, remote_n = 0;
        for (int i = 0; i < SHELF_EXTRA; ++i) {
            if (i & 1) {
                W p = take_block(ctx, shelf_wave2[remote_n].stamp);
                atomic_store_explicit(&shelf_wave2[remote_n].ptr, p, memory_order_release);
                remote_n++;
            } else {
                W stamp = (W)round * 10000 + SHELF_BLOCKS + SHELF_EXTRA + (W)local_n;
                local[local_n++] = take_block(ctx, stamp);
            }
        }
        for (int i = 0; i < local_n; ++i) {
            W stamp = (W)round * 10000 + SHELF_BLOCKS + SHELF_EXTRA + (W)i;
            W *block = (W *)local[i];
            assert(block[0] == stamp + 1 && block[27] == ~stamp);
            hirsel_core_free(local[i], PRICE);
        }
        for (int t = 0; t < RETURNS; ++t) assert(!pthread_join(threads[t], NULL));
        check_room(ctx, room);
        W last = take_block(ctx, 99);
        W payer = hirsel_core_block_payer(last);
        hirsel_core_context_free(ctx);
        assert(*(W *)last == 100);
        hirsel_core_free(last, PRICE);
        assert(!mapped(last) && !mapped(payer));
    }
}

static atomic_uint apart_sibling_ran;

static B apart_sibling_task(W ctx, W *out, W *in) {
    (void)ctx;
    (void)in;
    atomic_fetch_add(&apart_sibling_ran, 1);
    *out = 1;
    return 0;
}

static B apart_echo_task(W ctx, W *out, W *in) {
    W rx = in[0], tx = in[1], v = 0;
    Transfer r = hirsel_core_receive(ctx, rx, &v, 0);
    assert(r.transferred && !r.status && v == 123);
    v = 456;
    Transfer s = hirsel_core_send(ctx, tx, &v, 0);
    assert(s.transferred && !s.status);
    hirsel_core_sender_drop(tx);
    assert(!hirsel_core_receiver_drop(ctx, rx));
    *out = 7;
    return 0;
}

static B apart_spend_task(W ctx, W *out, W *in) {
    W rx = in[0];
    if (rx) {
        W v = 0;
        Transfer r = hirsel_core_receive(ctx, rx, &v, 0);
        assert(r.transferred && !r.status);
        assert(!hirsel_core_receiver_drop(ctx, rx));
    }
    assert(!hirsel_core_work_steps(ctx, 100, 0, 0, 81));
    *out = 9;
    return 0;
}

static B apart_unit_body(W ctx, W *out, W *in) {
    (void)in;
    assert(!hirsel_core_work_steps(ctx, 50, 0, 0, 82));
    *out = 11;
    return 0;
}

// One step the way compiled code pays it: from the window, and only below zero from the kernel.
static B pay_one(W ctx, W site) {
    return (int64_t)--((W *)ctx)[2] < 0 && hirsel_core_step_out(ctx, site);
}

static _Atomic B *stop_byte(W ctx) {
    return (_Atomic B *)(ctx + 177);
}

// MEM-30 for a packed run: its windows are short, and a limit still ends at its last step.
static void packed_step_tests(W ctx) {
    static const W limits[] = {65535, 65536, 65537, 200000};
    atomic_store(stop_byte(ctx), 1);
    for (W i = 0; i < 8; i++) {
        W limit = limits[i / 2], outer[6] = {0}, inner[7] = {0};
        assert(hirsel_core_step_enter(ctx, (W)outer, 1 << 20));
        assert(i % 2 ? hirsel_core_step_enter_at(ctx, (W)inner, limit, UINT64_MAX)
                     : hirsel_core_step_enter(ctx, (W)inner, limit));
        for (W paid = 0; paid < limit; paid++) {
            assert(((W *)ctx)[2] <= 65536 && !pay_one(ctx, 90));
        }
        assert(hirsel_core_step_remaining(ctx) == 0 && pay_one(ctx, 91));
        StepCatch sc = hirsel_core_step_catch(ctx);
        assert(sc.caught && sc.site == 91);
        assert(hirsel_core_step_remaining(ctx) == (1 << 20) - (i % 2 ? 0 : limit));
        hirsel_core_step_leave(ctx);
    }
    atomic_store(stop_byte(ctx), 0);
}

// A host's stop ends the run within one window, in cleanup too, and no step limit catches it.
static void packed_stop_tests(void) {
    for (W i = 0; i < 4; i++) {
        W ctx = hirsel_core_context_new(1048576), limit[7] = {0}, small[7] = {0}, slot[7], paid = 0;
        hirsel_core_task_bind(ctx);
        W owned = resource(ctx);
        atomic_store(stop_byte(ctx), 1);
        if (i % 2) hirsel_core_finalizer_begin(ctx, owned, (W)slot);
        assert(hirsel_core_step_enter_at(ctx, (W)limit, 1ULL << 40, UINT64_MAX));
        atomic_store(stop_byte(ctx), 2);
        if (i < 2) {
            while (!pay_one(ctx, 92)) assert(++paid <= 65536);
            assert(hirsel_core_step_remaining(ctx) == (1ULL << 40) - paid);
        } else {
            // Entering a limit refills the window, which must not outrun the stop.
            for (;; hirsel_core_step_leave(ctx)) {
                assert(hirsel_core_step_enter_at(ctx, (W)small, 8, UINT64_MAX));
                if (pay_one(ctx, 92)) break;
                assert(++paid <= 65536);
            }
        }
        assert(!hirsel_core_step_catch(ctx).caught);
        assert(hirsel_core_work_steps(ctx, 1 << 20, 0, 0, 93));
        hirsel_core_context_free(ctx);
    }
}

static B apart_scope_body(W ctx, W cfg, B *out) {
    (void)cfg;
    (void)out;
    static const Value word = {8, 8, 8, 0};
    static const Value pair = {16, 8, 16, 0};
    TaskLayout word_layout = {word, word};
    TaskLayout pair_layout = {pair, word};

    {
        W outer[6] = {0}, apart[7] = {0};
        assert(hirsel_core_step_enter(ctx, (W)outer, 11));
        assert(hirsel_core_step_enter_at(ctx, (W)apart, 158432593792ULL, UINT64_MAX));
        assert(hirsel_core_step_remaining(ctx) == 158432593792ULL);
        assert(!hirsel_core_work_steps(ctx, 100, 0, 0, 40));
        assert(hirsel_core_step_remaining(ctx) == 158432593692ULL);
        hirsel_core_step_leave(ctx);
        assert(hirsel_core_step_remaining(ctx) == 11);
        StepCatch sc = hirsel_core_step_catch(ctx);
        assert(!sc.caught);
    }

    {
        W outer[6] = {0}, apart[7] = {0};
        assert(hirsel_core_step_enter(ctx, (W)outer, 11));
        assert(hirsel_core_step_enter_at(ctx, (W)apart, 5, UINT64_MAX));
        assert(hirsel_core_work_steps(ctx, 6, 0, 0, 41) == 1);
        StepCatch sc = hirsel_core_step_catch(ctx);
        assert(sc.caught && sc.site == 41);
        assert(hirsel_core_step_remaining(ctx) == 11);
        hirsel_core_step_leave(ctx);
    }

    {
        W outer[6] = {0}, apart[7] = {0};
        assert(hirsel_core_step_enter(ctx, (W)outer, 20));
        assert(hirsel_core_step_enter_at(ctx, (W)apart, 3, UINT64_MAX));
        ((W *)ctx)[2] = (W)-1;
        assert(hirsel_core_step_out(ctx, 42) == 1);
        StepCatch sc = hirsel_core_step_catch(ctx);
        assert(sc.caught && sc.site == 42);
        assert(hirsel_core_step_remaining(ctx) == 20);
        hirsel_core_step_leave(ctx);
    }

    {
        W outer[6] = {0}, apart[7] = {0}, inner[6] = {0};
        assert(hirsel_core_step_enter(ctx, (W)outer, 100));
        assert(hirsel_core_step_enter_at(ctx, (W)apart, 0x4000000000000005ULL, UINT64_MAX));
        assert(hirsel_core_step_remaining(ctx) == 0x4000000000000005ULL);
        assert(((int64_t)((W *)ctx)[2]) > 0 && ((W *)ctx)[2] <= 0x4000000000000000ULL);
        ((W *)ctx)[2] = (W)-1;
        assert(hirsel_core_step_out(ctx, 51) == 0);
        assert(hirsel_core_step_remaining(ctx) == 4);
        assert(((W *)ctx)[2] == 4);
        hirsel_core_step_leave(ctx);
        assert(hirsel_core_step_remaining(ctx) == 100);
        hirsel_core_step_leave(ctx);

        assert(hirsel_core_step_enter(ctx, (W)outer, 100));
        assert(hirsel_core_step_enter_at(ctx, (W)apart, UINT64_MAX, UINT64_MAX));
        assert(hirsel_core_step_remaining(ctx) == UINT64_MAX);
        assert(((W *)ctx)[2] == 0x4000000000000000ULL);
        assert(hirsel_core_work_steps(ctx, 0x4000000000000001ULL, 0, 0, 52) == 0);
        assert(hirsel_core_step_remaining(ctx) == UINT64_MAX - 0x4000000000000001ULL);
        assert(((int64_t)((W *)ctx)[2]) > 0 && ((W *)ctx)[2] <= 0x4000000000000000ULL);
        assert(hirsel_core_step_enter(ctx, (W)inner, 0x4000000000000005ULL));
        assert(((int64_t)((W *)ctx)[2]) > 0 && ((W *)ctx)[2] <= 0x4000000000000000ULL);
        hirsel_core_step_leave(ctx);
        hirsel_core_step_leave(ctx);
        assert(hirsel_core_step_remaining(ctx) == 100);
        hirsel_core_step_leave(ctx);
    }

    {
        W outer[6] = {0}, apart1[7] = {0}, apart2[7] = {0}, record[4];
        assert(hirsel_core_step_enter(ctx, (W)outer, 100));
        assert(hirsel_core_step_enter_at(ctx, (W)apart1, 50, UINT64_MAX));
        assert(hirsel_core_isolate_enter(ctx, record).entered);
        hirsel_core_raise_builtin(ctx, 1, 61);
        Caught c = hirsel_core_isolate_catch(ctx);
        assert(!c.status && c.causes && hirsel_core_cause_value(c.causes)[3] == 61);
        hirsel_core_causes_drop(c.causes);
        assert(hirsel_core_step_remaining(ctx) == 50);

        assert(hirsel_core_isolate_enter(ctx, record).entered);
        assert(hirsel_core_step_enter_at(ctx, (W)apart2, 5, UINT64_MAX));
        assert(hirsel_core_work_steps(ctx, 6, 0, 0, 77) == 1);
        hirsel_core_step_leave(ctx);
        c = hirsel_core_isolate_catch(ctx);
        assert(!c.status && c.causes && hirsel_core_cause_value(c.causes)[3] == 77);
        hirsel_core_causes_drop(c.causes);
        assert(hirsel_core_step_remaining(ctx) == 50);

        assert(hirsel_core_isolate_enter(ctx, record).entered);
        assert(hirsel_core_work_steps(ctx, 51, 0, 0, 62) == 1);
        c = hirsel_core_isolate_catch(ctx);
        assert(c.status == 1 && !c.causes);
        StepCatch sc = hirsel_core_step_catch(ctx);
        assert(sc.caught && sc.site == 62);
        assert(hirsel_core_step_remaining(ctx) == 100);
        hirsel_core_step_leave(ctx);
    }

    {
        W outer[6] = {0}, apart[7] = {0};
        atomic_store(&apart_sibling_ran, 0);
        W zero = 0;
        TaskSpawn sib = hirsel_core_spawn(ctx, 10, 65536, &zero, apart_sibling_task, word_layout, 0);
        assert(sib.task && !sib.status);
        Channel req = hirsel_core_channel_new(ctx, 1, word, 0);
        Channel rep = hirsel_core_channel_new(ctx, 1, word, 0);
        assert(!req.status && !rep.status);
        W chans[2] = {req.receiver, rep.sender};
        TaskSpawn echo = hirsel_core_spawn(ctx, 10, 65536, chans, apart_echo_task, pair_layout, 0);
        assert(echo.task && !echo.status);

        assert(hirsel_core_step_enter(ctx, (W)outer, 100000));
        W w_before = ((W *)ctx)[2];
        assert(hirsel_core_step_enter_at(ctx, (W)apart, 200000, UINT64_MAX));
        assert(!hirsel_core_work_steps(ctx, 150000, 0, 0, 70));
        assert(atomic_load(&apart_sibling_ran) == 0);
        W msg = 123, got = 0;
        Transfer s = hirsel_core_send(ctx, req.sender, &msg, 0);
        assert(s.transferred && !s.status);
        Transfer r = hirsel_core_receive(ctx, rep.receiver, &got, 0);
        assert(r.transferred && !r.status && got == 456);
        assert(hirsel_core_step_remaining(ctx) == 50000);
        hirsel_core_step_leave(ctx);
        assert(hirsel_core_step_remaining(ctx) == 100000);
        assert(((W *)ctx)[2] == w_before);
        hirsel_core_step_leave(ctx);

        hirsel_core_sender_drop(req.sender);
        assert(!hirsel_core_receiver_drop(ctx, rep.receiver));
        W res = 0;
        Join j1 = hirsel_core_join(ctx, sib.task, &res, 0);
        assert(!j1.status && !j1.kind && res == 1);
        Join j2 = hirsel_core_join(ctx, echo.task, &res, 0);
        assert(!j2.status && !j2.kind && res == 7);
    }

    {
        W outer[6] = {0}, apart[7] = {0};
        assert(hirsel_core_step_enter(ctx, (W)outer, 1000));
        assert(!hirsel_core_work_steps(ctx, 100, 0, 0, 80));
        W w_before = ((W *)ctx)[2];
        assert(hirsel_core_step_enter_at(ctx, (W)apart, 500, UINT64_MAX));
        W zero = 0;
        TaskSpawn child = hirsel_core_spawn(ctx, 10, 65536, &zero, apart_spend_task, word_layout, 0);
        assert(child.task && !child.status);
        W res = 0;
        Join j = hirsel_core_join(ctx, child.task, &res, 0);
        assert(!j.status && !j.kind && res == 9);
        assert(hirsel_core_step_remaining(ctx) == 400);
        hirsel_core_step_leave(ctx);
        assert(hirsel_core_step_remaining(ctx) == 900);
        assert(((W *)ctx)[2] == w_before);
        hirsel_core_step_leave(ctx);
    }

    {
        W outer[6] = {0}, apart[7] = {0};
        Channel gate = hirsel_core_channel_new(ctx, 1, word, 0);
        assert(!gate.status);
        assert(hirsel_core_step_enter(ctx, (W)outer, 1000));
        W w_before = ((W *)ctx)[2];
        assert(hirsel_core_step_enter_at(ctx, (W)apart, 500, UINT64_MAX));
        TaskSpawn child = hirsel_core_spawn(ctx, 10, 65536, &gate.receiver, apart_spend_task, word_layout, 0);
        assert(child.task && !child.status);
        hirsel_core_step_leave(ctx);
        assert(hirsel_core_step_remaining(ctx) == 1000);
        assert(((W *)ctx)[2] == w_before);
        W go = 1;
        Transfer s = hirsel_core_send(ctx, gate.sender, &go, 0);
        assert(s.transferred && !s.status);
        W res = 0;
        Join j = hirsel_core_join(ctx, child.task, &res, 0);
        assert(!j.status && !j.kind && res == 9);
        assert(hirsel_core_step_remaining(ctx) == 1000);
        hirsel_core_sender_drop(gate.sender);
        hirsel_core_step_leave(ctx);
    }

    {
        W outer[6] = {0}, apart[7] = {0};
        assert(hirsel_core_step_enter(ctx, (W)outer, 1000));
        W w_before = ((W *)ctx)[2];
        assert(hirsel_core_step_enter_at(ctx, (W)apart, 500, UINT64_MAX));
        Unit unit = {.bridge = apart_unit_body, .input = word, .result = word, .inputs = {8}, .outputs = {8}};
        W arg = 1;
        UnitSpawn u = hirsel_core_spawn_unit(ctx, 10, 65536, &arg, &unit, 0);
        assert(u.task && !u.status);
        W res = 0;
        Join j = hirsel_core_join(ctx, u.task, &res, 0);
        assert(!j.status && !j.kind && res == 11);
        assert(hirsel_core_step_remaining(ctx) == 450);
        hirsel_core_step_leave(ctx);
        assert(hirsel_core_step_remaining(ctx) == 1000);
        assert(((W *)ctx)[2] == w_before);
        hirsel_core_step_leave(ctx);
    }

    packed_step_tests(ctx);
    return 0;
}

static void apart_scope_tests(void) {
    W tasks[2] = {9, 0};
    W input[64] = {1 << 24, [5] = 1 << 9, [7] = (W)tasks, [8] = 1, [280 / 8] = 1};
    assert(!hirsel_core_os_run_with_sources(input, 0, 0, apart_scope_body));
    packed_stop_tests();
}

static void concurrency_tests(void) {
    alarm(60);
    apart_scope_tests();
    share_saturation();
    slab_returns();
    slab_shelving_stress();
    for (W n = 1; n <= 8; n *= 2) {
        trace_pages = true;
        atomic_store(&allocated,0);
        assert(!pthread_barrier_init(&pages_ready,NULL,2));
        fanout(n,4,16);
        assert(!pthread_barrier_destroy(&pages_ready));
        for (W i = 0; i < FANOUT; ++i)
            assert(!mapped(first_slab[i]) && !mapped(first_payer[i]));
    }
    alarm(0);
}

static void kernel_bench(void) {
    W ctx = hirsel_core_context_new(4096);
    hirsel_core_task_bind(ctx);
    W start = nanos();
    for (int i = 0; i < 2000000; ++i) {
        W p = hirsel_core_alloc_admitted(ctx,0,64,8,0);
        *(W *)p = i;
        hirsel_core_free(p,0);
    }
    W admitted = nanos();
    for (int i = 0; i < 1000000; ++i) {
        W p = hirsel_core_alloc(ctx,0,64,8,96,false,0).pointer;
        *(W *)p = i;
        hirsel_core_free(p,96);
    }
    W charged = nanos();
    for (int i = 0; i < 20000; ++i) {
        assert(hirsel_core_limit_enter(ctx,256).pointer);
        hirsel_core_limit_exit(ctx);
    }
    W limits = nanos();
    check_room(ctx,4096);
    hirsel_core_context_free(ctx);
    W begin = nanos();
    fanout(8,32,128);
    W end = nanos();
    printf("admitted/s %.0f charged/s %.0f limits/s %.0f fanout/s %.0f\n",
           2e15/(admitted-start),1e15/(charged-admitted),2e13/(limits-charged),
           (32e9*FANOUT)/(end-begin));
}
