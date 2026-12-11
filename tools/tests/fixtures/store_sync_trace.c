// Read-only Linux syscall witness for the Store no-sync law. Every task is
// attached before it runs, and the witness owns the initial child and its wait
// statuses. It never rewrites registers, syscalls, or tracee memory.
#define _GNU_SOURCE
#include <errno.h>
#include <inttypes.h>
#include <limits.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/ptrace.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>
#include <linux/audit.h>
#include <linux/ptrace.h>
#include <linux/sched.h>

struct task {
    pid_t pid;
    bool announced, newborn, waiting;
    // While the tracer finishes one of these syscalls, it stops others at
    // entry. This covers CLONE_FILES without guessing which tasks share fds.
    bool exclusive;
    const char *sync;
    bool missing_fd, async_io;
    char kind, path[PATH_MAX];
    struct stat identity;
    struct task *next;
};

static struct task *tasks, *issuing;
static FILE *record;
static bool root_exec;

static void incomplete(const char *reason) {
    fprintf(stderr, "incomplete Store sync trace: %s\n", reason);
    exit(125); // PTRACE_O_EXITKILL covers the still-traced descendants.
}

static long trace(int request, pid_t pid, uintptr_t address, uintptr_t data) {
    errno = 0;
    long result = ptrace(request, pid, (void *)address, (void *)data);
    if (result == -1 && errno != 0) {
        fprintf(stderr, "ptrace request %#x for task %d: %m\n", request, pid);
        incomplete("tracer lost access to a task");
    }
    return result;
}

static void resume(pid_t pid, int signal) {
    // A tracee can die after waitpid reports a stop and before we resume it.
    // Keep it registered until waitpid reaps it and checks for a pending sync.
    if (ptrace(PTRACE_SYSCALL, pid, NULL, (void *)(intptr_t)signal) < 0 && errno != ESRCH) {
        perror("PTRACE_SYSCALL");
        incomplete("cannot resume traced task");
    }
}

static struct task *task_for(pid_t pid) {
    for (struct task *task = tasks; task; task = task->next)
        if (task->pid == pid) return task;
    struct task *task = calloc(1, sizeof(*task));
    if (!task) incomplete("cannot allocate task state");
    task->pid = pid;
    task->next = tasks;
    tasks = task;
    return task;
}

static void remove_task(struct task *task) {
    struct task **link = &tasks;
    while (*link != task) link = &(*link)->next;
    *link = task->next;
    free(task);
}

static const char *sync_operation(uint64_t nr) {
    switch (nr) {
        case SYS_fsync: return "fsync";
        case SYS_fdatasync: return "fdatasync";
        case SYS_syncfs: return "syncfs";
        case SYS_sync: return "sync";
        case SYS_sync_file_range: return "sync_file_range";
        default: return NULL;
    }
}

static bool replaces_descriptor(uint64_t nr) {
    // Other descriptor-returning syscalls allocate only empty slots. Exec
    // unshares the fd table before closing close-on-exec descriptors.
    return nr == SYS_close || nr == SYS_close_range || nr == SYS_dup2 || nr == SYS_dup3;
}

static bool async_io(uint64_t nr) {
    return nr == SYS_io_uring_setup || nr == SYS_io_uring_enter || nr == SYS_io_uring_register
        || nr == SYS_io_setup || nr == SYS_io_submit;
}

static void sample(struct task *task, int fd, bool global) {
    task->kind = '?';
    task->identity = (struct stat){0};
    task->path[0] = '\0';
    task->missing_fd = false;
    if (global) return;
    char descriptor[64];
    snprintf(descriptor, sizeof(descriptor), "/proc/%d/fd/%d", task->pid, fd);
    if (stat(descriptor, &task->identity) < 0) {
        if (errno != ENOENT) {
            perror(descriptor);
            incomplete("descriptor identity unavailable at syscall entry");
        }
        task->missing_fd = true;
        return;
    }
    mode_t mode = task->identity.st_mode;
    task->kind = S_ISREG(mode) ? 'f' : S_ISDIR(mode) ? 'd' : 'o';
    ssize_t length = readlink(descriptor, task->path, sizeof(task->path));
    if (length < 0 || (size_t)length == sizeof(task->path))
        incomplete("descriptor path unavailable at syscall entry");
    task->path[length] = '\0';
}

static void issue(struct task *task, uint64_t nr, uint64_t arg0) {
    if (task->exclusive || task->async_io) incomplete("missing syscall completion");
    task->async_io = async_io(nr);
    if (nr == SYS_clone || nr == SYS_clone3) {
        uint64_t flags = nr == SYS_clone ? arg0 : (uint64_t)trace(PTRACE_PEEKDATA, task->pid, arg0, 0);
        if (flags & CLONE_UNTRACED) incomplete("untraced clone requested by workload");
    }
    const char *operation = sync_operation(nr);
    task->sync = operation;
    if (operation || replaces_descriptor(nr)) {
        if (issuing) {
            task->waiting = true;
            return;
        }
        issuing = task;
        task->exclusive = true;
        if (operation) sample(task, (int)arg0, nr == SYS_sync);
    }
    resume(task->pid, 0);
}

static struct ptrace_syscall_info syscall_info(pid_t pid) {
    struct ptrace_syscall_info info = {0};
    trace(PTRACE_GET_SYSCALL_INFO, pid, sizeof(info), (uintptr_t)&info);
    if (info.arch != AUDIT_ARCH_X86_64) incomplete("unsupported syscall ABI");
    return info;
}

static void finish(struct task *task, int64_t result) {
    if (task->async_io && result >= 0)
        incomplete("asynchronous I/O enabled in the syscall-only workload");
    task->async_io = false;
    if (task->sync) {
        // If a descriptor was installed into an empty slot concurrently, the
        // current syscall may have found it. Such a result has no identity.
        if (task->missing_fd && result != -EBADF)
            incomplete("a sync used a descriptor absent at entry");
        if (fprintf(record, "%s %" PRId64 " %c %ju %ju %s%c", task->sync, result,
                    task->kind, (uintmax_t)task->identity.st_dev,
                    (uintmax_t)task->identity.st_ino, task->path, '\0') < 0)
            incomplete("cannot write observation");
        task->sync = NULL;
    }
    if (task->exclusive) {
        task->exclusive = false;
        issuing = NULL;
    }
}

static void resume_waiter(void) {
    if (issuing) return;
    for (struct task *task = tasks; task; task = task->next) {
        if (task->waiting) {
            task->waiting = false;
            struct ptrace_syscall_info info = syscall_info(task->pid);
            if (info.op != PTRACE_SYSCALL_INFO_ENTRY) incomplete("lost syscall entry");
            issue(task, info.entry.nr, info.entry.args[0]);
            return;
        }
    }
}

static unsigned long child_event(pid_t pid) {
    unsigned long id;
    trace(PTRACE_GETEVENTMSG, pid, 0, (uintptr_t)&id);
    if (!id || id > INT_MAX) incomplete("invalid task id in ptrace event");
    return id;
}

int main(int argc, char **argv) {
    if (argc < 4) incomplete("usage: store-sync-trace RECORD PIDFILE PROGRAM [ARG ...]");
    record = fopen(argv[1], "w");
    if (!record) incomplete("cannot open trace output");
    pid_t root = fork();
    if (root < 0) incomplete("cannot fork tracee");
    if (root == 0) {
        fclose(record);
        trace(PTRACE_TRACEME, 0, 0, 0);
        raise(SIGSTOP);
        execvp(argv[3], argv + 3);
        perror(argv[3]);
        _exit(126);
    }
    int status;
    if (waitpid(root, &status, 0) != root || !WIFSTOPPED(status) || WSTOPSIG(status) != SIGSTOP)
        incomplete("missing initial trace stop");
    trace(PTRACE_SETOPTIONS, root, 0, PTRACE_O_EXITKILL | PTRACE_O_TRACESYSGOOD |
          PTRACE_O_TRACEFORK | PTRACE_O_TRACEVFORK | PTRACE_O_TRACECLONE | PTRACE_O_TRACEEXEC);
    task_for(root)->announced = true;
    FILE *pidfile = fopen(argv[2], "wx");
    if (!pidfile || fprintf(pidfile, "%d\n", root) < 0 || fclose(pidfile) != 0)
        incomplete("cannot publish the owned child pid");
    resume(root, 0);

    int outcome = -1;
    while (tasks) {
        pid_t pid = waitpid(-1, &status, __WALL);
        if (pid < 0 && errno == EINTR) continue;
        if (pid < 0) incomplete("a task was not reaped");
        struct task *task = task_for(pid);
        if (WIFEXITED(status) || WIFSIGNALED(status)) {
            if (!task->announced || task->sync || task->async_io)
                incomplete("task exited with an unobserved operation");
            if (pid == root)
                outcome = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
            if (issuing == task) issuing = NULL;
            remove_task(task);
            resume_waiter();
            continue;
        }
        if (!WIFSTOPPED(status)) incomplete("unexpected wait status");
        int signal = WSTOPSIG(status);
        unsigned int event = (unsigned int)status >> 16;
        if (!task->announced) {
            if (signal != SIGSTOP || event) incomplete("missing child creation event");
            task->newborn = true;
            continue; // The new child's stop can precede its parent's event.
        }
        if (signal == (SIGTRAP | 0x80)) {
            struct ptrace_syscall_info info = syscall_info(pid);
            if (info.op == PTRACE_SYSCALL_INFO_ENTRY) {
                if (info.entry.nr >= 0x40000000) incomplete("unsupported syscall number");
                issue(task, info.entry.nr, info.entry.args[0]);
                continue;
            }
            if (info.op != PTRACE_SYSCALL_INFO_EXIT) incomplete("unexpected syscall stop");
            finish(task, info.exit.rval);
            resume_waiter();
            signal = 0;
        } else if (event == PTRACE_EVENT_FORK || event == PTRACE_EVENT_VFORK || event == PTRACE_EVENT_CLONE) {
            struct task *child = task_for((pid_t)child_event(pid));
            if (child->announced) incomplete("duplicate child creation event");
            child->announced = true;
            if (child->newborn) resume(child->pid, 0);
            signal = 0;
        } else if (event == PTRACE_EVENT_EXEC) {
            pid_t former = (pid_t)child_event(pid);
            if (former != pid) {
                // Exec from a nonleader takes over the leader's TID.
                struct task *thread = task_for(former);
                if (!thread->announced || thread->sync || thread->async_io ||
                    task->sync || task->async_io || issuing == task || issuing == thread)
                    incomplete("exec replaced a task with an unobserved operation");
                remove_task(thread);
                task->waiting = false;
            }
            if (pid == root) root_exec = true;
            signal = 0;
        } else if (event) {
            incomplete("unexpected ptrace event");
        } else if (signal == SIGSTOP && !task->newborn && pid != root) {
            task->newborn = true;
            signal = 0;
        }
        resume(pid, signal);
    }
    if (outcome < 0 || !root_exec) incomplete("missing workload exec or exit");
    if (fputs("complete", record) == EOF || fputc('\0', record) == EOF || fclose(record) != 0)
        incomplete("cannot finish trace output");
    return outcome;
}
