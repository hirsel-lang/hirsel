#define _GNU_SOURCE
#include <assert.h>
#include <pthread.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

/* Runs the shipped `memory_point` of programs without Tasks as a compiler worker reaches it:
 * on a second thread, while the boot thread is dispatching. Standard output is the report. */
__asm__(".section .text.memory_point,\"ax\"\n"
        "memory_point:\n"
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
    return 0;
}
