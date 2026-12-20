#include "pack_runtime.h"
#include <stdio.h>
#include <sys/file.h>
#include <sys/time.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <dirent.h>
#include "platform.h"

static uid_t os_uid(void) {
#ifdef __linux__
    return syscall(SYS_geteuid);
#else
    return geteuid();
#endif
}

static int os_rename(int dir, const char *from, const char *to) {
#ifdef __linux__
    return syscall(SYS_renameat2, dir, from, dir, to, 0);
#else
    return renameat(dir, from, dir, to);
#endif
}

static int local_socket(int listener, bool nonblock) {
#ifdef __linux__
    return listener < 0 ? syscall(SYS_socket, AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC |
                                   (nonblock ? SOCK_NONBLOCK : 0), 0)
                        : syscall(SYS_accept4, listener, NULL, NULL, SOCK_CLOEXEC);
#else
    int fd = listener < 0 ? socket(AF_UNIX, SOCK_STREAM, 0) : accept(listener, NULL, NULL);
    if (fd < 0) return -1;
    if (fcntl(fd, F_SETFD, FD_CLOEXEC) || fcntl(fd, F_SETFL, nonblock ? O_NONBLOCK : 0)) {
        int error = errno;
        close(fd);
        errno = error;
        return -1;
    }
    return fd;
#endif
}

static ssize_t local_send(int fd, const void *buf, size_t n, int flags) {
    return pack_os(sendto, fd, buf, n, flags, NULL, 0);
}

static ssize_t local_recv(int fd, void *buf, size_t n, int flags) {
    return pack_os(recvfrom, fd, buf, n, flags, NULL, NULL);
}

enum { CLIENTS = 32 };
typedef struct {
    struct sockaddr_un address;
    int lock, listener, client, image, dir, parent;
    struct stat identity;
    uint8_t *argv;
    size_t argc;
    uint64_t idle;
    int64_t last;
    void *children[CLIENTS];
    bool bound, stopping;
    int inherited;
    char request[65536];
} Server;

static int address(struct sockaddr_un *a, const uint8_t *name, size_t n, int *parent) {
    struct stat s;
    if (!n || n >= sizeof a->sun_path || memchr(name, 0, n))
        return EINVAL;
    char path[sizeof a->sun_path];
    memcpy(path, name, n);
    path[n] = 0;
    char *slash = memchr(path, '/', n);
    char *leaf = path;
    if (slash) {
        *slash = 0;
        if (!*path || !strcmp(path, "..")) return EINVAL;
        leaf = slash + 1;
    }
    if (!*leaf || !strcmp(leaf, ".") || !strcmp(leaf, "..") || memchr(leaf, '/', (size_t)(path + n - leaf))) return EINVAL;
    *parent = pack_os(openat, AT_FDCWD, slash ? path : ".", O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
    if (*parent < 0 || file_stat(*parent, &s)) return errno;
    if (s.st_uid != os_uid() || (s.st_mode & 0077)) return EPERM;
    a->sun_family = AF_UNIX;
#ifdef __APPLE__
    a->sun_len = sizeof *a;
    char root[PATH_MAX];
    if (fcntl(*parent, F_GETPATH, root)) return errno;
    int size = snprintf(a->sun_path, sizeof a->sun_path, "%s/%s", root, leaf);
#else
    int size = snprintf(a->sun_path, sizeof a->sun_path, "/proc/self/fd/%d/%s", *parent, leaf);
#endif
    if (size < 0 || (size_t)size >= sizeof a->sun_path) return ENAMETOOLONG;
    return 0;
}

static bool same_user(int fd) {
#ifdef __APPLE__
    uid_t uid;
    gid_t gid;
    return !getpeereid(fd, &uid, &gid) && uid == os_uid();
#else
    struct ucred peer;
    socklen_t len = sizeof peer;
    return !pack_os(getsockopt, fd, SOL_SOCKET, SO_PEERCRED, &peer, &len) && peer.uid == os_uid();
#endif
}

static int sweep(Server *s) {
    int count = 0;
    for (size_t i = 0; i < CLIENTS; i++) {
        if (!s->children[i]) continue;
        uint64_t info[5];
        int rc = hpr_reap(s->children[i], info, 5);
        if (rc < 0) return rc;
        if (rc) {
            hpr_close(s->children[i]);
            s->children[i] = NULL;
            s->last = millis();
        } else count++;
    }
    return count;
}

void hpr_close_local(void *ptr) {
    Server *s = ptr;
    if (s->listener >= 0) close(s->listener);
    struct stat current;
    if (s->bound && !pack_os(fstatat, AT_FDCWD, s->address.sun_path, &current, AT_SYMLINK_NOFOLLOW) &&
        current.st_dev == s->identity.st_dev && current.st_ino == s->identity.st_ino)
        pack_os(unlinkat, AT_FDCWD, s->address.sun_path, 0);
    for (size_t i = 0; i < CLIENTS; i++)
        if (s->children[i]) hpr_signal(s->children[i], 0);
    int64_t end = millis() + 5000;
    for (size_t i = 0; i < CLIENTS; i++) {
        if (!s->children[i]) continue;
        int64_t left = end - millis();
        if (left > 0) hpr_observe(s->children[i], -1, left);
        hpr_close(s->children[i]);
    }
    if (s->image >= 0) close(s->image);
    if (s->dir >= 0) close(s->dir);
    if (s->parent >= 0) close(s->parent);
    if (s->lock >= 0) close(s->lock);
    if (s->client >= 0) {
        if (s->stopping) local_send(s->client, "stopped\n", 8, MSG_NOSIGNAL);
        close(s->client);
    }
    free(s->argv);
    free(s);
}

static int bind_local(Server *s) {
    const char *path = s->address.sun_path;
    char lock[sizeof s->address.sun_path + 6];
    snprintf(lock, sizeof lock, "%s.lock", path);
    s->lock = pack_os(openat, AT_FDCWD, lock, O_CREAT | O_NOFOLLOW | O_CLOEXEC | O_RDWR, 0600);
    if (s->lock < 0 || pack_os(flock, s->lock, LOCK_EX | LOCK_NB)) return errno;
    struct stat st;
    if (pack_os(fstat, s->lock, &st)) return errno;
    if (!S_ISREG(st.st_mode) || st.st_uid != os_uid() || st.st_nlink != 1) return EPERM;
    if (s->inherited >= 0) {
        int fd = s->inherited, listening = 0, type = 0;
        socklen_t len = sizeof listening;
        struct sockaddr_un a = {0};
        socklen_t size = sizeof a;
        if (fd < 3 || pack_os(getsockopt, fd, SOL_SOCKET, SO_ACCEPTCONN, &listening, &len) || !listening ||
            pack_os(getsockopt, fd, SOL_SOCKET, SO_TYPE, &type, &len) || type != SOCK_STREAM ||
            pack_os(getsockname, fd, (void *)&a, &size) || a.sun_family != AF_UNIX ||
            size > sizeof a || size <= sizeof a.sun_family || !a.sun_path[0] ||
            !memchr(a.sun_path, 0, sizeof a.sun_path) || pack_os(fstatat, AT_FDCWD, a.sun_path, &st, AT_SYMLINK_NOFOLLOW) ||
            !S_ISSOCK(st.st_mode) || st.st_uid != os_uid() || pack_os(fstatat, AT_FDCWD, path, &s->identity, AT_SYMLINK_NOFOLLOW) ||
            st.st_dev != s->identity.st_dev || st.st_ino != s->identity.st_ino) return EACCES;
        if (fcntl(fd, F_SETFD, FD_CLOEXEC)) return errno;
        s->listener = fd;
        return 0;
    }
    if (!pack_os(fstatat, AT_FDCWD, path, &st, AT_SYMLINK_NOFOLLOW)) {
        if (!S_ISSOCK(st.st_mode) || st.st_uid != os_uid()) return EEXIST;
        int probe = local_socket(-1, true);
        if (probe < 0) return errno;
        int error = pack_os(connect, probe, (void *)&s->address, sizeof s->address) ? errno : 0;
        close(probe);
        if (error != ECONNREFUSED) return EADDRINUSE;
        if (pack_os(unlinkat, AT_FDCWD, path, 0)) return errno;
    } else if (errno != ENOENT) return errno;
    s->listener = local_socket(-1, true);
    if (s->listener < 0 || pack_os(bind, s->listener, (void *)&s->address, sizeof s->address) ||
        pack_os(fstatat, AT_FDCWD, path, &s->identity, AT_SYMLINK_NOFOLLOW)) return errno;
    s->bound = true;
    if (pack_os(fchmodat, AT_FDCWD, path, 0600, 0) || pack_os(listen, s->listener, CLIENTS)) return errno;
    s->last = millis();
    return s->last < 0 ? errno : 0;
}

void *hpr_listen_local(const uint8_t *name, uint64_t len, int image, const uint8_t *argv,
                       uint64_t argc, uint64_t idle, int32_t *error, uint64_t n) {
    if (n != 1) return NULL;
    Server *s = calloc(1, sizeof *s);
    if (!s) { *error = ENOMEM; return NULL; }
    s->lock = s->listener = s->client = s->image = s->dir = -1;
    s->parent = -1;
    s->inherited = -1;
    if (image == -2 && idle) {
        if (idle > INT_MAX) { *error = EINVAL; goto fail; }
        s->inherited = (int)idle;
        idle = 0;
    }
    if (image == -2) s->image = -2;
    *error = address(&s->address, name, len, &s->parent);
    if (*error) goto fail;
    if (image >= 0) {
        if (!argc || argv[argc-1] || !idle || idle > INT64_MAX/1000) {
            *error = EINVAL;
            goto fail;
        }
        s->image = fcntl(image, F_DUPFD_CLOEXEC, 3);
        if (s->image < 0) { *error = errno; goto fail; }
        s->dir = pack_os(openat, AT_FDCWD, ".", O_DIRECTORY | O_CLOEXEC);
        if (s->dir < 0) { *error = errno; goto fail; }
        s->argv = malloc(argc);
        if (!s->argv) { *error = ENOMEM; goto fail; }
        memcpy(s->argv, argv, argc);
        s->argc = argc;
        s->idle = idle * 1000;
    }
    *error = bind_local(s);
    if (!*error) return s;
fail:
    hpr_close_local(s);
    return NULL;
}

int32_t hpr_reply_local(void *ptr, const uint8_t *raw, uint64_t n) {
    Server *s = ptr;
    if (s->client < 0) return EBADF;
    ssize_t sent = local_send(s->client, raw, n, MSG_NOSIGNAL | MSG_DONTWAIT);
    int rc = sent < 0 ? errno : (uint64_t)sent == n ? 0 : EIO;
    close(s->client);
    s->client = -1;
    return rc;
}

static int start_session(Server *s, int fd) {
    size_t i = 0;
    while (i < CLIENTS && s->children[i]) i++;
    if (i == CLIENTS) return EBUSY;
    int32_t map[] = {fd, 0, fd, 1, 2, 2}, error;
    const uint8_t *path = NULL;
    size_t length = 0;
#ifdef __APPLE__
    char name[PATH_MAX];
    if (fcntl(s->image, F_GETPATH, name)) return errno;
    path = (const uint8_t *)name;
    length = strlen(name);
#endif
    s->children[i] = hpr_spawn(s->image, path, length, s->dir, -1, map, 6, s->argv,
                               s->argc, NULL, 0, 0, 0, &error, 1);
    return error;
}

int32_t hpr_next_local(void *ptr) {
    Server *s = ptr;
    if (s->client >= 0) return -EBUSY;
    int running = sweep(s);
    if (running < 0) return running;
    if (!running && s->idle && millis() - s->last >= (int64_t)s->idle) return 1;
    struct pollfd p = {s->listener, POLLIN, 0};
    int ready = poll(&p, 1, 50);
    if (ready <= 0) return !ready || errno == EINTR ? 0 : -errno;
    int fd = local_socket(s->listener, false);
    if (fd < 0) return errno == EAGAIN || errno == EINTR ? 0 : -errno;
    if (!same_user(fd)) { close(fd); return 0; }
    s->client = fd;
    struct timeval limit = {.tv_sec=1};
    if (pack_os(setsockopt, fd, SOL_SOCKET, SO_RCVTIMEO, &limit, sizeof limit)) return -errno;
    char line[sizeof s->request];
    size_t used = 0;
    while (used < sizeof line - 1 && local_recv(fd, line + used, 1, MSG_PEEK) == 1) {
        if (!used && line[0] == 's' && s->image >= 0) {
            char prefix[2];
            if (local_recv(fd, prefix, 2, MSG_PEEK | MSG_WAITALL) == 2 && prefix[1] == 'e') {
                limit.tv_sec = 0;
                if (pack_os(setsockopt, fd, SOL_SOCKET, SO_RCVTIMEO, &limit, sizeof limit)) return -errno;
                int error = start_session(s, fd);
                if (error) {
                    hpr_reply_local(s, (const uint8_t *)"unavailable\n", 12);
                    return 0;
                }
                close(fd);
                s->client = -1;
                return 0;
            }
        }
        if (local_recv(fd, line + used, 1, 0) != 1) break;
        if (line[used++] == '\n') break;
    }
    line[used] = 0;
    if (s->image == -2 && used > 6 && line[used-1] == '\n' && !memcmp(line, "call ", 5) && !memchr(line, 0, used)) {
        memcpy(s->request, line + 5, used - 6);
        s->request[used - 6] = 0;
        return 10;
    }
    if (!strcmp(line, "stop\n")) { s->stopping = true; return 1; }
    if (!strcmp(line, "health\n")) return 2;
    if (s->image < 0 && !strcmp(line, "call\n")) return 3;
    if (s->image < 0 && !strcmp(line, "replace\n")) return 4;
    if (s->image == -2 && !strcmp(line, "status\n")) return 5;
    if (s->image == -2 && !strcmp(line, "revision\n")) return 6;
    if (s->image == -2 && !strcmp(line, "tail\n")) return 7;
    if (s->image == -2 && !strcmp(line, "canary\n")) return 8;
    if (s->image == -2 && !strcmp(line, "rollback\n")) return 9;
    hpr_reply_local(s, (const uint8_t *)"refused\n", 8);
    return 0;
}

int32_t hpr_stop_local(const uint8_t *name, uint64_t n) {
    struct sockaddr_un a = {0};
    int parent = -1;
    int rc = address(&a, name, n, &parent);
    if (rc) {
        if (parent >= 0) close(parent);
        return rc;
    }
    int fd = local_socket(-1, false);
    if (fd < 0) { rc = errno; close(parent); return rc; }
    struct timeval limit = {.tv_sec=8};
    if (pack_os(setsockopt, fd, SOL_SOCKET, SO_RCVTIMEO, &limit, sizeof limit) ||
        pack_os(setsockopt, fd, SOL_SOCKET, SO_SNDTIMEO, &limit, sizeof limit) ||
        pack_os(connect, fd, (void *)&a, sizeof a)) rc = errno;
    else if (!same_user(fd)) rc = EPERM;
    else {
        char reply[8];
        if (local_send(fd, "stop\n", 5, MSG_NOSIGNAL) != 5 ||
            local_recv(fd, reply, sizeof reply, MSG_WAITALL) != 8 || memcmp(reply, "stopped\n", 8)) rc = EIO;
    }
    close(parent);
    close(fd);
    return rc;
}

int32_t hpr_local_request(void *ptr, uint8_t *raw, uint64_t n) {
    Server *s = ptr;
    size_t len = strlen(s->request);
    if (s->image != -2 || s->client < 0 || !len || len > n) return -EINVAL;
    memcpy(raw, s->request, len);
    s->request[0] = 0;
    return len;
}

static const char *state_path(char path[64], uint64_t pool, uint64_t mount) {
    if (!pool) return "places.state";
    snprintf(path, 64, "places.store.%llu.%llu", (unsigned long long)pool, (unsigned long long)mount);
    return path;
}

static int empty_directory(int parent, const char *name) {
    int fd = pack_os(openat, parent, name, O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
    if (fd < 0) return errno;
#ifdef __linux__
    struct Entry { uint64_t ino, off; uint16_t size; uint8_t type; char name[]; };
    int error = 0;
    while (!error) {
        _Alignas(8) char entries[4096];
        long n = syscall(SYS_getdents64, fd, entries, sizeof entries);
        if (n < 0) { error = errno; break; }
        if (!n) break;
        for (long at = 0; at < n;) {
            struct Entry *e = (void *)(entries + at);
            if (strcmp(e->name, ".") && strcmp(e->name, "..")) { error = ENOTEMPTY; break; }
            at += e->size;
        }
    }
    close(fd);
#else
    DIR *d = fdopendir(fd);
    if (!d) { int error = errno; close(fd); return error; }
    int error = 0;
    for (;;) {
        errno = 0;
        struct dirent *e = readdir(d);
        if (!e) { error = errno; break; }
        if (strcmp(e->d_name, ".") && strcmp(e->d_name, "..")) { error = ENOTEMPTY; break; }
    }
    closedir(d);
#endif
    return error;
}

enum { FRAME_LIMIT = 65536 };

int32_t hpr_state_read(void *ptr, uint64_t pool, uint64_t mount, uint8_t *raw, uint64_t n) {
    Server *s = ptr;
    if (s->image != -2 || s->lock < 0) return -EACCES;
    if (!pool != !mount) return -EINVAL;
    char path[64];
    const char *journal = state_path(path, pool, mount);
    int fd = pack_os(openat, s->parent, journal, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK);
    if (fd < 0) return errno == ENOENT ? 0 : -errno;
    struct stat st;
    int rc = -EBADMSG;
    if (pack_os(fstat, fd, &st)) rc = -errno;
    else if (!pool && S_ISDIR(st.st_mode)) rc = -empty_directory(s->parent, journal);
    else if (S_ISREG(st.st_mode) && st.st_uid == os_uid() && st.st_nlink == 1 &&
             st.st_size > 0 && st.st_size <= FRAME_LIMIT && (!n || n == (uint64_t)st.st_size)) {
        rc = st.st_size;
        while (n) {
            ssize_t got = read(fd, raw, n);
            if (got < 0 && errno == EINTR) continue;
            if (got <= 0) { rc = got ? -errno : -EIO; break; }
            raw += got;
            n -= got;
        }
    }
    close(fd);
    return rc;
}

int32_t hpr_durable_publish(void *ptr, uint64_t pool, uint64_t mount, const uint8_t *raw, uint64_t n) {
    Server *s = ptr;
    if (s->image != -2 || s->lock < 0 || !n || n > FRAME_LIMIT) return EINVAL;
    if (!pool != !mount) return EINVAL;
    char path[64];
    const char *journal = state_path(path, pool, mount);
    const char *staging = pool ? ".store.next" : ".places.next";
    int dir = s->parent;
    struct stat st;
    bool exchange = false;
    if (!pack_os(fstatat, dir, journal, &st, AT_SYMLINK_NOFOLLOW)) {
        exchange = !pool && S_ISDIR(st.st_mode);
        if (exchange) {
            int error = empty_directory(dir, journal);
            if (error) return error;
        } else if (!S_ISREG(st.st_mode) || st.st_nlink != 1 || st.st_uid != os_uid()) return EPERM;
    } else if (errno != ENOENT) return errno;
    if (!pack_os(fstatat, dir, staging, &st, AT_SYMLINK_NOFOLLOW)) {
        if (st.st_uid != os_uid() || (!S_ISDIR(st.st_mode) &&
                (!S_ISREG(st.st_mode) || st.st_nlink != 1))) return EPERM;
        if (pack_os(unlinkat, dir, staging, S_ISDIR(st.st_mode) ? AT_REMOVEDIR : 0)) return errno;
    } else if (errno != ENOENT) return errno;
    int fd = pack_os(openat, dir, staging, O_WRONLY | O_CLOEXEC | O_CREAT | O_EXCL, 0600);
    if (fd < 0) return errno;
    int error = 0;
    while (n) {
        ssize_t wrote = write(fd, raw, n);
        if (wrote < 0 && errno == EINTR) continue;
        if (wrote <= 0) { error = wrote ? errno : EIO; break; }
        raw += wrote;
        n -= wrote;
    }
    if (!error && pack_os(fsync, fd)) error = errno;
    if (close(fd) && !error) error = errno;
    if (error) return error;
    if (exchange ? exchange_files(dir, staging, journal) : os_rename(dir, staging, journal))
        return errno;
    if (pack_os(fsync, dir)) return errno;
    if (exchange && (pack_os(unlinkat, dir, staging, AT_REMOVEDIR) || pack_os(fsync, dir))) return errno;
    return 0;
}
