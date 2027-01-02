#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <pthread.h>
#include <sched.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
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
extern void hirsel_core_sha256_blocks(uint32_t *, const uint8_t *, uint64_t);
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

enum { LIMITS = 1, CHECK, LIBRARY, ARCHIVE, EVALUATE, COMPILE, COMPUTE, ADMIT, HOLD };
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

// A guest request the worker answers with `tag` and a body of `size` bytes that begins
// with the worker's own process id, so equal ids mean one worker. With `gate` set it first
// connects to that program and waits for a byte.
typedef struct { char kind; uint8_t tag; uint16_t salt; uint32_t gate; Word size; } Guest;

static unsigned char *body(pid_t pid, Word size) {
    unsigned char *p = malloc(size);
    for (Word i = 0; i < size; ++i) p[i] = (unsigned char)(i * 7 + (i >> 8) + pid);
    memcpy(p, &(Word){pid}, 8);
    return p;
}

static socklen_t gate_name(struct sockaddr_un *name, uint32_t pid) {
    *name = (struct sockaddr_un){.sun_family = AF_UNIX};
    return offsetof(struct sockaddr_un, sun_path) + 1 + sprintf(name->sun_path + 1, "hirsel-compiler-%u", pid);
}

static int guest(const Guest *g, Word op) {
    if (g->gate) {
        struct sockaddr_un name;
        socklen_t n = gate_name(&name, g->gate);
        int gate = socket(AF_UNIX, SOCK_STREAM, 0);
        char byte;
        if (connect(gate, (void *)&name, n)) return 99;
        full(gate, &byte, 1);
    }
    return respond(g->tag, body(op == COMPILE ? g->salt : getpid(), g->size), g->size);
}

// The first request byte picks what the worker does. A successful reply is every byte it
// read after its header, so the program sees exactly what crossed.
static int worker(int argc, char **argv) {
    static const char *names[] = {"HIRSEL_WORKER_SEAL=", "HIRSEL_JOBS=1", "HIRSEL_MEMORY_LIMIT=268435456"};
    extern char **environ;
    for (int i = 0; i < 3; ++i) if (!environ[i] || strcmp(environ[i], names[i])) return 92;
    char cwd[8];
    struct rlimit files, mem_data, mem_stack, mem_as;
    if (environ[3] || !getcwd(cwd, sizeof cwd) || strcmp(cwd, "/")) return 93;
    if (getrlimit(RLIMIT_FSIZE, &files) || files.rlim_max || fcntl(3, F_GETFD) != -1) return 94;
    if (getrlimit(RLIMIT_DATA, &mem_data) || mem_data.rlim_cur != mem_data.rlim_max || mem_data.rlim_max > 268435456) return 94;
    if (getrlimit(RLIMIT_STACK, &mem_stack) || mem_stack.rlim_max > 8 * 1024 * 1024) return 94;
    if (getrlimit(RLIMIT_AS, &mem_as) || mem_as.rlim_max > 536870912) return 94;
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
    const char *want = head[0] == ARCHIVE ? "__read-source" : head[0] >= EVALUATE ? "__evaluate-guest" : "__check-library";
    if (argc != 2 || strcmp(argv[1], want) || head[12] != 77 || head[13] != 88) return 95;
    size_t n = head[14], cap = 1 << 21;
    unsigned char *seen = malloc(cap);
    full(0, seen, n);
    switch (n ? seen[0] : 'e') {
    case 'c': raise(SIGKILL); break;
    case 'w': pause(); break;
    case 's': for (volatile unsigned i = 0;; ++i) {}
    case 'g':
        for (;;) {
            void *chunk = malloc(1 << 20);
            if (!chunk) return 71;
            memset(chunk, 1, 1 << 20);
        }
    case 'f': return fork() < 0 ? respond(0, "alone", 5) : 0;
    case 'm': return 71;
    case 'h': put(2, "guest run stop: HostMemory\n", 27); return 102;
    case 'o': put(1, seen, 9); for (;;) put(1, seen, n);
    case 'd': for (;;) put(2, seen, n);
    case 'u': return 0;
    case 'l': put(1, "\0\5\0\0\0\0\0\0\0abc", 12); return 0;
    case 'r': return 103;
    case 'n': return respond(1, "no", 2);
    case 'k': return guest((Guest *)seen, head[0]);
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

static void digest(const unsigned char *p, Word n, unsigned char *out) {
    uint32_t h[] = {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19};
    unsigned char last[128] = {0};
    Word rest = n % 64, size = rest < 56 ? 64 : 128;
    hirsel_core_sha256_blocks(h, p, n / 64);
    memcpy(last, p + n - rest, rest);
    last[rest] = 0x80;
    for (int i = 0; i < 8; ++i) last[size - 1 - i] = (unsigned char)(n * 8 >> (8 * i));
    hirsel_core_sha256_blocks(h, last, size / 64);
    for (int i = 0; i < 32; ++i) out[i] = (unsigned char)(h[i / 4] >> (24 - 8 * (i % 4)));
}

// Sends `p` under the key of `named`, which has the same length.
static void claim(Word ctx, Word call, const void *named, const void *p, Word n) {
    unsigned char key[32];
    digest(named, n, key);
    give(ctx, call, &(Word){n + 32}, 8);
    give(ctx, call, key, 32);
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

static const char broken[] = "compiler worker stopped outside its protocol";
static const char unmatched[] = "request does not match its key";
static int gate;

static Guest guest_of(uint16_t salt, uint8_t tag, Word size) {
    return (Guest){'k', tag, salt, (uint32_t)getpid(), size};
}

static Word submit(Word ctx, uint8_t op, Guest g) {
    Word call = ok(begin(ctx, op));
    claim(ctx, call, &g, &g, sizeof g);
    return call;
}

static Word ask(Word ctx, Guest g) { return submit(ctx, EVALUATE, g); }

// The next worker to reach the gate.
static int arrive(pid_t *pid) {
    struct pollfd wait = {gate, POLLIN, 0};
    struct ucred who;
    socklen_t n = sizeof who;
    assert(poll(&wait, 1, 20000) == 1);
    int worker = accept(gate, NULL, NULL);
    assert(worker >= 0 && !getsockopt(worker, SOL_SOCKET, SO_PEERCRED, &who, &n));
    *pid = who.pid;
    return worker;
}

static void pass(int worker) {
    assert(write(worker, "", 1) == 1 && !close(worker));
}

static void answered_by(Word ctx, Word call, Guest g, pid_t pid) {
    unsigned char *p = body(pid, g.size);
    reply(ctx, call, g.tag, p, g.size);
    free(p);
}

// The supervisor reads what earlier calls sent before it takes a new one, and a follower's
// request one turn after its key.
static void settle(Word ctx) {
    for (int i = 0; i < 2; ++i) {
        Word call = ok(begin(ctx, LIMITS));
        request(ctx, call, "", 0);
        reply(ctx, call, 0, limits, sizeof limits);
    }
}

// Runs `g` in a new worker.
static pid_t fresh(Word ctx, Guest g) {
    pid_t pid;
    Word call = ask(ctx, g);
    pass(arrive(&pid));
    answered_by(ctx, call, g, pid);
    return pid;
}

static void held_closure(Word ctx) {
    Word size = limits[OUTPUT_BYTES] / 2 + 100, held = ok(begin(ctx, HOLD));
    unsigned char *data = malloc(size + 9), head[41];
    memset(data, 'e', size + 9);
    request(ctx, held, data, size);
    take(ctx, held, head, sizeof head);
    Word count;
    memcpy(&count, head + 1, 8);
    assert(!head[0] && count == 32 && !memcmp(head + 9, data, 32));
    Word call = ok(begin(ctx, HOLD));
    request(ctx, call, data, size);
    reply(ctx, call, OUTPUT, "", 0);

    // The guest sends only a root. Its worker also gets the held bytes.
    call = ok(begin(ctx, EVALUATE));
    claim(ctx, call, data, data, 33);
    memcpy(data + 33, &(Word){size - 32}, 8);
    reply(ctx, call, 0, data, size + 9);
    finish(ctx, held);
    settle(ctx);
    call = ok(begin(ctx, HOLD));
    request(ctx, call, data, size);
    take(ctx, call, head, sizeof head);
    assert(!head[0] && !memcmp(head + 9, data, 32));
    finish(ctx, call);
    free(data);
}

static void module_store(Word ctx) {
    Guest g = guest_of(70, 0, limits[OUTPUT_BYTES] / 2 - 100);
    unsigned char *p = body(g.salt, g.size);
    pid_t pid, next;
    Word oversized = ok(begin(ctx, COMPILE));
    give(ctx, oversized, &(Word){32 + limits[RAW] + 1}, 8);
    reply(ctx, oversized, INPUT, "", 0);
    Word call = submit(ctx, COMPILE, g);
    int worker = arrive(&pid);
    Word follow = submit(ctx, COMPILE, g);
    pass(worker);
    reply(ctx, call, 0, p, 96);
    reply(ctx, follow, 0, p, 96);
    reply(ctx, submit(ctx, COMPILE, g), 0, p, 96);
    call = submit(ctx, COMPUTE, g);
    pass(arrive(&next));
    answered_by(ctx, call, g, next);
    answered_by(ctx, submit(ctx, COMPUTE, g), g, next);
    reply(ctx, submit(ctx, COMPILE, g), 0, p, 96);
    fresh(ctx, g);
    for (int i = 0; i <= 32; i += 32) {
        call = ok(begin(ctx, ADMIT));
        p[i] ^= 1;
        request(ctx, call, p, 64);
        reply(ctx, call, 1, "", 0);
        p[i] ^= 1;
    }
    fresh(ctx, guest_of(71, 0, g.size));
    call = ok(begin(ctx, ADMIT));
    request(ctx, call, p, 64);
    reply(ctx, call, 1, "", 0);
    call = submit(ctx, COMPILE, g);
    pass(arrive(&next));
    assert(next != pid);
    reply(ctx, call, 0, p, 96);
    call = ok(begin(ctx, ADMIT));
    give(ctx, call, &(Word){64}, 8);
    give(ctx, call, p, 17);
    settle(ctx);
    give(ctx, call, p + 17, 47);
    unsigned char head[9], *seen = malloc(g.size);
    Word size;
    take(ctx, call, head, 9);
    memcpy(&size, head + 1, 8);
    assert(!head[0] && size == g.size - 96);
    take(ctx, call, seen, size);
    assert(!memcmp(seen, p + 96, size));
    free(seen);
    finish(ctx, call);
    Guest large = guest_of(72, 0, limits[OUTPUT_BYTES] - 100);
    call = submit(ctx, COMPILE, large);
    pass(arrive(&next));
    unsigned char *replacement = body(large.salt, large.size);
    reply(ctx, call, 0, replacement, 96);
    free(replacement);
    call = ok(begin(ctx, ADMIT));
    request(ctx, call, p, 64);
    reply(ctx, call, 1, "", 0);
    free(p);
}

static uint8_t shared(Word ctx, Word cfg, Word out) {
    (void)cfg, (void)out;
    ++runs;
    pid_t pid, other;
    Word calls[8], call;
    int worker;

    // A reply is kept when the guest ended or could never run, and only then.
    for (uint8_t tag = 0; tag <= 17; ++tag) {
        Guest g = guest_of(100 + tag, tag, 100);
        pid = fresh(ctx, g);
        if (tag == 0 || tag == 2 || (tag >= 11 && tag <= 14)) answered_by(ctx, ask(ctx, g), g, pid);
        else assert(fresh(ctx, g) != pid);
    }

    // Requests of every padding, and one longer than a stream holds.
    static const Word sizes[] = {55, 56, 63, 64, 119, 120, 128, 700001};
    unsigned char *p = calloc(1, 700001);
    for (unsigned i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
        Guest g = guest_of(200, 0, 100);
        memcpy(p, &g, sizeof g);
        call = ok(begin(ctx, EVALUATE));
        claim(ctx, call, p, p, sizes[i]);
        pass(arrive(&pid));
        answered_by(ctx, call, g, pid);
        call = ok(begin(ctx, EVALUATE));
        claim(ctx, call, p, p, sizes[i]);
        answered_by(ctx, call, g, pid);
    }
    free(p);

    // Callers at once share one worker, whatever it answers, and one may leave.
    Guest g = guest_of(1, INPUT, 100);
    for (int i = 0; i < 4; ++i) calls[i] = ask(ctx, g);
    worker = arrive(&pid);
    settle(ctx);
    finish(ctx, calls[1]);
    settle(ctx);
    pass(worker);
    answered_by(ctx, calls[0], g, pid);
    answered_by(ctx, calls[2], g, pid);
    answered_by(ctx, calls[3], g, pid);

    // The first caller leaves with its request half sent, and the next sends its own.
    g = guest_of(2, 0, 100);
    unsigned char key[32];
    digest((void *)&g, sizeof g, key);
    calls[0] = ok(begin(ctx, EVALUATE));
    give(ctx, calls[0], &(Word){sizeof g + 32}, 8);
    give(ctx, calls[0], key, 32);
    give(ctx, calls[0], &g, sizeof g / 2);
    calls[1] = ask(ctx, g);
    calls[2] = ask(ctx, g);
    settle(ctx);
    finish(ctx, calls[0]);
    pass(arrive(&pid));
    answered_by(ctx, calls[1], g, pid);
    answered_by(ctx, calls[2], g, pid);

    // It leaves once another has joined. The worker goes on until the last one leaves.
    g = guest_of(3, 0, 100);
    for (int i = 0; i < 2; ++i) {
        calls[0] = ask(ctx, g);
        calls[1] = ask(ctx, g);
        worker = arrive(&pid);
        settle(ctx);
        finish(ctx, calls[0]);
        settle(ctx);
        if (i) {
            pass(worker);
            answered_by(ctx, calls[1], g, pid);
        } else {
            char byte;
            finish(ctx, calls[1]);
            assert(!read(worker, &byte, 1) && !close(worker));
        }
    }

    // It leaves the queue before it has a seat.
    Guest busy = guest_of(4, INPUT, 100);
    call = ask(ctx, busy);
    worker = arrive(&other);
    g = guest_of(5, 0, 100);
    calls[0] = ask(ctx, g);
    calls[1] = ask(ctx, g);
    settle(ctx);
    finish(ctx, calls[0]);
    settle(ctx);
    pass(worker);
    answered_by(ctx, call, busy, other);
    pass(arrive(&pid));
    answered_by(ctx, calls[1], g, pid);

    // The worker dies. Everyone who waited is told, and the next request starts another.
    g = guest_of(6, 0, 100);
    for (int i = 0; i < 3; ++i) calls[i] = ask(ctx, g);
    worker = arrive(&pid);
    settle(ctx);
    assert(!kill(pid, SIGKILL) && !close(worker));
    for (int i = 0; i < 3; ++i) reply(ctx, calls[i], INTERNAL, broken, strlen(broken));
    assert(fresh(ctx, g) != pid);

    // A key for another request: from the first caller, with one waiting behind it, then for
    // a running worker, then for a kept reply.
    g = guest_of(7, 0, 100);
    Guest forged = guest_of(8, 0, 100);
    call = ask(ctx, busy);
    worker = arrive(&other);
    calls[0] = ok(begin(ctx, EVALUATE));
    claim(ctx, calls[0], &g, &forged, sizeof g);
    calls[1] = ask(ctx, g);
    settle(ctx);
    pass(worker);
    answered_by(ctx, call, busy, other);
    reply(ctx, calls[0], INTERNAL, unmatched, strlen(unmatched));
    worker = arrive(&pid);
    call = ok(begin(ctx, EVALUATE));
    claim(ctx, call, &g, &forged, sizeof g);
    reply(ctx, call, INTERNAL, unmatched, strlen(unmatched));
    pass(worker);
    answered_by(ctx, calls[1], g, pid);
    call = ok(begin(ctx, EVALUATE));
    claim(ctx, call, &g, &forged, sizeof g);
    reply(ctx, call, INTERNAL, unmatched, strlen(unmatched));
    fresh(ctx, forged);

    // With the seat taken and the queue full of callers for one reply, a kept reply is
    // still returned and another request is refused.
    call = ask(ctx, busy);
    worker = arrive(&other);
    Guest same = guest_of(9, 0, 100);
    for (Word i = 0; i < limits[QUEUE]; ++i) calls[i] = ask(ctx, same);
    settle(ctx);
    calls[limits[QUEUE]] = ok(begin(ctx, EVALUATE));
    digest((const unsigned char *)&same, sizeof same, key);
    give(ctx, calls[limits[QUEUE]], &(Word){sizeof same + 32}, 8);
    give(ctx, calls[limits[QUEUE]], key, 32);
    reply(ctx, calls[limits[QUEUE]], BUSY, "", 0);
    reply(ctx, ok(begin(ctx, CHECK)), BUSY, "", 0);
    answered_by(ctx, ask(ctx, g), g, pid);
    pass(worker);
    answered_by(ctx, call, busy, other);
    pass(arrive(&pid));
    for (Word i = 0; i < limits[QUEUE]; ++i) answered_by(ctx, calls[i], same, pid);

    // Half a length and half a key hold up nobody.
    calls[0] = ok(begin(ctx, EVALUATE));
    give(ctx, calls[0], &(Word){sizeof g + 32}, 5);
    calls[1] = ok(begin(ctx, EVALUATE));
    give(ctx, calls[1], &(Word){sizeof g + 32}, 8);
    give(ctx, calls[1], key, 16);
    settle(ctx);
    fresh(ctx, guest_of(10, 0, 100));
    finish(ctx, calls[0]);
    finish(ctx, calls[1]);
    call = ok(begin(ctx, EVALUATE));
    give(ctx, call, &(Word){31}, 8);
    reply(ctx, call, INTERNAL, unmatched, strlen(unmatched));
    call = ok(begin(ctx, EVALUATE));
    give(ctx, call, &(Word){limits[RAW] + 4096 + 33}, 8);
    reply(ctx, call, INPUT, "", 0);

    // Four replies fill the bound. A fifth drops the one unused for longest.
    Word quarter = limits[OUTPUT_BYTES] / 4 - 100;
    pid_t first[4];
    for (int i = 0; i < 4; ++i) first[i] = fresh(ctx, guest_of(20 + i, 0, quarter));
    g = guest_of(20, 0, quarter);
    answered_by(ctx, ask(ctx, g), g, first[0]);
    fresh(ctx, guest_of(24, 0, quarter));
    for (int i = 0; i < 4; ++i) {
        if (i == 1) continue;
        g = guest_of(20 + i, 0, quarter);
        answered_by(ctx, ask(ctx, g), g, first[i]);
    }
    assert(fresh(ctx, guest_of(21, 0, quarter)) != first[1]);

    // A reply that a slow caller is still reading keeps its room, so the next is not kept.
    Word most = limits[OUTPUT_BYTES] - 100;
    g = guest_of(30, 0, most);
    Guest late = guest_of(31, 0, most);
    pid = fresh(ctx, g);
    call = ask(ctx, g);
    settle(ctx);
    other = fresh(ctx, late);
    answered_by(ctx, call, g, pid);
    answered_by(ctx, ask(ctx, g), g, pid);
    settle(ctx);
    pid = fresh(ctx, late);
    assert(pid != other);
    answered_by(ctx, ask(ctx, late), late, pid);
    held_closure(ctx);
    module_store(ctx);
    return 0;
}

// The table holds 1,024 replies. One more drops the one unused for longest.
static uint8_t crowded(Word ctx, Word cfg, Word out) {
    (void)cfg, (void)out;
    ++runs;
    pid_t first = 0, second = 0;
    for (uint16_t i = 0; i < 1024; ++i) {
        pid_t pid = fresh(ctx, guest_of(i, 0, 8));
        if (i == 0) first = pid;
        if (i == 1) second = pid;
    }
    Guest g = guest_of(0, 0, 8);
    answered_by(ctx, ask(ctx, g), g, first);
    fresh(ctx, guest_of(1024, 0, 8));
    answered_by(ctx, ask(ctx, g), g, first);
    assert(fresh(ctx, guest_of(1, 0, 8)) != second);
    return 0;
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
    claim(ctx, call, "echo", "echo", 4);
    reply(ctx, call, 0, "echo", 4);

    check(ctx, "crash", INTERNAL, broken);
    check(ctx, "unanswered", INTERNAL, broken);
    check(ctx, "long", INTERNAL, broken);
    check(ctx, "refused", UNAVAILABLE, "compiler worker cannot be confined");
    check(ctx, "spin", CPU, "");
    check(ctx, "memory", MEMORY, "");
    check(ctx, "host memory", MEMORY, "");
    check(ctx, "grow", MEMORY, "");
    if (group) {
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
    Word call = ok(begin(ctx, EVALUATE));
    give(ctx, call, &(Word){64}, 8);
    give(ctx, call, "half a key", 10);
    reply(ctx, call, WALL, "", 0);
    return 0;
}

static uint8_t absent(Word ctx, Word cfg, Word out) {
    (void)cfg, (void)out;
    ++runs;
    Word call = ok(begin(ctx, CHECK));
    reply(ctx, call, UNAVAILABLE, "compiler worker is not installed", 32);
    return 0;
}

static const char *group_failure;

static uint8_t refused_group(Word ctx, Word cfg, Word out) {
    (void)cfg, (void)out;
    ++runs;
    reply(ctx, ok(begin(ctx, CHECK)), UNAVAILABLE, group_failure, strlen(group_failure));
    return 0;
}

static uint8_t alone(Word ctx, Word cfg, Word out) {
    (void)cfg, (void)out;
    ++runs;
    static const struct { Word handle, operand; uint8_t mode; } wrong[] = {
        {16, 0, 0}, {16, 0, HOLD + 1}, {16, 1, CHECK}, {0, 0, CHECK}, {15, 0, CHECK}, {UINTPTR_MAX, 0, CHECK},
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
static atomic_uint answered;
static int ask_pipe[2];
static pid_t idle_tid;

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
    assert(write(ask_pipe[1], "", 1) == 1);
    take(ctx, *input, &byte, 1);
    return 0;
}

static void wait_parked(pid_t tid) {
    char stat_path[64], sys_path[64], buf[256];
    snprintf(stat_path, sizeof stat_path, "/proc/self/task/%d/stat", (int)tid);
    snprintf(sys_path, sizeof sys_path, "/proc/self/task/%d/syscall", (int)tid);
    struct timespec deadline;
    assert(!clock_gettime(CLOCK_MONOTONIC, &deadline));
    deadline.tv_sec += 5;
    for (unsigned n = 0;; ++n) {
        int fd = open(stat_path, O_RDONLY);
        assert(fd >= 0);
        ssize_t len = read(fd, buf, sizeof buf - 1);
        assert(len > 0 && !close(fd));
        buf[len] = 0;
        char *rp = strrchr(buf, ')');
        if (rp && rp[1] == ' ' && rp[2] == 'S') {
            fd = open(sys_path, O_RDONLY);
            assert(fd >= 0);
            len = read(fd, buf, sizeof buf - 1);
            assert(len > 0 && !close(fd));
            buf[len] = 0;
            long nr = strtol(buf, NULL, 10);
            if (nr == SYS_futex || nr == SYS_ppoll || nr == SYS_epoll_pwait
#ifdef SYS_poll
                || nr == SYS_poll
#endif
#ifdef SYS_epoll_wait
                || nr == SYS_epoll_wait
#endif
#ifdef SYS_epoll_pwait2
                || nr == SYS_epoll_pwait2
#endif
            ) {
                return;
            }
        }
        struct timespec now;
        assert(!clock_gettime(CLOCK_MONOTONIC, &now));
        assert(now.tv_sec < deadline.tv_sec
            || (now.tv_sec == deadline.tv_sec && now.tv_nsec < deadline.tv_nsec));
        if (n < 64) sched_yield();
        else nanosleep(&(struct timespec){.tv_nsec = 1000000}, NULL);
    }
}

// Answers on the call and then the producer, each after its task is parked waiting.
static void *slow(void *unused) {
    char tag, room[CMSG_SPACE(2 * sizeof(int))];
    struct iovec part = {&tag, 1};
    struct msghdr m = {.msg_iov = &part, .msg_iovlen = 1, .msg_control = room, .msg_controllen = sizeof room};
    int ends[2];
    assert(recvmsg(channel[1], &m, 0) == 1 && tag == LIBRARY);
    assert(CMSG_FIRSTHDR(&m)->cmsg_len == CMSG_LEN(sizeof ends));
    memcpy(ends, CMSG_DATA(CMSG_FIRSTHDR(&m)), sizeof ends);
    for (unsigned i = 0; i < 2; ++i) {
        assert(read(ask_pipe[0], &tag, 1) == 1);
        wait_parked(idle_tid);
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
        if (root >= 0) dup2(root, entry == refused_group ? 7 : 5);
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

static void check_delegation(const char *supervisor, int image, int kit) {
    char path[] = "controllers-XXXXXX";
    const char *saved = group;
    group = mkdtemp(path);
    assert(group);
    int parent = open(group, O_DIRECTORY | O_RDONLY | O_CLOEXEC);
    assert(parent >= 0);
    assert(!close(openat(parent, "cgroup.procs", O_WRONLY | O_CREAT, 0600)));
    static const char *controls[] = {"memory\n", "pids\n", "memory pids\n"};
    for (unsigned i = 0; i < 3; i++) {
        int fd = openat(parent, "cgroup.subtree_control", O_WRONLY | O_CREAT | O_TRUNC, 0600);
        assert(fd >= 0);
        put(fd, controls[i], strlen(controls[i]));
        assert(!close(fd));
        group_failure = i == 2 ? "compiler worker cannot be confined" :
            "compiler worker needs a parent cgroup that delegates memory and pids";
        serve(supervisor, image, kit, refused_group);
    }
    assert(!unlinkat(parent, "cgroup.subtree_control", 0) && !unlinkat(parent, "cgroup.procs", 0));
    assert(!close(parent) && !rmdir(path));
    group = saved;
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
    assert(!pipe(ask_pipe));
    idle_tid = (pid_t)syscall(SYS_gettid);
    pthread_t far;
    assert(!pthread_create(&far, NULL, slow, NULL));
    Word params[] = {15, 0, 1, 0}, rule[11] = {0, 0, INADDR_LOOPBACK, 32 | (1UL << 16) | (65535UL << 32)};
    Word input[40] = {[0] = 1 << 20, [5] = 1 << 15 | 2, [7] = (Word)params, [8] = 2, [9] = (Word)rule, [10] = 1};
    View names[] = {{"judge", 5}, {"net", 3}};
    assert(!hirsel_core_os_run(input, names, idle) && runs == 3);
    assert(!pthread_join(far, NULL) && !close(channel[1]) && !close(ask_pipe[0]) && !close(ask_pipe[1]));
// The confined worker has no room for a sanitizer's shadow, so a sanitized client serves
// the plain build of this file.
#if defined(__SANITIZE_ADDRESS__) || defined(__SANITIZE_THREAD__)
    int image = open("compiler-worker", O_RDONLY | O_CLOEXEC);
#else
    int image = open("/proc/self/exe", O_RDONLY | O_CLOEXEC);
#endif
    int kit = memfd_create("toolchain", MFD_CLOEXEC);
    assert(image >= 0 && kit >= 0);
    unsigned char *tools = malloc(TOOLCHAIN);
    for (Word i = 0; i < TOOLCHAIN; ++i) tools[i] = toolchain_byte(i);
    assert(write(kit, &(Word){TOOLCHAIN}, 8) == 8 && write(kit, tools, TOOLCHAIN) == TOOLCHAIN);
    free(tools);
    memcpy(limits, base, sizeof limits);
    check_delegation(argv[1], image, kit);
    serve(argv[1], image, kit, served);
    serve(argv[1], -1, kit, absent);
    serve(argv[1], image, -1, absent);
    limits[WALL_MS] = 200;
    serve(argv[1], image, kit, overdue);
    struct sockaddr_un name;
    socklen_t n = gate_name(&name, (uint32_t)getpid());
    gate = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    assert(gate >= 0 && !bind(gate, (void *)&name, n) && !listen(gate, 16));
    limits[WALL_MS] = base[WALL_MS];
    limits[QUEUE] = 4;
    limits[OUTPUT_BYTES] = 1 << 20;
    serve(argv[1], image, kit, shared);
    limits[OUTPUT_BYTES] = 1 << 23;
    serve(argv[1], image, kit, crowded);
    assert(runs == 12);
    puts("Compiler binding, idle clocks, calls, producer credits, worker failures, limits, queue, shared workers, kept replies and module storage passed");
}
