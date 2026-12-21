#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <unwind.h>

extern uint64_t hirsel_core_inner(void);
extern uint64_t hirsel_core_middle(void);
extern uint64_t hirsel_core_outer(void);

#if defined(__linux__) && defined(__aarch64__)
#include <assert.h>
#include <signal.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <ucontext.h>
#include <unistd.h>

static uintptr_t guard, page;
static int switched;
static unsigned char signal_stack[65536];

// Keep the caller's stack and a frame-pointer sentinel across the call.
extern uint64_t on_stack(void *top);
__asm__(".text\n"
        "on_stack:\n"
        "stp x29,x30,[sp,#-16]!\n"
        "stp x19,x20,[sp,#-16]!\n"
        "mov x19,sp\n"
        "mov x20,x0\n"
        "mov x29,#0x3456\n"
        "mov sp,x20\n"
        "bl hirsel_core_middle\n"
        "cmp sp,x20\n"
        "csel x0,x0,xzr,eq\n"
        "mov x9,#0x3456\n"
        "cmp x29,x9\n"
        "csel x0,x0,xzr,eq\n"
        "mov sp,x19\n"
        "ldp x19,x20,[sp],#16\n"
        "ldp x29,x30,[sp],#16\n"
        "ret\n");

static void fault(int sig, siginfo_t *info, void *raw) {
    ucontext_t *ctx = raw;
    uintptr_t sp = ctx->uc_mcontext.sp;
    const uint32_t *pc = (const uint32_t *)ctx->uc_mcontext.pc;
    _exit(sig == SIGSEGV && info->si_code == SEGV_ACCERR &&
          sp == (uintptr_t)info->si_addr && sp >= guard && sp < guard + page &&
          !(sp & 15) && *pc == 0xf90003ff ? 0 : 1);
}

static void guarded_frame(void) {
    page = sysconf(_SC_PAGESIZE);
    if (page > 16384) return; // A 48 KiB frame cannot skip a 64 KiB guard.
    size_t size = 131072;
    char *stack = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(stack != MAP_FAILED);
    switched = 1;
    assert(on_stack(stack + size) == 1);
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        stack_t alt = {.ss_sp = signal_stack, .ss_size = sizeof signal_stack};
        struct sigaction action = {.sa_sigaction = fault, .sa_flags = SA_SIGINFO | SA_ONSTACK};
        assert(!sigaltstack(&alt, NULL) && !sigaction(SIGSEGV, &action, NULL));
        guard = (uintptr_t)(stack + size) - 2 * page;
        assert(!mprotect((void *)guard, page, PROT_NONE));
        on_stack(stack + size);
        _exit(2);
    }
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    assert(!munmap(stack, size));
    switched = 0;
    printf("48 KiB frame probed %lu-byte guard, aligned SP and preserved saved registers\n", page);
}
#endif

static _Unwind_Reason_Code visit(struct _Unwind_Context *ctx, void *arg) {
    const uintptr_t expected[] = {(uintptr_t)hirsel_core_inner,
                                  (uintptr_t)hirsel_core_middle,
                                  (uintptr_t)hirsel_core_outer};
    unsigned *seen = arg;
    uintptr_t pc = _Unwind_GetRegionStart(ctx);
    if (*seen < 3 && pc == expected[*seen])
        ++*seen;
    else if (*seen && *seen < 3)
        return _URC_FATAL_PHASE1_ERROR;
    return _URC_NO_REASON;
}

uint64_t trace(void) {
#if defined(__linux__) && defined(__aarch64__)
    if (switched) {
        uintptr_t sp;
        __asm__ volatile ("mov %0,sp" : "=r"(sp));
        return !(sp & 15);
    }
#endif
    unsigned seen = 0;
    return _Unwind_Backtrace(visit, &seen) == _URC_END_OF_STACK && seen == 3;
}

int main(void) {
#if defined(__linux__) && defined(__aarch64__)
    guarded_frame();
#endif
    if (!hirsel_core_outer()) return 1;
    puts("_Unwind_Backtrace resolved inner -> middle -> outer, reached end of stack");
}
