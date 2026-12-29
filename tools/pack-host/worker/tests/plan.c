#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stddef.h>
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
#include "plan_head.h"
#include "../../../../runtime/hirsel-direct-shells/tests/protected.h"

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

static int sealed_plan(const void *plan, size_t n) {
    const uint64_t framing[2] = {1 << 20, n};
    int fd = memfd_create("plan", MFD_CLOEXEC | MFD_ALLOW_SEALING);
    assert(fd >= 0);
    assert(write(fd, framing, sizeof framing) == sizeof framing);
    assert(write(fd, plan, n) == (ssize_t)n);
    assert(!fcntl(fd, F_ADD_SEALS, F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL));
    return fd;
}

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
    int fds[11];
    size_t nfds = 6;
    fds[0] = channel[1];
    fds[1] = other[0];
    fds[2] = scratch;
    fds[3] = other[1];
    fds[4] = img_fd;
    fds[5] = sealed_plan(raw, n);
    if (with_all_fds) {
        assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, extra_pair));
        extra_dir = open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
        assert(extra_dir >= 0);
        for (int i = 0; i < 3; ++i) {
            seat_fds[i] = memfd_create("seat", MFD_CLOEXEC);
            assert(seat_fds[i] >= 0);
        }
        fds[6] = extra_pair[1];
        fds[7] = extra_dir;
        fds[8] = seat_fds[0];
        fds[9] = seat_fds[1];
        fds[10] = seat_fds[2];
        nfds = 11;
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
    close(fds[5]);
    assert(send(channel[0], raw + n, total - n, MSG_NOSIGNAL) == (ssize_t)(total - n));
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

// The text of an image with one secret fn. It runs at any address, calls the worker through its
// import slots and holds no constant: gcc would place one outside the section.
#define IMAGE __attribute__((section("image"), noinline, used))
#define CODE_DATA __attribute__((visibility("hidden")))
extern const uint8_t __start_image[] CODE_DATA, __stop_image[] CODE_DATA;

typedef struct {
    Table table;
    Row row;
    Input input;
    Word tag;
    Layout task;
    char key[17], right[16];
} Protected;
enum { OTHERS_ROW = TEXT - 8, PROTECTED_DATA = SLOTS + sizeof(Protected) };

#define SLOT(name) ((__typeof__(&name))((const Word *)(__start_image + TEXT))[PLAN_ROW_##name])
#define OWN ((Protected *)(__start_image + TEXT + SLOTS))

IMAGE static uint8_t discloses(const View *v) {
    v[5].data[0] = v[0].data[0] ^ OWN->tag;
    return 0;
}

IMAGE static uint8_t calls_both(Word ctx) {
    Protected *own = OWN;
    Buffer key = {own->key, 16, 0}, uses = {own->right, sizeof own->right - 1, 0};
    const Outcome sealed = SLOT(hirsel_core_secret_seal)(ctx, &key, &uses, 0);
    if (sealed.status || sealed.error) return 2;
    Word keys[1];
    keys[0] = sealed.value;
    Operands none;
    for (unsigned i = 0; i < sizeof none / 8; i++) ((volatile Word *)&none)[i] = 0;
    volatile uint8_t out[8];
    Word words[4];
    words[1] = (Word)keys;
    words[2] = (Word)&none;
    words[3] = (Word)out;
    out[0] = 0;
    words[0] = *(const volatile Word *)(__start_image + OTHERS_ROW);
    const Outcome other = SLOT(hirsel_core_host_io)(ctx, 254, 0, words, 0, 7);
    if (other.status || other.error != 1 || out[0]) return 3;
    words[0] = (Word)&own->row;
    const Outcome mine = SLOT(hirsel_core_host_io)(ctx, 254, 0, words, 0, 7);
    if (mine.status || mine.error || out[0] != (uint8_t)(own->key[0] ^ own->tag)) return 4;
    SLOT(hirsel_core_secret_drop)(ctx, sealed.value);
    return 0;
}

IMAGE static uint8_t in_child(Word ctx, Word *out, Word *input) {
    (void)input;
    *out = calls_both(ctx);
    return 0;
}

IMAGE static uint8_t prepares(Word ctx, Word cfg, Word out) {
    (void)cfg, (void)out;
    const uint8_t first = calls_both(ctx);
    if (first) return first;
    Word given = 0, answer = 9;
    const Spawn task = SLOT(hirsel_core_spawn)(ctx, 10, 1 << 16, &given, in_child, OWN->task, 0);
    if (task.status || !task.task) return 5;
    const Join joined = SLOT(hirsel_core_join)(ctx, task.task, &answer, 0);
    return joined.status || joined.kind ? 6 : answer ? 7 : 0;
}

typedef struct { int text, plan, channel, lifecycle, front; Word base; char name[16]; } Image;

static void put(int fd, const void *from, size_t n, off_t at) {
    assert(pwrite(fd, from, n, at) == (ssize_t)n);
}

static Word row_offset(void) { return SLOTS + offsetof(Protected, row); }

// Launches a root Prepare of the image and stops where the worker waits for the launcher.
static uint64_t launch_image(Image *image, Word op, const Protected *own, const uint32_t *fixes, size_t nf) {
    static const uint32_t imports[] = {
        PLAN_ROW_hirsel_core_secret_seal, PLAN_ROW_hirsel_core_secret_drop,
        PLAN_ROW_hirsel_core_host_io, PLAN_ROW_hirsel_core_spawn, PLAN_ROW_hirsel_core_join,
    };
    static const char words[] = "place\0--hirsel-prepare\0export\0"
        "00000000000000000000000000000000\0\0--hirsel-n-place=1048576";
    const uint64_t head[HEAD / 8] = {
        [PLAN_WORD_version] = PLAN_VERSION,
        [PLAN_WORD_root_limit] = 1 << 26,
        [PLAN_WORD_n_place] = 1 << 20,
        [PLAN_WORD_text] = TEXT,
        [PLAN_WORD_data] = PROTECTED_DATA,
        [PLAN_WORD_imports] = sizeof imports / 4,
        [PLAN_WORD_fixups] = nf,
        [PLAN_WORD_fact] = SLOTS,
        [PLAN_WORD_release] = SLOTS,
        [PLAN_WORD_prepare] = (const uint8_t *)prepares - __start_image,
        [PLAN_WORD_bindings] = 16,
        [PLAN_WORD_text_file_offset] = TEXT_OFF,
        [PLAN_WORD_text_padded] = TEXT,
        [PLAN_WORD_protected] = SLOTS + offsetof(Protected, table),
    };
    const size_t n = HEAD + 16 + sizeof imports + 4 * nf + PROTECTED_DATA, total = n + 32 + sizeof words;
    uint8_t *raw = calloc(1, total), *at = raw;
    assert(raw);
    at = mempcpy(at, head, HEAD) + 16;
    at = mempcpy(at, imports, sizeof imports);
    at = mempcpy(at, fixes, 4 * nf);
    at = mempcpy(at + SLOTS, own, sizeof *own) + 32;
    memcpy(at, words, sizeof words);
    int channel[2], lifecycle[2], front[2];
    assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, channel));
    assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, lifecycle));
    assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, front));
    const int scratch = open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    assert(scratch >= 0);
    if (image->plan < 0) image->plan = sealed_plan(raw, n);
    const int fds[] = {channel[1], lifecycle[1], scratch, front[1], image->text, image->plan};
    uint64_t order[] = {op, 0, n, sizeof words, 6, 0, 0};
    union { struct cmsghdr align; char raw[CMSG_SPACE(sizeof fds)]; } control = {0};
    struct iovec part = {order, sizeof order};
    struct msghdr message = {.msg_iov = &part, .msg_iovlen = 1, .msg_control = &control, .msg_controllen = sizeof control};
    struct cmsghdr *c = CMSG_FIRSTHDR(&message);
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = SCM_RIGHTS;
    c->cmsg_len = CMSG_LEN(sizeof fds);
    memcpy(CMSG_DATA(c), fds, sizeof fds);
    assert(sendmsg(pool, &message, MSG_NOSIGNAL) == sizeof order);
    close(channel[1]), close(lifecycle[1]), close(front[1]), close(scratch);
    assert(send(channel[0], raw + n, total - n, MSG_NOSIGNAL) == (ssize_t)(total - n));
    free(raw);
    uint64_t code = 0;
    if (recv(channel[0], &code, 8, MSG_WAITALL) != 8) code = UINT64_MAX;
    image->channel = channel[0];
    image->lifecycle = lifecycle[0];
    image->front = front[0];
    return code;
}

static void drop_image(Image *image) {
    close(image->channel), close(image->lifecycle), close(image->front);
    close(image->plan);
    image->plan = -1;
}

static void open_image(Image *image, const char *name) {
    strcpy(image->name, name);
    image->plan = -1;
    image->text = memfd_create(name, MFD_CLOEXEC);
    assert(image->text >= 0 && !ftruncate(image->text, TEXT_OFF + TEXT));
    const size_t size = __stop_image - __start_image;
    assert(size <= OTHERS_ROW);
    put(image->text, __start_image, size, TEXT_OFF);
}

// Where the worker mapped the text of an image, by the name of its file.
static Word mapped_at(pid_t worker, const char *name) {
    char path[32], line[512], want[32];
    snprintf(path, sizeof path, "/proc/%d/maps", worker);
    snprintf(want, sizeof want, "/memfd:%s ", name);
    FILE *maps = fopen(path, "r");
    assert(maps);
    Word base = 0;
    while (fgets(line, sizeof line, maps)) {
        if (!strstr(line, want)) continue;
        Word start, end;
        assert(sscanf(line, "%lx-%lx", &start, &end) == 2);
        assert(!base && end - start == TEXT && strstr(line, " r-x"));
        base = start;
    }
    fclose(maps);
    return base;
}

// Two images in one worker, both mapped before either runs. Each calls its own secret fn and is
// refused the other's, from its first task and from a child.
static void two_images(pid_t worker) {
    static const Value word = {8, 8, 8, 0};
    const uint32_t fixes[] = {
        SLOTS + offsetof(Protected, table.rows),
        SLOTS + offsetof(Protected, row.name),
        SLOTS + offsetof(Protected, row.entry),
        SLOTS + offsetof(Protected, row.input),
    };
    Protected own = {
        .table = {1, (const Row *)(TEXT + row_offset())},
        .row = {
            .version = 3, .inputs = 1, .updated = NONE, .depth = ROOMY, .disclosed = 1, .stage = 1, .steps = 1,
            .name = (const char *)(Word)(TEXT + SLOTS + offsetof(Protected, right)), .name_len = sizeof own.right - 1,
            .entry = (Kernel)((const uint8_t *)discloses - __start_image),
            .input = (const Input *)(Word)(TEXT + SLOTS + offsetof(Protected, input)),
        },
        .input = {.len = ANY},
        .task = {word, word},
        .key = "kkkkkkkkkkkkkkkk", .right = "kernel(t@0/m.f)",
    };
    if (mkdir("export", 0700)) assert(errno == EEXIST);
    Image images[2], peer;
    for (int i = 0; i < 2; ++i) {
        open_image(&images[i], i ? "second" : "first");
        own.tag = 0x5a + i;
        const uint64_t code = launch_image(&images[i], 100 + i, &own, fixes, 4);
        if (code) fprintf(stderr, "image %d: worker answered %#lx\n", i, (unsigned long)code);
        assert(!code);
        images[i].base = mapped_at(worker, images[i].name);
        assert(images[i].base);
        if (!i) {
            peer = images[i];
            peer.plan = dup(images[i].plan);
            assert(peer.plan >= 0);
            assert(!launch_image(&peer, 102, &own, fixes, 4));
            assert(mapped_at(worker, peer.name) == peer.base);
            Image bad = peer;
            bad.plan = -1;
            const uint32_t overlap[] = {fixes[0], fixes[0], fixes[2], fixes[3]};
            assert(launch_image(&bad, 103, &own, overlap, 4) == REFUSED);
            drop_image(&bad);
        }
    }
    Image swapped = peer;
    swapped.plan = dup(peer.plan);
    swapped.text = images[1].text;
    assert(swapped.plan >= 0);
    assert(launch_image(&swapped, 104, &own, fixes, 4) == REFUSED);
    drop_image(&swapped);
    for (int i = 0; i < 2; ++i) {
        const Word other = images[!i].base + TEXT + row_offset();
        put(images[i].text, &other, 8, TEXT_OFF + OTHERS_ROW);
    }
    // The test patched the peer addresses in place. Force a distinct modification time
    // even on coarse clocks and refuse another start against the earlier checked plan.
    const struct timespec times[2] = {{0, UTIME_OMIT}, {1, 0}};
    assert(!futimens(peer.text, times));
    Image changed = peer;
    changed.plan = dup(peer.plan);
    assert(changed.plan >= 0);
    assert(launch_image(&changed, 105, &own, fixes, 4) == REFUSED);
    drop_image(&changed);
    const uint64_t confirm = 0;
    for (int i = 0; i < 3; ++i) {
        Image *run = i == 2 ? &peer : &images[i];
        assert(send(run->channel, &confirm, 8, MSG_NOSIGNAL) == 8);
        uint64_t end[3];
        assert(recv(pool, end, sizeof end, 0) == sizeof end);
        if (end[1] || end[2]) fprintf(stderr, "image %lu ended with %lu\n", (unsigned long)end[0] - 100, (unsigned long)end[2]);
        assert(end[0] == 100u + i && !end[1] && !end[2]);
        assert(mapped_at(worker, peer.name) == (i == 2 ? 0 : peer.base));
    }
    drop_image(&peer);
    for (int i = 0; i < 2; ++i) drop_image(&images[i]);

    // Every part of the table lies in its image and has the current shape.
    const struct { Word *word, value; const char *what; } wrong[] = {
        {&own.table.count, UINT64_MAX / sizeof(Row) + 2, "a count that wraps"},
        {&own.table.count, 1 << 20, "a count past the image"},
        {(Word *)&own.table.rows, TEXT + PROTECTED_DATA - sizeof(Row) + 8, "a descriptor past the image"},
        {(Word *)&own.table.rows, -(Word)64, "a descriptor before the image"},
        {(Word *)&own.row.entry, TEXT, "code past the text"},
        {(Word *)&own.row.entry, -(Word)16, "code before the image"},
        {(Word *)&own.row.input, TEXT + PROTECTED_DATA - sizeof(Input) + 8, "an input past the image"},
        {(Word *)&own.row.input, -(Word)8, "an input before the image"},
        {(Word *)&own.row.name, TEXT + PROTECTED_DATA - 8, "a name past the image"},
        {(Word *)&own.row.name, -(Word)8, "a name before the image"},
        {&own.row.name_len, 0, "no name"},
        {&own.input.zero[0], 1, "an input with a role"},
    };
    own.row.version = 2;
    assert(launch_image(&images[0], 199, &own, fixes, 4) == REFUSED);
    drop_image(&images[0]);
    own.row.version = 3;
    for (unsigned i = 0; i < sizeof wrong / sizeof *wrong; ++i) {
        const Word held = *wrong[i].word;
        *wrong[i].word = wrong[i].value;
        const uint64_t got = launch_image(&images[0], 200 + i, &own, fixes, 4);
        if (got != REFUSED) fprintf(stderr, "%s: worker answered %#lx\n", wrong[i].what, (unsigned long)got);
        assert(got == REFUSED);
        drop_image(&images[0]);
        *wrong[i].word = held;
    }
    for (int i = 0; i < 2; ++i) close(images[i].text);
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
        fprintf(stderr, "11-fd order (places+tree+seat): worker answered %#lx, not %#lx\n", (unsigned long)all_fds_got, (unsigned long)MAPPED);
        exit(1);
    }
    const uint64_t bad_versions[] = {0, PLAN_VERSION + 1, 99};
    for (int i = 0; i < 3; ++i) {
        uint64_t bad[HEAD / 8];
        memcpy(bad, head, sizeof bad);
        bad[PLAN_WORD_version] = bad_versions[i];
        expect(bad, fixes, 0, 10ULL | (22ULL << 8) | (bad_versions[i] << 16), "version mismatch", bad_versions[i]);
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
        {PLAN_WORD_protected, DATA - 16},
    };
    for (int i = 0; i < 6; ++i) {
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
    two_images(worker);
    int status;
    expect(head, fixes, 2, MAPPED, "last plan", 0);
    assert(!waitpid(worker, &status, WNOHANG));
    shutdown(pool, SHUT_RDWR);
    close(pool);
    close(image_fd);
    kill(worker, SIGKILL);
    assert(waitpid(worker, &status, 0) == worker);
    puts("Packed plans: version, shared file mapping, 11-fd order, fixup sites, entry offsets and wrapped counts refused, each image its own secret fn, one worker throughout");
}
