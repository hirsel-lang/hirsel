#define _GNU_SOURCE
#include <errno.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <sched.h>
#include <stddef.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <unistd.h>

// The filter an operator supplies for `verify`. Holds it open as descriptor 9 for bwrap's
// --seccomp, sets the core limit and runs the command. The first argument names one refusal
// to leave out.
#ifdef __x86_64__
#define ARCH AUDIT_ARCH_X86_64
#else
#define ARCH AUDIT_ARCH_AARCH64
#endif
#define FIELD(name) BPF_STMT(BPF_LD|BPF_W|BPF_ABS, offsetof(struct seccomp_data, name))
#define ANSWER(errno_) BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ERRNO | (errno_))

static struct sock_filter rules[256];
static unsigned short count;
static void add(struct sock_filter rule) { rules[count++] = rule; }
static void refuse(unsigned nr) {
    add((struct sock_filter)BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, nr, 0, 1));
    add((struct sock_filter)ANSWER(EPERM));
}

int main(int argc, char **argv) {
    if (argc < 3) return 2;
    const char *without = argv[1];
#define WITH(name) if (strcmp(without, name))
    WITH("arch") {
        add((struct sock_filter)FIELD(arch));
        add((struct sock_filter)BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, ARCH, 1, 0));
        add((struct sock_filter)ANSWER(EPERM));
    }
    add((struct sock_filter)FIELD(nr));
    WITH("arch") {
        add((struct sock_filter)BPF_JUMP(BPF_JMP|BPF_JGE|BPF_K, 0x40000000, 0, 1));
        add((struct sock_filter)ANSWER(EPERM));
    }
    WITH("socket") refuse(SYS_socket);
    WITH("socketpair") refuse(SYS_socketpair);
    WITH("fork") {
#ifdef SYS_fork
        refuse(SYS_fork);
        refuse(SYS_vfork);
#endif
        add((struct sock_filter)BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, SYS_clone3, 0, 1));
        add((struct sock_filter)ANSWER(ENOSYS));
        add((struct sock_filter)BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, SYS_clone, 0, 4));
        add((struct sock_filter)FIELD(args[0]));
        add((struct sock_filter)BPF_JUMP(BPF_JMP|BPF_JSET|BPF_K, CLONE_THREAD, 1, 0));
        add((struct sock_filter)ANSWER(EPERM));
        add((struct sock_filter)BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ALLOW));
    }
    WITH("shared") {
        static const int calls[] = {
            SYS_shmget, SYS_shmat, SYS_shmctl, SYS_semget, SYS_semop, SYS_semtimedop, SYS_semctl,
            SYS_msgget, SYS_msgsnd, SYS_msgrcv, SYS_msgctl, SYS_mq_open, SYS_add_key, SYS_request_key,
            SYS_keyctl, SYS_io_uring_setup, SYS_memfd_create, SYS_unshare,
        };
        for (size_t i = 0; i < sizeof calls / sizeof *calls; ++i) refuse(calls[i]);
        WITH("mq_unlink") refuse(SYS_mq_unlink);
        WITH("setns") refuse(SYS_setns);
        WITH("io_uring_enter") refuse(SYS_io_uring_enter);
        WITH("io_uring_register") refuse(SYS_io_uring_register);
    }
    WITH("core") {
#ifdef SYS_setrlimit
        refuse(SYS_setrlimit);
#endif
        add((struct sock_filter)BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, SYS_prlimit64, 0, 6));
        add((struct sock_filter)FIELD(args[2]));
        add((struct sock_filter)BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, 0, 4, 0));
        add((struct sock_filter)FIELD(args[1]));
        add((struct sock_filter)BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K, RLIMIT_CORE, 0, 1));
        add((struct sock_filter)ANSWER(EPERM));
        add((struct sock_filter)BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ALLOW));
    }
    add((struct sock_filter)BPF_STMT(BPF_RET|BPF_K, SECCOMP_RET_ALLOW));
    int fd = memfd_create("filter", 0);
    if (fd < 0 || write(fd, rules, count * sizeof *rules) != (ssize_t)(count * sizeof *rules)) return 2;
    if (dup2(fd, 9) != 9 || lseek(9, 0, SEEK_SET)) return 2;
    struct rlimit core = {1, 1};
    if (strcmp(without, "limit") && setrlimit(RLIMIT_CORE, &core)) return 2;
    execvp(argv[2], argv + 2);
    return 2;
}
