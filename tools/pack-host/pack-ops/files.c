#include "internal.h"
#include "platform.h"
#include <stdio.h>
#include <time.h>
#include <sys/timex.h>
#ifdef __linux__
#include <sys/mman.h>
#ifndef MFD_EXEC
#define MFD_EXEC 0x0010U
#endif
#define SEALS (F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL)
#else
#include <sys/clonefile.h>
#include <sys/random.h>
#endif

uint32_t hpo_uid(void) { return os_geteuid(); }
uint32_t hpo_gid(void) { return os_getegid(); }

static bool name(char *out, const uint8_t *bytes, uint64_t n, bool leaf) {
    if (!n || n >= PATH_MAX || memchr(bytes, 0, n)) return false;
    memcpy(out, bytes, n);
    out[n] = 0;
    return !leaf || (!strchr(out, '/') && strcmp(out, ".") && strcmp(out, ".."));
}

void *hpo_directory(const uint8_t *bytes, uint64_t n) {
    char path[PATH_MAX];
    if (!name(path, bytes, n, false)) return NULL;
    return own(os_openat(AT_FDCWD, path, O_RDONLY | O_CLOEXEC | O_DIRECTORY | O_NOFOLLOW));
}

void *hpo_open(void *dir, const uint8_t *bytes, uint64_t n) {
    char leaf[PATH_MAX];
    if (!name(leaf, bytes, n, true)) return NULL;
    int fd = os_openat(hpo_descriptor(dir), leaf, O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
    if (fd < 0) return NULL;
    struct stat s;
    if (os_fstat(fd, &s) || !S_ISREG(s.st_mode)) {
        close(fd);
        return NULL;
    }
    return own(fd);
}

int32_t hpo_stat(void *ptr, uint64_t *out, uint64_t n) {
    int fd = hpo_descriptor(ptr);
    struct stat s;
    int flags = fcntl(fd, F_GETFL);
    if (n != 7 || flags < 0 || os_fstat(fd, &s) || s.st_size < 0) return -1;
    out[0] = s.st_dev;
    out[1] = s.st_ino;
    out[2] = s.st_uid;
    out[3] = s.st_gid;
    out[4] = s.st_mode & 07777;
    out[5] = s.st_size;
    out[6] = readable(flags);
    return 0;
}

int64_t hpo_read(void *ptr, uint64_t offset, uint8_t *data, uint64_t n) {
    int fd = hpo_descriptor(ptr);
    struct stat s;
    if (offset > INT64_MAX || n > INT64_MAX - offset || os_fstat(fd, &s) ||
        !S_ISREG(s.st_mode) || !readable(fcntl(fd, F_GETFL))) return -1;
    ssize_t got;
    do got = pread(fd, data, n, offset); while (got < 0 && errno == EINTR);
    return got;
}

static bool write_all(int fd, const uint8_t *data, uint64_t n) {
    while (n) {
        ssize_t wrote = write(fd, data, n > INT_MAX ? INT_MAX : n);
        if (wrote < 0 && errno == EINTR) continue;
        if (wrote <= 0) return false;
        data += wrote;
        n -= wrote;
    }
    return true;
}

static bool matches(int fd, const uint8_t *data, uint64_t n) {
    struct stat s;
    if (os_fstat(fd, &s) || !S_ISREG(s.st_mode) || (uint64_t)s.st_size != n) return false;
    uint8_t buf[8192];
    for (uint64_t at = 0; at < n;) {
        ssize_t got = pread(fd, buf, n - at < sizeof(buf) ? n - at : sizeof(buf), at);
        if (got < 0 && errno == EINTR) continue;
        if (got <= 0 || memcmp(buf, data + at, got)) return false;
        at += got;
    }
    return true;
}

static bool executable(Handle *h) {
    struct stat s;
    if (!h->image || os_fstat(h->fd, &s) || (s.st_mode & 07777) != 0500 ||
        s.st_uid != os_geteuid()) return false;
#ifdef __linux__
    int held = fcntl(h->fd, F_GET_SEALS);
    return held >= 0 && (held & SEALS) == SEALS;
#else
    struct stat named;
    return !lstat(h->program, &named) && named.st_dev == s.st_dev &&
        named.st_ino == s.st_ino && named.st_nlink == 1;
#endif
}

#ifdef __APPLE__
static Handle *clone_image(const uint8_t *data, uint64_t n) {
    Handle *h = calloc(1, sizeof(*h));
    if (!h) return NULL;
    h->fd = -1;
    strcpy(h->image_dir, "/tmp/hirsel-image.XXXXXX");
    if (!mkdtemp(h->image_dir)) {
        free(h);
        return NULL;
    }
    char source[96];
    snprintf(source, sizeof(source), "%s/source", h->image_dir);
    snprintf(h->program, sizeof(h->program), "%s/program", h->image_dir);
    int fd = open(source, O_CREAT | O_EXCL | O_RDWR | O_CLOEXEC, 0600);
    if (fd >= 0) {
        bool copied = write_all(fd, data, n) && !os_fchmod(fd, 0500) && !os_sync(fd) &&
            !fclonefileat(fd, AT_FDCWD, h->program, 0);
        close(fd);
        unlink(source);
        if (copied) h->fd = open(h->program, O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
    }
    if (h->fd >= 0) return h;
    hpo_close(h);
    return NULL;
}
#endif

void *hpo_seal(const uint8_t *data, uint64_t n) {
    if (!n || n > INT64_MAX) return NULL;
#ifdef __linux__
    unsigned flags = MFD_CLOEXEC | MFD_ALLOW_SEALING;
    int fd = memfd_create("platform_main", flags | MFD_EXEC);
    if (fd < 0 && errno == EINVAL) fd = memfd_create("platform_main", flags);
    Handle *h = own(fd);
    if (!h) return NULL;
    if (!write_all(fd, data, n) || os_fchmod(fd, 0500) || fcntl(fd, F_ADD_SEALS, SEALS)) {
        hpo_close(h);
        return NULL;
    }
#else
    Handle *h = clone_image(data, n);
    if (!h) return NULL;
#endif
    h->image = true;
    if (executable(h) && matches(h->fd, data, n)) return h;
    hpo_close(h);
    return NULL;
}

int32_t hpo_image(void *ptr, uint8_t *path, uint64_t n) {
    Handle *h = ptr;
    if (!executable(h)) return -1;
#ifdef __APPLE__
    if (n < strlen(h->program) + 1) return -1;
    memcpy(path, h->program, strlen(h->program) + 1);
#else
    if (n) path[0] = 0;
#endif
    return h->fd;
}

int32_t hpo_sync(void *ptr) {
    int dir = hpo_descriptor(ptr);
    struct stat s;
    if (os_fstat(dir, &s) || !S_ISDIR(s.st_mode)) return -1;
#ifdef __linux__
    int flags = fcntl(dir, F_GETFL);
    if (flags < 0) return -1;
    if (flags & O_PATH) {
        int opened = os_openat(dir, ".", O_DIRECTORY | O_RDONLY | O_CLOEXEC);
        if (opened < 0) return -1;
        int result = os_sync(opened);
        close(opened);
        return result;
    }
#endif
    return os_sync(dir);
}

int32_t hpo_publish(void *ptr, const uint8_t *bytes, uint64_t len,
                    const uint8_t *data, uint64_t n, uint32_t mode) {
    int dir = hpo_descriptor(ptr);
    char leaf[PATH_MAX];
    struct stat s;
    if (!name(leaf, bytes, len, true) || mode > 0777 || n > INT64_MAX ||
        os_fstat(dir, &s) || !S_ISDIR(s.st_mode) || s.st_uid != os_geteuid() ||
        (s.st_mode & 0022)) return -1;
    uint64_t nonce;
    if (!random_nonce(&nonce)) return -1;
    char stage[48];
    snprintf(stage, sizeof(stage), ".stage-%016llx", (unsigned long long)nonce);
    if (!strcmp(leaf, stage)) return -1;
    int fd = os_openat(dir, stage, O_CREAT | O_EXCL | O_WRONLY | O_CLOEXEC, 0600);
    if (fd < 0) return -1;
    bool ok = write_all(fd, data, n) && !os_fchmod(fd, mode) && !os_sync(fd);
    if (close(fd)) ok = false;
    int status = -1;
    if (ok) {
        if (!os_linkat(dir, stage, dir, leaf, 0)) status = 0;
        else if (errno == EEXIST) status = 1;
    }
    int cleanup = unlinkat(dir, stage, 0);
    if (status == 0) return hpo_sync(ptr) || cleanup ? 2 : 0;
    return cleanup ? -1 : status;
}

static int bounds(int64_t sec, int64_t ns, int64_t error_us, uint64_t *out) {
    if (sec < 0 || ns < 0 || ns >= 1000000000 || error_us < 0 ||
        error_us >= 16000000 || (uint64_t)sec > UINT64_MAX / 1000) return -1;
    uint64_t ms = (uint64_t)sec * 1000;
    uint64_t error = (error_us + 999) / 1000;
    if (UINT64_MAX - ms < (uint64_t)ns / 1000000 + error + 1) return -1;
    ms += ns / 1000000;
    if (ms < error) return -1;
    out[0] = ms - error;
    out[1] = ms + error + 1;
    return 0;
}

static int monotonic(uint64_t *out) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t) || t.tv_sec < 0 ||
        (uint64_t)t.tv_sec > (UINT64_MAX - t.tv_nsec) / 1000000000) return -1;
    *out = (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
    return 0;
}

int32_t hpo_clock(uint64_t *out, uint64_t n) {
    if (n != 4 || monotonic(out + 2)) return -1;
#ifdef __linux__
    struct timex t = {0};
    if (os_adjtimex(&t) != TIME_OK || (t.status & (STA_UNSYNC | STA_CLOCKERR))) return -1;
    int unit = t.status & STA_NANO ? 1 : 1000;
    if (t.time.tv_usec < 0 || t.time.tv_usec >= 1000000000 / unit ||
        bounds(t.time.tv_sec, t.time.tv_usec * unit, t.maxerror, out)) return -1;
#else
    struct ntptimeval t;
    if (ntp_gettime(&t) || t.time_state ||
        bounds(t.time.tv_sec, t.time.tv_nsec, t.maxerror, out)) return -1;
#endif
    return monotonic(out + 3);
}
