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

extern uint64_t hirsel_core_weave(uint64_t, uint64_t, uint64_t, uint64_t,
                                  uint64_t, uint64_t, uint64_t, uint64_t);

#if defined(__linux__) && defined(__x86_64__)
// Calls with a value in each register that a function must keep.
extern uint64_t hold(const uint64_t args[8]);
__asm__(".text\n"
        "hold:\n"
        ".cfi_startproc\n"
        "push %rbx\n.cfi_adjust_cfa_offset 8\n"
        "push %r12\n.cfi_adjust_cfa_offset 8\n"
        "push %r13\n.cfi_adjust_cfa_offset 8\n"
        "push %r14\n.cfi_adjust_cfa_offset 8\n"
        "push %r15\n.cfi_adjust_cfa_offset 8\n"
        "mov $1003,%ebx\nmov $1012,%r12d\nmov $1013,%r13d\nmov $1014,%r14d\nmov $1015,%r15d\n"
        "push 56(%rdi)\n.cfi_adjust_cfa_offset 8\n"
        "push 48(%rdi)\n.cfi_adjust_cfa_offset 8\n"
        "mov 40(%rdi),%r9\nmov 32(%rdi),%r8\nmov 24(%rdi),%rcx\n"
        "mov 16(%rdi),%rdx\nmov 8(%rdi),%rsi\nmov (%rdi),%rdi\n"
        "call hirsel_core_weave\n"
        "add $16,%rsp\n.cfi_adjust_cfa_offset -16\n"
        "xor %ecx,%ecx\n"
        "cmp $1003,%rbx\ncmovne %rcx,%rax\n"
        "cmp $1012,%r12\ncmovne %rcx,%rax\n"
        "cmp $1013,%r13\ncmovne %rcx,%rax\n"
        "cmp $1014,%r14\ncmovne %rcx,%rax\n"
        "cmp $1015,%r15\ncmovne %rcx,%rax\n"
        "pop %r15\n.cfi_adjust_cfa_offset -8\n"
        "pop %r14\n.cfi_adjust_cfa_offset -8\n"
        "pop %r13\n.cfi_adjust_cfa_offset -8\n"
        "pop %r12\n.cfi_adjust_cfa_offset -8\n"
        "pop %rbx\n.cfi_adjust_cfa_offset -8\n"
        "ret\n"
        ".cfi_endproc\n");

static _Unwind_Reason_Code held(struct _Unwind_Context *ctx, void *arg) {
    if (_Unwind_GetRegionStart(ctx) != (uintptr_t)hold) return _URC_NO_REASON;
    static const int registers[] = {3, 12, 13, 14, 15};
    unsigned *kept = arg;
    for (int i = 0; i < 5; ++i)
        *kept += _Unwind_GetGR(ctx, registers[i]) == 1000u + registers[i];
    return _URC_NORMAL_STOP;
}
#else
static uint64_t hold(const uint64_t v[8]) {
    return hirsel_core_weave(v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]);
}
#endif

static unsigned steps, unwound;
uint64_t step(uint64_t x) {
    ++steps;
#if defined(__linux__) && defined(__x86_64__)
    unsigned kept = 0;
    _Unwind_Backtrace(held, &kept);
    unwound += kept == 5;
#else
    ++unwound;
#endif
    return x * 5 + 1;
}

static int weaves(void) {
    const uint64_t v[8] = {3, 11, 7, 29, 13, 17, 90, 9};
    uint64_t x = v[0], y = v[1];
    for (uint64_t i = 0; i < v[7]; ++i) {
        uint64_t t = x + v[2] * i;
        x = y ^ v[3];
        y = (t + (x + v[4]) * 5 + 1) & 0xffffff;
        if (i % 2 || x > v[6]) y += v[5];
        else x += v[6];
    }
    uint64_t want = x * 3 + y + v[0] + v[2] * v[3] + v[4] * v[5];
    return hold(v) == want && steps == v[7] && unwound == steps;
}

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
    if (!weaves()) return 1;
    puts("values and saved registers survived a loop of calls, and unwound");
}
