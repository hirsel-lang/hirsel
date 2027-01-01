#include "net.h"
#include <poll.h>
#include <sys/mman.h>

enum { MAX_CALLERS = 16, MAX_TARGETS = 4, CALLS = 2048, WARM = 128 };
typedef struct { int fd; pid_t pid; int slots; } Pool;
typedef struct { int life, places, front; u64 id, serial, count; unsigned char input[12]; } Slot;
typedef struct { int active, head, size, queue[MAX_CALLERS]; } Window;
static Window window[MAX_TARGETS];
static Slot caller[MAX_CALLERS], target[MAX_TARGETS];
static u64 latency[MAX_CALLERS * CALLS], plan_size, image[4];
static int callers, targets, counter, image_fd = -1, plan_fd = -1;
static u64 serial, refused, digest;

static void send_bytes(int fd, const void *buf, size_t n) {
    for (size_t i = 0; i < n;) {
        ssize_t sent = send(fd, (const char *)buf + i, n - i, MSG_NOSIGNAL);
        CHECK(sent > 0);
        i += sent;
    }
}

static void receive(int fd, void *buf, size_t n) {
    CHECK(recv(fd, buf, n, MSG_WAITALL) == (ssize_t)n);
}

static Pool start(const char *worker) {
    int pair[2];
    CHECK(!socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, pair));
    pid_t pid = fork();
    CHECK(pid >= 0);
    if (!pid) {
        CHECK(!prctl(PR_SET_PDEATHSIG, SIGKILL) && getppid() != 1);
        CHECK(!prctl(PR_CAP_AMBIENT, PR_CAP_AMBIENT_CLEAR_ALL, 0, 0, 0));
        CHECK(dup2(pair[1], 3) == 3);
        execle(worker, worker, NULL, (char *[]){NULL});
        _exit(127);
    }
    close(pair[1]);
    return (Pool){pair[0], pid, 0};
}

static void finish(Pool p) {
    for (int i = 0; i < p.slots; i++) {
        u64 end[3];
        receive(p.fd, end, sizeof end);
        CHECK(!end[1] && !end[2]);
    }
    close(p.fd);
    int status;
    CHECK(waitpid(p.pid, &status, 0) == p.pid && status == 0);
}

static void launch(Pool *pool, Slot *s) {
    static const char words[] = "place\0--hirsel-wake\0--hirsel-generation=1\0"
        "--hirsel-n-place=1048576\0--hirsel-activation=1\0HIRSEL_CONTROL_FD=4\0HIRSEL_PLACES=8:1";
    int pair[4][2];
    for (int i = 0; i < 4; i++) CHECK(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, pair[i]));
    int fds[] = {pair[0][1], pair[1][1], open(".", O_DIRECTORY | O_CLOEXEC), pair[2][1],
                 image_fd, plan_fd, pair[3][1]};
    u64 order[] = {++pool->slots, 0, plan_size, sizeof words, 5 | (2ull << 32), 1, 0};
    struct iovec part = {order, sizeof order};
    union { struct cmsghdr align; char data[CMSG_SPACE(sizeof fds)]; } control = {0};
    struct msghdr msg = {.msg_iov = &part, .msg_iovlen = 1, .msg_control = &control,
                         .msg_controllen = sizeof control};
    struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = SCM_RIGHTS;
    c->cmsg_len = CMSG_LEN(sizeof fds);
    memcpy(CMSG_DATA(c), fds, sizeof fds);
    CHECK(sendmsg(pool->fd, &msg, MSG_NOSIGNAL) == sizeof order);
    for (size_t i = 0; i < sizeof fds / sizeof *fds; i++) {
        if (fds[i] != image_fd && fds[i] != plan_fd) close(fds[i]);
    }
    int fd = pair[0][0];
    send_bytes(fd, image, sizeof image);
    send_bytes(fd, words, sizeof words);
    u64 ack;
    receive(fd, &ack, 8);
    if (ack) fprintf(stderr, "pack refused slot %lu\n", ack);
    CHECK(!ack);
    send_bytes(fd, &ack, 8);
    close(fd);
    s->life = pair[1][0];
    s->front = pair[2][0];
    s->places = pair[3][0];
}

static u64 word(const void *p) { u64 x; memcpy(&x, p, 8); return x; }
static uint32_t size32(const void *p) { uint32_t x; memcpy(&x, p, 4); return x; }
static void put(void *p, u64 n) { memcpy(p, &n, 8); }
static void put32(void *p, uint32_t n) { memcpy(p, &n, 4); }

static void answer(Slot *s, u64 value) {
    unsigned char buf[26] = {18};
    buf[8] = 128;
    put(buf + 9, s->id);
    put(buf + 18, value);
    send_bytes(s->places, buf, sizeof buf);
}

static u64 request(Slot *s, unsigned char *b) {
    u64 n;
    receive(s->places, &n, 8);
    CHECK(n >= 29 && n <= 65536);
    receive(s->places, b, n);
    CHECK(word(b + 1) > s->id);
    s->id = word(b + 1);
    return n;
}

static void confirm(Slot *s, const char *entry, int salt) {
    unsigned char b[65536], reply[95] = {87};
    u64 n = request(s, b);
    CHECK(b[0] == 22 && n >= 86 + strlen(entry) && word(b + 21) == n - 29);
    CHECK(word(b + 29) == 1 && b[77] == 'a' + salt && word(b + 78) == strlen(entry));
    CHECK(!memcmp(b + 86, entry, strlen(entry)));
    reply[8] = 128;
    put(reply + 9, s->id);
    memcpy(reply + 18, b + 29, 49);
    put(reply + 67, salt + 1);
    put(reply + 75, 1);
    put32(reply + 83, 1);
    put32(reply + 87, 60000);
    put32(reply + 91, 1);
    send_bytes(s->places, reply, sizeof reply);
}

static void configure(Slot *s, u64 id) {
    unsigned char b[65536];
    confirm(s, "control", 0);
    CHECK(request(s, b) == 99 && b[0] == 23 && word(b + 70) == 1 && !size32(b + 95));
    answer(s, id);
}

static uint32_t lifecycle(int fd, unsigned char *b) {
    uint32_t n;
    receive(fd, &n, 4);
    CHECK(n >= 4 && n <= 65536);
    receive(fd, b, n);
    return n;
}

static void command(int fd, uint32_t tag) {
    uint32_t frame[] = {4, tag};
    send_bytes(fd, frame, sizeof frame);
}

static void forward_call(Slot *s, int i, int j, const unsigned char *arg, uint32_t len) {
    CHECK(len <= 65536 - 87);
    unsigned char b[87 + len];
    put32(b, 83 + len);
    put32(b + 4, 28);
    s->serial = ++serial;
    put(b + 8, serial);
    put(b + 16, 1);
    memset(b + 24, 'a', 41);
    b[24] = 'c';
    b[64] = 'f' + i;
    put32(b + 65, 6);
    memcpy(b + 69, "answer", 6);
    put(b + 75, clock_ns(CLOCK_MONOTONIC) + 10000000000ull);
    put32(b + 83, len);
    memcpy(b + 87, arg, len);
    send_bytes(target[j].life, b, 87 + len);
}

static void dispatch(int j) {
    Window *w = &window[j];
    if (!w->size || w->active == 2) return;
    w->active++;
    int i = w->queue[w->head++ % MAX_CALLERS];
    w->size--;
    Slot *s = &caller[i];
    unsigned char *arg = s->input;
    CHECK(!s->serial && s->count < WARM + CALLS);
    u64 x = ((i + 1) * 100 + j + 1) * 10000 + s->count++;
    CHECK(word(arg + 4) == x);
    forward_call(s, i, j, arg, 12);
}

static void relay_probe(void) {
    unsigned char b[65536], reply[65536] = {0};
    Slot *s = &caller[0];
    u64 n = request(s, b);
    CHECK(b[0] == 23 && n >= 95 && !b[86] && word(b + 70) == 2 && word(b + 87) == n - 95);
    forward_call(s, 0, 0, b + 95, n - 95);
    do { n = lifecycle(target[0].life, b); } while (n == 20 && size32(b) == 29);
    CHECK(size32(b) == 37 && n >= 17 && word(b + 4) == s->serial && size32(b + 12) == n - 16);
    CHECK(!b[16] && n < sizeof reply);
    put(reply, n - 7);
    reply[8] = 128;
    put(reply + 9, s->id);
    memcpy(reply + 18, b + 17, n - 17);
    send_bytes(s->places, reply, n + 1);
    confirm(s, "report", 0);
    n = request(s, b);
    CHECK(b[0] == 23 && n > 99 && word(b + 70) == 1 && word(b + 87) == n - 95 && size32(b + 95) == n - 99);
    CHECK(fwrite(b + 99, 1, n - 99, stdout) == n - 99);
    answer(s, 1);
}

static void deliver(int j) {
    unsigned char b[65536];
    uint32_t n = lifecycle(target[j].life, b);
    if (size32(b) == 29 && n == 20) return;
    CHECK(size32(b) == 37 && n >= 17 && size32(b + 12) == n - 16);
    if (b[16]) {
        fprintf(stderr, "refused=%lu status=%u\n", ++refused, b[16]);
        exit(1);
    }
    CHECK(n == 25);
    for (int i = j; i < callers; i += targets) {
        Slot *s = &caller[i];
        if (!s->serial || s->serial != word(b + 4)) continue;
        s->serial = 0;
        u64 value = word(b + 17);
        CHECK(value == word(s->input + 4) * 3 + j + 1);
        if (s->count > WARM) digest += value;
        answer(s, value);
        window[j].active--;
        dispatch(j);
        return;
    }
    CHECK(0);
}

static u64 instructions(void) {
    u64 n;
    CHECK(read(counter, &n, 8) == 8);
    return n;
}

static u64 rss(pid_t pid) {
    char path[64];
    snprintf(path, sizeof path, "/proc/%d/statm", pid);
    FILE *f = fopen(path, "r");
    u64 pages;
    CHECK(f && fscanf(f, "%*s%lu", &pages) == 1);
    fclose(f);
    return pages * sysconf(_SC_PAGESIZE);
}

static int cmp(const void *a, const void *b) {
    return (word(a) > word(b)) - (word(a) < word(b));
}

int main(int argc, char **argv) {
    CHECK(argc == 6 && !chdir(argv[5]));
    int probe = !strcmp(argv[2], "probe");
    CHECK(probe || !strcmp(argv[2], "pack") || !strcmp(argv[2], "wire"));
    int split = !strcmp(argv[2], "wire");
    callers = atoi(argv[3]);
    targets = atoi(argv[4]);
    CHECK(callers >= 1 && callers <= MAX_CALLERS && targets >= 1 && targets <= MAX_TARGETS && targets <= callers);
    alarm(110);
    int fd = open("plan", O_RDONLY | O_CLOEXEC);
    off_t size = lseek(fd, 0, SEEK_END);
    CHECK(size > 16);
    const u64 *plan = mmap(NULL, size, PROT_READ, MAP_PRIVATE, fd, 0);
    CHECK(plan != MAP_FAILED && plan[0] == 1048576 && plan[1] == (u64)size - 16);
    plan_size = plan[1];
    plan_fd = memfd_create("plan", MFD_CLOEXEC | MFD_ALLOW_SEALING);
    CHECK(plan_fd >= 0 && write(plan_fd, plan, size) == size);
    CHECK(!fcntl(plan_fd, F_ADD_SEALS, F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL));
    CHECK(!munmap((void *)plan, size));
    close(fd);
    fd = open("image", O_RDONLY | O_CLOEXEC);
    CHECK(read(fd, image, sizeof image) == sizeof image);
    close(fd);
    char img_path[128] = "objects/images/";
    const unsigned char *img_bytes = (const unsigned char *)image;
    for (int i = 0; i < 32; i++) sprintf(img_path + 15 + i * 2, "%02x", img_bytes[i]);
    image_fd = open(img_path, O_RDONLY | O_CLOEXEC);
    CHECK(image_fd >= 0);
    struct perf_event_attr a = {.type = PERF_TYPE_HARDWARE, .size = sizeof a,
        .config = PERF_COUNT_HW_INSTRUCTIONS, .exclude_kernel = 1, .exclude_hv = 1, .inherit = 1};
    if (probe) {
        CHECK(callers == 1 && targets == 1);
    } else {
        counter = syscall(SYS_perf_event_open, &a, 0, -1, -1, PERF_FLAG_FD_CLOEXEC);
        CHECK(counter >= 0);
    }
    Pool pool = start(argv[1]), second;
    if (split) second = start(argv[1]);
    struct pollfd fds[MAX_TARGETS + MAX_CALLERS];
    unsigned char b[65536];
    for (int j = 0; j < targets; j++) {
        Slot *s = &target[j];
        launch(&pool, s);
        configure(s, j + 1);
        lifecycle(s->life, b);
        CHECK(size32(b) == 0);
        command(s->life, 4);
        fds[callers + j] = (struct pollfd){s->life, POLLIN, 0};
    }
    for (int i = 0; i < callers; i++) {
        Slot *s = &caller[i];
        launch(split ? &second : &pool, s);
        configure(s, (i + 1) * 100 + i % targets + 1);
        confirm(s, "answer", i % targets + 1);
        fds[i] = (struct pollfd){s->places, POLLIN, 0};
    }
    close(plan_fd);
    close(image_fd);
    if (probe) {
        relay_probe();
        command(target[0].life, 12);
        finish(pool);
        return 0;
    }
    u64 ins = 0, wall = 0, memory = 0;
    for (int phase = 1; phase <= 3; phase++) {
        int arrived = 0;
        while (arrived < callers) {
            CHECK(poll(fds, callers + targets, 12000) > 0);
            for (int k = 0; k < callers + targets; k++) {
                if (!fds[k].revents) continue;
                if (k >= callers) {
                    deliver(k - callers);
                    continue;
                }
                Slot *s = &caller[k];
                u64 n = request(s, b);
                CHECK(b[0] == 23 && n >= 99 && word(b + 87) == n - 95 && !b[86]);
                int j = k % targets;
                if (word(b + 70) == (u64)j + 2) {
                    CHECK(n == 107 && size32(b + 95) == 1 && phase < 3);
                    memcpy(s->input, b + 95, 12);
                    Window *w = &window[j];
                    CHECK(w->size < MAX_CALLERS);
                    w->queue[(w->head + w->size++) % MAX_CALLERS] = k;
                    dispatch(j);
                    continue;
                }
                CHECK(word(b + 70) == 1 && !s->serial);
                if (n == 107 && !word(b + 99)) {
                    fprintf(stderr, "refused=%lu\n", ++refused);
                    return 1;
                }
                CHECK(s->count == (phase == 1 ? WARM : WARM + CALLS));
                if (phase == 3) {
                    CHECK(n == 99 + CALLS * 8 && size32(b + 95) == CALLS);
                    memcpy(latency + k * CALLS, b + 99, CALLS * 8);
                } else CHECK(n == 107 && word(b + 99) == (u64)phase);
                fds[k].fd = -1;
                arrived++;
            }
        }
        if (phase == 1) {
            ins = instructions();
            wall = clock_ns(CLOCK_MONOTONIC);
        } else if (phase == 2) {
            wall = clock_ns(CLOCK_MONOTONIC) - wall;
            ins = instructions() - ins;
            memory = rss(getpid()) + rss(pool.pid) + (split ? rss(second.pid) : 0);
        }
        for (int k = 0; k < callers; k++) {
            fds[k].fd = caller[k].places;
            answer(&caller[k], 1);
        }
    }
    for (int j = 0; j < targets; j++) command(target[j].life, 12);
    if (split) finish(second);
    finish(pool);
    u64 count = callers * CALLS;
    CHECK(ins && wall && serial == count + callers * WARM);
    qsort(latency, count, sizeof(u64), cmp);
    printf("{\"arm\":\"%s\",\"callers\":%d,\"targets\":%d,\"ops\":%lu,\"calls_s\":%lu,"
           "\"p50_ns\":%lu,\"p99_ns\":%lu,\"wall_ns\":%lu,\"instructions\":%lu,\"rss\":%lu,"
           "\"digest\":%lu,\"refused\":%lu}\n", argv[2], callers, targets, count, count * 1000000000ul / wall,
           latency[count / 2 - 1], latency[(count * 99 + 99) / 100 - 1], wall, ins, memory, digest, refused);
}
