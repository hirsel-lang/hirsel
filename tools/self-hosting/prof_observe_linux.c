// Fixed Linux observations only. The checked owner holds the descriptors
// and parses both records. No caller-supplied path, flags or timeout.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/magic.h>
#include <poll.h>
#include <stdint.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <sys/vfs.h>
#include <unistd.h>

struct bytes {
    unsigned char *data;
    uint64_t len, cap;
};

static int procfs(int fd) {
    if (fd < 0) return -errno;
    struct statfs fs;
    int rc = fstatfs(fd, &fs) < 0 ? -errno : fs.f_type == PROC_SUPER_MAGIC ? 0 : -ENODEV;
    if (!rc) return fd;
    close(fd);
    return rc;
}

static char *decimal(char end[11], uint32_t n) {
    char *p = end + 10;
    *p = 0;
    do {
        *--p = '0' + n % 10;
        n /= 10;
    } while (n);
    return p;
}

static int numbered(const char *root, uint32_t n, int flags) {
    int parent = procfs(open(root, O_PATH | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW));
    if (parent < 0) return parent;
    char name[11];
    int fd = procfs(openat(parent, decimal(name, n), flags | O_CLOEXEC | O_NOFOLLOW));
    close(parent);
    return fd;
}

int64_t hp_os_dir(int32_t pid) {
    return numbered("/proc", pid, O_PATH | O_DIRECTORY);
}

static int64_t record(struct bytes *out, int fd) {
    if (fd < 0) return fd;
    size_t n = 0;
    int rc = -EOVERFLOW;
    while (n < out->cap) {
        ssize_t got = read(fd, out->data + n, out->cap - n);
        if (got < 0 && errno == EINTR) continue;
        if (got <= 0) {
            rc = got ? -errno : 0;
            break;
        }
        n += got;
    }
    close(fd);
    if (!rc) out->len = n;
    return rc;
}

int64_t hp_os_stat(struct bytes **scratch, int64_t dir) {
    return record(*scratch, procfs(openat(dir, "stat", O_RDONLY | O_CLOEXEC | O_NOFOLLOW)));
}

int64_t hp_os_fdinfo(struct bytes **scratch, int64_t fd) {
    return record(*scratch, numbered("/proc/self/fdinfo", fd, O_RDONLY));
}

int64_t hp_os_exe(uint64_t image[2], int64_t dir) {
    struct statx st;
    if (statx(dir, "exe", 0, STATX_INO, &st) < 0) return -errno;
    if (!(st.stx_mask & STATX_INO)) return -EIO;
    image[0] = makedev(st.stx_dev_major, st.stx_dev_minor);
    image[1] = st.stx_ino;
    return 0;
}

int64_t hp_os_poll(int64_t fd) {
    struct pollfd p = { .fd = fd, .events = POLLIN };
    return poll(&p, 1, 0) < 0 ? -errno : p.revents;
}

int64_t hp_os_close(int64_t fd) {
    return close(fd) < 0 ? -errno : 0;
}
