#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

// The program side is the Direct runtime and the launcher side is the real supervisor,
// given as the first argument. This image is also the supervisor's worker. An optional
// second argument is a delegated cgroup directory for the workers.
typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { void *data; Word len, cap; } Buffer;
typedef struct { const char *data; Word len; } View;
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
extern uint8_t hirsel_core_os_run(Word *, View *, Entry);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_split(Word, Word, Word);
extern void hirsel_core_socket_drop(Word, Word);
extern Outcome hirsel_core_host_connect(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern Outcome hirsel_core_host_sleep_until(Word, Word, Word, Word);
extern Outcome hirsel_core_provide_clock(Word, Word, Word, Word);
extern Outcome hirsel_core_clock_idle(Word, Word, Word);
extern Outcome hirsel_core_clock_advance_to(Word, Word, Word, Word);

enum { LIMITS = 1, CHECK, LIBRARY, ARCHIVE, EVALUATE };
enum { INPUT = 3, CPU, WALL, MEMORY, OUTPUT, BUSY, UNAVAILABLE, INTERNAL };
enum { RAW, TOTAL, PACKAGES, HISTORY, CPU_SECONDS, MEMORY_BYTES, WALL_MS, OUTPUT_BYTES, DIAGNOSTICS, WORKERS, QUEUE };
static const Word base[13] = {
    1 << 20, 1 << 20, 4, 4096, 1, 1 << 28, 30000, 1 << 18, 1000, 1, 1, 77, 88,
};
static Word limits[13];
static int channel[2];
static unsigned runs;
static const char *group;
// Longer than a pipe holds, and framed by its own length.
enum { TOOLCHAIN = 300000 };
static unsigned char toolchain_byte(Word i) { return (unsigned char)(i * 11 + (i >> 9)); }

static void full(int fd, void *p, size_t n) {
    for (size_t at = 0; at < n;) {
        ssize_t r = read(fd, (char *)p + at, n - at);
        if (r <= 0) _exit(90);
        at += r;
    }
}

static void put(int fd, const void *p, size_t n) {
    for (size_t at = 0; at < n;) {
        ssize_t r = write(fd, (const char *)p + at, n - at);
        if (r <= 0) _exit(91);
        at += r;
    }
}

static int respond(uint8_t tag, const void *p, Word n) {
    put(1, &tag, 1);
    put(1, &n, 8);
    put(1, p, n);
    return 0;
}

// The first request byte picks what the worker does. A successful reply is every byte it
// read after its header, so the program sees exactly what crossed.
static int worker(int argc, char **argv) {
    static const char *names[] = {"HIRSEL_WORKER_SEAL=", "HIRSEL_JOBS=1", "HIRSEL_MEMORY_LIMIT=268435456"};
    extern char **environ;
    for (int i = 0; i < 3; ++i) if (!environ[i] || strcmp(environ[i], names[i])) return 92;
    char cwd[8];
    struct rlimit files;
    if (environ[3] || !getcwd(cwd, sizeof cwd) || strcmp(cwd, "/")) return 93;
    if (getrlimit(RLIMIT_FSIZE, &files) || files.rlim_max || fcntl(3, F_GETFD) != -1) return 94;
    Word head[15];
    int reads = argc == 2 && !strcmp(argv[1], "__read-source");
    if (!reads) {
        Word size;
        unsigned char *kit = malloc(TOOLCHAIN);
        full(0, &size, 8);
        if (size != TOOLCHAIN) return 97;
        full(0, kit, size);
        for (Word i = 0; i < size; ++i) if (kit[i] != toolchain_byte(i)) return 98;
    }
    full(0, head, sizeof head);
    const char *want = head[0] == ARCHIVE ? "__read-source" : head[0] == EVALUATE ? "__evaluate-guest" : "__check-library";
    if (argc != 2 || strcmp(argv[1], want) || head[12] != 77 || head[13] != 88) return 95;
    size_t n = head[14], cap = 1 << 21;
    unsigned char *seen = malloc(cap);
    full(0, seen, n);
    switch (n ? seen[0] : 'e') {
    case 'c': raise(SIGKILL); break;
    case 'w': pause(); break;
    case 's': for (volatile unsigned i = 0;; ++i) {}
    case 'g': for (;;) memset(malloc(1 << 20), 1, 1 << 20);
    case 'f': return fork() < 0 ? respond(0, "alone", 5) : 0;
    case 'm': return 71;
    case 'h': put(2, "guest run stop: HostMemory\n", 27); return 102;
    case 'o': put(1, seen, 9); for (;;) put(1, seen, n);
    case 'd': for (;;) put(2, seen, n);
    case 'u': return 0;
    case 'l': put(1, "\0\5\0\0\0\0\0\0\0abc", 12); return 0;
    case 'r': return 103;
    case 'n': return respond(1, "no", 2);
    }
    if (head[0] == LIBRARY) put(1, "\377", 1);
    for (ssize_t r; (r = read(0, seen + n, cap - n)) != 0; n += r) if (r < 0) return 96;
    return respond(0, seen, n);
}

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static Outcome opened(Word ctx, uint8_t op) { return hirsel_core_host_io(ctx, 252, 16, 0, op, 7); }

// Sockets send and receive through their halves.
static Outcome begin(Word ctx, uint8_t op) {
    Outcome r = opened(ctx, op);
    ok(r);
    ok(hirsel_core_net_split(ctx, r.value, 7));
    if (r.written) ok(hirsel_core_net_split(ctx, r.written, 7));
    return r;
}

static void finish(Word ctx, Word socket) {
    hirsel_core_socket_drop(ctx, socket | 1);
    hirsel_core_socket_drop(ctx, socket | 2);
}

static void give(Word ctx, Word socket, const void *p, Word n) {
    Word sent = 0;
    while (sent < n) {
        Buffer b = {(char *)p + sent, n - sent, 0}, none = {0};
        sent += ok(hirsel_core_host_send_pair(ctx, socket | 2, &b, &none, 0, 0, 0, 7));
    }
}

static void take(Word ctx, Word socket, void *p, Word n) {
    Buffer b = {p, 0, n};
    while (b.len < n) assert(ok(hirsel_core_host_recv_bounded(ctx, socket | 1, &b, n, 0, 0, 0, 7)));
}

static void request(Word ctx, Word call, const void *p, Word n) {
    give(ctx, call, &n, 8);
    give(ctx, call, p, n);
}

static void reply(Word ctx, Word call, uint8_t tag, const void *p, Word n) {
    unsigned char head[9], *body = malloc(n + 1);
    Word size;
    take(ctx, call, head, 9);
    memcpy(&size, head + 1, 8);
    if (head[0] != tag || size != n) fprintf(stderr, "reply %u of %lu, expected %u of %lu\n", head[0], size, tag, n);
    assert(head[0] == tag && size == n);
    take(ctx, call, body, n);
    assert(!memcmp(body, p, n));
    Buffer end = {body, 0, 1};
    assert(!ok(hirsel_core_host_recv_bounded(ctx, call | 1, &end, 1, 0, 0, 0, 7)));
    finish(ctx, call);
    free(body);
}

static void check(Word ctx, const char *text, uint8_t tag, const char *answer) {
    Word call = ok(begin(ctx, CHECK));
    request(ctx, call, text, strlen(text));
    reply(ctx, call, tag, answer, strlen(answer));
}

static void credit(Word ctx, Word producer) {
    unsigned char byte;
    take(ctx, producer, &byte, 1);
    assert(byte == 1);
}

static void library(Word ctx) {
    Outcome r = begin(ctx, LIBRARY);
    Word call = ok(r), producer = r.written;
    assert(producer);
    request(ctx, call, "e-manifest", 10);
    // Two extents, the first of a largest chunk and a small one.
    unsigned char *seen = malloc(70000);
    memcpy(seen, "e-manifest", 10);
    Word at = 10;
    static const uint32_t frames[] = {65536, 3, 0, 5, 0, UINT32_MAX};
    credit(ctx, producer);
    for (unsigned i = 0; i < 6; ++i) {
        Word n = frames[i] == UINT32_MAX ? 0 : frames[i], start = at;
        memcpy(seen + at, &frames[i], 4);
        for (Word k = 0; k < n; ++k) seen[at + 4 + k] = (unsigned char)(k * 7 + i);
        at += 4 + n;
        give(ctx, producer, seen + start, 4 + n);
        if (i < 5) credit(ctx, producer);
    }
    reply(ctx, call, 0, seen, at);
    finish(ctx, producer);
    free(seen);

    // A manifest refusal closes the producer without a credit.
    r = begin(ctx, LIBRARY);
    request(ctx, ok(r), "n", 1);
    unsigned char byte;
    Buffer b = {&byte, 0, 1};
    assert(!ok(hirsel_core_host_recv_bounded(ctx, r.written | 1, &b, 1, 0, 0, 0, 7)));
    finish(ctx, r.written);
    reply(ctx, r.value, 1, "no", 2);

    r = begin(ctx, LIBRARY);
    request(ctx, ok(r), "e", 1);
    credit(ctx, r.written);
    give(ctx, r.written, &(uint32_t){65537}, 4);
    reply(ctx, r.value, INTERNAL, "library input is malformed", 26);
    finish(ctx, r.written);
}

static uint8_t served(Word ctx, Word cfg, Word out) {
    (void)out;
    ++runs;
    assert(!getenv("HIRSEL_COMPILER") && hirsel_core_entry_grant(cfg, 15, 0) == 16);
    Word call = ok(begin(ctx, LIMITS));
    request(ctx, call, "", 0);
    reply(ctx, call, 0, limits, sizeof limits);
    check(ctx, "echo", 0, "echo");
    library(ctx);

    // The reply limit, the source request's length, the request and the archive.
    unsigned char *source = malloc(500000);
    for (Word i = 0; i < 500000; ++i) source[i] = (unsigned char)(i * 13);
    source[0] = 'e';
    call = ok(begin(ctx, ARCHIVE));
    request(ctx, call, source, 200000);
    reply(ctx, call, 0, source, 200000);
    // The bound is raw_bytes and 4 KiB for the request around it.
    call = ok(begin(ctx, ARCHIVE));
    give(ctx, call, &(Word){(1 << 20) + 4097}, 8);
    reply(ctx, call, INPUT, "", 0);
    free(source);
    call = ok(begin(ctx, EVALUATE));
    request(ctx, call, "echo", 4);
    reply(ctx, call, 0, "echo", 4);

    static const char broken[] = "compiler worker stopped outside its protocol";
    check(ctx, "crash", INTERNAL, broken);
    check(ctx, "unanswered", INTERNAL, broken);
    check(ctx, "long", INTERNAL, broken);
    check(ctx, "refused", UNAVAILABLE, "compiler worker cannot be confined");
    check(ctx, "spin", CPU, "");
    check(ctx, "memory", MEMORY, "");
    check(ctx, "host memory", MEMORY, "");
    if (group) {
        check(ctx, "grow", MEMORY, "");
        check(ctx, "fork", 0, "alone");
    }
    check(ctx, "output", OUTPUT, "");
    check(ctx, "diagnostics", OUTPUT, "");

    // One seat and one place in the queue. Ending the first call gives its seat to the second.
    Word first = ok(begin(ctx, CHECK)), second = ok(begin(ctx, CHECK)), third = ok(begin(ctx, CHECK));
    request(ctx, first, "wait", 4);
    request(ctx, second, "echo", 4);
    reply(ctx, third, BUSY, "", 0);
    finish(ctx, first);
    reply(ctx, second, 0, "echo", 4);
    return 0;
}

static uint8_t overdue(Word ctx, Word cfg, Word out) {
    (void)cfg, (void)out;
    ++runs;
    check(ctx, "wait", WALL, "");
    return 0;
}

static uint8_t absent(Word ctx, Word cfg, Word out) {
    (void)cfg, (void)out;
    ++runs;
    Word call = ok(begin(ctx, CHECK));
    reply(ctx, call, UNAVAILABLE, "compiler worker is not installed", 32);
    return 0;
}

static uint8_t alone(Word ctx, Word cfg, Word out) {
    (void)cfg, (void)out;
    ++runs;
    static const struct { Word handle, operand; uint8_t mode; } wrong[] = {
        {16, 0, 0}, {16, 0, EVALUATE + 1}, {16, 1, CHECK}, {0, 0, CHECK}, {15, 0, CHECK}, {UINTPTR_MAX, 0, CHECK},
    };
    for (unsigned i = 0; i < sizeof wrong / sizeof *wrong; ++i) {
        Outcome r = hirsel_core_host_io(ctx, 252, wrong[i].handle, wrong[i].operand, wrong[i].mode, 7);
        assert(!r.status && r.error == 1 && !r.value && !r.written);
    }
    char byte;
    assert(recv(channel[1], &byte, 1, MSG_DONTWAIT) < 0 && errno == EAGAIN);
    assert(!close(channel[1]));
    Outcome r = opened(ctx, LIBRARY);
    assert(!r.status && r.error == 5 && !r.value && !r.written);
    return 0;
}

static uint8_t bare(Word ctx, Word cfg, Word out) {
    (void)cfg, (void)out;
    ++runs;
    assert(opened(ctx, CHECK).error == 1);
    return 0;
}

static Word spawn(Word ctx, Body body, Word arg) {
    Value word = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 4096, &arg, body, (Layout){word, word}, 1);
    assert(s.task && !s.status);
    return s.task;
}

static void join(Word ctx, Word task) {
    Word value;
    Join j = hirsel_core_join(ctx, task, &value, 1);
    assert(!j.status && !j.kind);
}

static Word virtual_time;
static atomic_uint asked, answered;

static uint8_t sleeper(Word ctx, Word *result, Word *input) {
    *result = 0;
    ok(hirsel_core_host_sleep_until(ctx, virtual_time, *input, 7));
    return 0;
}

static uint8_t expires(Word ctx, Word *result, Word *input) {
    char byte;
    Buffer b = {&byte, 0, 1};
    *result = 0;
    Outcome r = hirsel_core_host_recv_bounded(ctx, *input | 1, &b, 1, 1, virtual_time, 50, 7);
    assert(!r.status && r.error == 6);
    return 0;
}

static uint8_t replied(Word ctx, Word *result, Word *input) {
    char byte;
    *result = 0;
    atomic_fetch_add(&asked, 1);
    take(ctx, *input, &byte, 1);
    return 0;
}

// Answers on the call and then the producer, each long after its task began to wait.
static void *slow(void *unused) {
    char tag, room[CMSG_SPACE(2 * sizeof(int))];
    struct iovec part = {&tag, 1};
    struct msghdr m = {.msg_iov = &part, .msg_iovlen = 1, .msg_control = room, .msg_controllen = sizeof room};
    int ends[2];
    assert(recvmsg(channel[1], &m, 0) == 1 && tag == LIBRARY);
    assert(CMSG_FIRSTHDR(&m)->cmsg_len == CMSG_LEN(sizeof ends));
    memcpy(ends, CMSG_DATA(CMSG_FIRSTHDR(&m)), sizeof ends);
    for (unsigned i = 0; i < 2; ++i) {
        while (atomic_load(&asked) == i) usleep(1000);
        usleep(100000);
        atomic_store(&answered, i + 1);
        assert(write(ends[i], "", 1) == 1);
    }
    assert(!close(ends[0]) && !close(ends[1]));
    return unused;
}

static uint8_t idle(Word ctx, Word cfg, Word out) {
    (void)cfg, (void)out;
    ++runs;
    int listener = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t len = sizeof addr;
    assert(listener >= 0 && !bind(listener, (void *)&addr, len) && !listen(listener, 1));
    assert(!getsockname(listener, (void *)&addr, &len));
    Word live = ok(hirsel_core_host_connect(ctx, 2, 0, 0, INADDR_LOOPBACK, ntohs(addr.sin_port), 0, 0, 0, 0));
    ok(hirsel_core_net_split(ctx, live, 7));
    Outcome clock = hirsel_core_provide_clock(ctx, 0, 0, 0);
    virtual_time = ok(clock);

    // An open call no task waits on leaves live waits and their virtual deadlines alone.
    Outcome call = begin(ctx, LIBRARY);
    Word waiting = spawn(ctx, expires, live);
    Outcome next = hirsel_core_clock_idle(ctx, clock.written, 0);
    assert(ok(next) == 50 && next.written == 1);
    ok(hirsel_core_clock_advance_to(ctx, clock.written, 50, 0));
    join(ctx, waiting);

    Word sockets[] = {call.value, call.written}, asleep = spawn(ctx, sleeper, 73);
    for (unsigned i = 0; i < 2; ++i) {
        waiting = spawn(ctx, replied, sockets[i]);
        next = hirsel_core_clock_idle(ctx, clock.written, 0);
        assert(atomic_load(&answered) == i + 1 && ok(next) == 73 && next.written == 1);
        join(ctx, waiting);
        finish(ctx, sockets[i]);
    }
    ok(hirsel_core_clock_advance_to(ctx, clock.written, 73, 0));
    join(ctx, asleep);
    finish(ctx, live);
    assert(!close(listener));
    return 0;
}

static uint8_t start(int granted, Entry entry) {
    Word params[] = {15, 0};
    Word input[40] = {[0] = 65536, [5] = granted ? 1 << 15 : 0, [7] = (Word)params, [8] = granted};
    View names[] = {{"judge", 5}};
    return hirsel_core_os_run(input, names, entry);
}

static void refused(int granted, const char *designation, const char *line) {
    char text[512];
    int saved = dup(2), log = memfd_create("stderr", MFD_CLOEXEC);
    assert(saved >= 0 && log >= 0 && dup2(log, 2) == 2);
    if (designation) assert(!setenv("HIRSEL_COMPILER", designation, 1));
    uint8_t status = start(granted, bare);
    assert(dup2(saved, 2) == 2 && !close(saved));
    ssize_t n = pread(log, text, sizeof text - 1, 0);
    assert(n >= 0 && !close(log));
    text[n] = 0;
    if (strcmp(text, line)) fprintf(stderr, "got %sexpected %s", text, line);
    assert(status == 103 && !strcmp(text, line) && !getenv("HIRSEL_COMPILER"));
}

static void malformed(int granted, const char *designation, const char *detail) {
    char line[256];
    snprintf(line, sizeof line, "not started: the launcher's compiler worker is malformed: %s; "
        "start it with `hirsel launcher run IMAGE`\n", detail);
    refused(granted, designation, line);
}

static void designate(void) {
    char fd[16];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
    snprintf(fd, sizeof fd, "%d", channel[0]);
    assert(!setenv("HIRSEL_COMPILER", fd, 1));
}

static void serve(const char *supervisor, int image, int kit, Entry entry) {
    designate();
    int words[2], status;
    assert(!pipe(words) && write(words[1], limits, sizeof limits) == sizeof limits);
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        // Move clear of the fixed numbers before taking them.
        int peer = fcntl(channel[1], F_DUPFD, 32), self = image < 0 ? -1 : fcntl(image, F_DUPFD, 32);
        int tools = kit < 0 ? -1 : fcntl(kit, F_DUPFD, 32);
        int root = group ? fcntl(open(group, O_RDONLY | O_DIRECTORY), F_DUPFD, 32) : -1;
        dup2(words[0], 0);
        for (int fd = 3; fd < 32; ++fd) close(fd);
        dup2(peer, 3);
        if (self >= 0) dup2(self, 4);
        if (tools >= 0) dup2(tools, 6);
        if (root >= 0) dup2(root, 5);
        close(peer);
        close(self);
        close(tools);
        close(root);
        execl(supervisor, supervisor, (char *)NULL);
        _exit(99);
    }
    assert(!close(words[0]) && !close(words[1]) && !close(channel[1]));
    assert(!start(1, entry));
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && !WEXITSTATUS(status));
}

int main(int argc, char **argv) {
    if (!strcmp(argv[0], "hirsel")) return worker(argc, argv);
    assert((argc == 2 || argc == 3) && !unsetenv("HIRSEL_COMPILER"));
    group = argv[2];
    refused(1, NULL, "not started: grant `judge` needs the launcher's compiler worker; "
        "start it with `hirsel launcher run IMAGE`\n");
    static const char *numbers[] = {"", "2", "-7", "7x", "/bin/hirsel", "2147483648"};
    for (unsigned i = 0; i < sizeof numbers / sizeof *numbers; ++i)
        malformed(1, numbers[i], "HIRSEL_COMPILER is not a descriptor number");
    malformed(1, "900", "the compiler descriptor is not open");
    int ends[2];
    char fd[16];
    assert(!pipe(ends));
    snprintf(fd, sizeof fd, "%d", ends[0]);
    malformed(1, fd, "the compiler descriptor is not a Unix stream socket");
    assert(fcntl(ends[0], F_GETFD) == -1 && !close(ends[1]));
    designate();
    char byte;
    malformed(0, getenv("HIRSEL_COMPILER"), "HIRSEL_COMPILER is set, but this program has no grant that uses it");
    assert(!read(channel[1], &byte, 1) && !close(channel[1]) && !runs);

    assert(!start(0, bare) && runs == 1);
    designate();
    assert(!start(1, alone) && runs == 2);
    designate();
    pthread_t far;
    assert(!pthread_create(&far, NULL, slow, NULL));
    Word params[] = {15, 0, 1, 0}, rule[11] = {0, 0, INADDR_LOOPBACK, 32 | (1UL << 16) | (65535UL << 32)};
    Word input[40] = {[0] = 1 << 20, [5] = 1 << 15 | 2, [7] = (Word)params, [8] = 2, [9] = (Word)rule, [10] = 1};
    View names[] = {{"judge", 5}, {"net", 3}};
    assert(!hirsel_core_os_run(input, names, idle) && runs == 3);
    assert(!pthread_join(far, NULL) && !close(channel[1]));
    int image = open("/proc/self/exe", O_RDONLY | O_CLOEXEC);
    int kit = memfd_create("toolchain", MFD_CLOEXEC);
    assert(image >= 0 && kit >= 0);
    unsigned char *tools = malloc(TOOLCHAIN);
    for (Word i = 0; i < TOOLCHAIN; ++i) tools[i] = toolchain_byte(i);
    assert(write(kit, &(Word){TOOLCHAIN}, 8) == 8 && write(kit, tools, TOOLCHAIN) == TOOLCHAIN);
    free(tools);
    memcpy(limits, base, sizeof limits);
    serve(argv[1], image, kit, served);
    serve(argv[1], -1, kit, absent);
    serve(argv[1], image, -1, absent);
    limits[WALL_MS] = 200;
    serve(argv[1], image, kit, overdue);
    assert(runs == 7);
    puts("Compiler binding, idle clocks, calls, producer credits, worker failures, limits and queue passed");
}
