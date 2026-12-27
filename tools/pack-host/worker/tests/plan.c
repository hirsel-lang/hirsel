#define _GNU_SOURCE
#include <assert.h>
#include <fcntl.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>
#include "plan_head.h"

enum { SLOTS = PLAN_ROWS * 8, TEXT = 1 << 18, DATA = SLOTS + 64, HEAD = PLAN_HEAD_SIZE };
enum { MAPPED = 10 | 10 << 8, REFUSED = 11 };
static int pool;

static uint64_t send_plan(const uint64_t *head, const uint32_t *fixes, size_t nf) {
    const size_t n = HEAD + 4 * nf + TEXT + DATA;
    uint8_t *raw = calloc(1, n + 32 + 1);
    assert(raw);
    memcpy(raw, head, HEAD);
    memcpy(raw + HEAD, fixes, 4 * nf);
    int channel[2], other[2], scratch = open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    assert(scratch >= 0 && !socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, channel));
    assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, other));
    const int fds[] = {channel[1], other[0], scratch, other[1]};
    uint64_t order[] = {1, 0, n, 1, 0, 0, 0};
    union { struct cmsghdr align; char raw[CMSG_SPACE(sizeof fds)]; } control = {0};
    struct iovec part = {order, sizeof order};
    struct msghdr message = {.msg_iov = &part, .msg_iovlen = 1, .msg_control = &control, .msg_controllen = sizeof control};
    struct cmsghdr *c = CMSG_FIRSTHDR(&message);
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = SCM_RIGHTS;
    c->cmsg_len = CMSG_LEN(sizeof fds);
    memcpy(CMSG_DATA(c), fds, sizeof fds);
    assert(sendmsg(pool, &message, MSG_NOSIGNAL) == sizeof order);
    close(channel[1]), close(other[0]), close(other[1]), close(scratch);
    assert(send(channel[0], raw, n + 32 + 1, MSG_NOSIGNAL) == (ssize_t)(n + 32 + 1));
    uint64_t code = 0;
    if (recv(channel[0], &code, 8, MSG_WAITALL) != 8) code = UINT64_MAX;
    close(channel[0]);
    free(raw);
    return code;
}

static void expect(const uint64_t *head, const uint32_t *fixes, size_t nf, uint64_t want, const char *what, uint64_t value) {
    const uint64_t got = send_plan(head, fixes, nf);
    if (got == want) return;
    fprintf(stderr, "%s %#lx: worker answered %#lx, not %#lx\n", what, (unsigned long)value, (unsigned long)got, (unsigned long)want);
    exit(1);
}

int main(int argc, char **argv) {
    assert(argc == 2);
    int pair[2];
    assert(!socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, pair));
    const pid_t worker = fork();
    assert(worker >= 0);
    if (!worker) {
        char *const args[] = {argv[1], NULL}, *const env[] = {NULL};
        prctl(PR_SET_PDEATHSIG, SIGKILL);
        const int fd = fcntl(pair[1], F_DUPFD_CLOEXEC, 10);
        if (fd >= 0 && dup2(fd, 3) == 3) execve(argv[1], args, env);
        _exit(127);
    }
    close(pair[1]);
    pool = pair[0];
    const struct timeval limit = {10, 0};
    assert(!setsockopt(pool, SOL_SOCKET, SO_SNDTIMEO, &limit, sizeof limit));

    uint64_t head[HEAD / 8] = {
        [PLAN_WORD_version] = PLAN_VERSION,
        [PLAN_WORD_text] = TEXT,
        [PLAN_WORD_data] = DATA,
        [PLAN_WORD_fact] = SLOTS,
        [PLAN_WORD_release] = DATA - 8,
    };
    const uint32_t fixes[] = {SLOTS, DATA - 8};
    expect(head, fixes, 0, MAPPED, "no fixups", 0);
    const uint64_t bad_versions[] = {0, PLAN_VERSION + 1, 99};
    for (int i = 0; i < 3; ++i) {
        uint64_t bad[HEAD / 8];
        memcpy(bad, head, sizeof bad);
        bad[PLAN_WORD_version] = bad_versions[i];
        expect(bad, fixes, 0, 10ULL | (17ULL << 8) | (bad_versions[i] << 16), "version mismatch", bad_versions[i]);
    }
    head[PLAN_WORD_fixups] = 2;
    for (uint32_t i = 0; i < 96; ++i) {
        const uint32_t edges[] = {0, SLOTS - 16, DATA - 32, UINT32_MAX - 15};
        const uint32_t site = edges[i / 24] + i % 24, sites[] = {SLOTS, site};
        expect(head, sites, 2, site >= SLOTS + 8 && site <= DATA - 8 ? MAPPED : REFUSED, "second fixup", site);
    }
    for (uint32_t site = SLOTS - 9; site <= SLOTS + 8; ++site) {
        const uint32_t sites[] = {site, DATA - 8};
        expect(head, sites, 2, site >= SLOTS ? MAPPED : REFUSED, "first fixup", site);
    }
    const struct { int field; uint64_t last; } offsets[] = {
        {PLAN_WORD_activate, TEXT - 1},
        {PLAN_WORD_factory, TEXT - 1},
        {PLAN_WORD_prepare, TEXT - 1},
        {PLAN_WORD_fact, DATA - 8},
        {PLAN_WORD_release, DATA - 8},
    };
    for (int i = 0; i < 5; ++i) {
        const int field = offsets[i].field;
        const uint64_t last = offsets[i].last, held = head[field];
        const uint64_t values[] = {last, last + 1, UINT32_MAX, UINT64_MAX - 7, UINT64_MAX};
        for (int k = 0; k < 5; ++k) {
            head[field] = values[k];
            expect(head, fixes, 2, k ? REFUSED : MAPPED, "entry offset", values[k]);
        }
        if (i > 2) {
            head[field] = SLOTS - 1;
            expect(head, fixes, 2, REFUSED, "entry offset", SLOTS - 1);
        }
        head[field] = held;
    }
    const struct { int field; uint64_t unit; } counts[] = {
        {PLAN_WORD_grants, 1},
        {PLAN_WORD_text, 1},
        {PLAN_WORD_data, 1},
        {PLAN_WORD_imports, 4},
        {PLAN_WORD_fixups, 4},
        {PLAN_WORD_bindings, 1},
    };
    for (int a = 0; a < 6; ++a) for (int b = 0; b < 6; ++b) {
        if (a == b) continue;
        for (uint64_t skew = TEXT * 4; skew; skew <<= 10) {
            uint64_t bad[HEAD / 8];
            memcpy(bad, head, sizeof bad);
            bad[counts[a].field] += skew / counts[a].unit;
            bad[counts[b].field] -= skew / counts[b].unit;
            expect(bad, fixes, 2, REFUSED, "wrapped counts", skew);
        }
    }
    const int row_fields[] = {PLAN_WORD_imports, PLAN_WORD_fixups};
    for (int i = 0; i < 2; ++i) {
        uint64_t bad[HEAD / 8];
        memcpy(bad, head, sizeof bad);
        bad[row_fields[i]] += UINT64_C(1) << 62;
        expect(bad, fixes, 2, REFUSED, "wrapped rows", bad[row_fields[i]]);
    }
    int status;
    expect(head, fixes, 2, MAPPED, "last plan", 0);
    assert(!waitpid(worker, &status, WNOHANG));
    shutdown(pool, SHUT_RDWR);
    close(pool);
    kill(worker, SIGKILL);
    assert(waitpid(worker, &status, 0) == worker);
    puts("Packed plans: version, fixup sites, entry offsets and wrapped counts refused, one worker throughout");
}
