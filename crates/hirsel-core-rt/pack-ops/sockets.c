#include "internal.h"
#include "platform.h"
#include <arpa/inet.h>
#include <poll.h>
#include <pthread.h>
#include <stdio.h>
#include <sys/socket.h>
#include <sys/un.h>
#ifdef __APPLE__
#include <libproc.h>
#endif

HIRSEL_ABI_TEXT

static void clear(Handle *h) {
    while (h->count) close(h->rights[--h->count]);
}

void hpo_close(void *ptr) {
    Handle *h = ptr;
    if (h->cursor && (h->state == RECEIVING || h->state == SENDING))
        os_shutdown(h->fd, h->state == RECEIVING ? SHUT_RD : SHUT_WR);
    clear(h);
    if (h->fd >= 0) close(h->fd);
#ifdef __APPLE__
    if (h->program[0]) unlink(h->program);
    if (h->image_dir[0]) rmdir(h->image_dir);
#endif
    free(h);
}

int32_t hpo_descriptor(void *ptr) {
    Handle *h = ptr;
    return h->state == OWNED && !h->image ? h->fd : -1;
}

static bool cloexec(int fd) {
    return fcntl(fd, F_SETFD, FD_CLOEXEC) == 0;
}

void *hpo_pair(void) {
    int pair[2];
    int type = SOCK_STREAM;
#ifdef __linux__
    type |= SOCK_CLOEXEC;
#endif
    if (os_socketpair(AF_UNIX, type, 0, pair)) return NULL;
    Handle *h = own(pair[0]);
    if (!h) {
        close(pair[1]);
        return NULL;
    }
    h->rights[h->count++] = pair[1];
#ifdef __APPLE__
    if (!cloexec(pair[0]) || !cloexec(pair[1])) {
        hpo_close(h);
        return NULL;
    }
#endif
    return h;
}

static bool option(int fd, int key, int expected) {
    int value;
    socklen_t len = sizeof(value);
    return !os_getsockopt(fd, SOL_SOCKET, key, &value, &len) && len == sizeof(value)
        && value == expected;
}

static bool endpoint(int fd, unsigned kind, uint64_t port, struct sockaddr_storage *addr) {
    socklen_t len = sizeof(*addr);
    if (os_getsockname(fd, (struct sockaddr *)addr, &len) ||
        !option(fd, SO_TYPE, kind == UDP ? SOCK_DGRAM : SOCK_STREAM)) return false;
    bool local = addr->ss_family == AF_UNIX;
    if (kind == OPERATOR) return local && option(fd, SO_ACCEPTCONN, 1);
    struct sockaddr_storage peer;
    len = sizeof(peer);
    int status = os_getpeername(fd, (struct sockaddr *)&peer, &len);
    if (kind == STREAM) return local && !status && peer.ss_family == AF_UNIX;
    if (kind != TCP && kind != UDP) return false;
    if (kind == UDP && (status == 0 || errno != ENOTCONN)) return false;
    if (kind == TCP && !option(fd, SO_ACCEPTCONN, 1)) return false;
#ifdef SO_PROTOCOL
    if (!option(fd, SO_PROTOCOL, kind == TCP ? IPPROTO_TCP : IPPROTO_UDP)) return false;
#endif
    if (!port) return false;
    if (addr->ss_family == AF_INET)
        return ntohs(((struct sockaddr_in *)addr)->sin_port) == port;
    return addr->ss_family == AF_INET6 &&
        ntohs(((struct sockaddr_in6 *)addr)->sin6_port) == port;
}

static bool valid(int fd, unsigned kind, uint64_t size) {
    struct sockaddr_storage addr;
    if (kind == STREAM || (kind >= TCP && kind <= OPERATOR)) return endpoint(fd, kind, size, &addr);
    struct stat s;
    int flags = fcntl(fd, F_GETFL);
    if (flags < 0 || os_fstat(fd, &s)) return false;
    switch (kind) {
    case DIRECTORY: return S_ISDIR(s.st_mode);
    case INPUT: return S_ISREG(s.st_mode) && readable(flags);
    case ENTRY_PIPE: return S_ISFIFO(s.st_mode) && readable(flags);
    case STDERR_PIPE: return S_ISFIFO(s.st_mode) && (flags & O_ACCMODE) == O_WRONLY;
    case TELEMETRY:
        if ((flags & O_ACCMODE) != O_RDWR || size < 48 || (uint64_t)s.st_size != size)
            return false;
#ifdef __linux__
        int seals = fcntl(fd, F_GET_SEALS);
        int fixed = F_SEAL_GROW | F_SEAL_SHRINK;
        return S_ISREG(s.st_mode) && seals >= 0 && (seals & fixed) == fixed &&
            !(seals & F_SEAL_WRITE);
#else
        unsigned char info[2048];
        return !(s.st_mode & S_IFMT) &&
            proc_pidfdinfo(os_getpid(), fd, PROC_PIDFDPSHMINFO, info, sizeof(info)) > 0;
#endif
    default: return false;
    }
}

// Only launcher slots survive exec without CLOEXEC. Never take a recycled runtime fd.
static pthread_mutex_t slots = PTHREAD_MUTEX_INITIALIZER;

static bool inherited(int fd) {
    return fd >= 3 && fcntl(fd, F_GETFD) == 0;
}

void *hpo_inherit(int32_t slot, uint32_t kind, uint64_t size) {
    pthread_mutex_lock(&slots);
    Handle *h = NULL;
    if (inherited(slot) && valid(slot, kind, size) && cloexec(slot)) h = own(slot);
    pthread_mutex_unlock(&slots);
    return h;
}

static bool same_address(struct sockaddr_storage *a, struct sockaddr_storage *b) {
    if (a->ss_family != b->ss_family) return false;
    if (a->ss_family == AF_INET)
        return ((struct sockaddr_in *)a)->sin_addr.s_addr ==
               ((struct sockaddr_in *)b)->sin_addr.s_addr;
    struct sockaddr_in6 *x = (void *)a, *y = (void *)b;
    return x->sin6_scope_id == y->sin6_scope_id &&
        !memcmp(&x->sin6_addr, &y->sin6_addr, sizeof(x->sin6_addr));
}

void *hpo_activate(uint16_t http, uint16_t https, uint16_t quic, uint8_t op,
                   const uint8_t *pid, uint64_t pid_len, const uint8_t *count, uint64_t count_len,
                   const uint8_t *labels, uint64_t label_len) {
    if (!!https != !!quic || (https && !http) || (!http && !op)) return NULL;
    const char *names[] = {"http", "https", "quic", "operator"};
    const unsigned kinds[] = {TCP, TCP, UDP, OPERATOR};
    const uint16_t ports[] = {http, https, quic, op};
    int number = !!http + !!https + !!quic + !!op;
    char self[32], list[32];
    int len_pid = snprintf(self, sizeof(self), "%d", (int)os_getpid());
    if (pid_len != (uint64_t)len_pid || memcmp(pid, self, pid_len) || count_len != 1 ||
        *count != '0' + number || !label_len || label_len >= sizeof(list) ||
        memchr(labels, 0, label_len)) return NULL;
    memcpy(list, labels, label_len);
    list[label_len] = 0;
    const char *at = list;
    int found[4] = {0};
    struct sockaddr_storage addresses[4];
    Handle *h = NULL;
    pthread_mutex_lock(&slots);
    for (int i = 0; i < number; i++) {
        size_t len = strcspn(at, ":");
        unsigned j = 0;
        while (j < 4 && (strlen(names[j]) != len || memcmp(names[j], at, len))) j++;
        if (j == 4 || found[j] || !ports[j] || (at[len] == ':') != (i + 1 < number) ||
            !inherited(i + 3) || !endpoint(i + 3, kinds[j], ports[j], &addresses[j]))
            goto done;
        found[j] = i + 3;
        at += len + (i + 1 < number);
    }
    if (https && (!same_address(&addresses[0], &addresses[1]) ||
                  !same_address(&addresses[1], &addresses[2]))) goto done;
    h = calloc(1, sizeof(*h));
    if (!h) goto done;
    h->fd = -1;
    for (unsigned j = 0; j < 4; j++) {
        if (!found[j]) continue;
        int fd = fcntl(found[j], F_DUPFD_CLOEXEC, 3 + number);
        if (fd < 0) {
            hpo_close(h);
            h = NULL;
            goto done;
        }
        h->rights[h->count++] = fd;
    }
    if (op) {
        int flags = fcntl(found[3], F_GETFL);
        if (flags < 0 || fcntl(found[3], F_SETFL, flags | O_NONBLOCK)) {
            hpo_close(h);
            h = NULL;
            goto done;
        }
    }
    for (int i = 0; i < number; i++) close(3 + i);
done:
    pthread_mutex_unlock(&slots);
    return h;
}

uint32_t hpo_count(void *ptr) {
    Handle *h = ptr;
    return h->state == OWNED || h->state == COMPLETE ? h->count : 0;
}

void *hpo_extract(void *ptr, uint32_t kind, uint64_t size) {
    Handle *h = ptr;
    if (!hpo_count(h) || !valid(h->rights[0], kind, size)) return NULL;
    int fd = h->rights[0];
    h->count--;
    memmove(h->rights, h->rights + 1, h->count * sizeof(int));
    return own(fd);
}

int32_t hpo_peer(void *ptr, uint32_t *out, uint64_t n) {
    int fd = hpo_descriptor(ptr);
    if (n != 3 || !valid(fd, STREAM, 0)) return -1;
#ifdef __linux__
    struct ucred c;
    socklen_t len = sizeof(c);
    if (os_getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &c, &len) || len != sizeof(c) ||
        c.pid <= 0) return -1;
    out[0] = c.pid;
    out[1] = c.uid;
    out[2] = c.gid;
#else
    pid_t pid;
    uid_t uid;
    gid_t gid;
    socklen_t len = sizeof(pid);
    if (getpeereid(fd, &uid, &gid) ||
        os_getsockopt(fd, SOL_LOCAL, LOCAL_PEERPID, &pid, &len) || len != sizeof(pid) ||
        pid <= 0) return -1;
    out[0] = pid;
    out[1] = uid;
    out[2] = gid;
#endif
    return 0;
}

int32_t hpo_ready(void *ptr, uint8_t write, int32_t timeout) {
    struct pollfd p = {hpo_descriptor(ptr), write ? POLLOUT : POLLIN, 0};
    if (timeout < 0 || p.fd < 0) return -1;
    int rc = poll(&p, 1, timeout);
    if (rc <= 0) return rc;
    return p.revents & POLLNVAL ? -1 : 1;
}

int32_t hpo_shutdown(void *ptr, uint32_t how) {
    return how > 2 ? -1 : os_shutdown(hpo_descriptor(ptr), (int)how);
}

void *hpo_frame(void *ptr, uint8_t sending, uint64_t cap, uint32_t limit) {
    int fd = hpo_descriptor(ptr);
    if (limit > MAX_RIGHTS || cap > UINT32_MAX || !valid(fd, STREAM, 0)) return NULL;
    Handle *h = own(fcntl(fd, F_DUPFD_CLOEXEC, 3));
    if (h) {
        h->state = sending ? SENDING : RECEIVING;
        h->limit = limit;
        h->cap = cap;
    }
    return h;
}

int32_t hpo_attach(void *ptr, void *right) {
    Handle *h = ptr;
    if (h->state != SENDING || h->cursor || h->count >= h->limit) return -1;
    int fd = fcntl(hpo_descriptor(right), F_DUPFD_CLOEXEC, 3);
    if (fd < 0) return -1;
    h->rights[h->count++] = fd;
    return 0;
}

typedef union {
    struct cmsghdr align;
    unsigned char space[CMSG_SPACE(MAX_RIGHTS * sizeof(int))];
} Control;

static int broken(Handle *h) {
    os_shutdown(h->fd, h->state == RECEIVING ? SHUT_RD : SHUT_WR);
    h->state = BROKEN;
    clear(h);
    return -1;
}

int32_t hpo_send(void *ptr, const uint8_t *data, uint64_t n) {
    Handle *h = ptr;
    if (h->state != SENDING || n > h->cap) return -1;
    if (!h->cursor) {
        h->cap = n;
        for (int i = 0; i < 4; i++) h->prefix[i] = n >> (i * 8);
    } else if (n != h->cap) return broken(h);

    struct iovec vec[2];
    struct msghdr msg = {0};
    msg.msg_iov = vec;
    if (h->cursor < 4)
        vec[msg.msg_iovlen++] = (struct iovec){h->prefix + h->cursor, 4 - h->cursor};
    uint64_t sent = h->cursor > 4 ? h->cursor - 4 : 0;
    if (sent < n) vec[msg.msg_iovlen++] = (struct iovec){(void *)(data + sent), n - sent};
    Control control = {0};
    if (h->count) {
        unsigned bytes = h->count * sizeof(int);
        msg.msg_control = control.space;
        msg.msg_controllen = CMSG_SPACE(bytes);
        struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
        c->cmsg_level = SOL_SOCKET;
        c->cmsg_type = SCM_RIGHTS;
        c->cmsg_len = CMSG_LEN(bytes);
        memcpy(CMSG_DATA(c), h->rights, bytes);
    }
    ssize_t written = os_sendmsg(h->fd, &msg, MSG_DONTWAIT | MSG_NOSIGNAL);
    if (written < 0 && (errno == EAGAIN || errno == EINTR)) return 0;
    if (written <= 0) return broken(h);
    clear(h);
    h->cursor += written;
    if (h->cursor != n + 4) return 0;
    h->state = COMPLETE;
    return 1;
}

// Even a truncated message installs the rights that fit. Drain them all before refusal.
static bool collect(Handle *h, struct msghdr *msg) {
    bool ok = !(msg->msg_flags & (MSG_CTRUNC | MSG_TRUNC));
    for (struct cmsghdr *c = CMSG_FIRSTHDR(msg); c; c = CMSG_NXTHDR(msg, c)) {
        if (c->cmsg_level != SOL_SOCKET || c->cmsg_type != SCM_RIGHTS ||
            c->cmsg_len < CMSG_LEN(0)) {
            ok = false;
            continue;
        }
        size_t bytes = c->cmsg_len - CMSG_LEN(0);
        if (!bytes || bytes % sizeof(int)) ok = false;
        for (unsigned i = 0; i < bytes / sizeof(int); i++) {
            int fd;
            memcpy(&fd, CMSG_DATA(c) + i * sizeof(fd), sizeof(fd));
            if (h->cursor || h->count >= h->limit || !cloexec(fd)) {
                close(fd);
                ok = false;
            } else h->rights[h->count++] = fd;
        }
    }
    return ok;
}

int64_t hpo_receive(void *ptr, uint8_t *data, uint64_t n) {
    Handle *h = ptr;
    if (h->state != RECEIVING || (h->cursor >= 4 && n < h->cap)) return -1;
    struct iovec vec;
    if (h->cursor < 4) {
        // A separate first byte makes SCM_RIGHTS on any subsequent byte detectable.
        vec = (struct iovec){h->prefix + h->cursor, h->cursor ? 4 - h->cursor : 1};
    } else {
        vec = (struct iovec){data + (h->cursor - 4), h->cap + 4 - h->cursor};
    }
    Control control;
    struct msghdr msg = {0};
    msg.msg_iov = &vec;
    msg.msg_iovlen = 1;
    msg.msg_control = control.space;
    msg.msg_controllen = sizeof(control.space);
    int flags = MSG_DONTWAIT;
#ifdef __linux__
    flags |= MSG_CMSG_CLOEXEC;
#endif
    ssize_t got = os_recvmsg(h->fd, &msg, flags);
    if (got < 0 && (errno == EAGAIN || errno == EINTR)) return -2;
    if (got < 0 || !collect(h, &msg) || !got) return broken(h);
    h->cursor += got;
    if (h->cursor < 4) return -2;
    if (h->cursor == 4) {
        uint64_t size = 0;
        for (int i = 0; i < 4; i++) size |= (uint64_t)h->prefix[i] << (8 * i);
        if (size > h->cap) return broken(h);
        h->cap = size;
        if (size > n) return -3;
    }
    if (h->cursor < 4 + h->cap) return -2;
    h->state = COMPLETE;
    return h->cap;
}

uint64_t hpo_length(void *ptr) {
    Handle *h = ptr;
    return h->state == RECEIVING && h->cursor == 4 ? h->cap : 0;
}

static int64_t progress(ssize_t bytes) {
    if (bytes >= 0) return bytes;
    return errno == EAGAIN || errno == EINTR ? -2 : -1;
}

int64_t hpo_write_part(void *ptr, const uint8_t *data, uint64_t n) {
    int fd = hpo_descriptor(ptr);
    if (!n || n > INT64_MAX || !valid(fd, STREAM, 0)) return -1;
    struct iovec vec = {(void *)data, n};
    struct msghdr msg = {0};
    msg.msg_iov = &vec;
    msg.msg_iovlen = 1;
    return progress(os_sendmsg(fd, &msg, MSG_DONTWAIT | MSG_NOSIGNAL));
}

int64_t hpo_read_part(void *ptr, uint8_t *data, uint64_t n) {
    int fd = hpo_descriptor(ptr);
    if (!n || n > INT64_MAX || !valid(fd, STREAM, 0)) return -1;
    struct iovec vec = {data, n};
    struct msghdr msg = {0};
    msg.msg_iov = &vec;
    msg.msg_iovlen = 1;
    ssize_t got = os_recvmsg(fd, &msg, MSG_DONTWAIT);
    if (got >= 0 && (msg.msg_flags & MSG_CTRUNC)) {
        os_shutdown(fd, SHUT_RD);
        return -1;
    }
    return progress(got);
}
