#define _GNU_SOURCE
#include <elf.h>
#include <signal.h>
#include <stdint.h>
#include <sys/auxv.h>
#include <errno.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <stdbool.h>
#include <stddef.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <unistd.h>

#if !defined(__linux__) || !defined(__x86_64__) || defined(__ILP32__)
#error "The private static worker requires Linux x86-64 LP64"
#endif

#define LOAD(field) BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, field))
#define EQ(value, yes, no) BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, value, yes, no)
#define RETURN(value) BPF_STMT(BPF_RET | BPF_K, value)
#define ALLOW(call) EQ(SYS_##call, 0, 1), RETURN(SECCOMP_RET_ALLOW)
#define DENY RETURN(SECCOMP_RET_ERRNO | EPERM)

static struct sock_filter final_filter[] = {
    LOAD(arch),
    EQ(AUDIT_ARCH_X86_64, 1, 0),
    RETURN(SECCOMP_RET_KILL_PROCESS),
    LOAD(nr),
    EQ(SYS_mmap, 0, 7),
    LOAD(args[3]),
    BPF_JUMP(BPF_JMP | BPF_JSET | BPF_K, MAP_FIXED, 0, 1),
    DENY,
    LOAD(args[2]),
    BPF_JUMP(BPF_JMP | BPF_JSET | BPF_K, PROT_EXEC, 0, 1),
    DENY,
    RETURN(SECCOMP_RET_ALLOW),
    ALLOW(read), ALLOW(write), ALLOW(readv), ALLOW(writev),
    ALLOW(close), ALLOW(fstat), ALLOW(lseek),
    ALLOW(brk), ALLOW(munmap), ALLOW(madvise), ALLOW(futex),
    ALLOW(rt_sigaction), ALLOW(rt_sigprocmask), ALLOW(rt_sigreturn),
    ALLOW(sigaltstack), ALLOW(getpid), ALLOW(gettid),
    ALLOW(clock_gettime), ALLOW(gettimeofday), ALLOW(getrandom),
    ALLOW(sched_getaffinity), ALLOW(sched_yield), ALLOW(getrusage),
    ALLOW(exit), ALLOW(exit_group),
    DENY,
};

extern const Elf64_Ehdr __ehdr_start __attribute__((visibility("hidden")));

static bool relro_span(uintptr_t *begin, uintptr_t *end) {
    const Elf64_Ehdr *header = &__ehdr_start;
    uintptr_t base = (uintptr_t)header;
    if (header->e_type != ET_DYN || header->e_machine != EM_X86_64 ||
        header->e_phentsize != sizeof(Elf64_Phdr) || !header->e_phnum ||
        getauxval(AT_PAGESZ) != 4096 || header->e_phoff > UINTPTR_MAX - base)
        return false;
    const Elf64_Phdr *ph = (const Elf64_Phdr *)(base + header->e_phoff);
    if ((uintptr_t)ph != getauxval(AT_PHDR) || header->e_phnum != getauxval(AT_PHNUM))
        return false;
    const Elf64_Phdr *relro = NULL;
    for (unsigned i = 0; i < header->e_phnum; ++i) {
        if (ph[i].p_type != PT_GNU_RELRO) continue;
        if (relro) return false;
        relro = &ph[i];
    }
    if (!relro || !relro->p_memsz || relro->p_vaddr > UINTPTR_MAX - base)
        return false;
    *begin = base + relro->p_vaddr;
    if (relro->p_memsz > UINTPTR_MAX - *begin) return false;
    *end = *begin + relro->p_memsz;
    if (*end & 4095) return false;
    for (unsigned i = 0; i < header->e_phnum; ++i) {
        if (ph[i].p_type == PT_LOAD && ph[i].p_flags == (PF_R | PF_W) &&
            ph[i].p_vaddr == relro->p_vaddr && ph[i].p_memsz == relro->p_memsz)
            return true;
    }
    return false;
}

bool hirsel_sh4_ready(void) {
    if (!environ || environ[0]) return false;
    // The pinned static PIE dedicates one writable LOAD to relocations.
    // Finish them before the final filter permanently denies mprotect.
    uintptr_t begin, end;
    if (!relro_span(&begin, &end)) return false;
    uintptr_t page = begin & ~(uintptr_t)4095;
    if (mprotect((void *)page, end - page, PROT_READ) != 0) return false;

    const struct sock_fprog program = {
        .len = sizeof final_filter / sizeof final_filter[0],
        .filter = final_filter,
    };
    if (syscall(SYS_seccomp, SECCOMP_SET_MODE_FILTER, SECCOMP_FILTER_FLAG_TSYNC,
                &program) != 0) return false;
    return write(STDERR_FILENO, "HLLVMRD1", 8) == 8 && close(STDERR_FILENO) == 0;
}

// Test invocation only. A successful store must return to the caller as failure.
static volatile unsigned char *volatile probe;

static void fault(int sig, siginfo_t *info, void *unused) {
    (void)unused;
    if (sig != SIGSEGV || info->si_code != SEGV_ACCERR || info->si_addr != probe ||
        write(STDOUT_FILENO, "ACCERR01", 8) != 8)
        _exit(71);
    _exit(73);
}

void hirsel_relro_law(void) {
    uintptr_t begin, end;
    struct sigaction action = { .sa_sigaction = fault, .sa_flags = SA_SIGINFO };
    if (!relro_span(&begin, &end) || sigemptyset(&action.sa_mask) ||
        sigaction(SIGSEGV, &action, NULL))
        _exit(72);
    probe = (volatile unsigned char *)begin;
    *probe = *probe;
}
