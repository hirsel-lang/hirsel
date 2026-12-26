#include <errno.h>
#include <stdatomic.h>
#include <time.h>

extern W hirsel_core_alloc_admitted(W,W,W,W,B), hirsel_core_block_payer(W);
extern void hirsel_core_free(W,W), hirsel_core_refunds_drain(W);
extern B hirsel_core_work_steps(W,W,W,W,W);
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

static void concurrency_tests(void) {
    alarm(60);
    slab_returns();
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
