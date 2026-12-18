#define _GNU_SOURCE
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <sys/ucontext.h>

#pragma GCC visibility push(hidden)

typedef void (*hs_fault_fn)(int, siginfo_t *, void *);
_Static_assert(ATOMIC_POINTER_LOCK_FREE == 2, "signal entry must be lock free");
static _Atomic(hs_fault_fn) handler;
static struct sigaction action;

static void fault_entry(int signal, siginfo_t *info, void *context) {
    atomic_load_explicit(&handler, memory_order_acquire)(signal, info, context);
}

int hs_fault_is_entry(uintptr_t addr) {
    return addr == (uintptr_t)fault_entry;
}

int hs_fault_arm(uint32_t signal, hs_fault_fn policy, struct sigaction *replaced) {
    action.sa_flags = SA_SIGINFO | SA_ONSTACK;
    action.sa_sigaction = fault_entry;
    atomic_store_explicit(&handler, policy, memory_order_release);
    return sigaction(signal, &action, replaced);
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

uintptr_t hs_ucontext_pc(const void *context) {
    return PC((const ucontext_t *)context);
}

void hs_ucontext_redirect(void *context, uintptr_t sp, uintptr_t pc) {
    ucontext_t *uc = context;
    SP(uc) = sp;
    PC(uc) = pc;
}

#pragma GCC visibility pop
