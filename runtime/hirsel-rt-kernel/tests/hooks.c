#define _GNU_SOURCE
#include <assert.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uintptr_t W;
typedef uint8_t B;
typedef uint32_t U;
typedef struct { W readers, stacks, frames; } Backing;
typedef B (*Body)(W, W, B *);
extern B hirsel_core_os_run_with_sources(W *, W, W, Body);
extern W hirsel_core_code_bind(W), hirsel_core_code_slot_new(W);
extern bool hirsel_core_code_install(const void *);
extern B hirsel_core_code_load(W,W,W,W,B,W*,W*,W);
extern void hirsel_core_code_slot_drop(W), hirsel_core_code_drop(W);
extern B hirsel_core_code_activate(W,W,W,W*);
extern W hirsel_core_code_dispatch_begin(W,W*);
extern void hirsel_core_code_dispatch_end(W), hirsel_core_code_identity(W,W*);
extern W hirsel_core_ready_arm(W,bool,bool);
extern bool hirsel_core_ready_take(W,W,bool), hirsel_core_test_hold(B);
extern void hirsel_core_ready(W);
extern Backing hirsel_core_test_ready_wait_backing(void);
extern bool hirsel_core_instance_attach(W,const void *);
extern void hirsel_core_instance_drop(W,W,W);
extern bool hirsel_core_observers_install(const void *);
extern void hirsel_core_prof_mark(W,W,W,W,W,W,W), hirsel_core_prof_link(W,W,W,W);
extern void hirsel_core_prof_unit_state(W,W,W,W), hirsel_core_prof_count(W,W,W,W);
extern void hirsel_core_telemetry_add(U,W), hirsel_core_telemetry_emit(U,W,W);
extern void hirsel_core_telemetry_open(W), hirsel_core_telemetry_close(W,U,W,W);
extern W hirsel_core_telemetry_cell(W,W,W), hirsel_core_telemetry_drain(W,W,W,W);
extern void hirsel_core_law_timing_init(void), hirsel_core_observe_charge(void);
extern W hirsel_core_peak_charge(void);
extern const char *hirsel_core_memory_report(W*);
extern void hirsel_core_memory_checkpoint(const char*,W);
extern void hirsel_core_limit_exit(W);
extern W hirsel_core_context_new(W);
extern void hirsel_core_context_free(W), hirsel_core_task_bind(W);
extern bool hirsel_core_serving_admit(W,W,const W *,const void *,W,W);
extern W hirsel_core_front_session(W,W), hirsel_core_lifecycle_session(W,W), hirsel_core_startup_scratch(W,W);
typedef struct { W pointer, requested, available; } Allocation;
extern Allocation hirsel_core_limit_enter(W,W);
extern Allocation hirsel_core_alloc(W,W,W,W,W,bool,B);

static W image[2], refs;
static W bind_code(W d) { return d | 1; }
static W retain(W code) { assert(code == (W)image && refs); ++refs; return code; }
static void release(W code) { assert(code == (W)image && refs); --refs; }
static bool admitted(W pool) { return pool == 7 || pool == 8; }
static bool belongs(W pool,W code) { return pool == 7 && code == (W)image; }
static W target(void) { return 73; }
static B load(W pool,W key,W id,W sig,B waits,W out,W word,W data) {
    assert(pool == 7 && key && id && sig && waits && word && data);
    if (*(B*)sig != 42) return 3;
    image[0] = (W)target - (W)image;
    image[1] = id;
    *(W*)out = (W)image;
    refs++;
    return 0;
}
static void slots(void) {
    static const W provider[] = {(W)bind_code,(W)load,(W)retain,(W)release,(W)admitted,(W)belongs};
    W slot, other, code = 123, word = 91, token = 0, ver = 10, bytes[4], desc[4] = {0,2,0,0x6261};
    B key[32] = {1}, sig[32] = {0};
#define LOAD(pool) hirsel_core_code_load(pool,(W)key,(W)desc,(W)sig,1,&code,&word,(W)bytes)
    assert(LOAD(7) == 10 && !hirsel_core_code_slot_new(7));
    assert(hirsel_core_code_install(provider) && !hirsel_core_code_install(provider));
    assert(LOAD(9) == 1 && LOAD(7) == 3 && code == 123 && !refs);
    sig[0] = 42;
    assert(!LOAD(7) && refs == 1);
    hirsel_core_code_identity(code,bytes);
    assert(bytes[1] == 2 && !memcmp((void*)bytes[0],"ab",2));
    slot = hirsel_core_code_slot_new(7);
    other = hirsel_core_code_slot_new(8);
    assert(slot && other && !hirsel_core_code_slot_new(9));
    assert(!hirsel_core_code_dispatch_begin(slot,&token) && !token);
    assert(hirsel_core_code_activate(other,0,code,&ver) == 1 && ver == 10);
    assert(!hirsel_core_code_activate(slot,0,code,&ver) && ver == 1 && refs == 2);
    assert(hirsel_core_code_activate(slot,0,code,&ver) == 2 && ver == 1 && refs == 2);
    W entry = hirsel_core_code_dispatch_begin(slot,&token);
    assert(entry == (W)target && refs == 3);
    hirsel_core_code_drop(code);
    assert(!hirsel_core_code_activate(slot,1,hirsel_core_code_bind((W)desc),&ver) && ver == 2);
    hirsel_core_code_slot_drop(other);
    hirsel_core_code_slot_drop(slot);
    assert(refs == 1 && ((W (*)(void))entry)() == 73);
    hirsel_core_code_dispatch_end(token);
    assert(!refs);
}

static W delivered, ended, n, counter, span, marks;
static B logbuf[16];
static void emit(U name,W p,W len,W time) {
    assert(name == 4 && time && len <= sizeof logbuf - n);
    memcpy(logbuf+n,(void*)p,len);
    n += len;
}
static void start(W id,W time) { assert(time); span = id; }
static void finish(W id,U name,W p,W len,W time) {
    assert(id == span);
    span = 0;
    emit(name,p,len,time);
}
static void add(U id,W value) { assert(id == 2); counter += value; }
static W drain(W region,W at,W p,W cap) {
    if (region || at || cap < n) return 0;
    W len = n;
    memcpy((void*)p,logbuf,n);
    n = 0;
    return len;
}
static W cell(W region,W at,W id) { return !region && !at && id == 2 ? counter : 0; }
static void mark(W a,W b,W c,W d,W e,W f,W g) {
    assert(a==1 && b==2 && c==3 && d==4 && e==5 && f==6 && g==7);
    marks = 1;
}
static void link_event(W a,W b,W c,W d) { assert(a==2 && b==3 && c==4 && d==5); marks |= 2; }
static void state(W a,W b,W c,W d) { assert(a==3 && b==4 && c==5 && d==6); marks |= 4; }
static void count(W a,W b,W c,W d) { assert(a==4 && b==5 && c==6 && d==7); marks |= 8; }
static void observe(void) {
    static const W sink[] = {(W)emit,(W)start,(W)finish,(W)add,(W)drain,(W)cell,(W)mark,(W)link_event,(W)state,(W)count};
    B dst[5] = {0};
    assert(!hirsel_core_telemetry_cell(0,0,2));
    assert(hirsel_core_telemetry_cell(UINT64_MAX,0,1));
    assert(hirsel_core_observers_install(sink) && !hirsel_core_observers_install(sink));
    hirsel_core_telemetry_open(19);
    hirsel_core_telemetry_emit(4,(W)"ab",2);
    hirsel_core_telemetry_add(2,27);
    hirsel_core_telemetry_close(19,4,(W)"cd",2);
    assert(!span && hirsel_core_telemetry_cell(0,0,2)==27);
    assert(!hirsel_core_telemetry_drain(0,0,(W)dst,3) && !dst[0]);
    assert(hirsel_core_telemetry_drain(0,0,(W)dst,4)==4 && !strcmp((char*)dst,"abcd"));
    hirsel_core_prof_mark(1,2,3,4,5,6,7);
    hirsel_core_prof_link(2,3,4,5);
    hirsel_core_prof_unit_state(3,4,5,6);
    hirsel_core_prof_count(4,5,6,7);
    assert(marks==15);
}

static void *send_ready(void *arg) { hirsel_core_ready((W)arg); return NULL; }
static void notify(W ctx) {
    pthread_t t;
    assert(hirsel_core_test_hold(0));
    W a = hirsel_core_ready_arm(ctx,true,false), b = hirsel_core_ready_arm(ctx,false,true);
    Backing s = hirsel_core_test_ready_wait_backing();
    assert(s.readers==2 && s.stacks==1 && s.frames==1);
    assert(!pthread_create(&t,NULL,send_ready,(void*)b) && !pthread_join(t,NULL));
    hirsel_core_ready(b);
    hirsel_core_ready(a);
    assert(!hirsel_core_ready_take(ctx,b,false) && hirsel_core_test_hold(2));
    assert(!hirsel_core_ready_take(ctx,a,false) && !hirsel_core_ready_take(ctx+8,b,false));
    assert(hirsel_core_ready_take(ctx,b,false) && !hirsel_core_ready_take(ctx,b,false));
    hirsel_core_ready(b);
    assert(hirsel_core_test_hold(1) && hirsel_core_ready_take(ctx,a,false));
    assert(!hirsel_core_test_hold(2) && !hirsel_core_test_ready_wait_backing().readers);
    W c = hirsel_core_ready_arm(ctx,false,false);
    hirsel_core_ready(a);
    assert(!hirsel_core_ready_take(ctx,c,false) && hirsel_core_ready_take(ctx,c,true));
}
static void drop_owned(W ctx,W id,W generation) {
    assert(ctx && id==5);
    if (generation==9) ++delivered;
}
static void end_instances(W ctx) { assert(ctx); ++ended; }
static B run(W ctx,W cfg,B *out) {
    static const W ops[] = {(W)drop_owned,(W)end_instances};
    assert(cfg && hirsel_core_instance_attach(ctx,ops) && !hirsel_core_instance_attach(ctx,ops));
    hirsel_core_instance_drop(ctx,5,8);
    assert(!delivered);
    hirsel_core_instance_drop(ctx,5,9);
    notify(ctx);
    assert(hirsel_core_limit_enter(ctx,128).pointer);
    hirsel_core_observe_charge();
    hirsel_core_memory_checkpoint("a\"b",3);
    hirsel_core_limit_exit(ctx);
    out[0] = 2;
    out[1] = 23;
    return 0;
}
static void serving(void) {
    W ctx = hirsel_core_context_new(65536), rights[] = {11,0,33};
    hirsel_core_task_bind(ctx);
    assert(!hirsel_core_serving_admit(ctx,90,rights,"abc",3,0));
    rights[1] = 22;
    assert(hirsel_core_serving_admit(ctx,90,rights,"abc",3,0));
    assert(!hirsel_core_serving_admit(ctx,91,rights,"abc",3,0));
    assert(!hirsel_core_lifecycle_session(ctx,91) && !hirsel_core_startup_scratch(ctx,91));
    assert(!hirsel_core_front_session(ctx,91));
    assert(hirsel_core_lifecycle_session(ctx,90)==11 && !hirsel_core_lifecycle_session(ctx,90));
    assert(hirsel_core_startup_scratch(ctx,90)==22 && !hirsel_core_startup_scratch(ctx,90));
    assert(hirsel_core_front_session(ctx,90)==33 && !hirsel_core_front_session(ctx,90));
    hirsel_core_context_free(ctx);
}

typedef struct { bool entered; W available; } Isolate;
typedef struct { W causes; B status; } Caught;
extern Isolate hirsel_core_isolate_enter(W,W *);
extern Caught hirsel_core_isolate_catch(W);
extern void hirsel_core_raise_builtin(W,B,W), hirsel_core_causes_drop(W);
extern W hirsel_core_cause_next(W);
extern const W *hirsel_core_cause_value(W);
static void caught(W ctx,W first,W last) {
    W head = hirsel_core_isolate_catch(ctx).causes;
    for (W at = head; at; at = hirsel_core_cause_next(at)) assert(hirsel_core_cause_value(at)[3] == first++);
    assert(first == last + 1);
    hirsel_core_causes_drop(head);
}
// FAIL-10: causes keep the order they were raised in. A catch inside takes only its own, and
// the causes raised after it follow those raised before it.
static void causes(void) {
    W ctx = hirsel_core_context_new(65536), outer[4], inner[4];
    hirsel_core_task_bind(ctx);
    assert(hirsel_core_isolate_enter(ctx,outer).entered);
    for (W site = 1; site < 5; site++) {
        hirsel_core_raise_builtin(ctx,1,site);
        assert(hirsel_core_isolate_enter(ctx,inner).entered);
        hirsel_core_raise_builtin(ctx,1,10);
        hirsel_core_raise_builtin(ctx,1,11);
        caught(ctx,10,11);
    }
    caught(ctx,1,4);
    hirsel_core_context_free(ctx);
}

extern void hirsel_core_finalizer_begin(W,W,W), hirsel_core_finalizer_end(W,W,W), hirsel_core_resource_free(W,W);
extern void hirsel_core_reached(W,W);
extern Allocation hirsel_core_resource_alloc(W,W,W,W,W);
static W resource(W ctx) {
    W p = hirsel_core_resource_alloc(ctx,8,8,8,65536).pointer;
    assert(p);
    return p;
}
// A core call at site that fails with a cause that has no site yet.
static void failed(W ctx,W site) {
    hirsel_core_raise_builtin(ctx,1,0);
    hirsel_core_reached(ctx,site);
}
// FAIL-2: a failure in a core function has the site of the call that reached it. The drops that
// the failure causes have calls of their own, whose sites differ.
static void reached(void) {
    W ctx = hirsel_core_context_new(1048576), all[4], outer[4], inner[4], slot[4][7];
    hirsel_core_task_bind(ctx);
    assert(hirsel_core_isolate_enter(ctx,outer).entered);
    for (W i = 0; i < 4; i++) all[i] = resource(ctx);
    failed(ctx,1);
    hirsel_core_raise_builtin(ctx,1,0);
    hirsel_core_finalizer_begin(ctx,all[0],(W)slot[0]);
    failed(ctx,3);
    hirsel_core_raise_builtin(ctx,1,0);
    hirsel_core_finalizer_begin(ctx,all[1],(W)slot[1]);
    hirsel_core_finalizer_begin(ctx,all[2],(W)slot[2]);
    assert(hirsel_core_isolate_enter(ctx,inner).entered);
    failed(ctx,20);
    caught(ctx,20,20);
    failed(ctx,5);
    hirsel_core_finalizer_end(ctx,all[2],(W)slot[2]);
    failed(ctx,6);
    hirsel_core_finalizer_end(ctx,all[1],(W)slot[1]);
    hirsel_core_raise_builtin(ctx,1,7);
    hirsel_core_reached(ctx,4);
    hirsel_core_finalizer_begin(ctx,all[3],(W)slot[3]);
    failed(ctx,8);
    hirsel_core_finalizer_end(ctx,all[3],(W)slot[3]);
    hirsel_core_finalizer_end(ctx,all[0],(W)slot[0]);
    hirsel_core_reached(ctx,2);
    failed(ctx,9);
    caught(ctx,1,9);
    for (W i = 0; i < 4; i++) hirsel_core_resource_free(all[i],8);
    hirsel_core_context_free(ctx);
}

static B exit_code;
static B leave(W ctx,W cfg,B *out) {
    (void)ctx, (void)cfg;
    out[0] = 2;
    out[1] = exit_code;
    return 0;
}

// PROG-3: an Exit keeps 1 to 100 and 104 to 255. 0 and the run's own 101 to 103 exit 1.
static void statuses(void) {
    static const B laws[][2] = {{0,1},{1,1},{100,100},{101,1},{102,1},{103,1},{104,104},{128,128},{255,255}};
    for (W i = 0; i < sizeof laws/sizeof *laws; i++) {
        W input[64] = {4096};
        exit_code = laws[i][0];
        assert(hirsel_core_os_run_with_sources(input,0,0,leave)==laws[i][1]);
    }
}

typedef struct { W size, align, logical, clean; } Value;
typedef B (*UnitBody)(W, W *, W *);
typedef struct { UnitBody bridge; W adapter; Value input, result; W inputs[5], outputs[5]; } Unit;
typedef struct { W task, requested, available; B status; } UnitSpawn;
typedef struct { B kind; W causes; B status; } Join;
extern UnitSpawn hirsel_core_spawn_unit(W,W,W,W *,const Unit *,W);
extern Join hirsel_core_join(W,W,W *,W);
extern B hirsel_core_foreign_wait(W,W (*)(W *),W *,B,W *,W);

#include "concurrency.inc"

// No host can map these stacks, so every later thread is refused.
static void refuse(void) {
    pthread_attr_t attr;
    assert(!pthread_attr_init(&attr) && !pthread_attr_setstacksize(&attr,1UL<<47));
    assert(!pthread_setattr_default_np(&attr));
}
static pthread_barrier_t both;
static W thread_body(W *args) { return *args; }
static B calls(W ctx,W *result,W *input) {
    if (pthread_barrier_wait(&both) == PTHREAD_BARRIER_SERIAL_THREAD) refuse();
    pthread_barrier_wait(&both);
    return hirsel_core_foreign_wait(ctx,thread_body,input,0,result,0);
}
// No address space holds these blocks, and the second has no mapping size.
static const W hoards[] = {1UL<<60,1UL<<63};
static W hoarded;
static B hoard(W ctx,W *result,W *input) {
    (void)result, (void)input;
    pthread_barrier_wait(&both);
    hirsel_core_alloc(ctx,0,hoarded,8,0,false,0);
    return 0;
}
static B two_units(W ctx,UnitBody body) {
    static const Value word = {8,8,8,0};
    Unit unit = {.bridge=body,.input=word,.result=word,.inputs={8},.outputs={8}};
    W tasks[2], value = 9;
    for (int i = 0; i < 2; i++) {
        UnitSpawn s = hirsel_core_spawn_unit(ctx,10,4096,&value,&unit,0);
        assert(s.task && !s.status);
        tasks[i] = s.task;
    }
    for (int i = 0; i < 2; i++) hirsel_core_join(ctx,tasks[i],&value,0);
    return 0;
}
static B two_calls(W ctx,W cfg,B *out) { (void)cfg, (void)out; return two_units(ctx,calls); }
static B two_blocks(W ctx,W cfg,B *out) { (void)cfg, (void)out; return two_units(ctx,hoard); }
static B refused_unit(W ctx,W cfg,B *out) {
    refuse();
    return two_calls(ctx,cfg,out);
}
static void *starve(void *input) {
    pthread_barrier_wait(&both);
    pthread_barrier_wait(&both);
    hirsel_core_context_new(1048576);
    return input;
}
// Two hosts make their first contexts when no mapping is left, so neither has
// kernel state to share.
static void starved(void) {
    pthread_t other;
    struct rlimit limit = {1,1};
    assert(!pthread_create(&other,NULL,starve,0));
    pthread_barrier_wait(&both);
    assert(!setrlimit(RLIMIT_AS,&limit));
    if (mmap(NULL,4096,PROT_READ,MAP_PRIVATE|MAP_ANONYMOUS,-1,0) != MAP_FAILED) _exit(77);
    pthread_barrier_wait(&both);
    hirsel_core_context_new(1048576);
}
static void refused(Body body,const char *reason) {
    int fds[2], status;
    assert(!pipe(fds));
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        alarm(30);
        assert(dup2(fds[1],2) == 2);
        W input[64] = {1048576};
        if (body) hirsel_core_os_run_with_sources(input,0,0,body);
        else starved();
        _exit(0);
    }
    close(fds[1]);
    char text[96] = {0};
    size_t n = 0;
    for (ssize_t rc; (rc = read(fds[0],text+n,sizeof text-1-n)) > 0;) n += rc;
    close(fds[0]);
    assert(waitpid(child,&status,0) == child && WIFEXITED(status));
    if (!body && WEXITSTATUS(status) == 77) {
        puts("RLIMIT_AS is not enforced here, first mapping refusal not run");
        return;
    }
    assert(WEXITSTATUS(status) == 102 && !strcmp(text,reason));
}
static void refusals(void) {
    assert(!pthread_barrier_init(&both,NULL,2));
    for (int i = 0; i < 32; i++) refused(0,"run stop: HostMemory\n");
    refused(refused_unit,"workers (2 requested): pthread_create 11\n");
    for (int i = 0; i < 32; i++) refused(two_calls,"foreign helpers: errno 11\n");
    for (int i = 0; i < 32; i++) {
        hoarded = hoards[i % 2];
        refused(two_blocks,"run stop: HostMemory\n");
    }
    assert(!pthread_barrier_destroy(&both));
}

extern void service_tests(void);
int main(int argc,char **argv) {
    assert(argc==2);
    if (!strcmp(argv[1],"slots")) slots();
    else if (!strcmp(argv[1],"observers")) observe();
    else if (!strcmp(argv[1],"serving")) serving();
    else if (!strcmp(argv[1],"statuses")) statuses();
    else if (!strcmp(argv[1],"causes")) { causes(); reached(); }
    else if (!strcmp(argv[1],"refused")) refusals();
    else if (!strcmp(argv[1],"services")) {
        service_tests();
        concurrency_tests();
    }
    else if (!strcmp(argv[1],"slab-stress")) slab_shelving_stress();
    else if (!strcmp(argv[1],"kernel-bench")) kernel_bench();
    else {
        W input[64] = {4096}, len;
        hirsel_core_law_timing_init();
        assert(!getenv("HIRSEL_LAW_WORKER_REPORT") && !getenv("HIRSEL_LAW_WORKER_START_NS") && !getenv("HIRSEL_LAW_WORKER_ID"));
        assert(hirsel_core_os_run_with_sources(input,0,0,run)==23);
        assert(delivered==1 && ended==1 && hirsel_core_peak_charge()==416);
        const char *json = hirsel_core_memory_report(&len);
        assert(memmem(json,len,"\"peak_root_reserved_bytes\":416",30));
        assert(memmem(json,len,"\"name\":\"a\\\"b\"",13));
    }
}
