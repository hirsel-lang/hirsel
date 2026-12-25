#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

/* Exercises the shipped `free_list` routine in compiler/hirsel-compiler/native_heap.s across:
 * 1. Fast path for uncharged class-2 headers (with epoch reset and HEADER_FREE push).
 * 2. Null list pointer and null data buffer (both uncharged and charged headers).
 * 3. Accounting for charged class-2 headers (root and open bound frame) and non-class-2 headers.
 * 4. Multi-threaded fallback (boot-owned block skipped, worker-owned block freed to worker heap).
 * 5. Tracing enabled (both buffer and header trace records emitted on fd 198). */
__asm__(".section .text.free_list,\"ax\"\n"
        "free_list:\n"
        ".include \"compiler/hirsel-compiler/native_heap.s\"\n"
        ".att_syntax\n.text\n");

typedef uint64_t Word;

static Word *const state = (Word *)0x3ff000;

enum {
    LIMIT_W = 24 / 8,
    BOUND_W = 32 / 8,
    FREE_W = 64 / 8,
    HEADER_CLASS = 2,
    HEADER_FREE_W = FREE_W + HEADER_CLASS,
    OBSERVE_W = 2304 / 8,
    MT_FLAG_W = 2312 / 8,
    BOOT_TID_W = 2320 / 8,
    WORKERS_W = 2344 / 8,
    WORKER_TIDS_W = 2368 / 8,
    WORKER_STATES_W = 2624 / 8,
};

struct TraceRecord {
    Word ns;
    Word ptr;
    Word size;
    Word cls;
    Word caller;
};

static void call_free_list(void *hdr) {
    Word rax_out = 1;
    Word rdx_out = 1;
    void *arg = hdr;
    __asm__ volatile("call free_list"
                     : "=a"(rax_out), "=d"(rdx_out), "+D"(arg)
                     :
                     : "rcx", "rsi", "r8", "r9", "r10", "r11", "xmm0", "cc", "memory");
    assert(rax_out == 0);
    assert(rdx_out == 0);
}

static void reset_state(Word *s) {
    memset(s, 0, 4096);
}

struct WorkerArgs {
    Word *worker_state;
    Word *buf_block;
    Word *hdr_block;
};

static void *worker_free_thread(void *raw) {
    struct WorkerArgs *a = raw;
    Word tid = 0;
    __asm__("movq %%fs:0, %0" : "=r"(tid));
    state[WORKER_TIDS_W] = tid;
    state[WORKER_STATES_W] = (Word)a->worker_state;
    state[WORKERS_W] = 1;
    call_free_list(a->hdr_block + 2);
    return 0;
}

static ssize_t read_full(int fd, void *buf, size_t n) {
    size_t got = 0;
    while (got < n) {
        ssize_t r = read(fd, (char *)buf + got, n - got);
        if (r < 0 && errno == EINTR) continue;
        if (r <= 0) return (ssize_t)got;
        got += (size_t)r;
    }
    return (ssize_t)got;
}

int main(void) {
    void *at = mmap(state, 4096, 3, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
    assert(at == (void *)state);
    Word *worker_state = mmap(0, 4096, 3, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(worker_state != MAP_FAILED);

    /* Aligned backing blocks: 16-byte allocation header + payload. */
    _Alignas(16) Word buf_block[16];
    _Alignas(16) Word hdr_block[8];

    /* 1. Fast path: uncharged class-2 header with epoch and non-null buffer. */
    reset_state(state);
    state[LIMIT_W] = 1000;
    const Word sentinel = 0x1234567800ULL;
    state[HEADER_FREE_W] = sentinel;
    memset(buf_block, 0, sizeof(buf_block));
    memset(hdr_block, 0, sizeof(hdr_block));
    buf_block[0] = 0x300ULL | 4ULL;
    buf_block[1] = 64;
    hdr_block[0] = 0x300ULL | HEADER_CLASS;
    hdr_block[1] = 0;
    hdr_block[2] = (Word)(buf_block + 2);
    call_free_list(hdr_block + 2);
    assert(state[LIMIT_W] == 936);
    assert(state[FREE_W + 4] == (Word)buf_block);
    assert(buf_block[0] == 4);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS);
    assert(hdr_block[1] == sentinel);

    /* 2. Null pointer and null buffers (uncharged and charged headers). */
    reset_state(state);
    state[LIMIT_W] = 500;
    state[HEADER_FREE_W] = sentinel;
    call_free_list(0);
    assert(state[LIMIT_W] == 500);
    assert(state[HEADER_FREE_W] == sentinel);

    memset(hdr_block, 0, sizeof(hdr_block));
    hdr_block[0] = 0x500ULL | HEADER_CLASS;
    hdr_block[1] = 0;
    hdr_block[2] = 0; /* null data buffer */
    call_free_list(hdr_block + 2);
    assert(state[LIMIT_W] == 500);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS);
    assert(hdr_block[1] == sentinel);

    memset(hdr_block, 0, sizeof(hdr_block));
    hdr_block[0] = 0x600ULL | HEADER_CLASS;
    hdr_block[1] = 48; /* charged header with null buffer */
    hdr_block[2] = 0;
    state[HEADER_FREE_W] = sentinel;
    call_free_list(hdr_block + 2);
    assert(state[LIMIT_W] == 452);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS);
    assert(hdr_block[1] == sentinel);

    /* 3. Accounting: charged class-2 header (root + open bound) and non-class-2 header. */
    reset_state(state);
    state[LIMIT_W] = 500;
    state[HEADER_FREE_W] = sentinel;
    buf_block[0] = 0x200ULL | 4ULL;
    buf_block[1] = 32;
    hdr_block[0] = 0x200ULL | HEADER_CLASS;
    hdr_block[1] = 96;
    hdr_block[2] = (Word)(buf_block + 2);
    call_free_list(hdr_block + 2);
    assert(state[LIMIT_W] == 372);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS);
    assert(hdr_block[1] == sentinel);

    /* Open bound frame: header predates bound (epoch 0x100 < 0x200), buffer is inside (0x200). */
    reset_state(state);
    Word bound_frame[3] = {400, 0, 0x200ULL};
    state[LIMIT_W] = 100;
    state[BOUND_W] = (Word)bound_frame;
    state[HEADER_FREE_W] = sentinel;
    buf_block[0] = 0x200ULL | 4ULL;
    buf_block[1] = 32;
    hdr_block[0] = 0x100ULL | HEADER_CLASS;
    hdr_block[1] = 80;
    hdr_block[2] = (Word)(buf_block + 2);
    call_free_list(hdr_block + 2);
    assert(state[LIMIT_W] == 68);
    assert(bound_frame[0] == 320);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS);
    assert(hdr_block[1] == sentinel);

    /* Non-class-2 uncharged header must route through ordinary release to class 3. */
    reset_state(state);
    state[HEADER_FREE_W] = sentinel;
    hdr_block[0] = 0x400ULL | 3ULL;
    hdr_block[1] = 0;
    hdr_block[2] = 0;
    call_free_list(hdr_block + 2);
    assert(state[HEADER_FREE_W] == sentinel);
    assert(state[FREE_W + 3] == (Word)hdr_block);
    assert(hdr_block[0] == 3);
    assert(hdr_block[1] == 0);

    /* 4. Multi-threaded fallback: boot-owned block skipped, worker-owned freed to worker heap. */
    reset_state(state);
    reset_state(worker_state);
    state[MT_FLAG_W] = 1;
    __asm__("movq %%fs:0, %0" : "=r"(state[BOOT_TID_W]));
    state[HEADER_FREE_W] = sentinel;
    hdr_block[0] = 0x100ULL | HEADER_CLASS; /* bit 63 clear => boot-owned */
    hdr_block[1] = 0;
    hdr_block[2] = 0;
    call_free_list(hdr_block + 2);
    assert(state[HEADER_FREE_W] == sentinel);
    assert(hdr_block[0] == (0x100ULL | HEADER_CLASS));

    const Word worker_sentinel = 0x9988776600ULL;
    worker_state[HEADER_FREE_W] = worker_sentinel;
    buf_block[0] = (1ULL << 63) | 4ULL;
    buf_block[1] = 0;
    hdr_block[0] = (1ULL << 63) | 0x300ULL | HEADER_CLASS;
    hdr_block[1] = 0;
    hdr_block[2] = (Word)(buf_block + 2);
    struct WorkerArgs wa = {worker_state, buf_block, hdr_block};
    pthread_t th;
    assert(pthread_create(&th, 0, worker_free_thread, &wa) == 0);
    assert(pthread_join(th, 0) == 0);
    assert(state[HEADER_FREE_W] == sentinel);
    assert(worker_state[FREE_W + 4] == (Word)buf_block);
    assert(buf_block[0] == 4);
    assert(worker_state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS);
    assert(hdr_block[1] == worker_sentinel);

    /* 5. Tracing enabled: both buffer and header release records emitted on fd 198. */
    reset_state(state);
    int pfd[2];
    assert(pipe2(pfd, O_NONBLOCK) == 0);
    assert(dup2(pfd[1], 198) == 198);
    state[OBSERVE_W] = 0x10000000ULL;
    state[HEADER_FREE_W] = sentinel;
    buf_block[0] = 0x200ULL | 4ULL;
    buf_block[1] = 0;
    hdr_block[0] = 0x200ULL | HEADER_CLASS;
    hdr_block[1] = 0;
    hdr_block[2] = (Word)(buf_block + 2);
    call_free_list(hdr_block + 2);

    struct TraceRecord recs[3];
    ssize_t got = read_full(pfd[0], recs, sizeof(struct TraceRecord) * 2);
    assert(got == (ssize_t)(sizeof(struct TraceRecord) * 2));
    char extra = 0;
    assert(read(pfd[0], &extra, 1) == -1 && (errno == EAGAIN || errno == EWOULDBLOCK));
    assert(recs[0].ptr == (Word)(buf_block + 2));
    assert(recs[0].size == 256 && recs[0].cls == 256);
    assert((recs[0].caller >> 63) == 1);
    assert(recs[1].ptr == (Word)(hdr_block + 2));
    assert(recs[1].size == 256 && recs[1].cls == 256);
    assert((recs[1].caller >> 63) == 1);
    assert(recs[0].caller == recs[1].caller);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS);
    assert(hdr_block[1] == sentinel);

    /* Tracing enabled with null buffer: exactly 1 record (header release). */
    state[HEADER_FREE_W] = sentinel;
    hdr_block[0] = 0x300ULL | HEADER_CLASS;
    hdr_block[1] = 0;
    hdr_block[2] = 0;
    call_free_list(hdr_block + 2);
    got = read_full(pfd[0], recs, sizeof(struct TraceRecord));
    assert(got == (ssize_t)sizeof(struct TraceRecord));
    assert(read(pfd[0], &extra, 1) == -1 && (errno == EAGAIN || errno == EWOULDBLOCK));
    assert(recs[0].ptr == (Word)(hdr_block + 2));
    assert(recs[0].size == 256 && recs[0].cls == 256);
    assert((recs[0].caller >> 63) == 1);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS);

    close(198);
    close(pfd[0]);
    close(pfd[1]);
    return 0;
}
