#include "internal.h"
#include "platform.h"
#include <linux/openat2.h>
#include <sys/syscall.h>
#include <linux/sched.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/wait.h>

static bool copy_path(char out[PATH_MAX], const uint8_t *raw, uint64_t len) {
    if (!len || len >= PATH_MAX || memchr(raw, 0, len)) return false;
    memcpy(out, raw, len);
    out[len] = 0;
    return true;
}

static bool component(char out[PATH_MAX], const uint8_t *raw, uint64_t len) {
    return copy_path(out, raw, len) && !strchr(out, '/') && strcmp(out, ".") && strcmp(out, "..");
}

void *hpo_beneath(const uint8_t *raw, uint64_t n) {
    char path[PATH_MAX];
    if (!copy_path(path, raw, n)) return NULL;
    struct open_how how = {
        .flags = O_RDONLY | O_CLOEXEC | O_DIRECTORY,
        .resolve = RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS,
    };
    return own(syscall(SYS_openat2, AT_FDCWD, path, &how, sizeof(how)));
}

int32_t hpo_link_at(int32_t dir, const uint8_t *raw, uint64_t n,
                    const uint8_t *data, uint64_t len) {
    char leaf[PATH_MAX], target[PATH_MAX];
    struct stat s;
    if (!component(leaf, raw, n) || !copy_path(target, data, len) || target[0] == '/' ||
        os_fstat(dir, &s) || !S_ISDIR(s.st_mode) || s.st_uid != os_geteuid() || (s.st_mode & 0022))
        return -1;
    return syscall(SYS_symlinkat, target, dir, leaf);
}

static bool link_or_absent(int dir, const char *name) {
    struct stat s;
    if (syscall(SYS_newfstatat, dir, name, &s, AT_SYMLINK_NOFOLLOW)) return errno == ENOENT;
    return S_ISLNK(s.st_mode);
}

int32_t hpo_current(int32_t dir, const uint8_t *raw, uint64_t n, uint32_t publish) {
    const char *pending = ".current-next";
    struct stat s;
    if (os_fstat(dir, &s) || !S_ISDIR(s.st_mode) || s.st_uid != os_geteuid() ||
        (s.st_mode & 0022) || !link_or_absent(dir, "current") || !link_or_absent(dir, pending))
        return -1;
    if (publish) return syscall(SYS_renameat, dir, pending, dir, "current");
    if (syscall(SYS_unlinkat, dir, pending, 0) && errno != ENOENT) return -1;
    if (!n) return 0;
    char target[PATH_MAX];
    if (!copy_path(target, raw, n) || strncmp(target, "toolchains/", 11)) return -1;
    for (const char *p = target; (p = strchr(p, '/')); ++p)
        if (p[1] == '.' && p[2] == '.' && (!p[3] || p[3] == '/')) return -1;
    return syscall(SYS_symlinkat, target, dir, pending);
}

int64_t hpo_read_link_at(int32_t dir, const uint8_t *raw, uint64_t n,
                         uint8_t *data, uint64_t len) {
    char leaf[PATH_MAX];
    if (!component(leaf, raw, n) || !len || len > PATH_MAX) return -1;
    ssize_t got = syscall(SYS_readlinkat, dir, leaf, (char *)data, len);
    return got < 0 || (uint64_t)got == len ? -1 : got;
}

int64_t hpo_cwd(uint8_t *data, uint64_t len) {
    long n = syscall(SYS_getcwd, data, len);
    return n > 1 && data[0] == '/' ? n - 1 : -1;
}

static bool same_image(int program, int sealed) {
    struct stat s, ref;
    if (os_fstat(program, &s) || os_fstat(sealed, &ref) || s.st_size != ref.st_size ||
        !S_ISREG(s.st_mode) || (s.st_mode & 07777) != 0500 || s.st_uid != os_geteuid()) return false;
    uint8_t a[16384], b[16384];
    for (off_t pos = 0; pos < s.st_size;) {
        ssize_t n = pread(program, a, sizeof(a), pos);
        if (n <= 0 || pread(sealed, b, n, pos) != n || memcmp(a, b, n)) return false;
        pos += n;
    }
    return true;
}

// The candidate locates its products relative to /proc/self/exe. Run the
// checked staging descriptor so a successful report must name that directory.
int64_t hpo_probe(void *candidate, int32_t sealed, void *scratch, uint32_t report,
                  uint8_t *output, uint64_t len) {
    int program = hpo_descriptor(candidate), dir = hpo_descriptor(scratch);
    if (program < 3 || dir < 3 || report > 1 || len != 65537 || !same_image(program, sealed)) return -1;
    char path[64], home[PATH_MAX+6] = "HOME=", temp[PATH_MAX+8] = "TMPDIR=";
    snprintf(path, sizeof(path), "/proc/self/fd/%d", dir);
    ssize_t n = syscall(SYS_readlinkat, AT_FDCWD, path, home + 5, PATH_MAX);
    if (n <= 0 || n >= PATH_MAX) return -1;
    memcpy(temp + 7, home + 5, n);
    char *env[] = {"PATH=/usr/bin:/bin", "LC_ALL=C", home, temp, NULL};
    char *args[] = {"hirsel", report ? "env" : "--version", report ? "--json" : NULL, NULL};
    int out = memfd_create("hirsel-report", MFD_CLOEXEC);
    if (out < 0) return -1;
    int64_t result = -1;
    struct rlimit limit = {len, len};
    int pidfd = -1;
    pid_t pid = syscall(SYS_clone, CLONE_PIDFD | SIGCHLD, NULL, &pidfd, NULL, NULL);
    if (pid == 0) {
        int null = os_openat(AT_FDCWD, "/dev/null", O_RDWR | O_CLOEXEC, 0);
        if (null < 0 || syscall(SYS_fchdir, dir) || syscall(SYS_prlimit64, 0, RLIMIT_FSIZE, &limit, NULL) ||
            syscall(SYS_dup3, null, 0, 0) < 0 || syscall(SYS_dup3, out, 1, 0) < 0 || syscall(SYS_dup3, null, 2, 0) < 0 ||
            syscall(SYS_close_range, 3u, ~0u, CLOSE_RANGE_CLOEXEC)) syscall(SYS_exit, 126);
        syscall(SYS_execveat, program, "", args, env, AT_EMPTY_PATH);
        syscall(SYS_exit, 127);
        __builtin_unreachable();
    }
    if (pid > 0) {
        int status;
        struct pollfd child = {.fd = pidfd, .events = POLLIN};
        bool completed = syscall(SYS_poll, &child, 1, 120000) == 1 && (child.revents & POLLIN);
        if (!completed) syscall(SYS_pidfd_send_signal, pidfd, SIGKILL, NULL, 0);
        close(pidfd);
        pid_t reaped;
        do reaped = syscall(SYS_wait4, pid, &status, 0, NULL); while (reaped < 0 && errno == EINTR);
        if (completed && reaped == pid && WIFEXITED(status) && !WEXITSTATUS(status))
            result = pread(out, output, len, 0);
    }
    close(out);
    return result;
}
