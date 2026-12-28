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
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/vfs.h>
#include <time.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
typedef struct { uint8_t kind, status; } Transfer;
typedef struct { Word first, second; } Pair;
typedef struct { const char *data; Word len, cap; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, uint8_t (*)(Word, Word, Word));
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);
extern bool hirsel_core_direct_yield(Word);
extern Word hirsel_core_io_wait(Word, Word, Word, Word, Word, Word, bool);
extern Outcome hirsel_core_host_op(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_host_dir_entry(Word, uint8_t, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern Channel hirsel_core_channel_new(Word, Word, Value, Word);
extern Transfer hirsel_core_receive(Word, Word, Word *, Word);
extern void hirsel_core_sender_drop(Word);
extern uint8_t hirsel_core_receiver_drop(Word, Word);
extern Channel hirsel_core_conn_new(Word, Word, Word, Word *, Word, Word);
extern Pair hirsel_core_conn_receive(Word, Word, Word *, Word, bool);
extern void hirsel_core_client_drop(Word, Word);
extern uint8_t hirsel_core_inbox_drop(Word, Word);
extern Word __real_hirsel_core_host_sync(Word);
extern Word __real_hirsel_core_host_fdatasync(Word);
extern Word __real_hirsel_core_host_write_behind(Word, Word, Word);
extern bool __real_hirsel_core_test_io_probe(Word, Word, Word);
extern int __real_pthread_create(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);
extern int __real_pthread_join(pthread_t, void **);

enum { HELPERS = 8, NEAR = 64, LOST = 777, PIECE = 1 << 16 };
enum { TIMER, SOCKET, HELPER, READY, STOP, WAKERS };
static const Layout words = {{8, 8, 8, 0}, {8, 8, 8, 0}};
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t changed = PTHREAD_COND_INITIALIZER;
static unsigned inside, calls;
static atomic_uint created, joined;
static bool hold, queued;
static Word file, dir;
static int wire[2], raw;
static atomic_bool issued, asleep, woke;
static Word waker;
static pthread_t ran;

int __wrap_pthread_create(pthread_t *id, const pthread_attr_t *a, void *(*f)(void *), void *p) {
    int rc = __real_pthread_create(id, a, f, p);
    if (!rc) ++created;
    return rc;
}

int __wrap_pthread_join(pthread_t id, void **out) {
    int rc = __real_pthread_join(id, out);
    if (!rc) ++joined;
    return rc;
}

bool __wrap_hirsel_core_test_io_probe(Word ctx, Word op, Word site) {
    if (site == 93) return true;
    return __real_hirsel_core_test_io_probe(ctx, op, site);
}

// The sync that `issued` marks lasts until the sibling has run.
static void await_sibling(void) {
    if (waker == SOCKET) assert(write(wire[1], "x", 1) == 1);
    if (waker == STOP) assert(!kill(getpid(), SIGTERM));
    for (unsigned i = 0; !atomic_load(&woke) && i < 10000; ++i) usleep(1000);
    assert(atomic_load(&woke));
}

static void block(Word fd) {
    struct stat before, after;
    assert(!fstat(fd, &before));
    pthread_mutex_lock(&lock);
    ++calls;
    ++inside;
    assert(inside <= HELPERS);
    ran = pthread_self();
    bool caller = atomic_load(&issued);
    if (caller) hold = false;
    pthread_cond_broadcast(&changed);
    while (hold) pthread_cond_wait(&changed, &lock);
    --inside;
    pthread_mutex_unlock(&lock);
    if (caller) await_sibling();
    assert(!fstat(fd, &after));
    assert(before.st_dev == after.st_dev && before.st_ino == after.st_ino);
}

Word __wrap_hirsel_core_host_sync(Word fd) {
    block(fd);
    return __real_hirsel_core_host_sync(fd);
}

Word __wrap_hirsel_core_host_fdatasync(Word fd) {
    block(fd);
    return __real_hirsel_core_host_fdatasync(fd);
}

// A range of length `LOST` has a writeback error.
Word __wrap_hirsel_core_host_write_behind(Word fd, Word at, Word len) {
    block(fd);
    return len == LOST ? (Word)-EIO : __real_hirsel_core_host_write_behind(fd, at, len);
}

static Outcome write_behind(Word ctx, Word f, Word at, Word len) {
    return hirsel_core_host_dir_entry(ctx, 178, f, (Buffer *)at, (Buffer *)len, 71);
}

static uint8_t lose_one(Word ctx, Word *out, Word *id) {
    if (*id == 3) {
        Word range[] = {4096, LOST};
        Outcome r = hirsel_core_host_op(ctx, 178, raw | 1ull << 33, (Buffer *)range, 8, 71);
        assert(!r.status && !r.error && r.value == (Word)-EIO);
    } else {
        Outcome r = write_behind(ctx, file, 4096, LOST);
        assert(!r.status && r.error == ((Word)EIO << 32 | 5));
    }
    *out = 42;
    return 0;
}

static uint8_t sync_one(Word ctx, Word *out, Word *id) {
    Buffer dot = {".", 1, 0};
    Outcome r;
    if (*id == 1) r = hirsel_core_host_op(ctx, 17, dir, NULL, 0, 71);
    else if (*id == 2) r = hirsel_core_host_dir_entry(ctx, 86, dir, &dot, NULL, 71);
    else {
        if (*id == HELPERS) queued = true;
        r = hirsel_core_host_op(ctx, 16, file, NULL, 0, 71);
    }
    assert(!r.error && !r.value);
    *out = 42;
    return r.status;
}

static uint8_t socket_reader(Word ctx, Word *out, Word *id) {
    char ch;
    hirsel_core_io_wait(ctx, wire[0], 1, 0, UINT64_MAX, 0, false);
    assert(read(wire[0], &ch, 1) == 1 && ch == 'x');
    *out = *id;
    return 0;
}

static Word unit(Word ctx, Body body, Word id) {
    Unit u = {.bridge=body, .layout=words, .input={8}, .output={8}};
    UnitSpawn s = hirsel_core_spawn_unit(ctx, 10, 65536, &id, &u, 0);
    assert(!s.status && s.task);
    return s.task;
}

static void join_ok(Word ctx, Word task) {
    Word out;
    Join j = hirsel_core_join(ctx, task, &out, 0);
    assert(!j.kind && !j.status && !j.causes && out == 42);
}

static void open_log(Word ctx, Word cfg) {
    dir = hirsel_core_entry_grant(cfg, 0, 0);
    Buffer name = {"log", 3, 0};
    Outcome opened = hirsel_core_host_op(ctx, 0, dir, &name, 4, 0);
    assert(!opened.status && !opened.error);
    file = opened.value;
}

static uint8_t dozing(Word ctx, Word *out, Word *id) {
    Word none = 0;
    Outcome r;
    atomic_store(&asleep, true);
    switch (*id) {
    case TIMER: {
        struct timespec now;
        assert(!clock_gettime(CLOCK_MONOTONIC, &now));
        r = hirsel_core_host_io(ctx, 248, 3, now.tv_sec * 1000000000ull + now.tv_nsec + 200000000, 0, 0);
        assert(!r.status && !r.error);
        break;
    }
    case SOCKET: assert(!socket_reader(ctx, out, id)); break;
    case HELPER: assert(!sync_one(ctx, out, &none)); break;
    case STOP: {
        Outcome held = hirsel_core_host_io(ctx, 29, 9, 0, 0, 0);
        assert(!held.status && !held.error && held.value);
        r = hirsel_core_host_io(ctx, 30, held.value, 0, 0, 0);
        assert(!r.status && !r.error && r.value == 1);
        hirsel_core_hostfile_drop(ctx, held.value);
        break;
    }
    }
    atomic_store(&woke, true);
    *out = 42;
    return 0;
}

// Something other than the caller ends the sibling's wait while a sync is slow, so
// the sibling must run before that sync returns.
static uint8_t woken(Word ctx, Word cfg, Word out) {
    Word none = 0, result;
    (void)out;
    open_log(ctx, cfg);
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &waker, dozing, words, 0);
    assert(!s.status && s.task);
    while (waker != READY && !atomic_load(&asleep)) assert(hirsel_core_direct_yield(ctx));
    pthread_mutex_lock(&lock);
    while (waker == HELPER && !inside) pthread_cond_wait(&changed, &lock);
    pthread_mutex_unlock(&lock);
    assert(!atomic_load(&woke));
    atomic_store(&issued, true);
    assert(!sync_one(ctx, &result, &none));
    atomic_store(&issued, false);
    join_ok(ctx, s.task);
    assert(!hirsel_core_host_op(ctx, 3, file, NULL, 0, 0).error);
    return 0;
}

static Word plain_cross[] = {8, 0, 0};

static uint8_t receiving(Word ctx, Word *out, Word *channel) {
    Word item;
    ++*(unsigned *)channel[1];
    if (channel[2]) {
        (void)hirsel_core_conn_receive(ctx, channel[0], &item, 0, true);
        (void)hirsel_core_inbox_drop(ctx, channel[0]);
    } else {
        (void)hirsel_core_receive(ctx, channel[0], &item, 0);
        (void)hirsel_core_receiver_drop(ctx, channel[0]);
    }
    *out = 42;
    return 0;
}

// Siblings that wait for the caller's next message cannot run before it returns, so
// up to `NEAR` of them the sync needs no helper, in the root or in a task it joins.
static uint8_t quiet(Word ctx, Word cfg, Word out) {
    static const Layout receiver = {{24, 8, 24, 0}, {8, 8, 8, 0}};
    Channel channels[NEAR + 1];
    Word tasks[NEAR + 1], none = 0, result;
    unsigned parked = 0;
    pthread_t self = pthread_self();
    (void)out;
    open_log(ctx, cfg);
    for (unsigned i = 0; i <= NEAR; ++i) {
        bool conn = i & 1;
        channels[i] = conn ? hirsel_core_conn_new(ctx, 1, 0, plain_cross, 8, 0)
                           : hirsel_core_channel_new(ctx, 1, words.input, 0);
        assert(channels[i].receiver);
        Word input[] = {channels[i].receiver, (Word)&parked, conn};
        tasks[i] = hirsel_core_spawn(ctx, 10, 65536, input, receiving, receiver, 0).task;
        assert(tasks[i]);
        while (parked <= i) assert(hirsel_core_direct_yield(ctx));
        if (i > 1 && i < NEAR - 1) continue;
        assert(!sync_one(ctx, &result, &none));
        assert(!pthread_equal(ran, self) == (i == NEAR));
        join_ok(ctx, hirsel_core_spawn(ctx, 10, 65536, &none, sync_one, words, 0).task);
        assert(!pthread_equal(ran, self) == (i == NEAR));
    }
    for (unsigned i = 0; i <= NEAR; ++i) {
        if (i & 1) hirsel_core_client_drop(ctx, channels[i].sender);
        else hirsel_core_sender_drop(channels[i].sender);
        join_ok(ctx, tasks[i]);
    }
    assert(!hirsel_core_host_op(ctx, 3, file, NULL, 0, 0).error);
    return 0;
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)out;
    open_log(ctx, cfg);
    raw = open("log", O_RDWR);
    assert(raw >= 0);
    assert(!hirsel_core_host_op(ctx, 16, file, NULL, 0, 0).error);
    assert(calls == 1 && !created);
    assert(hirsel_core_host_op(ctx, 16, file, NULL, 0, 93).error == ((Word)EIO << 32 | 5));
    assert(hirsel_core_host_op(ctx, 17, dir, NULL, 0, 93).error == ((Word)EIO << 32 | 5));
    assert(calls == 1);
    hold = true;
    Word tasks[HELPERS];
    for (unsigned i = 0; i < HELPERS; ++i) {
        tasks[i] = unit(ctx, i == 3 || i == 4 ? lose_one : sync_one, i);
    }
    pthread_mutex_lock(&lock);
    while (inside < HELPERS) pthread_cond_wait(&changed, &lock);
    pthread_mutex_unlock(&lock);

    Word reader = unit(ctx, socket_reader, 42);
    assert(write(wire[1], "x", 1) == 1);
    join_ok(ctx, reader);
    Word id = HELPERS;
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &id, sync_one, words, 0);
    assert(!s.status && s.task);
    while (!queued) assert(hirsel_core_direct_yield(ctx));
    hirsel_core_cancel(ctx, s.task);
    Word result;
    Join j = hirsel_core_join(ctx, s.task, &result, 0);
    assert(!j.status && j.kind == 2 && j.causes && ((Word *)j.causes)[3] == 71);
    hirsel_core_causes_drop(j.causes);
    // An issued call still returns its error to a cancelled task.
    hirsel_core_cancel(ctx, tasks[0]);
    hirsel_core_cancel(ctx, tasks[3]);
    hirsel_core_cancel(ctx, tasks[4]);
    assert(!hirsel_core_host_op(ctx, 3, file, NULL, 0, 0).error);
    assert(!close(raw));
    int replacement[16];
    for (unsigned i = 0; i < 16; ++i) {
        replacement[i] = open("/dev/null", O_RDONLY);
        assert(replacement[i] >= 0);
    }
    pthread_mutex_lock(&lock);
    assert(calls == HELPERS + 1 && inside == HELPERS);
    hold = false;
    pthread_cond_broadcast(&changed);
    pthread_mutex_unlock(&lock);
    for (unsigned i = 0; i < HELPERS; ++i) join_ok(ctx, tasks[i]);
    assert(calls == HELPERS + 1);
    Outcome failed = hirsel_core_host_op(ctx, 16, replacement[0], NULL, 8, 0);
    assert(!failed.status && !failed.error && failed.value == (Word)-EINVAL);
    for (unsigned i = 0; i < 16; ++i) assert(!close(replacement[i]));
    return 0;
}

typedef struct { uint64_t cached, dirty, writing, evicted, recent; } Pages;

static Pages pages(int fd, Word at, Word len) {
    struct { uint64_t at, len; } range = {at, len};
    Pages p;
    assert(!syscall(451, fd, &range, &p, 0));
    assert(p.cached == len / 4096);
    return p;
}

// The kernel's own page counts say which bytes a call wrote and waited for.
static uint8_t ranges(Word ctx, Word cfg, Word out) {
    static char piece[PIECE];
    static const struct { Word at, len, written, dirty; } cases[] = {
        {2 * PIECE, PIECE, 2, 3},
        {2 * PIECE, 0, 2, 2},
        {0, PIECE, 0, 1},
        {0, 0, 0, 0},
    };
    struct statfs fs;
    (void)out;
    open_log(ctx, cfg);
    int fd = open("log", O_RDWR);
    assert(fd >= 0 && !fstatfs(fd, &fs));
    for (unsigned i = 0; i < sizeof cases / sizeof *cases; ++i) {
        Word done = cases[i].written * PIECE, from = cases[i].dirty * PIECE;
        bool untouched = false;
        // The kernel may write the rest by itself, but not on every attempt.
        for (unsigned attempt = 0; !untouched && attempt < 100; ++attempt) {
            for (Word k = 0; k < 4; ++k) assert(pwrite(fd, piece, PIECE, k * PIECE) == PIECE);
            Outcome r = write_behind(ctx, file, cases[i].at, cases[i].len);
            assert(!r.status && !r.error);
            if (fs.f_type == 0x01021994) break; // tmpfs has no writeback.
            if (done) {
                Pages p = pages(fd, 0, done);
                assert(!p.dirty && !p.writing);
            }
            if (cases[i].len) assert(!pages(fd, cases[i].at, cases[i].len).dirty);
            untouched = pages(fd, from, 4 * PIECE - from).dirty == (4 * PIECE - from) / 4096;
        }
        assert(untouched || fs.f_type == 0x01021994);
    }
    static const struct { Word at, len, error; } edges[] = {
        {INT64_MAX, 0, 0},
        {INT64_MAX - 1, 1, 0},
        {INT64_MAX, 1, (Word)EFBIG << 32 | 5},
        {1, INT64_MAX, (Word)EFBIG << 32 | 5},
        {UINT64_MAX, 2, (Word)EFBIG << 32 | 5},
        {2, UINT64_MAX, (Word)EFBIG << 32 | 5},
    };
    for (unsigned i = 0; i < sizeof edges / sizeof *edges; ++i) {
        assert(write_behind(ctx, file, edges[i].at, edges[i].len).error == edges[i].error);
    }
    assert(!hirsel_core_host_op(ctx, 3, file, NULL, 0, 0).error);
    Buffer name = {"log", 3, 0};
    Outcome reader = hirsel_core_host_op(ctx, 0, dir, &name, 0, 0);
    assert(!reader.status && !reader.error);
    assert(write_behind(ctx, reader.value, 0, 1).error == 2);
    assert(!hirsel_core_host_op(ctx, 3, reader.value, NULL, 0, 0).error);
    assert(!close(fd));
    return 0;
}

int main(void) {
    alarm(30);
    char tmp[] = "sync-pool-XXXXXX";
    assert(mkdtemp(tmp) && !chdir(tmp));
    assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0, wire));
    Word params[] = {0, 0, 2, 0, 8, 0, 9, 0}, dirs[] = {(Word)".", 1};
    Word input[40] = {1 << 24, [3]=(Word)dirs, [4]=1, [5]=1 << 9 | 1 << 8 | 4, [7]=(Word)params, [8]=4};
    for (unsigned width = 1; width <= 8; width *= 2) {
        input[35] = width;
        calls = created = joined = 0;
        queued = false;
        assert(!hirsel_core_os_run(input, 0, exercise));
        assert(created > HELPERS && created == joined && !inside);
    }
    assert(!hirsel_core_os_run(input, 0, ranges));
    created = joined = 0;
    assert(!hirsel_core_os_run(input, 0, quiet));
    assert(created == joined);
    for (waker = 0; waker < WAKERS; ++waker) {
        asleep = woke = false;
        hold = waker == HELPER;
        assert(!hirsel_core_os_run(input, 0, woken));
    }
    assert(!close(wire[0]) && !close(wire[1]));
    assert(!unlink("log") && !chdir("..") && !rmdir(tmp));
    puts("Writeback ranges and errors, sync saturation, sibling progress, inline sync, cancellation, descriptor lifetime and drain passed");
}
