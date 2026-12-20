#include "files.c"
#include <arpa/inet.h>
#include <assert.h>
#include <dirent.h>
#include <sys/socket.h>
#include <sys/wait.h>

#define BYTES(s) (const uint8_t *)(s), sizeof(s) - 1
#define DROP(h) do { assert(h); hpo_close(h); } while (0)

static unsigned descriptors(void) {
    DIR *dir = opendir("/proc/self/fd");
    assert(dir);
    unsigned count = 0;
    while (readdir(dir)) count++;
    closedir(dir);
    return count;
}

static void install(int fd) {
    assert(fd >= 0);
    if (fd != 3) {
        assert(dup2(fd, 3) == 3);
        close(fd);
    }
    assert(!fcntl(3, F_SETFD, 0));
}

static void startup(void) {
    install(open("/dev/null", O_RDONLY));
    assert(!hpo_inherit(3, STREAM, 0) && !fcntl(3, F_GETFD));
    install(socket(AF_UNIX, SOCK_STREAM, 0));
    assert(!hpo_inherit(3, STREAM, 0) && !fcntl(3, F_GETFD));
    int pair[2];
    assert(!socketpair(AF_UNIX, SOCK_DGRAM, 0, pair));
    install(pair[0]);
    assert(!hpo_inherit(3, STREAM, 0));
    close(pair[1]);
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    install(pair[0]);
    Handle *order = hpo_inherit(3, STREAM, 0);
    assert(order && fcntl(3, F_GETFD) == FD_CLOEXEC && !hpo_inherit(3, STREAM, 0));
    uint32_t peer[3];
    assert(!hpo_peer(order, peer, 3));
    assert(peer[0] == (uint32_t)getpid() && peer[1] == geteuid() && peer[2] == getegid());
    assert(!hpo_ready(order, 0, 0));
    assert(write(pair[1], "x", 1) == 1 && hpo_ready(order, 0, 0) == 1);
    assert(!hpo_shutdown(order, 1));
    char b;
    assert(!read(pair[1], &b, 1));
    close(pair[1]);
    DROP(order);
    assert(fcntl(3, F_GETFD) < 0);

    install(open(".", O_PATH | O_DIRECTORY));
    assert(!hpo_inherit(3, INPUT, 0));
    Handle *work = hpo_inherit(3, DIRECTORY, 0);
    DROP(work);
    int pipefd[2];
    assert(!pipe(pipefd));
    install(pipefd[0]);
    assert(!hpo_inherit(3, STDERR_PIPE, 0));
    Handle *entries = hpo_inherit(3, ENTRY_PIPE, 0);
    assert(!hpo_inherit(pipefd[1], ENTRY_PIPE, 0));
    Handle *errors = hpo_inherit(pipefd[1], STDERR_PIPE, 0);
    DROP(errors);
    DROP(entries);

    install(memfd_create("telemetry", MFD_ALLOW_SEALING));
    assert(!ftruncate(3, 4096));
    assert(!hpo_inherit(3, INPUT, 0) && !hpo_inherit(3, TELEMETRY, 4096));
    assert(!fcntl(3, F_ADD_SEALS, F_SEAL_GROW | F_SEAL_SHRINK));
    assert(!hpo_inherit(3, TELEMETRY, 2048));
    Handle *sink = hpo_inherit(3, TELEMETRY, 4096);
    DROP(sink);

    install(socket(AF_INET, SOCK_STREAM, 0));
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t len = sizeof(addr);
    assert(!bind(3, (struct sockaddr *)&addr, len));
    assert(!getsockname(3, (struct sockaddr *)&addr, &len));
    uint16_t port = ntohs(addr.sin_port);
    char pid[32];
    int size = snprintf(pid, sizeof(pid), "%d", getpid());
    assert(!hpo_inherit(3, TCP, port));
    assert(!listen(3, 1));
    assert(!hpo_activate(port, 0, 0, 0, BYTES("0"), BYTES("1"), BYTES("http")));
    assert(!hpo_activate(port + 1, 0, 0, 0, (uint8_t *)pid, size, BYTES("1"), BYTES("http")));
    assert(!hpo_activate(port, 0, 0, 0, (uint8_t *)pid, size, BYTES("1"), BYTES("https")));
    assert(!fcntl(3, F_GETFD));
    Handle *batch = hpo_activate(port, 0, 0, 0, (uint8_t *)pid, size, BYTES("1"), BYTES("http"));
    assert(batch && hpo_count(batch) == 1 && fcntl(3, F_GETFD) < 0);
    Handle *listener = hpo_extract(batch, TCP, port);
    assert(listener && fcntl(listener->fd, F_GETFD) == FD_CLOEXEC);
    DROP(listener);
    DROP(batch);
}

static void partial(void) {
    Handle *a = hpo_pair();
    assert(a);
    Handle *b = hpo_extract(a, STREAM, 0);
    assert(b);
    int size = 4096;
    assert(!setsockopt(a->fd, SOL_SOCKET, SO_SNDBUF, &size, sizeof(size)));
    enum { N = 1 << 20 };
    uint8_t *input = malloc(N), *out = malloc(N);
    assert(input && out);
    for (unsigned i = 0; i < N; i++) input[i] = i * 31;
    Handle *tx = hpo_frame(a, 1, N, 1), *rx = hpo_frame(b, 0, N, 1);
    assert(tx && rx && !hpo_attach(tx, b));
    assert(hpo_receive(rx, out, N) == -2);
    assert(hpo_send(tx, input, N) == 0);
    uint8_t header[4];
    assert(recv(b->fd, header, 4, MSG_PEEK) == 4 && !memcmp(header, "\0\0\020\0", 4));
    assert(hpo_attach(tx, b) == -1);
    int sent = 0;
    int64_t got = -2;
    for (int i = 0; i < 2048 && got == -2; i++) {
        if (!sent) sent = hpo_send(tx, input, N);
        got = hpo_receive(rx, out, N);
    }
    assert(sent == 1 && got == N && !memcmp(input, out, N));
    assert(hpo_count(rx) == 1 && !hpo_extract(rx, INPUT, 0));
    Handle *passed = hpo_extract(rx, STREAM, 0);
    assert(passed && fcntl(passed->fd, F_GETFD) == FD_CLOEXEC);
    assert(write(a->fd, "z", 1) == 1 && read(passed->fd, out, 1) == 1 && *out == 'z');
    DROP(passed);
    DROP(tx);
    DROP(rx);
    DROP(a);
    DROP(b);
    free(input);
    free(out);
}

static void malformed(unsigned n, bool late, bool short_body) {
    Handle *a = hpo_pair(), *b = hpo_extract(a, STREAM, 0);
    Handle *rx = hpo_frame(b, 0, 1, 16);
    assert(a && b && rx);
    uint8_t out;
    if (late) {
        assert(write(a->fd, "\1", 1) == 1);
        assert(hpo_receive(rx, &out, 1) == -2);
    }
    int fds[17];
    for (unsigned i = 0; i < n; i++) fds[i] = a->fd;
    union { struct cmsghdr c; char data[CMSG_SPACE(sizeof(fds))]; } control = {0};
    struct iovec vec = {(void *)"\1\0\0\0", 4};
    struct msghdr msg = {.msg_iov = &vec, .msg_iovlen = 1, .msg_control = control.data,
                          .msg_controllen = CMSG_SPACE(n * sizeof(int))};
    struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
    c->cmsg_len = CMSG_LEN(n * sizeof(int));
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = SCM_RIGHTS;
    memcpy(CMSG_DATA(c), fds, n * sizeof(int));
    assert(sendmsg(a->fd, &msg, 0) == 4);
    unsigned before = descriptors();
    if (short_body) {
        assert(!shutdown(a->fd, SHUT_WR));
        assert(hpo_receive(rx, &out, 1) == -2 && !hpo_count(rx));
        assert(hpo_receive(rx, &out, 1) == -2);
    }
    assert(hpo_receive(rx, &out, 1) == -1 && !hpo_count(rx) && descriptors() == before);
    DROP(rx);
    DROP(a);
    DROP(b);
}

static bool fail_sync;
static unsigned directories;
int __real_fsync(int);
int __wrap_fsync(int fd) {
    struct stat s;
    assert(!fstat(fd, &s));
    if (S_ISDIR(s.st_mode)) {
        directories++;
        if (fail_sync) {
            errno = EIO;
            return -1;
        }
    }
    return __real_fsync(fd);
}

static void publication(void) {
    char path[] = "/tmp/hirsel-publish.XXXXXX";
    assert(mkdtemp(path));
    Handle *dir = hpo_directory(BYTES(path));
    assert(dir && hpo_publish(dir, BYTES("../escape"), BYTES("bad"), 0400) == -1);
    assert(!hpo_publish(dir, BYTES("object"), BYTES("abc"), 0400) && directories == 1);
    Handle *file = hpo_open(dir, BYTES("object"));
    uint64_t fields[7];
    assert(file && !hpo_stat(file, fields, 7));
    struct stat s;
    assert(!fstatat(dir->fd, "object", &s, AT_SYMLINK_NOFOLLOW));
    assert(fields[0] == s.st_dev && fields[1] == s.st_ino && fields[2] == geteuid() &&
           fields[3] == getegid() && fields[4] == 0400 && fields[5] == 3 && fields[6]);
    assert(hpo_publish(dir, BYTES("object"), BYTES("xyz"), 0600) == 1);
    struct stat still;
    assert(!fstatat(dir->fd, "object", &still, 0) && still.st_ino == s.st_ino);
    uint8_t buf[8];
    assert(hpo_read(file, 0, buf, sizeof(buf)) == 3 && !memcmp(buf, "abc", 3));
    assert(!unlinkat(dir->fd, "object", 0));
    fail_sync = true;
    assert(hpo_publish(dir, BYTES("object"), BYTES("new"), 0500) == 2);
    fail_sync = false;
    assert(!hpo_sync(dir) && directories == 3);
    assert(hpo_publish(dir, BYTES("object"), BYTES("retry"), 0500) == 1);
    assert(!fstatat(dir->fd, "object", &still, 0) && still.st_ino != s.st_ino);
    assert(hpo_read(file, 0, buf, sizeof(buf)) == 3 && !memcmp(buf, "abc", 3));
    assert(!unlinkat(dir->fd, "object", 0));
    assert(!symlinkat("/dev/null", dir->fd, "object"));
    assert(!hpo_open(dir, BYTES("object")));
    assert(!unlinkat(dir->fd, "object", 0));
    DROP(file);
    DROP(dir);
    assert(!rmdir(path));
}

static void executable_image(void) {
    int fd = open("/bin/true", O_RDONLY | O_CLOEXEC);
    struct stat s;
    assert(fd >= 0 && !fstat(fd, &s));
    uint8_t *data = mmap(NULL, s.st_size, PROT_READ, MAP_PRIVATE, fd, 0);
    assert(data != MAP_FAILED);
    Handle *image = hpo_seal(data, s.st_size);
    assert(image && !munmap(data, s.st_size));
    close(fd);
    int executable = hpo_image(image, NULL, 0);
    assert(executable >= 0 && fcntl(executable, F_GETFD) == FD_CLOEXEC);
    assert((fcntl(executable, F_GET_SEALS) & SEALS) == SEALS);
    assert(pwrite(executable, "x", 1, 0) == -1 && errno == EPERM);
    assert(ftruncate(executable, 0) == -1 && errno == EPERM);
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        fexecve(executable, (char *[]){"true", NULL}, (char *[]){NULL});
        _exit(127);
    }
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && !WEXITSTATUS(status));
    assert(!fchmod(executable, 0600) && hpo_image(image, NULL, 0) == -1);
    DROP(image);
}

int main(void) {
    assert(fcntl(3, F_GETFD) == -1 && errno == EBADF);
    unsigned before = descriptors();
    startup();
    partial();
    malformed(17, false, false);
    malformed(1, true, false);
    malformed(1, false, true);
    publication();
    executable_image();
    assert(hpo_uid() == geteuid() && hpo_gid() == getegid());
    uint64_t t[4];
    assert(!bounds(100, 999999, 1001, t) && t[0] == 99998 && t[1] == 100003);
    assert(bounds(100, 0, -1, t) && bounds(100, 0, 16000000, t));
    assert(bounds(0, 0, 1, t) && bounds(INT64_MAX, 0, 0, t));
    if (hpo_clock(t, 4) == 0) {
        assert(t[2] <= t[3] && t[0] < t[1] && t[1] - t[0] <= 32001);
    } else {
        struct timex ntp = {0};
        assert(adjtimex(&ntp) != TIME_OK || (ntp.status & (STA_UNSYNC | STA_CLOCKERR)) ||
               ntp.maxerror < 0 || ntp.maxerror >= 16000000);
    }
    assert(before == descriptors());
    puts("pack operations passed");
}
