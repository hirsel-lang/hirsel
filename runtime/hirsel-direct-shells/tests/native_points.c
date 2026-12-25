#define _GNU_SOURCE
#include <assert.h>
#include <pthread.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

/* Runs the shipped `memory_point` of programs without Tasks as a compiler worker reaches it:
 * on a second thread, while the boot thread is dispatching. Standard output is the report.
 * Then 4 and 8 workers call it and `memory_cache` while the boot thread writes records. */
__asm__(".section .text.memory_point,\"ax\"\n"
        "memory_point:\n"
        ".section .text.memory_cache,\"ax\"\n"
        "memory_cache:\n"
        ".include \"compiler/hirsel-compiler/native_heap.s\"\n"
        ".att_syntax\n.text\n");

typedef uint64_t Word;
static Word *const state = (Word *)0x3ff000;
enum { POINTS = 2272 / 8, DISPATCHING = 2312 / 8, BOOT = 2320 / 8, WORKERS = 2344 / 8 };

static void point(const char *name) {
    const Word words[3] = {(Word)name, strlen(name), 7};
    const Word *given = words;
    __asm__ volatile("call memory_point" : "+D"(given) : : "rax", "rbx", "rcx", "rdx", "rsi",
                     "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15", "xmm0", "cc", "memory");
}

static void *work(void *page) {
    Word before[512];
    memcpy(before, page, 4096);
    point("worker");
    Word *now = page;
    assert(now[5] && !before[5]);
    before[5] = now[5];
    assert(!memcmp(before, page, 4096));
    return 0;
}

struct Out {
    Word value, status;
};
extern struct Out memory_cache(const Word *words);

enum { MOST = 8, CALLS = 20000, RECORDS = 1000, RECORD = 288 };
static pthread_barrier_t start, storm, done;
static int writing;

static void *calls(void *raw) {
    const Word words[5] = {(Word)"stray", 5, 1, 1, 1};
    for (int round = 0; round < 2; round++) {
        pthread_barrier_wait(round ? &storm : &start);
        for (int i = 0; i < CALLS || __atomic_load_n(&writing, __ATOMIC_ACQUIRE); i++) {
            point("stray");
            struct Out got = memory_cache(words);
            assert(got.value == 0 && got.status == 0);
        }
        pthread_barrier_wait(&done);
    }
    return raw;
}

/* Workers set the skipped word and nothing else, so every record is the boot thread's. */
static void contend(Word *page, Word workers) {
    pthread_t threads[MOST];
    Word before[512];
    const int out = memfd_create("points", MFD_CLOEXEC);
    assert(out >= 0);
    memset(page, 0, 4096);
    page[0] = 0x504d4c4553524948;
    page[2] = 0x100000002;
    page[3] = 4096;
    page[256] = out;
    state[WORKERS] = workers;
    assert(!pthread_barrier_init(&start, 0, workers + 1));
    assert(!pthread_barrier_init(&storm, 0, workers + 1));
    assert(!pthread_barrier_init(&done, 0, workers + 1));
    for (Word i = 0; i < workers; i++) assert(!pthread_create(threads + i, 0, calls, 0));
    assert(!mprotect(state, 4096, PROT_READ));

    point("boot");
    memcpy(before, page, 4096);
    assert(before[4] == 1 && !before[5]);
    pthread_barrier_wait(&start);
    pthread_barrier_wait(&done);
    assert(page[5] == 1);
    before[5] = 1;
    assert(!memcmp(before, page, 4096));

    __atomic_store_n(&writing, 1, __ATOMIC_RELEASE);
    pthread_barrier_wait(&storm);
    for (int i = 1; i < RECORDS; i++) point("boot");
    __atomic_store_n(&writing, 0, __ATOMIC_RELEASE);
    pthread_barrier_wait(&done);
    for (Word i = 0; i < workers; i++) assert(!pthread_join(threads[i], 0));
    assert(!mprotect(state, 4096, PROT_READ | PROT_WRITE));

    assert(lseek(out, 0, SEEK_END) == RECORDS * RECORD);
    for (Word i = 0; i < RECORDS; i++) {
        Word r[RECORD / 8];
        assert(pread(out, r, RECORD, i * RECORD) == RECORD);
        assert(r[0] == 0x504d4c4553524948 && r[35] == r[0] && r[1] == RECORD);
        assert(r[2] == 0x100000002 && r[3] == 4096);
        assert(r[4] == i && r[5] == (i > 0) && r[6] == 7);
        for (int k = 7; k < 14; k++) assert(r[k] == before[k]);
        assert(r[14] == workers && !r[15] && !r[16]);
        assert(r[17] == 4 && !memcmp(r + 18, "boot\0\0\0", 8));
        for (int k = 19; k < 26; k++) assert(!r[k]);
    }
    assert(!pthread_barrier_destroy(&start));
    assert(!pthread_barrier_destroy(&storm));
    assert(!pthread_barrier_destroy(&done));
    close(out);
}

int main(void) {
    void *at = mmap(state, 4096, 3, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
    assert(at == (void *)state);
    point("unopened");
    Word *page = mmap(0, 4096, 3, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(page != MAP_FAILED);
    page[0] = 0x504d4c4553524948;
    page[2] = 0x100000002;
    page[3] = 4096;
    page[256] = STDOUT_FILENO;
    state[POINTS] = (Word)page;
    state[DISPATCHING] = 1;
    __asm__("movq %%fs:0, %0" : "=r"(state[BOOT]));
    state[WORKERS] = 2;
    pthread_t thread;
    assert(!pthread_create(&thread, 0, work, page));
    assert(!pthread_join(thread, 0));
    point("boot");
    contend(page, 4);
    contend(page, 8);
    return 0;
}
