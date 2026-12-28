#define _GNU_SOURCE
#include <assert.h>
#include <fcntl.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>
#include "plan_head.h"

enum {
    SLOTS = PLAN_ROWS * 8,
#if defined(__aarch64__) && defined(__linux__)
    PAGE = 65536,
#elif defined(__APPLE__)
    PAGE = 16384,
#else
    PAGE = 4096,
#endif
    TEXT_OFF = PAGE,
    TEXT = 1 << 18,
    DATA = SLOTS + 64,
    HEAD = PLAN_HEAD_SIZE,
};
enum { MAPPED = 10 | 10 << 8, REFUSED = 11 };
static int pool;
static int image_fd;

static uint64_t send_plan_opts(
    const uint64_t *head,
    const uint32_t *fixes,
    size_t nf,
    int img_fd,
    int with_all_fds
) {
    const size_t n = HEAD + 4 * nf + DATA;
    const size_t assets_len = with_all_fds ? 64 : 0;
    const size_t seat_len = with_all_fds ? 1 : 0;
    const size_t total = n + 32 + assets_len + 1 + seat_len;
    uint8_t *raw = calloc(1, total);
    assert(raw);
    memcpy(raw, head, HEAD);
    memcpy(raw + HEAD, fixes, 4 * nf);
    int channel[2], other[2], scratch = open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    assert(scratch >= 0 && !socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, channel));
    assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, other));
    int extra_pair[2] = {-1, -1};
    int extra_dir = -1;
    int seat_fds[3] = {-1, -1, -1};
    int fds[10];
    size_t nfds = 5;
    fds[0] = channel[1];
    fds[1] = other[0];
    fds[2] = scratch;
    fds[3] = other[1];
    fds[4] = img_fd;
    if (with_all_fds) {
        assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, extra_pair));
        extra_dir = open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
        assert(extra_dir >= 0);
        for (int i = 0; i < 3; ++i) {
            seat_fds[i] = memfd_create("seat", MFD_CLOEXEC);
            assert(seat_fds[i] >= 0);
        }
        fds[5] = extra_pair[1];
        fds[6] = extra_dir;
        fds[7] = seat_fds[0];
        fds[8] = seat_fds[1];
        fds[9] = seat_fds[2];
        nfds = 10;
    }
    uint64_t order[] = {
        1,
        seat_len,
        n,
        1,
        0,
        with_all_fds ? 3ULL : 0ULL,
        with_all_fds ? 1ULL : 0ULL,
    };
    union { struct cmsghdr align; char raw[CMSG_SPACE(sizeof fds)]; } control = {0};
    struct iovec part = {order, sizeof order};
    struct msghdr message = {.msg_iov = &part, .msg_iovlen = 1, .msg_control = &control, .msg_controllen = CMSG_SPACE(nfds * sizeof(int))};
    struct cmsghdr *c = CMSG_FIRSTHDR(&message);
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = SCM_RIGHTS;
    c->cmsg_len = CMSG_LEN(nfds * sizeof(int));
    memcpy(CMSG_DATA(c), fds, nfds * sizeof(int));
    assert(sendmsg(pool, &message, MSG_NOSIGNAL) == sizeof order);
    close(channel[1]), close(other[0]), close(other[1]), close(scratch);
    if (with_all_fds) {
        close(extra_pair[0]), close(extra_pair[1]), close(extra_dir);
        for (int i = 0; i < 3; ++i) close(seat_fds[i]);
    }
    assert(send(channel[0], raw, total, MSG_NOSIGNAL) == (ssize_t)total);
    uint64_t code = 0;
    if (recv(channel[0], &code, 8, MSG_WAITALL) != 8) code = UINT64_MAX;
    close(channel[0]);
    free(raw);
    return code;
}

static uint64_t send_plan(const uint64_t *head, const uint32_t *fixes, size_t nf) {
    return send_plan_opts(head, fixes, nf, image_fd, 0);
}

static void expect(const uint64_t *head, const uint32_t *fixes, size_t nf, uint64_t want, const char *what, uint64_t value) {
    const uint64_t got = send_plan(head, fixes, nf);
    if (got == want) return;
    fprintf(stderr, "%s %#lx: worker answered %#lx, not %#lx\n", what, (unsigned long)value, (unsigned long)got, (unsigned long)want);
    exit(1);
}

int main(int argc, char **argv) {
    assert(argc == 2);
    image_fd = memfd_create("image", MFD_CLOEXEC);
    assert(image_fd >= 0);
    assert(ftruncate(image_fd, TEXT_OFF + TEXT) == 0);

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
        [PLAN_WORD_text_file_offset] = TEXT_OFF,
        [PLAN_WORD_text_padded] = TEXT,
    };
    const uint32_t fixes[] = {SLOTS, DATA - 8};
    expect(head, fixes, 0, MAPPED, "no fixups", 0);
    const uint64_t all_fds_got = send_plan_opts(head, fixes, 0, image_fd, 1);
    if (all_fds_got != MAPPED) {
        fprintf(stderr, "10-fd order (places+tree+seat): worker answered %#lx, not %#lx\n", (unsigned long)all_fds_got, (unsigned long)MAPPED);
        exit(1);
    }
    const uint64_t bad_versions[] = {0, PLAN_VERSION + 1, 99};
    for (int i = 0; i < 3; ++i) {
        uint64_t bad[HEAD / 8];
        memcpy(bad, head, sizeof bad);
        bad[PLAN_WORD_version] = bad_versions[i];
        expect(bad, fixes, 0, 10ULL | (17ULL << 8) | (bad_versions[i] << 16), "version mismatch", bad_versions[i]);
    }
    {
        uint64_t bad[HEAD / 8];
        memcpy(bad, head, sizeof bad);
        bad[PLAN_WORD_text_file_offset] = 1;
        expect(bad, fixes, 0, REFUSED, "unaligned text_file_offset", 1);
        memcpy(bad, head, sizeof bad);
        bad[PLAN_WORD_text_file_offset] = TEXT_OFF + PAGE;
        expect(bad, fixes, 0, REFUSED, "text_file_offset past eof", TEXT_OFF + PAGE);
        memcpy(bad, head, sizeof bad);
        bad[PLAN_WORD_text_padded] = TEXT + PAGE;
        expect(bad, fixes, 0, REFUSED, "text_padded mismatch", TEXT + PAGE);
        memcpy(bad, head, sizeof bad);
        bad[PLAN_WORD_text_padded] = 0;
        expect(bad, fixes, 0, REFUSED, "zero text_padded", 0);
        memcpy(bad, head, sizeof bad);
        bad[PLAN_WORD_image] = 1;
        expect(bad, fixes, 0, REFUSED, "mismatched plan image", 1);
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
        {PLAN_WORD_data, 1},
        {PLAN_WORD_imports, 4},
        {PLAN_WORD_fixups, 4},
        {PLAN_WORD_bindings, 1},
    };
    for (int a = 0; a < 5; ++a) for (int b = 0; b < 5; ++b) {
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
    close(image_fd);
    kill(worker, SIGKILL);
    assert(waitpid(worker, &status, 0) == worker);
    puts("Packed plans: version, file mapping, 10-fd order, fixup sites, entry offsets and wrapped counts refused, one worker throughout");
}
