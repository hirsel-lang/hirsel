#include "pack_runtime.h"
#include <stdio.h>

int32_t hpr_descriptor(void *g) { return *(int *)g; }

void hpr_release(void *g) {
    close(hpr_descriptor(g));
    free(g);
}

#ifdef __linux__
static int leaf(char out[NAME_MAX + 1], const uint8_t *name, size_t n) {
    if (!n || n > NAME_MAX || memchr(name, '/', n) || memchr(name, 0, n) ||
        (n == 1 && name[0] == '.') || (n == 2 && !memcmp(name, "..", 2))) return EINVAL;
    memcpy(out, name, n);
    out[n] = 0;
    return 0;
}

static int file(int dir, const char *name, int mode) {
    return syscall(SYS_openat, dir, name, mode | O_CLOEXEC | O_NOFOLLOW, 0);
}

void *hpr_group(int32_t parent, const uint8_t *name, uint64_t n, uint8_t create,
                int32_t *error, uint64_t count) {
    if (count != 1) return NULL;
    char path[NAME_MAX + 1];
    if ((*error = cgroup_fd(parent)) || (*error = leaf(path, name, n))) return NULL;
    int *group = calloc(1, sizeof(int));
    if (!group) {
        *error = ENOMEM;
        return NULL;
    }
    if (create && syscall(SYS_mkdirat, parent, path, 0700)) {
        *error = errno;
        free(group);
        return NULL;
    }
    *group = file(parent, path, O_RDONLY | O_DIRECTORY);
    *error = *group < 0 ? errno : cgroup_fd(*group);
    if (!*error) return group;
    if (*group >= 0) close(*group);
    if (create) syscall(SYS_unlinkat, parent, path, AT_REMOVEDIR);
    free(group);
    return NULL;
}

static int read_text(int fd, char *out, size_t cap) {
    ssize_t n;
    do { n = pread(fd, out, cap, 0); } while (n < 0 && errno == EINTR);
    if (n < 0) return errno;
    if ((size_t)n == cap) return EOVERFLOW;
    if (n && out[n-1] != '\n') return EIO;
    out[n] = 0;
    return 0;
}

static int counter(int fd, const char *key, uint64_t *value) {
    char text[1024];
    int error = read_text(fd, text, sizeof(text));
    if (error) return error;
    size_t len = strlen(key);
    for (char *at = text; *at;) {
        char *end = strchr(at, '\n');
        if (!end) return EIO;
        if ((size_t)(end - at) > len && !memcmp(at, key, len)) {
            uint64_t v = 0;
            for (at += len; at != end; at++) {
                unsigned digit = *at - '0';
                if (digit > 9 || v > (UINT64_MAX - digit) / 10) return EIO;
                v = v * 10 + digit;
            }
            *value = v;
            return 0;
        }
        at = end + 1;
    }
    return ENODATA;
}

static int controllers(int dir, const char *name, uint64_t *mask) {
    int fd = file(dir, name, O_RDONLY);
    if (fd < 0) return errno;
    char text[4096];
    int error = read_text(fd, text, sizeof(text));
    close(fd);
    if (error) return error;
    *mask = 0;
    for (char *at = text; *at;) {
        char *end = at;
        while (*end && *end != ' ' && *end != '\n') ++end;
        if (end - at == 6 && !memcmp(at, "memory", 6)) *mask |= 1;
        if (end - at == 4 && !memcmp(at, "pids", 4)) *mask |= 2;
        if (end - at == 3 && !memcmp(at, "cpu", 3)) *mask |= 4;
        at = *end ? end + 1 : end;
    }
    return 0;
}

int32_t hpr_inspect(int32_t fd, uint64_t *info, uint64_t n) {
    if (n != 7) return EINVAL;
    int error = cgroup_fd(fd);
    if (error) return error;
    struct stat s;
    if (file_stat(fd, &s)) return errno;
    uint64_t fields[7] = {s.st_dev, s.st_ino};
    if ((error = controllers(fd, "cgroup.controllers", fields+2)) ||
        (error = controllers(fd, "cgroup.subtree_control", fields+3))) return error;
    int events = file(fd, "cgroup.events", O_RDONLY);
    if (events < 0) return errno;
    error = counter(events, "populated ", fields+4);
    close(events);
    if (error) return error;
    int memory = file(fd, "memory.events", O_RDONLY);
    if (memory < 0) {
        if (errno != ENOENT || (fields[2] & 1)) return errno;
    } else {
        error = counter(memory, "oom_kill ", fields+6);
        close(memory);
        if (error) return error;
        fields[5] = 1;
    }
    memcpy(info, fields, sizeof(fields));
    return 0;
}

static int command(int dir, const char *name, const char *value) {
    int error = cgroup_fd(dir);
    if (error) return error;
    int fd = file(dir, name, O_WRONLY);
    if (fd < 0) return errno;
    size_t n = strlen(value);
    ssize_t wrote;
    do { wrote = write(fd, value, n); } while (wrote < 0 && errno == EINTR);
    error = wrote < 0 ? errno : (size_t)wrote != n ? EIO : 0;
    close(fd);
    return error;
}

int32_t hpr_enable(int32_t fd, uint32_t mask) {
    if (!mask || mask > 7) return EINVAL;
    char text[32];
    snprintf(text, sizeof(text), "%s%s%s", mask & 1 ? "+memory " : "",
             mask & 2 ? "+pids " : "", mask & 4 ? "+cpu " : "");
    return command(fd, "cgroup.subtree_control", text);
}

int32_t hpr_limit(int32_t fd, uint32_t controller, uint64_t bound) {
    if (controller != 1 && controller != 2 && controller != 4) return EINVAL;
    char text[32];
    snprintf(text, sizeof(text), "%llu", (unsigned long long)bound);
    return command(fd, controller == 1 ? "memory.max" : controller == 2 ? "pids.max" :
                   "cpu.max", text);
}

int32_t hpr_kill_group(int32_t fd) { return command(fd, "cgroup.kill", "1"); }

int32_t hpr_empty(int32_t fd, int32_t ms) {
    if (ms < 0) return EINVAL;
    int error = cgroup_fd(fd);
    if (error) return error;
    int events = file(fd, "cgroup.events", O_RDONLY);
    if (events < 0) return errno;
    int64_t start = millis();
    if (start < 0) error = errno;
    while (!error) {
        uint64_t populated;
        error = counter(events, "populated ", &populated);
        if (error || !populated) break;
        int64_t now = millis();
        if (now < 0) error = errno;
        else if (now >= start + ms) error = ETIMEDOUT;
        else {
            struct pollfd event = {events, POLLPRI, 0};
            int ready = poll(&event, 1, start + ms - now);
            if (ready < 0 && errno != EINTR) error = errno;
            if (ready > 0 && event.revents & POLLNVAL) error = EBADF;
        }
    }
    close(events);
    return error;
}

int32_t hpr_remove(int32_t parent, const uint8_t *name, uint64_t n, int32_t fd) {
    char path[NAME_MAX + 1];
    int error;
    if ((error = cgroup_fd(parent)) || (error = leaf(path, name, n)) ||
        (error = hpr_empty(fd, 0))) return error;
    struct stat held, named;
    if (file_stat(fd, &held) || syscall(SYS_newfstatat, parent, path, &named, AT_SYMLINK_NOFOLLOW))
        return errno;
    if (held.st_dev != named.st_dev || held.st_ino != named.st_ino) return ESTALE;
    return syscall(SYS_unlinkat, parent, path, AT_REMOVEDIR) ? errno : 0;
}
#else
void *hpr_group(int32_t parent, const uint8_t *name, uint64_t n, uint8_t create,
                int32_t *error, uint64_t count) {
    (void)parent; (void)name; (void)n; (void)create;
    if (count == 1) *error = ENOTSUP;
    return NULL;
}
int32_t hpr_inspect(int32_t fd, uint64_t *info, uint64_t n) {
    (void)fd; (void)info; (void)n; return ENOTSUP;
}
int32_t hpr_enable(int32_t fd, uint32_t mask) { (void)fd; (void)mask; return ENOTSUP; }
int32_t hpr_limit(int32_t fd, uint32_t controller, uint64_t bound) {
    (void)fd; (void)controller; (void)bound; return ENOTSUP;
}
int32_t hpr_empty(int32_t fd, int32_t ms) { (void)fd; (void)ms; return ENOTSUP; }
int32_t hpr_kill_group(int32_t fd) { (void)fd; return ENOTSUP; }
int32_t hpr_remove(int32_t parent, const uint8_t *name, uint64_t n, int32_t fd) {
    (void)parent; (void)name; (void)n; (void)fd; return ENOTSUP;
}
#endif
