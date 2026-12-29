#define _GNU_SOURCE
#include <assert.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>
#ifdef __APPLE__
#include <libproc.h>
#include <sys/proc_info.h>
#endif

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { char *data; Word len, cap; } Buffer;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_op(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_host_dir_entry(Word, uint8_t, Word, Word, const Word *, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);

enum { Step = 65536, Size = 16 * Step, Rounds = 20000 };
static const Word Truncated = 5 | 0x40000006UL << 32, Invalid = 5 | 22UL << 32, NoMemory = 5 | 12UL << 32;
static char want[Size], got[Size];
static int cut_fd, whole_fd;

static Word open_file(Word ctx, Word dir, char *path, uint8_t mode) {
    Outcome r = hirsel_core_host_op(ctx, 0, dir, &(Buffer){path, strlen(path), 0}, mode, 0);
    assert(!r.status && !r.error);
    return r.value;
}

static Word map(Word ctx, Word file, Word at, Word n) {
    Outcome r = hirsel_core_host_dir_entry(ctx, 102, file, at, (Word[]){n, 0}, 0);
    assert(!r.status);
    return r.error;
}

static Word fetch(Word ctx, Word file, Word at, Word n, Buffer *out) {
    Word before = out->len;
    Outcome r = hirsel_core_host_dir_entry(ctx, 103, file, at, (Word[]){n, (Word)out}, 0);
    assert(!r.status && out->len == before + (r.error ? 0 : n));
    return r.error;
}

static void same(Word ctx, Word file, Word at, Word n) {
    Buffer out = {got, 0, Size};
    assert(!fetch(ctx, file, at, n, &out) && !memcmp(got, want + at, n));
}

static void lost(Word ctx, Word file, Word at, Word n) {
    Buffer out = {got, 0, Size};
    assert(fetch(ctx, file, at, n, &out) == Truncated);
}

static void fill(int fd) {
    assert(!ftruncate(fd, 0) && pwrite(fd, want, Size, 0) == Size);
}

static int mappings(const char *name) {
    int n = 0;
#ifdef __APPLE__
    uint64_t addr = 0;
    pid_t pid = getpid();
    for (;;) {
        struct proc_regionwithpathinfo info;
        if (proc_pidinfo(pid, PROC_PIDREGIONPATHINFO, addr, &info, sizeof info) <= 0) break;
        if (info.prp_vip.vip_path[0] && strstr(info.prp_vip.vip_path, name)) ++n;
        uint64_t next = info.prp_prinfo.pri_address + info.prp_prinfo.pri_size;
        if (next <= addr) break;
        addr = next;
    }
#else
    char line[4096];
    FILE *maps = fopen("/proc/self/maps", "r");
    assert(maps);
    while (fgets(line, sizeof line, maps)) n += strstr(line, name) != NULL;
    fclose(maps);
#endif
    return n;
}

static char *hole;
static volatile sig_atomic_t segv, bus;

// The program's own handler repairs the page, and the access runs again.
static void prior(int sig, siginfo_t *info, void *uc) {
    (void)uc;
    uintptr_t at = (uintptr_t)info->si_addr;
    int in_hole = hole && at >= (uintptr_t)hole && at < (uintptr_t)hole + Step;
#ifdef __APPLE__
    if (sig != SIGBUS) abort();
#else
    if (sig != (in_hole ? SIGSEGV : SIGBUS)) abort();
#endif
    if (in_hole ? mprotect(hole, Step, PROT_READ) : ftruncate(cut_fd, Size)) abort();
    if (in_hole) ++segv;
    else ++bus;
}

static void truncation(Word ctx, Word dir) {
    static const Word sizes[] = {1, 2, 3, 4, 7, 8, 9, 15, 16, 17, 20, 31, 32, 33, 64, 255, 256, 257, 300, 4096, Step + 5};
    Word file = open_file(ctx, dir, "mapped-cut", 0), whole = open_file(ctx, dir, "mapped-whole", 0);
    assert(!map(ctx, file, 0, Size) && map(ctx, file, 0, Size) == 3 && !map(ctx, whole, 0, Size));
    for (Word i = 0; i < sizeof sizes / sizeof *sizes; ++i)
        for (Word at = 0; at < 20; ++at) same(ctx, file, 3 * Step - 9 + at, sizes[i]);
    assert(!ftruncate(cut_fd, Step));
    for (Word i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
        lost(ctx, file, 10 * Step + i, sizes[i]);
        // The first bytes arrive and the last ones do not.
        if (sizes[i] > 1) lost(ctx, file, Step - 1, sizes[i]);
        same(ctx, file, 5, 4096);
        same(ctx, whole, 10 * Step + i, sizes[i]);
    }
    hole = mmap(NULL, Step, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    char *past = mmap(NULL, 2 * Step, PROT_READ, MAP_SHARED, cut_fd, 0);
    assert(hole != MAP_FAILED && past != MAP_FAILED && !segv && !bus);
    assert(!*(volatile char *)hole && segv == 1 && !bus);
    lost(ctx, file, 10 * Step, 20);
    assert(!*(volatile char *)(past + Step) && segv == 1 && bus == 1);
    fill(cut_fd);
    same(ctx, file, 10 * Step, 20);
    assert(mappings("mapped-cut") > 1);
    assert(!munmap(past, 2 * Step) && !munmap(hole, Step));
    assert(!hirsel_core_host_op(ctx, 3, file, NULL, 0, 0).error);
    hirsel_core_hostfile_drop(ctx, whole);
    assert(!mappings("mapped-cut") && !mappings("mapped-whole"));
    char byte = 0;
    assert(pread(cut_fd, &byte, 1, 10 * Step) == 1 && byte == want[10 * Step]);

    // Unaligned range past a 16 KiB page boundary, truncated across a step boundary, then closed while another handle stays open.
    Word extra = open_file(ctx, dir, "mapped-cut", 0), keeper = open_file(ctx, dir, "mapped-cut", 0);
    Word start = Step + 16384 + 13, span = 60000;
    assert(!map(ctx, extra, start, span));
    same(ctx, extra, start, span);
    assert(!ftruncate(cut_fd, 2 * Step));
    same(ctx, extra, 2 * Step - 1, 1);
    lost(ctx, extra, 2 * Step - 1, 2);
    assert(!hirsel_core_host_op(ctx, 3, extra, NULL, 0, 0).error);
    assert(!mappings("mapped-cut"));
    Buffer kept = {got, 0, 16};
    Outcome rd = hirsel_core_host_op(ctx, 1, keeper, &kept, 0, 0);
    assert(!rd.status && !rd.error && rd.value == 16 && !memcmp(got, want, 16));
    hirsel_core_hostfile_drop(ctx, keeper);
    fill(cut_fd);
}

static void ranges(Word ctx, Word dir) {
    Word file = open_file(ctx, dir, "mapped-whole", 0);
    Buffer out = {got, 0, Size}, tight = {got, 4, 8};
    assert(!map(ctx, file, Step + 13, 50000));
    same(ctx, file, Step + 13, 50000);
    same(ctx, file, Step + 50012, 1);
    assert(fetch(ctx, file, Step + 12, 1, &out) == Invalid && fetch(ctx, file, Step + 50012, 2, &out) == Invalid);
    assert(fetch(ctx, file, Step + 14, UINTPTR_MAX, &out) == Invalid && fetch(ctx, file, Step + 13, 5, &tight) == 6);
    for (Word advice = 0; advice < 4; ++advice)
        assert(!hirsel_core_host_dir_entry(ctx, 104, file, Step + 5000, (Word[]){40000, advice}, 0).error);
    same(ctx, file, Step + 13, 50000);
    hirsel_core_hostfile_drop(ctx, file);

    file = open_file(ctx, dir, "mapped-huge", 0);
    assert(map(ctx, file, 0, 2UL << 40) == NoMemory && map(ctx, file, UINTPTR_MAX - 5, 10) == Invalid);
    assert(!map(ctx, file, (2UL << 40) - 20, 20) && !fetch(ctx, file, (2UL << 40) - 20, 20, &out));
    hirsel_core_hostfile_drop(ctx, file);
    file = open_file(ctx, dir, "mapped-write", 2);
    assert(map(ctx, file, 0, 1) == 2);
    hirsel_core_hostfile_drop(ctx, file);
}

typedef struct {
    pthread_mutex_t lock;
    pthread_cond_t cond;
    unsigned waiting, gen;
} Barrier;

static void barrier_init(Barrier *b) {
    assert(!pthread_mutex_init(&b->lock, NULL) && !pthread_cond_init(&b->cond, NULL));
    b->waiting = 0;
    b->gen = 0;
}

static void barrier_wait(Barrier *b) {
    assert(!pthread_mutex_lock(&b->lock));
    unsigned gen = b->gen;
    if (++b->waiting == 2) {
        b->waiting = 0;
        ++b->gen;
        assert(!pthread_cond_broadcast(&b->cond));
    } else {
        while (b->gen == gen) assert(!pthread_cond_wait(&b->cond, &b->lock));
    }
    assert(!pthread_mutex_unlock(&b->lock));
}

static void barrier_destroy(Barrier *b) {
    assert(!pthread_cond_destroy(&b->cond) && !pthread_mutex_destroy(&b->lock));
}

typedef struct { Barrier ready; Word dir; } Race;

static uint8_t faulting(Word ctx, Word *result, Word *input) {
    Race *race = (Race *)*input;
    char few[64];
    Word file = open_file(ctx, race->dir, "mapped-cut", 0);
    assert(!map(ctx, file, 0, Size));
    barrier_wait(&race->ready);
    barrier_wait(&race->ready);
    for (int i = 0; i < Rounds; ++i)
        assert(fetch(ctx, file, (Word)(2 + i % 14) * Step, 20, &(Buffer){few, 0, sizeof few}) == Truncated);
    hirsel_core_hostfile_drop(ctx, file);
    *result = Rounds;
    return 0;
}

// Two threads copy at once, and every fault belongs to one of them.
static void threads(Word ctx, Word dir) {
    Race race = {.dir = dir};
    Word input = (Word)&race, result = 0, file = open_file(ctx, dir, "mapped-whole", 0);
    Value word = {8, 8, 8, 0};
    Unit unit = {.bridge = faulting, .layout = {word, word}, .input = {8}, .output = {8}};
    barrier_init(&race.ready);
    assert(!map(ctx, file, 0, Size));
    UnitSpawn child = hirsel_core_spawn_unit(ctx, 10, 65536, &input, &unit, 1);
    assert(child.task && !child.status);
    barrier_wait(&race.ready);
    assert(!ftruncate(cut_fd, Step));
    barrier_wait(&race.ready);
    for (Word i = 0; i < Rounds; ++i) same(ctx, file, i * 4099 % (Size - 300), 1 + i % 300);
    assert(!hirsel_core_join(ctx, child.task, &result, 0).status && result == Rounds);
    hirsel_core_hostfile_drop(ctx, file);
    barrier_destroy(&race.ready);
}

static uint8_t stopped(Word ctx, Word *result, Word *input) {
    (void)result;
    char few[8];
    Buffer out = {few, 0, sizeof few};
    Outcome r = hirsel_core_host_dir_entry(ctx, 103, *input, 0, (Word[]){1, (Word)&out}, 0);
    assert(r.status == 1 && !out.len);
    return r.status;
}

// CONC-7: a read observes a pending cancellation before it copies. Packed code leaves this to the runtime.
static void cancellation(Word ctx, Word dir) {
    Word file = open_file(ctx, dir, "mapped-whole", 0), value;
    Value word = {8, 8, 8, 0};
    assert(!map(ctx, file, 0, Size));
    Spawn child = hirsel_core_spawn(ctx, 10, 65536, &file, stopped, (Layout){word, word}, 0);
    assert(child.task && !child.status);
    hirsel_core_cancel(ctx, child.task);
    Join j = hirsel_core_join(ctx, child.task, &value, 0);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
    same(ctx, file, 0, 20);
    hirsel_core_hostfile_drop(ctx, file);
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    truncation(ctx, dir);
    ranges(ctx, dir);
    threads(ctx, dir);
    cancellation(ctx, dir);
    return 0;
}

enum { Hole, PastEnd, Destination };
static int fatal;

static uint8_t die(Word ctx, Word cfg, Word out) {
    (void)out;
    Word file = open_file(ctx, hirsel_core_entry_grant(cfg, 0, 0), "mapped-cut", 0);
    hole = mmap(NULL, Step, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    char *past = mmap(NULL, 2 * Step, PROT_READ, MAP_SHARED, cut_fd, 0);
    assert(hole != MAP_FAILED && past != MAP_FAILED && !map(ctx, file, 0, Size) && !ftruncate(cut_fd, Step));
    lost(ctx, file, 10 * Step, 20);
    if (fatal == Hole) (void)*(volatile char *)hole;
    if (fatal == PastEnd) (void)*(volatile char *)(past + Step);
    // The copy is active, but the bad address is not in its mapping.
    if (fatal == Destination) fetch(ctx, file, 0, 20, &(Buffer){hole, 0, 20});
    return 0;
}

static void launch(Entry entry) {
    Word params[] = {0, 0}, root[] = {(Word)".", 1};
    Word input[40] = {1048576, [3] = (Word)root, [4] = 1, [7] = (Word)params, [8] = 1};
    assert(!hirsel_core_os_run(input, 0, entry));
}

int main(void) {
    for (Word i = 0; i < Size; ++i) want[i] = (char)(i * 31 + i / 251 + i / Step);
    cut_fd = open("mapped-cut", O_RDWR | O_CREAT | O_TRUNC, 0600);
    whole_fd = open("mapped-whole", O_RDWR | O_CREAT | O_TRUNC, 0600);
    int huge = open("mapped-huge", O_RDWR | O_CREAT | O_TRUNC, 0600);
    assert(cut_fd >= 0 && whole_fd >= 0 && huge >= 0 && !ftruncate(huge, 2L << 40));
    fill(whole_fd);
    for (fatal = Hole; fatal <= Destination; ++fatal) {
        int status;
        fill(cut_fd);
        pid_t child = fork();
        assert(child >= 0);
        if (!child) {
            signal(SIGSEGV, SIG_DFL), signal(SIGBUS, SIG_DFL);
            launch(die);
            _exit(0);
        }
    assert(waitpid(child, &status, 0) == child && WIFSIGNALED(status));
#ifdef __APPLE__
        assert(WTERMSIG(status) == SIGBUS);
#else
        assert(WTERMSIG(status) == (fatal == PastEnd ? SIGBUS : SIGSEGV));
#endif
    }
    fill(cut_fd);
    struct sigaction action = {.sa_sigaction = prior, .sa_flags = SA_SIGINFO};
    assert(!sigaction(SIGSEGV, &action, 0) && !sigaction(SIGBUS, &action, 0));
    launch(exercise);
    unlink("mapped-cut"), unlink("mapped-whole"), unlink("mapped-huge"), unlink("mapped-write");
    puts("Mapped reads of cut files, outside faults, ranges, limits, unmapping, concurrent faults and cancellation passed");
}
