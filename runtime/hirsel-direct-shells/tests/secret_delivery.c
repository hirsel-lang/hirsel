// Op 254 modes 5 to 9 and 13 on real pipes, children and a controlling terminal. The oracles are the
// bytes that arrive outside the process and the table in PROTECTED.md.
#define _GNU_SOURCE
#include "protected.h"
#include <fcntl.h>
#include <malloc.h>
#include <pthread.h>
#include <pty.h>
#include <signal.h>
#include <stdlib.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>

typedef struct { Word ptr, requested, available; } Allocation;
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Outcome hirsel_core_secret_narrow(Word, Word, Buffer *, Word);
extern Outcome hirsel_core_exec_wait(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern void hirsel_core_media_drop(Word, Word);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);

#define OP(mode, handle, words) hirsel_core_host_io(ctx, 254, (handle), (words), (mode), 7)
#define ROLE(s) (s), sizeof(s) - 1
#define TOKEN "synthetic-token"
#define SEE "kernel(t@1/m.see)"
#define PLAIN "mac stdout_plain host_stdin(agent) " SEE
enum { DENIED = 1, INVALID, CLOSED, CAPACITY = 4, LATE = 4 };

// No freed block may still hold the token. `charge` never exceeds a block's size.
extern void __real_free(void *);
extern void __real_hirsel_core_free(void *, Word);
static Word scanned;
static void clean(const void *p, Word n) {
    if (p && n >= sizeof TOKEN - 1) {
        assert(!memmem(p, n, ROLE(TOKEN)));
        scanned++;
    }
}
void __wrap_free(void *p) { clean(p, p ? malloc_usable_size(p) : 0); __real_free(p); }
void __wrap_hirsel_core_free(void *p, Word charge) { clean(p, charge); __real_hirsel_core_free(p, charge); }

static uint8_t seen[2048];
static Word seen_len, runs;
static uint8_t observe(const View *v) {
    runs++;
    memcpy(seen, v[0].data, seen_len = v[0].len);
    return 0;
}
static const Input key = {.len = ANY};
static const Row kernel = {.version = 3, .inputs = 1, .updated = NONE, .depth = ROOMY, .steps = 1,
                           .name = SEE, .name_len = sizeof SEE - 1, .entry = observe, .input = &key};
static const Table table = {1, &kernel};

typedef struct { uint32_t recipient, sources; const char *role; Word role_len, zero; } Grant;
typedef struct { Word count; const Grant *rows; } Grants;
static const Grant approved[] = {{1, 3, 0, 0, 0}, {2, 3, ROLE("agent"), 0}, {2, 1, ROLE("vault"), 0}};

static Word now(void) {
    struct timespec t;
    assert(!clock_gettime(CLOCK_MONOTONIC, &t));
    return (Word)t.tv_sec * 1000000000 + t.tv_nsec;
}

// The runtime's clock stands still until `held_fd` holds `held_bytes`, so a deadline cannot
// pass before the write that it interrupts.
extern Word __real_hirsel_core_host_clock_gettime(Word, Word *);
static _Atomic Word held_at;
static int held_fd, held_bytes;
static void hold(int fd, int bytes) {
    held_fd = fd;
    held_bytes = bytes;
    held_at = now();
}
Word __wrap_hirsel_core_host_clock_gettime(Word which, Word *ts) {
    Word at = held_at;
    if (which != CLOCK_MONOTONIC || !at) return __real_hirsel_core_host_clock_gettime(which, ts);
    int n;
    assert(!ioctl(held_fd, FIONREAD, &n));
    if (n >= held_bytes) {
        held_at = 0;
        return __real_hirsel_core_host_clock_gettime(which, ts);
    }
    ts[0] = at / 1000000000;
    ts[1] = at % 1000000000;
    return 0;
}

static Word ok(Outcome r) {
    if (r.status || r.error) fprintf(stderr, "status %u error %#lx\n", r.status, r.error);
    assert(!r.status && !r.error);
    return r.value;
}
static void fails(Outcome r, Word error) {
    if (r.status || r.error != error) fprintf(stderr, "status %u error %#lx, expected %#lx\n", r.status, r.error, error);
    assert(!r.status && r.error == error);
}

// The Secret, a status, and what the frame says for each of four public names.
typedef struct {
    Word id;
    uint8_t status;
    struct { uint8_t present, len[2], text[256]; } __attribute__((packed)) facts[4];
} Taken;
_Static_assert(offsetof(Taken, facts) == 9, "facts");
typedef char Names[5][32];
static Outcome capture(Word ctx, Word handle, const Names *names, const char *uses, void *to) {
    Word words[] = {(Word)names, names ? sizeof *names : 0, (Word)uses, strlen(uses), (Word)to, 1, 3, now() + 2000000000};
    return OP(9, handle, words);
}
// What a kernel that may read the Secret receives.
static void holds(Word ctx, Word id, const void *want, Word n) {
    Operands none = {0};
    Word words[] = {(Word)&kernel, (Word)&id, (Word)&none, 0};
    ok(OP(0, 0, words));
    assert(seen_len == n && !memcmp(seen, want, n));
}
static Outcome send_until(Word ctx, uint8_t mode, Word handle, Word secret, Word at) {
    Word mark[] = {2, 0, 0, 0};
    Buffer wire = {"<<>>", 4, 4}, ids = {&secret, 1, 1}, marks = {mark, 4, 4};
    Word words[] = {(Word)&wire, (Word)&ids, (Word)&marks, at != 0, at ? 3 : 0, at, 0, 0};
    return OP(mode, handle, words);
}
static Outcome deliver(Word ctx, uint8_t mode, Word handle, Word secret) {
    return send_until(ctx, mode, handle, secret, now() + 2000000000);
}

// Modes 13 (stdout) and 14 (a child's stdin) hold one offset for each Secret.
static Outcome place_in(Word ctx, uint8_t mode, Word handle, Word *secrets, Word n, Word offsets) {
    Word at[] = {2, 4};
    Buffer wire = {"<<>>", 4, 4}, ids = {secrets, n, n}, marks = {at, offsets, 2};
    Word words[] = {(Word)&wire, (Word)&ids, (Word)&marks, 1, 3, now() + 2000000000};
    return OP(mode, handle, words);
}
static Outcome place(Word ctx, Word handle, Word *secrets, Word n, Word offsets) {
    return place_in(ctx, 13, handle, secrets, n, offsets);
}

static int in, out, stdout_end;
static void put(const void *s, Word n) { assert(write(in, s, n) == (ssize_t)n); }
static void feed(const char *s) { put(s, strlen(s)); }
// Exactly these bytes wait in the pipe.
static void waits_in(int fd, const char *want) {
    char got[256];
    int n;
    assert(!ioctl(fd, FIONREAD, &n) && n == (int)strlen(want));
    if (n) assert(read(fd, got, sizeof got) == n && !memcmp(got, want, n));
}

typedef struct {
    const Buffer *program, *args;
    Word inherit;
    const Buffer *set, *remove, *cwd;
    Word stdio[3], foreground, pipes[3];
    const Buffer *role;
} Command;
_Static_assert(sizeof(Command) == 112, "host command operand");

static Outcome start(Word ctx, const char *script, const char *role, Word *pipes) {
    Buffer name = {(void *)script, strlen(script), 0}, none = {0}, text = {(void *)role, role ? strlen(role) : 0, 0};
    Command c = {&name, &none, 1, &none, &none, &none, {role ? 3 : 1, 1, 2}, 0, {0}, role ? &text : 0};
    Outcome r = hirsel_core_host_io(ctx, 253, 28, &c, 2, 0);
    memcpy(pipes, c.pipes, sizeof c.pipes);
    return r;
}
static void finish(Word ctx, Word proc, Word *pipes) {
    if (pipes[0]) hirsel_core_socket_drop(ctx, pipes[0]);
    hirsel_core_socket_drop(ctx, pipes[1]);
    ok(hirsel_core_exec_wait(ctx, proc, 0, 0, 0, 0));
    hirsel_core_media_drop(ctx, proc);
}

static const Names names = {"password=", "user=", "host=", "\n", "\n"};

static void captures(Word ctx) {
    Taken t;
    feed(TOKEN "\r\nrest");
    ok(capture(ctx, 7, 0, SEE, &t));
    assert(t.status == 1);
    holds(ctx, t.id, ROLE(TOKEN "\r"));
    hirsel_core_secret_drop(ctx, t.id);
    waits_in(0, "rest");
    feed("\n");
    ok(capture(ctx, 7, 0, SEE, &t));
    assert(t.status == 2 && !t.id);

    // SECRET-1: a line holds at most 1024 bytes, a frame 4096, a sealed value 1024 and a public
    // one 256. One name appears at most once, and no byte before the frame's end is a NUL.
    static char x[8192];
    memset(x, 'x', sizeof x);
    put(x, 1024);
    feed("\n");
    ok(capture(ctx, 7, 0, SEE, &t));
    holds(ctx, t.id, x, 1024);
    hirsel_core_secret_drop(ctx, t.id);
    put(x, 1025);
    fails(capture(ctx, 7, 0, SEE, &t), INVALID);

    // `n` more bytes of filler follow `head`, and then `tail`.
    static const struct { const char *head; Word n; const char *tail, *sealed, *user, *host; } frames[] = {
        {"user=u\npassword=" TOKEN "\nhost=h.example\n", 0, "", TOKEN, "u", "h.example"},
        {"password=password=user=1\n", 0, "", "password=user=1", 0, 0},
        {"host=\nmy user=1\nuser\npassword=a\nUSER=2\n", 0, "", "a", 0, ""},
        {"password=a\npassword=b\n", 0, "", 0, 0, 0},
        {"password=a\nuser=1\nhost=2\nuser=1\n", 0, "", 0, 0, 0},
        {"password=\nuser=" TOKEN "\n", 0, "", 0, 0, 0},
        {"user=" TOKEN "\nhost=h\n", 0, "", 0, 0, 0},
        {"password=", 1024, "\nuser=u\n", x, "u", 0},
        {"password=", 1025, "\nuser=u\n", 0, 0, 0},
        {"user=", 256, "\npassword=p\n", "p", x, 0},
        {"user=", 257, "\npassword=p\n", 0, 0, 0},
        {"password=p\n", 4084, "\n", "p", 0, 0},
    };
    for (unsigned i = 0; i < sizeof frames / sizeof *frames; i++) {
        feed(frames[i].head);
        put(x, frames[i].n);
        feed(frames[i].tail);
        feed("\nZ");
        memset(&t, 9, sizeof t);
        ok(capture(ctx, 7, &names, SEE " mac", &t));
        char z;
        assert(read(0, &z, 1) == 1 && z == 'Z');
        const char *sealed = frames[i].sealed, *want[4] = {frames[i].user, frames[i].host};
        if (t.status != (sealed ? 1 : 2)) fprintf(stderr, "frame %u has status %u\n", i, t.status);
        assert(t.status == (sealed ? 1 : 2) && !t.id == !sealed);
        for (int k = 0; k < 4; k++) {
            uint8_t text[256] = {0};
            Word n = want[k] ? want[k] == x ? frames[i].n : strlen(want[k]) : 0;
            if (n) memcpy(text, want[k], n);
            assert(t.facts[k].present == !!want[k] && t.facts[k].len[0] + 256 * t.facts[k].len[1] == (int)n);
            assert(!memcmp(t.facts[k].text, text, 256));
        }
        if (!sealed) continue;
        holds(ctx, t.id, sealed, sealed == x ? frames[i].n : strlen(sealed));
        hirsel_core_secret_drop(ctx, t.id);
    }
    put(ROLE("password=a\0b\n\n"));
    ok(capture(ctx, 7, &names, SEE, &t));
    assert(t.status == 2 && !t.id);
    feed("password=p\n");
    put(x, 4086);
    fails(capture(ctx, 7, &names, SEE, &t), INVALID);

    // These refuse before the stream is read.
    feed(TOKEN "\n");
    memset(&t, 9, sizeof t);
    fails(capture(ctx, 7, 0, "mac host_stdin(vault)", &t), INVALID);
    fails(capture(ctx, 7, 0, "host_stdin(other)", &t), INVALID);
    fails(capture(ctx, 7, 0, "kernel(t@1)", &t), INVALID);
    fails(capture(ctx, 7, 0, "", &t), INVALID);
    Word words[] = {(Word)names, sizeof names - 1, (Word)SEE, sizeof SEE - 1, (Word)&t, 0, 0, 0};
    fails(OP(9, 7, words), INVALID);
    fails(capture(ctx, 5, 0, SEE, &t), DENIED);
    assert(hirsel_core_limit_enter(ctx, 100).ptr);
    fails(capture(ctx, 7, 0, SEE, &t), CAPACITY);
    hirsel_core_limit_exit(ctx);
    waits_in(0, TOKEN "\n");
    assert(t.id == 0x0909090909090909 && t.status == 9);
}

static Word token(Word ctx, const char *uses) {
    Word ids[2];
    feed(TOKEN "\n");
    ok(capture(ctx, 7, 0, uses, ids));
    return ids[0];
}

typedef struct {
    char *uses_buf;
    Word *req;
} CaptureRace;

static void *capture_race_mutator(void *arg) {
    CaptureRace *r = arg;
    struct timespec ts = {0, 20000000};
    nanosleep(&ts, NULL);
    // Overwrite live `uses` in-place (same 16B length) and mutate request after validation.
    memcpy(r->uses_buf, "mac stdout_plain", 16);
    r->req[2] = (Word)PLAIN;
    r->req[3] = sizeof PLAIN - 1;
    feed(TOKEN "\n");
    return NULL;
}

static void capture_toctou(Word ctx) {
    char uses_buf[17] = "kernel(t@1/m.s1)";
    Word ids[2] = {0, 0};
    Word req[8] = {0, 0, (Word)uses_buf, 16, (Word)ids, 0, 0, 0};
    CaptureRace race = {uses_buf, req};
    pthread_t th;
    assert(!pthread_create(&th, NULL, capture_race_mutator, &race));
    ok(OP(9, 7, req));
    assert(!pthread_join(th, NULL));
    assert(ids[0] != 0);
    // Regression law (P1-9): mutating `uses` across await must never escalate to `stdout_plain`.
    fails(deliver(ctx, 7, 5, ids[0]), DENIED);
    waits_in(out, "");
    hirsel_core_secret_drop(ctx, ids[0]);
}

static void sends(Word ctx, Word cfg) {
    capture_toctou(ctx);
    Word both = token(ctx, PLAIN), mac = token(ctx, "mac");
    assert(!ok(deliver(ctx, 7, 5, both)));
    waits_in(out, "<<" TOKEN ">>");

    // Only a new Secret from a granted source holds the use. Narrowing drops it and never adds it.
    Buffer bytes = {"abc", 3, 0}, plain = {ROLE("stdout_plain"), 0}, only = {ROLE("mac"), 0};
    assert(hirsel_core_secret_seal(ctx, &bytes, &plain, 0).error);
    assert(hirsel_core_secret_narrow(ctx, mac, &plain, 0).error);
    Word less = ok(hirsel_core_secret_narrow(ctx, both, &only, 0));
    Word same = ok(hirsel_core_secret_narrow(ctx, both, &plain, 0));
    Word refused[] = {mac, less, 12345};
    for (int i = 0; i < 3; i++) {
        Outcome r = deliver(ctx, 7, 5, refused[i]);
        fails(r, DENIED);
        assert(!r.value);
    }
    fails(deliver(ctx, 7, 7, both), DENIED);
    waits_in(out, "");
    ok(deliver(ctx, 7, 5, same));
    waits_in(out, "<<" TOKEN ">>");

    // Each offset takes its own Secret, and a count that differs is no message.
    Word pair[3] = {0};
    feed("second\n");
    ok(capture(ctx, 7, 0, PLAIN, pair));
    pair[1] = pair[0];
    pair[0] = both;
    assert(!ok(place(ctx, 5, pair, 2, 2)));
    waits_in(out, "<<" TOKEN ">>second");
    fails(place(ctx, 5, pair, 2, 1), INVALID);
    fails(place(ctx, 5, pair, 1, 2), INVALID);
    fails(place(ctx, 5, pair, 1, 0), INVALID);
    fails(place(ctx, 7, pair, 1, 1), DENIED);
    fails(place(ctx, 5, refused, 1, 1), DENIED);
    waits_in(out, "");

    // A provider that records refuses every mode before any effect.
    Word *provider = (Word *)(cfg + 40), live = *provider, ids[3];
    feed("kept");
    *provider = cfg;
    Word tty[6] = {0};
    Outcome r[] = {OP(5, 29, tty), OP(6, 29, tty), deliver(ctx, 7, 5, both), deliver(ctx, 8, 5, both),
                   capture(ctx, 7, 0, "mac", ids), place(ctx, 5, &both, 1, 1)};
    *provider = live;
    for (int i = 0; i < 6; i++) fails(r[i], i < 2 ? 0x4000000300000008 : DENIED);
    waits_in(out, "");
    waits_in(0, "kept");

    // A child that exposes a token, then one that reads it in a role.
    Word pipes[3], from[3], proc = ok(start(ctx, "printf '" TOKEN "\\nmore'", 0, from));
    ok(capture(ctx, from[1], 0, PLAIN, ids));
    finish(ctx, proc, from);
    fails(start(ctx, "touch effect", "other", pipes), DENIED);
    assert(access("effect", F_OK) == -1);
    proc = ok(start(ctx, "exec cat", "agent", pipes));
    fails(deliver(ctx, 8, pipes[0], mac), DENIED);
    fails(deliver(ctx, 8, pipes[1], ids[0]), DENIED);
    fails(deliver(ctx, 8, 5, ids[0]), DENIED);
    fails(place_in(ctx, 14, pipes[0], &mac, 1, 1), DENIED);
    fails(place_in(ctx, 14, pipes[1], ids, 1, 1), DENIED);
    fails(place_in(ctx, 14, 5, ids, 1, 1), DENIED);
    fails(place(ctx, pipes[0], ids, 1, 1), DENIED);
    ok(deliver(ctx, 8, pipes[0], ids[0]));
    ok(place_in(ctx, 14, pipes[0], ids, 1, 1));
    hirsel_core_socket_drop(ctx, pipes[0]);
    pipes[0] = 0;
    char data[64];
    Buffer got = {data, 0, sizeof data};
    while (ok(hirsel_core_host_recv_bounded(ctx, pipes[1], &got, 64, 0, 0, 0, 0))) {}
    static const char twice[] = "<<" TOKEN ">><<" TOKEN ">>";
    assert(got.len == sizeof twice - 1 && !memcmp(data, twice, got.len));
    finish(ctx, proc, pipes);

    // Another approved role, a plain pipe and a child that is gone all refuse.
    static const struct { const char *script, *role; } wrong[] = {{"exec cat", "vault"}, {"exec cat", 0}, {"exit 0", "agent"}};
    for (int i = 0; i < 3; i++) {
        proc = ok(start(ctx, wrong[i].script, wrong[i].role, pipes));
        got.len = 0;
        // End of output, and then the exit itself, without reaping the child.
        if (i == 2) while (ok(hirsel_core_host_recv_bounded(ctx, pipes[1], &got, 64, 0, 0, 0, 0))) {}
        siginfo_t gone_child;
        if (i == 2) assert(!waitid(P_ALL, 0, &gone_child, WEXITED | WNOWAIT | __WALL));
        Outcome gone = deliver(ctx, 8, pipes[0], both);
        fails(gone, DENIED);
        assert(!gone.value);
        finish(ctx, proc, pipes);
    }

    // The child closed its input but still runs. The failed write spends the pipe.
    proc = ok(start(ctx, "exec 0<&-; echo; sleep 1", "agent", pipes));
    got.len = 0;
    ok(hirsel_core_host_recv_bounded(ctx, pipes[1], &got, 64, 0, 0, 0, 0));
    Outcome closed = deliver(ctx, 8, pipes[0], both);
    assert(closed.error == CLOSED || closed.error == DENIED);
    fails(deliver(ctx, 8, pipes[0], both), DENIED);
    finish(ctx, proc, pipes);

    // Nothing left while stdout was full, so the deadline does not spend it. A broken pipe does.
    static char fill[65536];
    int size = fcntl(stdout_end, F_SETPIPE_SZ, sizeof fill);
    assert(size == (int)sizeof fill && write(stdout_end, fill, sizeof fill) == size);
    Outcome late = send_until(ctx, 7, 5, both, now() + 30000000);
    fails(late, LATE);
    assert(!late.value && read(out, fill, sizeof fill) == size);
    ok(deliver(ctx, 7, 5, both));
    waits_in(out, "<<" TOKEN ">>");
    // One page of room takes part of a longer message. Those bytes are already exposed.
    assert(write(stdout_end, fill, sizeof fill - 4096) == size - 4096);
    memset(fill, 'x', sizeof fill);
    Word mark[] = {0, 0, 0, 0}, at = now() + 30000000;
    Buffer wire = {fill, 8192, 0}, held = {&both, 1, 1}, marks = {mark, 4, 4};
    Word words[] = {(Word)&wire, (Word)&held, (Word)&marks, 1, 3, at, 0, 0};
    hold(out, size);
    late = OP(7, 5, words);
    fails(late, LATE);
    assert(late.value == 1 && read(out, fill, sizeof fill) == size);
    fails(deliver(ctx, 7, 5, both), DENIED);
    waits_in(out, "");
}

static uint8_t live(Word ctx, Word cfg, Word unused) {
    (void)unused;
    captures(ctx);
    sends(ctx, cfg);
    assert(scanned);
    return 0;
}
static uint8_t broken(Word ctx, Word cfg, Word unused) {
    (void)cfg; (void)unused;
    Word both = token(ctx, PLAIN), ids[3] = {9, 9, 9};
    close(in);
    Outcome end = capture(ctx, 7, 0, "mac", ids);
    assert(ok(end) == 1 && !ids[0]);
    close(out);
    Outcome r = deliver(ctx, 7, 5, both);
    fails(r, CLOSED);
    assert(r.value == 1);
    fails(deliver(ctx, 7, 5, both), DENIED);
    return 0;
}
// Without a table no delivery use can be created, and no stream byte is read.
static uint8_t ungranted(Word ctx, Word cfg, Word unused) {
    (void)cfg; (void)unused;
    Word ids[3], pipes[3];
    feed(TOKEN "\n");
    fails(capture(ctx, 7, 0, "mac stdout_plain", ids), INVALID);
    fails(capture(ctx, 7, 0, "host_stdin(agent)", ids), INVALID);
    ok(capture(ctx, 7, 0, "mac", ids));
    fails(deliver(ctx, 7, 5, ids[0]), DENIED);
    fails(place(ctx, 5, ids, 1, 1), DENIED);
    fails(start(ctx, "exit 0", "agent", pipes), DENIED);
    waits_in(out, "");
    return 0;
}

static int master, stage;
typedef struct { const char *prompt, *line; int hidden, echoed; } Typist;
static void expect(const char *want) {
    static char got[4096];
    static size_t n;
    char *at;
    while (!(at = memmem(got, n, want, strlen(want)))) {
        assert(n < sizeof got);
        ssize_t more = read(master, got + n, sizeof got - n);
        assert(more > 0);
        n += more;
    }
    // Nothing else was shown first.
    assert(at == got);
    n -= strlen(want);
    memmove(got, got + strlen(want), n);
}
static void *type(void *arg) {
    Typist *t = arg;
    struct termios m = {0};
    expect(t->prompt);
    assert(!tcgetattr(master, &m) && (m.c_lflag & ECHO ? 0 : 1) == t->hidden);
    if (!t->line) { assert(!kill(getpid(), SIGHUP)); return 0; }
    assert(write(master, t->line, strlen(t->line)) == (ssize_t)strlen(t->line));
    if (t->echoed) expect(t->line[strlen(t->line) - 1] == '\n' ? "typed\r\n" : "");
    else expect("\r\n");
    return 0;
}
static Outcome ask(Word ctx, uint8_t mode, const char *prompt, void *target, const char *line) {
    struct termios before = {0}, after = {0};
    Typist t = {prompt, line, mode == 6, mode == 5};
    pthread_t thread;
    assert(!tcgetattr(master, &before) && before.c_lflag & ECHO);
    if (line || stage == 2) assert(!pthread_create(&thread, 0, type, &t));
    Word words[] = {(Word)prompt, strlen(prompt), (Word)target, 1, 3, now() + (held_at ? 50000000 : 4000000000)};
    Outcome r = OP(mode, 29, words);
    if (line) assert(!pthread_join(thread, 0));
    assert(!tcgetattr(master, &after) && !memcmp(&before, &after, sizeof before));
    return r;
}
static uint8_t terminal(Word ctx, Word cfg, Word unused) {
    (void)cfg; (void)unused;
    char room[16] = "name=";
    Buffer line = {room, 5, 10}, plain = {ROLE(PLAIN), 0};
    if (stage) {
        // No controlling terminal, no grant, or a hangup while the terminal is quiet.
        Outcome r = ask(ctx, 6, "secret: ", &plain, 0);
        fails(r, stage == 1 ? 1 : 0x900000008);
        return 0;
    }
    feed("stdin");
    assert(ok(ask(ctx, 5, "name: ", &line, "typed\n")) == 5);
    assert(line.len == 10 && !memcmp(room, "name=typed", 10));
    fails(ask(ctx, 5, "again: ", &line, "typed\n"), 4);
    assert(line.len == 10);

    // The policy refuses before the prompt is shown, and only the terminal's own row counts.
    Buffer other = {ROLE("host_stdin(other)"), 0}, streamed = {ROLE("host_stdin(streamed)"), 0};
    fails(ask(ctx, 6, "never: ", &other, 0), 0x100000009);
    fails(ask(ctx, 6, "never: ", &streamed, 0), 0x100000009);
    hold(master, sizeof "late: " - 1);
    fails(ask(ctx, 6, "late: ", &plain, 0), 6);
    expect("late: ");
    Word secret = ok(ask(ctx, 6, "secret: ", &plain, TOKEN "\n"));
    ok(deliver(ctx, 7, 5, secret));
    waits_in(out, "<<" TOKEN ">>");
    waits_in(0, "stdin");
    // A kernel sees the typed length, not the room that the line was read into.
    holds(ctx, secret, ROLE(TOKEN));
    return 0;
}

// SECRET-1: a secret of 1 MiB comes in through a named pipe and goes out to stdout. It is the
// token over and over, so the scan sees every buffer that held a part of it.
enum { LARGE = 1 << 20 };
static const char fifo[] = "secret-delivery.fifo";
static uint8_t large[LARGE], arrived[LARGE + 4];
static Word root_limit = 4194304;
static void *drain(void *unused) {
    (void)unused;
    for (Word n = 0; n < sizeof arrived;) {
        ssize_t more = read(out, arrived + n, sizeof arrived - n);
        assert(more > 0);
        n += more;
    }
    return 0;
}
static uint8_t whole(Word ctx, Word cfg, Word unused) {
    (void)unused;
    Word id = hirsel_core_entry_grant(cfg, 11, 0);
    pthread_t thread;
    assert(id && !pthread_create(&thread, 0, drain, 0));
    ok(deliver(ctx, 7, 5, id));
    assert(!pthread_join(thread, 0));
    assert(!memcmp(arrived, "<<", 2) && !memcmp(arrived + 2, large, LARGE) && !memcmp(arrived + 2 + LARGE, ">>", 2));
    assert(scanned);
    return 0;
}
static uint8_t launch_large(void) {
    static Word params[][2] = {{2, 0}, {4, 0}, {11, 0}};
    static const Grant from_file = {1, 64, 0, 0, 0};
    static const Grants g = {1, &from_file};
    char source[64];
    int n = snprintf(source, sizeof source, "file:%s", fifo);
    Word names[] = {(Word)"clock", 5, (Word)"out", 3, (Word)"k", 1};
    Word binding[] = {(Word)"k", 1, (Word)source, n, (Word)"stdout_plain", 12};
    Word input[40] = {root_limit, [5] = 1 << 2 | 1 << 4 | (Word)1 << 57, [6] = stdout_end | (Word)2 << 32, [7] = (Word)params,
                      [8] = 3, [16] = (Word)binding, [17] = 1, [29] = (Word)&g};
    return hirsel_core_os_run(input, (Word)names, whole);
}

static uint8_t launch(Entry body, const Grants *g, Word mask) {
    if (body == whole) return launch_large();
    static Word params[][2] = {{2, 0}, {4, 0}, {6, 0}, {27, 0}, {28, 0}};
    Word n = mask ? 5 : 4;
    Word input[40] = {4194304, [5] = 1 << 2 | 1 << 4 | 1 << 6 | 1 << 27 | mask | (Word)1 << 59 | (g ? (Word)1 << 57 : 0),
                      [6] = stdout_end | (Word)2 << 32, [7] = (Word)params, [8] = n, [29] = (Word)g, [31] = (Word)&table};
    return hirsel_core_os_run(input, 0, body);
}

static uint8_t nothing(Word ctx, Word cfg, Word unused) { (void)ctx; (void)cfg; (void)unused; return 0; }

// Fresh pipes and one process per launch.
static int child(Entry body, const Grants *g, Word mask, int tty) {
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        int i[2], o[2];
        alarm(30);
        assert(!pipe(i) && !pipe(o) && dup2(i[0], 0) == 0);
        in = i[1]; out = o[0]; stdout_end = o[1];
        assert(!fcntl(in, F_SETFD, FD_CLOEXEC) && !fcntl(out, F_SETFD, FD_CLOEXEC));
        if (tty >= 0) assert(setsid() != -1 && !ioctl(tty, TIOCSCTTY, 0));
        if (body == terminal && stage == 1) assert(setsid() != -1);
        if (stage == 2) {
            // The session outlives the prompt, so only the handler restores the modes.
            pid = fork();
            assert(pid >= 0);
            if (pid) {
                int status;
                struct termios m;
                assert(waitpid(pid, &status, 0) == pid && WIFSIGNALED(status) && WTERMSIG(status) == SIGHUP);
                assert(!tcgetattr(master, &m) && m.c_lflag & ECHO);
                _exit(0);
            }
        }
        _exit(launch(body, g, mask));
    }
    int status;
    assert(waitpid(pid, &status, 0) == pid);
    if (!WIFEXITED(status)) fprintf(stderr, "launch ended with %#x\n", status);
    assert(WIFEXITED(status));
    return WEXITSTATUS(status);
}

// The launch reads the pipe that another process fills.
static int through_pipe(void) {
    pid_t writer = fork();
    assert(writer >= 0);
    if (!writer) {
        signal(SIGPIPE, SIG_IGN);
        int fd = open(fifo, O_WRONLY);
        assert(fd >= 0);
        for (Word n = 0; n < LARGE;) {
            ssize_t more = write(fd, large + n, LARGE - n);
            if (more <= 0) break;
            n += more;
        }
        _exit(0);
    }
    int code = child(whole, 0, 0, -1), status;
    assert(waitpid(writer, &status, 0) == writer && !status);
    return code;
}

int main(void) {
    Grants all = {3, approved}, none = {0, approved};
    const Word tty = 1 << 28;
    assert(!child(live, &all, 0, -1) && !child(broken, &all, 0, -1));
    assert(!child(ungranted, 0, 0, -1) && !child(ungranted, &none, 0, -1));

    // Startup refuses every table that is not canonical.
    const Grant bad[][2] = {
        {{1, 1, 0, 0, 0}, {1, 2, 0, 0, 0}}, {{2, 1, ROLE("a"), 0}, {1, 1, 0, 0, 0}},
        {{2, 1, ROLE("b"), 0}, {2, 1, ROLE("a"), 0}}, {{2, 1, ROLE("ab"), 0}, {2, 1, ROLE("a"), 0}},
        {{1, 0, 0, 0, 0}, {2, 1, ROLE("a"), 0}}, {{1, 256, 0, 0, 0}, {2, 1, ROLE("a"), 0}},
        {{0, 1, 0, 0, 0}, {2, 1, ROLE("a"), 0}}, {{1, 1, ROLE("a"), 0}, {2, 1, ROLE("a"), 0}},
        {{1, 1, 0, 0, 0}, {2, 1, ROLE("A"), 0}}, {{1, 1, 0, 0, 0}, {2, 1, "", 0, 0}},
        {{1, 1, 0, 0, 0}, {3, 1, ROLE("a"), 0}}, {{1, 1, 0, 0, 1}, {2, 1, ROLE("a"), 0}}};
    for (unsigned i = 0; i < sizeof bad / sizeof *bad; i++) {
        Grants g = {2, bad[i]};
        assert(child(nothing, &g, 0, -1));
    }
    assert(!child(nothing, &all, 0, -1));

    int slave;
    const Grant typed[] = {{1, 1, 0, 0, 0}, {2, 1, ROLE("agent"), 0}, {2, 2, ROLE("streamed"), 0}};
    Grants from_tty = {3, typed};
    for (stage = 0; stage < 4; stage++) {
        assert(!openpty(&master, &slave, 0, 0, 0));
        // 0 a terminal, 1 none, 2 a hangup, 3 no grant.
        int code = child(terminal, &from_tty, stage == 3 ? 0 : tty, stage == 1 ? -1 : slave);
        if (code) fprintf(stderr, "terminal stage %d ended with %d\n", stage, code);
        assert(!code);
        close(slave);
        close(master);
    }
    for (Word i = 0; i < LARGE; i++) large[i] = TOKEN[i % (sizeof TOKEN - 1)];
    unlink(fifo);
    assert(!mkfifo(fifo, 0600));
    int whole_code = through_pipe();
    if (whole_code) fprintf(stderr, "a secret of 1 MiB ended with %d\n", whole_code);
    assert(!whole_code);
    // One byte more than the memory limit is refused before the program starts.
    root_limit = LARGE - 1;
    assert(through_pipe() == 103);
    assert(!unlink(fifo));
    puts("Terminal lines, plaintext delivery and stream capture kept their grants, bytes and refusals");
}
