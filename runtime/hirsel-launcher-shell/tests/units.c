// Independent consumer of the private ABI. No link-time kernel references.
#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <termios.h>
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
    alarm(300);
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

static int master, slave;

static bool vault_line(Slot *slots, W n, W limit, const char *expected) {
    static union { Byte b[65824]; W w[8228]; } p;
    memset(&p,0,sizeof p);
    memcpy(p.b,"HIRSEL_VAULT__01",16);
    p.w[2] = 18;
    p.w[3] = n;
    p.w[36] = limit;
    W buf[] = {(W)&p,sizeof p,sizeof p}, *arg = buf, out[3] = {0};
    Reply r = slots[26](out,&arg);
    assert(!r.fault);
    if (!expected) {
        for (size_t i=288; i<sizeof p; i++) assert(!p.b[i]);
        return out[0] == 1;
    }
    size_t len = strlen(expected);
    return !out[0] && out[1] == 288+len && !memcmp(p.b+288,expected,len);
}

// Type once echo is off, or signal the whole process if there is no text.
static void *type(void *text) {
    struct termios modes;
    do {
        usleep(1000);
        assert(!tcgetattr(slave,&modes));
    } while (modes.c_lflag & ECHO);
    if (!text) {
        assert(!kill(getpid(),SIGTERM));
        return NULL;
    }
    assert(write(master,text,strlen(text)) == (ssize_t)strlen(text));
    return NULL;
}

static void typed(Slot *slots, char *text, W limit, const char *expected) {
    struct termios before, after;
    memset(&before,0,sizeof before);
    memset(&after,0,sizeof after);
    assert(!tcgetattr(slave,&before) && (before.c_lflag & ECHO));
    pthread_t writer;
    assert(!pthread_create(&writer,NULL,type,text));
    assert(vault_line(slots,8,limit,expected) && !pthread_join(writer,NULL));
    assert(!tcgetattr(slave,&after) && !memcmp(&before,&after,sizeof before));
    char echo[64];
    assert(read(master,echo,sizeof echo) == 2 && !memcmp(echo,"\r\n",2));
}

void launcher_vault_laws(Slot *slots) {
    int saved = dup(0), channel[2];
    assert(saved >= 0 && !pipe(channel) && write(channel[1],"q",1) == 1);
    alarm(30);
    assert(dup2(channel[0],0) == 0 && vault_line(slots,8,64,""));
    char b;
    assert(read(0,&b,1) == 1 && b == 'q');
    assert(!close(0) && vault_line(slots,8,64,NULL));

    master = posix_openpt(O_RDWR|O_NOCTTY);
    assert(master > 0 || (master = dup(master)) > 0);
    assert(!grantpt(master) && !unlockpt(master));
    slave = open(ptsname(master),O_RDWR|O_NOCTTY);
    assert(slave >= 0 && dup2(slave,0) == 0);
    assert(vault_line(slots,0,0,NULL) && vault_line(slots,8,1025,NULL));
    typed(slots,"correct horse\n",13,"correct horse");
    typed(slots,"correct horse\n",12,NULL);
    typed(slots,"\n",64,NULL);

    struct termios before, after;
    memset(&before,0,sizeof before);
    memset(&after,0,sizeof after);
    assert(!tcgetattr(slave,&before));
    // The watch's handler cancels the read; the default action ends the process.
    for (int unhandled=0; unhandled<2; unhandled++) {
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) {
            pthread_t writer;
            alarm(10);
            if (unhandled) assert(signal(SIGTERM,SIG_DFL) != SIG_ERR);
            assert(!pthread_create(&writer,NULL,type,NULL));
            _exit(!vault_line(slots,8,64,NULL));
        }
        int status;
        assert(waitpid(pid,&status,0) == pid);
        assert(unhandled ? WIFSIGNALED(status) && WTERMSIG(status) == SIGTERM : !status);
        assert(!tcgetattr(slave,&after) && !memcmp(&before,&after,sizeof before));
    }
    alarm(0);
    assert(dup2(saved,0) == 0);
    close(saved);
    close(slave);
    close(master);
    close(channel[0]);
    close(channel[1]);
    puts("vault line input, limits, pipe passthrough and terminal restoration passed");
}

static void read_pair(int fd, char a, char b) {
    char seen[2];
    assert(read(fd, &seen[0], 1) == 1);
    assert(read(fd, &seen[1], 1) == 1);
    assert((seen[0] == a && seen[1] == b) || (seen[0] == b && seen[1] == a));
}

// Resetting session_asked across session_begin() keeps the first signal of a second
// profiled session on SIGTERM rather than escalating straight to SIGKILL.
void launcher_session_laws(Slot *slots, W dir) {
    typedef struct { void *p; W n, capacity; } Bytes;
    typedef struct { W tag, a, b, c; } Outcome;
    int in[2], out[2], status;
    char byte;
    assert(!rename("libexec/hirsel/helper", "libexec/hirsel/prof"));
    assert(!pipe2(in, O_CLOEXEC) && !pipe2(out, O_CLOEXEC));
    alarm(30);
    pid_t launcher = fork();
    assert(launcher >= 0);
    if (!launcher) {
        alarm(15);
        assert(!setpgid(0, 0) && dup2(in[0], 0) == 0 && dup2(out[1], 1) == 1);
        assert(signal(SIGTERM, SIG_DFL) != SIG_ERR);
        char path[] = "libexec/hirsel/prof";
        Bytes rel = {path, sizeof(path) - 1, sizeof(path)};
        Outcome res = {0};
        Reply reply = slots[7]((W)&res, dir, (W)&rel, 0500);
        assert(!reply.fault && !res.tag);
        W file = res.a;
        struct stat st;
        assert(!fstat((int)file, &st));
        W info[] = {res.b, res.c, (W)st.st_size, 0};
        Bytes meta = {info, 4, 4};
        Bytes name = {path, sizeof(path), sizeof(path)};
        char empty_s[] = "", prof_s[] = "prof", flag_s[] = "-c";
        char script1_s[] =
            "exec 3<&0; { read -r x <&3; } >/dev/null & bg=$!; n=0; "
            "trap 'n=$((n+1)); printf a; if [ \"$n\" -eq 2 ]; then kill $bg 2>/dev/null; exit 0; fi' TERM; "
            "printf 1; while :; do wait; done";
        char script2_s[] =
            "exec 3<&0; { read -r x <&3; } >/dev/null & bg=$!; "
            "trap 'printf b; kill $bg 2>/dev/null; exit 0' TERM; "
            "printf 2; while :; do wait; done";
        Bytes empty = {empty_s, sizeof(empty_s), sizeof(empty_s)};
        Bytes prof = {prof_s, sizeof(prof_s), sizeof(prof_s)};
        Bytes flag = {flag_s, sizeof(flag_s), sizeof(flag_s)};
        Bytes script1 = {script1_s, sizeof(script1_s), sizeof(script1_s)};
        Bytes script2 = {script2_s, sizeof(script2_s), sizeof(script2_s)};

        Bytes *spec1[] = {&name, &empty, &prof, &flag, &script1};
        Bytes specs1 = {spec1, 5, 5};
        reply = slots[10]((W)&res, file, dir, dir, (W)&specs1, (W)&meta);
        assert(!reply.fault && !res.tag);
        pid_t child1 = (pid_t)res.a;
        assert(write(1, "S", 1) == 1);
        while (waitpid(child1, &status, 0) != child1) assert(errno == EINTR);
        assert(WIFEXITED(status) && WEXITSTATUS(status) == 0);

        Bytes *spec2[] = {&name, &empty, &prof, &flag, &script2};
        Bytes specs2 = {spec2, 5, 5};
        reply = slots[10]((W)&res, file, dir, dir, (W)&specs2, (W)&meta);
        assert(!reply.fault && !res.tag);
        pid_t child2 = (pid_t)res.a;
        assert(write(1, "R", 1) == 1);
        while (waitpid(child2, &status, 0) != child2) assert(errno == EINTR);
        _exit(WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status));
    }
    close(in[0]);
    close(out[1]);
    read_pair(out[0], '1', 'S');
    for (int i = 0; i < 2; i++) {
        assert(!kill(-launcher, SIGTERM));
        assert(read(out[0], &byte, 1) == 1 && byte == 'a');
    }
    read_pair(out[0], '2', 'R');
    assert(!kill(-launcher, SIGTERM));
    assert(read(out[0], &byte, 1) == 1 && byte == 'b');
    assert(waitpid(launcher, &status, 0) == launcher);
    assert(WIFEXITED(status) && WEXITSTATUS(status) == 0);
    alarm(0);
    close(in[1]);
    close(out[0]);
    assert(!rename("libexec/hirsel/prof", "libexec/hirsel/helper"));
    puts("consecutive profiled sessions reset signal escalation passed");
}
