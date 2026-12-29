#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static void die(const char *msg) {
    fprintf(stderr, "packed-startup: %s\n", msg);
    exit(1);
}

static int send_all(int fd, const void *buf, size_t n) {
    const uint8_t *p = buf;
    while (n > 0) {
        ssize_t got = send(fd, p, n, MSG_NOSIGNAL);
        if (got < 0) {
            if (errno == EINTR) continue;
            return -1;
        }
        if (got == 0) return -1;
        p += got;
        n -= (size_t)got;
    }
    return 0;
}

static int recv_all(int fd, void *buf, size_t n) {
    uint8_t *p = buf;
    while (n > 0) {
        ssize_t got = recv(fd, p, n, 0);
        if (got < 0) {
            if (errno == EINTR) continue;
            return -1;
        }
        if (got == 0) return -1;
        p += got;
        n -= (size_t)got;
    }
    return 0;
}

static int hex_nibble(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

static void decode_hex32(const char *hex, uint8_t out[32]) {
    if (strlen(hex) != 64) die("invalid image digest length");
    for (size_t i = 0; i < 32; ++i) {
        int hi = hex_nibble(hex[2 * i]);
        int lo = hex_nibble(hex[2 * i + 1]);
        if (hi < 0 || lo < 0) die("invalid image digest hex");
        out[i] = (uint8_t)((hi << 4) | lo);
    }
}

static void set_timeouts(int fd) {
    const struct timeval limit = {10, 0};
    if (setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &limit, sizeof limit) != 0
        || setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &limit, sizeof limit) != 0) {
        die("setsockopt timeout failed");
    }
}

static uint8_t *read_file(const char *path, size_t *out_size) {
    int fd = open(path, O_RDONLY | O_CLOEXEC);
    if (fd < 0) die("cannot open plan file");
    struct stat st;
    if (fstat(fd, &st) != 0 || st.st_size < 16) die("invalid plan file");
    size_t size = (size_t)st.st_size;
    uint8_t *buf = malloc(size);
    if (!buf) die("out of memory");
    size_t at = 0;
    while (at < size) {
        ssize_t got = read(fd, buf + at, size - at);
        if (got < 0) {
            if (errno == EINTR) continue;
            die("read plan failed");
        }
        if (got == 0) die("short plan read");
        at += (size_t)got;
    }
    close(fd);
    *out_size = size;
    return buf;
}

int main(int argc, char **argv) {
    if (argc != 4) die("usage: packed-startup WORKER PLAN IMAGE_HEX");

    size_t file_size = 0;
    uint8_t *file = read_file(argv[2], &file_size);
    uint64_t allowance = 0, plan_size = 0;
    memcpy(&allowance, file, 8);
    memcpy(&plan_size, file + 8, 8);
    if (allowance == 0 || plan_size == 0 || 16 + plan_size != file_size) {
        die("pack-check output framing mismatch");
    }

    uint8_t image[32];
    decode_hex32(argv[3], image);

    char words[256];
    int words_len = snprintf(
        words,
        sizeof words,
        "a%c--hirsel-wake%c--hirsel-generation=68%c--hirsel-n-place=%" PRIu64 "%c--hirsel-activation=1%cHIRSEL_CONTROL_FD=4%c",
        0, 0, 0, allowance, 0, 0, 0);
    if (words_len <= 0 || (size_t)words_len >= sizeof words) die("launch words overflow");

    int pair[2];
    if (socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, pair) != 0) die("socketpair pool failed");
    pid_t worker = fork();
    if (worker < 0) die("fork failed");
    if (worker == 0) {
        char *const args[] = {argv[1], NULL};
        char *const env[] = {NULL};
        prctl(PR_SET_PDEATHSIG, SIGKILL);
        int fd = fcntl(pair[1], F_DUPFD_CLOEXEC, 10);
        if (fd >= 0 && dup2(fd, 3) == 3) execve(argv[1], args, env);
        _exit(127);
    }
    close(pair[1]);
    int pool = pair[0];
    set_timeouts(pool);

    int channel[2], life[2], front[2];
    int scratch = open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    char image_path[128];
    int image_path_len = snprintf(image_path, sizeof image_path, "objects/images/%s", argv[3]);
    if (image_path_len <= 0 || (size_t)image_path_len >= sizeof image_path) {
        die("image path overflow");
    }
    int image_fd = open(image_path, O_RDONLY | O_CLOEXEC);
    if (scratch < 0
        || image_fd < 0
        || socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, channel) != 0
        || socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, life) != 0
        || socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, front) != 0) {
        die("failed to create slot descriptors");
    }
    set_timeouts(channel[0]);
    set_timeouts(life[0]);
    set_timeouts(front[0]);

    int plan_fd = memfd_create("plan", MFD_CLOEXEC | MFD_ALLOW_SEALING);
    if (plan_fd < 0 || write(plan_fd, file, file_size) != (ssize_t)file_size
        || fcntl(plan_fd, F_ADD_SEALS, F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL)) {
        die("failed to seal checked plan");
    }
    const int fds[] = {channel[1], life[1], scratch, front[1], image_fd, plan_fd};
    uint64_t order[7] = {
        68,
        0,
        plan_size,
        (uint64_t)words_len,
        5ULL | (1ULL << 32),
        0,
        0,
    };
    union {
        struct cmsghdr align;
        char raw[CMSG_SPACE(sizeof fds)];
    } control = {0};
    struct iovec part = {order, sizeof order};
    struct msghdr msg = {
        .msg_iov = &part,
        .msg_iovlen = 1,
        .msg_control = &control,
        .msg_controllen = sizeof control,
    };
    struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = SCM_RIGHTS;
    c->cmsg_len = CMSG_LEN(sizeof fds);
    memcpy(CMSG_DATA(c), fds, sizeof fds);
    if (sendmsg(pool, &msg, MSG_NOSIGNAL) != (ssize_t)sizeof order) {
        die("sendmsg to pack-worker failed");
    }
    close(channel[1]);
    close(life[1]);
    close(front[1]);
    close(scratch);
    close(image_fd);
    close(plan_fd);

    if (send_all(channel[0], image, sizeof image) != 0
        || send_all(channel[0], words, (size_t)words_len) != 0) {
        uint64_t ack = 0;
        if (recv_all(channel[0], &ack, sizeof ack) == 0 && ack != 0) {
            fprintf(
                stderr,
                "packed-startup: pack-worker refused plan: ack=%#" PRIx64 " (code=%" PRIu64 " check=%" PRIu64 " value=%" PRIu64 ")\n",
                ack,
                ack & 255,
                (ack >> 8) & 255,
                ack >> 16);
        } else {
            fprintf(stderr, "packed-startup: pack-worker rejected plan transfer (errno=%d)\n", errno);
        }
        exit(1);
    }

    uint64_t ack = UINT64_MAX;
    if (recv_all(channel[0], &ack, sizeof ack) != 0) {
        die("pack-worker closed channel before ack");
    }
    if (ack != 0) {
        fprintf(
            stderr,
            "packed-startup: pack-worker refused plan: ack=%#" PRIx64 " (code=%" PRIu64 " check=%" PRIu64 " value=%" PRIu64 ")\n",
            ack,
            ack & 255,
            (ack >> 8) & 255,
            ack >> 16);
        exit(1);
    }

    uint64_t confirm = 0;
    if (send_all(channel[0], &confirm, sizeof confirm) != 0) {
        die("failed to confirm slot");
    }
    close(channel[0]);

    uint64_t ready[2] = {0, 0};
    if (recv_all(life[0], ready, sizeof ready) != 0) {
        die("pooled Place did not report ready on lifecycle");
    }
    if (ready[0] != (uint64_t)worker || ready[1] != 68) {
        fprintf(
            stderr,
            "packed-startup: unexpected ready identity pid=%" PRIu64 " gen=%" PRIu64 " (expected pid=%d gen=68)\n",
            ready[0],
            ready[1],
            (int)worker);
        exit(1);
    }

    const char req[] = "GET / HTTP/1.1\r\nHost: test\r\n\r\n";
    const char want[] = "HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\nD";
    char reply[sizeof want - 1];
    if (send_all(front[0], req, sizeof req - 1) != 0) {
        die("failed to send HTTP request to pooled Place");
    }
    if (recv_all(front[0], reply, sizeof reply) != 0) {
        die("pooled Place did not answer HTTP request");
    }
    if (memcmp(reply, want, sizeof reply) != 0) {
        fprintf(stderr, "packed-startup: unexpected HTTP reply: %.*s\n", (int)sizeof reply, reply);
        exit(1);
    }

    close(life[0]);
    close(front[0]);

    uint64_t exited[3] = {0, 0, 0};
    if (recv_all(pool, exited, sizeof exited) != 0) {
        die("pack-worker did not report slot exit");
    }
    if (exited[0] != 68 || exited[1] != 0 || exited[2] != 0) {
        fprintf(
            stderr,
            "packed-startup: unexpected slot exit op=%" PRIu64 " reason=%" PRIu64 " status=%" PRIu64 "\n",
            exited[0],
            exited[1],
            exited[2]);
        exit(1);
    }

    shutdown(pool, SHUT_RDWR);
    close(pool);
    int status = 0;
    if (waitpid(worker, &status, 0) != worker || !WIFEXITED(status) || WEXITSTATUS(status) != 0) {
        fprintf(stderr, "packed-startup: pack-worker exited abnormally (status=%d)\n", status);
        exit(1);
    }
    free(file);
    puts("Packed startup law passed");
    return 0;
}
