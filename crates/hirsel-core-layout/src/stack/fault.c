#define _GNU_SOURCE
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <sys/ucontext.h>

#pragma GCC visibility push(hidden)

typedef void (*hs_fault_fn)(int, siginfo_t *, void *);
_Static_assert(ATOMIC_POINTER_LOCK_FREE == 2, "signal entry must be lock free");
static _Atomic(hs_fault_fn) handler;

// Only the installer reads the action returned by sigaction, under ARM_LOCK.
struct sigaction hs_fault_replaced;

void hs_fault_entry(int signal, siginfo_t *info, void *context) {
    atomic_load_explicit(&handler, memory_order_acquire)(signal, info, context);
}

int hs_fault_arm(uint32_t signal, hs_fault_fn policy) {
    struct sigaction action = {0};
    action.sa_flags = SA_SIGINFO | SA_ONSTACK;
    action.sa_sigaction = hs_fault_entry;
    sigemptyset(&action.sa_mask);
    atomic_store_explicit(&handler, policy, memory_order_release);
    return sigaction(signal, &action, &hs_fault_replaced);
}

#ifdef __APPLE__
#define PC(uc) ((uc)->uc_mcontext->__ss.__pc)
#define SP(uc) ((uc)->uc_mcontext->__ss.__sp)
#elif defined(__x86_64__)
#define PC(uc) ((uc)->uc_mcontext.gregs[REG_RIP])
#define SP(uc) ((uc)->uc_mcontext.gregs[REG_RSP])
#elif defined(__aarch64__)
#define PC(uc) ((uc)->uc_mcontext.pc)
#define SP(uc) ((uc)->uc_mcontext.sp)
#else
#error unsupported ucontext
#endif

void hs_ucontext_pcsp(const void *context, uintptr_t out[2]) {
    const ucontext_t *uc = context;
    out[0] = PC(uc);
    out[1] = SP(uc);
}

void hs_ucontext_redirect(void *context, uintptr_t sp, uintptr_t pc) {
    ucontext_t *uc = context;
    SP(uc) = sp;
    PC(uc) = pc;
}

#pragma GCC visibility pop
