#define _GNU_SOURCE
#include <netdb.h>
#include <sys/socket.h>
#include <stdlib.h>
#include <errno.h>
#if defined(__linux__) && defined(__x86_64__)
#include <linux/sched.h>
#include <sys/syscall.h>
#endif
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

typedef struct { unsigned char *data; size_t len, cap; } Bytes;
typedef struct { uint64_t value, fault; } Reply;

#if defined(__aarch64__)
Reply hirsel_core_launcher_wall_ms(void) {
    struct timespec now;
    if (clock_gettime(CLOCK_REALTIME, &now)) return (Reply){0, EIO};
    return (Reply){now.tv_sec * 1000ULL + now.tv_nsec / 1000000, 0};
}
#endif

static bool ready(int fd, short events, uint64_t deadline) {
    for (;;) {
        struct timespec now;
        if (clock_gettime(CLOCK_MONOTONIC, &now)) return false;
        uint64_t ns = now.tv_sec * 1000000000ULL + now.tv_nsec;
        if (ns >= deadline) return false;
        uint64_t ms = (deadline - ns) / 1000000 + 1;
        struct pollfd p = {fd, events, 0};
        int rc = poll(&p, 1, ms > INT_MAX ? INT_MAX : (int)ms);
        if (rc < 0 && errno == EINTR) continue;
        return rc == 1 && (p.revents & events);
    }
}

static int dial(uint64_t port, const Bytes *name, uint64_t deadline) {
    char host[256];
    if (!name->len || name->len >= sizeof host || memchr(name->data, 0, name->len)) return -1;
    memcpy(host, name->data, name->len);
    host[name->len] = 0;
    if (port > 65535) return -1;
    char service[6];
    snprintf(service, sizeof service, "%u", port ? (unsigned)port : 443);
    struct addrinfo hints = {.ai_socktype = SOCK_STREAM, .ai_flags = AI_NUMERICSERV};
    struct addrinfo *all;
    if (port) hints.ai_flags |= AI_NUMERICHOST;
    if (getaddrinfo(port ? "127.0.0.1" : host, service, &hints, &all)) return -1;
    int fd = -1;
    for (struct addrinfo *a = all; a; a = a->ai_next) {
        fd = socket(a->ai_family, a->ai_socktype, a->ai_protocol);
        if (fd < 0) continue;
        int error = 0;
        socklen_t len = sizeof error;
        if (!fcntl(fd, F_SETFD, FD_CLOEXEC) && !fcntl(fd, F_SETFL, O_NONBLOCK) &&
            (connect(fd, a->ai_addr, a->ai_addrlen) == 0 ||
             (errno == EINPROGRESS && ready(fd, POLLOUT, deadline) &&
              !getsockopt(fd, SOL_SOCKET, SO_ERROR, &error, &len) && !error))) break;
        close(fd);
        fd = -1;
    }
    freeaddrinfo(all);
    return fd;
}

Reply hirsel_core_registry_io(Bytes **dst, uint64_t op, uint64_t handle, Bytes *data, uint64_t deadline) {
    Bytes *out = *dst;
    if (op == 0) return (Reply){dial(handle, data, deadline) + 1, 0};
    if (op == 4) {
#ifdef __APPLE__
        const char *path = "/etc/ssl/cert.pem";
#else
        const char *path = "/etc/ssl/certs/ca-certificates.crt";
#endif
        int roots = open(path, O_RDONLY | O_CLOEXEC);
        if (roots < 0) return (Reply){0,0};
        ssize_t n = -1;
        while (out->len < out->cap) {
            n = read(roots, out->data + out->len, out->cap - out->len);
            if (n <= 0) break;
            out->len += n;
        }
        close(roots);
        return (Reply){n == 0 && out->len != 0,0};
    }
    if (!handle || handle > INT_MAX) return (Reply){0,0};
    int fd = (int)handle - 1;
    if (op == 3) return (Reply){close(fd) == 0,0};
    if (op != 1 && op != 2) return (Reply){0,0};
    size_t off = 0, len = op == 1 ? data->len : out->cap - out->len;
    while (off < len) {
        if (!ready(fd, op == 1 ? POLLOUT : POLLIN, deadline)) return (Reply){0,0};
        ssize_t n = op == 1 ? send(fd, data->data + off, len - off, MSG_NOSIGNAL)
                            : recv(fd, out->data + out->len + off, len - off, 0);
        if (n < 0 && (errno == EAGAIN || errno == EINTR)) continue;
        if (n <= 0) return (Reply){0,0};
        off += n;
    }
    if (op == 2) out->len += off;
    return (Reply){1,0};
}


static bool copy(char *dst, size_t cap, const Bytes *src) {
    if (!src->len || src->len >= cap || memchr(src->data, 0, src->len)) return false;
    memcpy(dst, src->data, src->len);
    dst[src->len] = 0;
    return true;
}

Reply hirsel_core_release_file(Bytes **dst, uint64_t dir, Bytes *name, uint64_t op, Bytes *data, uint64_t inode) {
    char leaf[NAME_MAX + 1], target[PATH_MAX];
    struct stat s;
    Bytes *out = *dst;
    if (op == 0) {
        if (fstat(dir, &s) || !S_ISDIR(s.st_mode) || s.st_uid != geteuid() || (s.st_mode & 0022))
            return (Reply){0,0};
#ifdef __APPLE__
        if (out->cap < PATH_MAX || fcntl((int)dir, F_GETPATH, out->data)) return (Reply){0,0};
        ssize_t n = strlen((char *)out->data);
#else
        snprintf(leaf, sizeof leaf, "/proc/self/fd/%d", (int)dir);
        ssize_t n = readlink(leaf, (char *)out->data, out->cap);
#endif
        if (n <= 0 || (size_t)n >= out->cap || out->data[0] != '/') return (Reply){0,0};
        out->len = n;
        return (Reply){1,0};
    }
    if (!copy(leaf, sizeof leaf, name) || strchr(leaf, '/') || !strcmp(leaf, ".") || !strcmp(leaf, ".."))
        return (Reply){0,0};
    if (op == 1) {
        ssize_t n = readlinkat(dir, leaf, (char *)out->data, out->cap);
        if (n <= 0 || (size_t)n >= out->cap) return (Reply){0,0};
        out->len = n;
        return (Reply){1,0};
    }
    if (op == 2) {
        if (fstatat(dir, leaf, &s, AT_SYMLINK_NOFOLLOW) || !S_ISREG(s.st_mode) || s.st_ino != inode)
            return (Reply){0,0};
        return (Reply){1 + (s.st_mode & 07777),0};
    }
    if (dir > INT_MAX || fstat(dir, &s) || !S_ISDIR(s.st_mode) || s.st_uid != geteuid() ||
        (s.st_mode & 0022)) return (Reply){0,0};
    if (op == 3) {
        if (!copy(target, sizeof target, data) || target[0] == '/') return (Reply){0,0};
        return (Reply){symlinkat(target, dir, leaf) == 0,0};
    }
    // The manager lock covers staging, record publication and link replacement.
    // The regular-file rename capability deliberately rejects symbolic links.
    if (op >= 6 && op <= 8 && !strcmp(leaf, "current")) {
        const char *pending = ".current-next";
        if (!fstatat(dir, leaf, &s, AT_SYMLINK_NOFOLLOW)) {
            if (!S_ISLNK(s.st_mode)) return (Reply){0,0};
        } else if (errno != ENOENT) return (Reply){0,0};
        if (!fstatat(dir, pending, &s, AT_SYMLINK_NOFOLLOW)) {
            if (!S_ISLNK(s.st_mode)) return (Reply){0,0};
            if (op == 7) return (Reply){renameat(dir, pending, dir, leaf) == 0,0};
            if (unlinkat(dir, pending, 0)) return (Reply){0,0};
        } else if (errno != ENOENT || op == 7) return (Reply){0,0};
        if (op == 8) return (Reply){1,0};
        if (!copy(target, sizeof target, data) || strncmp(target, "toolchains/", 11) ||
            strstr(target, "/../")) return (Reply){0,0};
        return (Reply){symlinkat(target, dir, pending) == 0,0};
    }
    if (op != 4 && op != 5) return (Reply){0,0};
    int fd = openat(dir, leaf, O_WRONLY | O_CLOEXEC | O_CREAT | O_EXCL, 0600);
    if (fd < 0) return (Reply){errno == EEXIST ? 2 : 0,0};
    size_t off = 0;
    while (off < data->len) {
        ssize_t n = write(fd, data->data + off, data->len - off);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) break;
        off += n;
    }
    bool ok = off == data->len && !fchmod(fd, op == 4 ? 0500 : 0644) && !fsync(fd);
    if (close(fd) || !ok) {
        unlinkat(dir, leaf, 0);
        return (Reply){0,0};
    }
    int parent = openat(dir, ".", O_DIRECTORY | O_RDONLY | O_CLOEXEC);
    if (parent < 0) return (Reply){0,0};
    ok = !fsync(parent);
    close(parent);
    return (Reply){ok,0};
}
// The candidate locates its products relative to /proc/self/exe. Run the
// checked staging descriptor so a successful report must name that directory.
static int64_t probe(int program, int dir, uint32_t report,
                  uint8_t *output, uint64_t len) {
    if (program < 3 || dir < 3 || report > 1 || len != 65537) return -1;
#if defined(__linux__) && defined(__x86_64__)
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
        int null = openat(AT_FDCWD, "/dev/null", O_RDWR | O_CLOEXEC, 0);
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
#else
    char home[PATH_MAX+6] = "HOME=", temp[PATH_MAX+8] = "TMPDIR=";
#ifdef __APPLE__
    if (fcntl(dir, F_GETPATH, home + 5)) return -1;
    const char *file = ".report";
    int out = openat(dir, file, O_RDWR | O_CREAT | O_EXCL | O_CLOEXEC, 0600);
    if (out < 0) return -1;
    unlinkat(dir, file, 0);
#else
    char path[64];
    snprintf(path, sizeof path, "/proc/self/fd/%d", dir);
    ssize_t n = readlink(path, home + 5, PATH_MAX);
    if (n <= 0 || n >= PATH_MAX) return -1;
    int out = memfd_create("hirsel-report", MFD_CLOEXEC);
    if (out < 0) return -1;
#endif
    strcpy(temp + 7, home + 5);
    char *env[] = {"PATH=/usr/bin:/bin", "LC_ALL=C", home, temp, NULL};
    char *args[] = {"hirsel", report ? "env" : "--version", report ? "--json" : NULL, NULL};
    struct rlimit limit = {len, len};
    pid_t pid = fork();
    if (pid == 0) {
        int null = open("/dev/null", O_RDWR | O_CLOEXEC);
        if (null < 0 || fchdir(dir) || setrlimit(RLIMIT_FSIZE, &limit) ||
            dup2(null, 0) < 0 || dup2(out, 1) < 0 || dup2(null, 2) < 0 ||
            dup2(program, 3) < 0 || fcntl(3, F_SETFD, FD_CLOEXEC)) _exit(126);
#ifdef __APPLE__
        for (int i = 4, max = getdtablesize(); i < max; i++) close(i);
#else
        closefrom(4);
#endif
#ifdef __APPLE__
        execve("/dev/fd/3", args, env);
#else
        execve("/proc/self/fd/3", args, env);
#endif
        _exit(127);
    }
    int64_t result = -1;
    if (pid > 0) {
        struct timespec start, now;
        int status;
        pid_t reaped = 0;
        if (clock_gettime(CLOCK_MONOTONIC, &start) == 0) {
            while (clock_gettime(CLOCK_MONOTONIC, &now) == 0 &&
                   (now.tv_sec - start.tv_sec) * 1000000000LL + now.tv_nsec - start.tv_nsec < 120000000000LL) {
                reaped = waitpid(pid, &status, WNOHANG);
                if (reaped == pid || (reaped < 0 && errno != EINTR)) break;
                nanosleep(&(struct timespec){0, 10000000}, NULL);
            }
        }
        if (reaped == pid) {
            if (WIFEXITED(status) && !WEXITSTATUS(status)) result = pread(out, output, len, 0);
        } else if (reaped == 0 || errno == EINTR) {
            kill(pid, SIGKILL);
            while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
        }
    }
    close(out);
    return result;
#endif
}

Reply hirsel_core_release_probe(Bytes **dst, uint64_t root, uint64_t scratch, Bytes *image, uint64_t report) {
    int fd = openat(root, "hirsel", O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW);
    if (fd < 0) return (Reply){0,0};
    struct stat s;
    Bytes *out = *dst;
    bool ok = !fstat(fd, &s) && S_ISREG(s.st_mode) && (s.st_mode & 07777) == 0500 &&
              s.st_uid == geteuid() && s.st_nlink == 1 && (size_t)s.st_size == image->len;
    unsigned char buf[16384];
    for (size_t pos = 0; ok && pos < image->len;) {
        ssize_t n = pread(fd, buf, sizeof buf, pos);
        ok = n > 0 && (size_t)n <= image->len - pos && !memcmp(buf, image->data + pos, n);
        if (ok) pos += n;
    }
    int64_t n = ok ? probe(fd, scratch, report, out->data, out->cap) : -1;
    close(fd);
    if (n < 0 || (size_t)n >= out->cap) return (Reply){0,0};
    out->len = n;
    return (Reply){1,0};
}
