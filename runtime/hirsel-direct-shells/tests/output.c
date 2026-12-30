// A standard stream whose reader is slow, on every kind of file that can hold a write up.
#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <termios.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Body bridge; Word adapter; Layout layout; Word input[5], output[5]; } Unit;
typedef struct { Word task, requested, available; uint8_t status; } UnitSpawn;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
extern uint8_t hirsel_core_os_run(Word *, Word, uint8_t (*)(Word, Word, Word));
extern UnitSpawn hirsel_core_spawn_unit(Word, Word, Word, Word *, const Unit *, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_cancel(Word, Word);
extern void hirsel_core_causes_drop(Word);
extern bool hirsel_core_direct_yield(Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);

enum { PIPE, FIFO, SOCKET, TTY, KINDS };
enum { LOG_OP = 648, LONG = 1 << 20, PIECE = 20000, PIECES = 40, WRITERS = 4 };
typedef struct { Word stream; char fill; size_t n; Outcome r; atomic_bool ended; Word task; } Job;
static const Layout words = {{8, 8, 8, 0}, {8, 8, 8, 0}};
static int reader, streams[2], kind;
static char *got;
static size_t taken;

static Outcome put(Word ctx, Word stream, const char *data, size_t n) {
    Word text[] = {(Word)data, n, n};
    // Zero is the program's own stream. A program with provided streams names them.
    Word handle = kind % 2 ? 0 : stream + 4;
    return hirsel_core_host_io(ctx, stream == 1 ? 12 : 13, handle, (Word)text, 0, 7);
}

static uint8_t writing(Word ctx, Word *out, Word *input) {
    Job *job = (Job *)*input;
    char *text = malloc(job->n);
    assert(text);
    memset(text, job->fill, job->n);
    job->r = put(ctx, job->stream, text, job->n);
    free(text);
    *out = 0;
    atomic_store(&job->ended, true);
    return job->r.status;
}

static void turns(Word ctx) {
    for (int i = 0; i < 50; ++i) assert(hirsel_core_direct_yield(ctx));
}

// The root has the only worker, so it goes on here only if the write does not keep that worker.
static void start(Word ctx, Job *job, Word stream, char fill, size_t n) {
    *job = (Job){.stream = stream, .fill = fill, .n = n};
    Word input = (Word)job;
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &input, writing, words, 0);
    assert(!s.status && s.task);
    job->task = s.task;
    turns(ctx);
}

static void end(Word ctx, Job *job, bool cancelled) {
    Word out;
    Join j = hirsel_core_join(ctx, job->task, &out, 0);
    assert(!j.status && atomic_load(&job->ended) && (j.causes != 0) == cancelled);
    assert(job->r.status == cancelled);
    if (j.causes) hirsel_core_causes_drop(j.causes);
}

static bool take(int wait) {
    struct pollfd p = {reader, POLLIN, 0};
    if (poll(&p, 1, wait) <= 0) return false;
    ssize_t n = read(reader, got + taken, 65536);
    if (n <= 0) return false;
    taken += n;
    return true;
}

static void drain(Word ctx, Job *job) {
    while (!atomic_load(&job->ended)) {
        take(0);
        assert(hirsel_core_direct_yield(ctx));
    }
    while (take(20)) {}
}

static size_t run_of(size_t from, char fill) {
    size_t at = from;
    while (at < taken && got[at] == fill) ++at;
    return at - from;
}

static uint8_t slow(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Job a, b, c, d;
    taken = 0;
    // Both streams are this file: later writes to either wait for their turn.
    start(ctx, &a, 2, 'a', LONG);
    start(ctx, &b, 1, 'b', LONG);
    start(ctx, &c, 2, 'c', LONG);
    start(ctx, &d, 1, 'd', 5);
    assert(!a.ended && !b.ended && !c.ended && !d.ended);
    hirsel_core_cancel(ctx, c.task);
    end(ctx, &c, true);
    drain(ctx, &a);
    drain(ctx, &b);
    drain(ctx, &d);
    end(ctx, &a, false);
    end(ctx, &b, false);
    end(ctx, &d, false);
    assert(!a.r.error && a.r.written == LONG && !b.r.error && b.r.written == LONG);
    assert(!d.r.error && d.r.written == 5);
    assert(run_of(0, 'a') == LONG && run_of(LONG, 'b') == LONG);
    assert(run_of(2 * LONG, 'd') == 5 && taken == 2 * LONG + 5);

    // A write that ends in its middle says how much it wrote, and the next one goes on.
    taken = 0;
    start(ctx, &a, 1, 'a', LONG);
    start(ctx, &b, 2, 'b', 3);
    hirsel_core_cancel(ctx, a.task);
    end(ctx, &a, false);
    assert(a.r.error == ((Word)ECANCELED << 32 | 5) && a.r.written && a.r.written < LONG);
    drain(ctx, &b);
    end(ctx, &b, false);
    assert(!b.r.error && run_of(0, 'a') == a.r.written && run_of(a.r.written, 'b') == 3);
    assert(taken == a.r.written + 3);

    // The reader goes away.
    start(ctx, &a, 2, 'a', LONG);
    start(ctx, &b, 1, 'b', 3);
    assert(!a.ended && !b.ended && !close(reader));
    reader = -1;
    end(ctx, &a, false);
    end(ctx, &b, false);
    // IoError.Closed, or Other(EIO) of a terminal.
    Word gone = kind == TTY ? (Word)EIO << 32 | 5 : 4;
    assert(a.r.error == gone && a.r.written && a.r.written < LONG);
    assert(b.r.error == gone && !b.r.written);
    return 0;
}

// A stream that nobody reads does not stop the other one.
static uint8_t apart(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Job a;
    start(ctx, &a, 2, 'a', LONG);
    assert(!a.ended);
    Outcome r = put(ctx, 1, "answer", 6);
    assert(!r.status && !r.error && r.written == 6);
    hirsel_core_cancel(ctx, a.task);
    end(ctx, &a, false);
    return 0;
}

// A Place that the host runs writes whole lines to the host's log, which is descriptor 2.
static uint8_t logged(Word ctx, Word cfg, Word out) {
    (void)out;
    Job a, b;
    ((Word *)cfg)[LOG_OP / 8] = 0x1234;
    taken = 0;
    start(ctx, &a, 2, 'x', LONG);
    start(ctx, &b, 1, 'y', 3);
    assert(!a.ended && !b.ended);
    drain(ctx, &a);
    drain(ctx, &b);
    end(ctx, &a, false);
    end(ctx, &b, false);
    assert(!a.r.error && a.r.written == LONG && !b.r.error && b.r.written == 3);
    size_t at = 0, n = 0;
    while (n < LONG) {
        assert(!memcmp(got + at, "place[0000000000001234] stderr: ", 32));
        size_t line = run_of(at + 32, 'x');
        assert(line && got[at + 32 + line] == '\n');
        n += line;
        at += 33 + line;
    }
    const char last[] = "place[0000000000001234] stdout: yyy\n";
    assert(n == LONG && taken == at + sizeof last - 1 && !memcmp(got + at, last, sizeof last - 1));
    return 0;
}

static uint8_t alone(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Job a = {.stream = 1, .fill = 'a', .n = LONG};
    Word input = (Word)&a, result;
    assert(!writing(ctx, &result, &input) && !a.r.error && a.r.written == LONG);
    return 0;
}

static void *collect(void *all) {
    while (taken < *(size_t *)all) take(1000);
    return NULL;
}

// Writes from several workers at once.
static uint8_t pieces(Word ctx, Word *out, Word *input) {
    char *text = malloc(PIECE);
    assert(text);
    memset(text, 'a' + *input, PIECE);
    for (int i = 0; i < PIECES; ++i) {
        Outcome r = put(ctx, 1 + *input % 2, text, PIECE);
        assert(!r.status && !r.error && r.written == PIECE);
    }
    free(text);
    *out = 0;
    return 0;
}

static uint8_t workers(Word ctx, Word cfg, Word out) {
    static const Unit unit = {pieces, 0, {{8, 8, 8, 0}, {8, 8, 8, 0}}, {0}, {0}};
    Word tasks[WRITERS], result;
    (void)cfg; (void)out;
    for (Word i = 0; i < WRITERS; ++i) {
        UnitSpawn s = hirsel_core_spawn_unit(ctx, 65536, 100000, &i, &unit, 0);
        assert(!s.status && s.task);
        tasks[i] = s.task;
    }
    for (int i = 0; i < WRITERS; ++i) {
        Join j = hirsel_core_join(ctx, tasks[i], &result, 0);
        assert(!j.status && !j.causes);
    }
    return 0;
}

static void open_stream(void) {
    int ends[2];
    if (kind == PIPE) {
        assert(!pipe(ends));
    } else if (kind == SOCKET) {
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, ends));
    } else if (kind == FIFO) {
        char name[] = "output-XXXXXX";
        assert(mkdtemp(name) && !chdir(name) && !mkfifo("fifo", 0600));
        ends[0] = open("fifo", O_RDONLY | O_NONBLOCK);
        ends[1] = open("fifo", O_WRONLY);
        assert(!fcntl(ends[0], F_SETFL, 0) && !unlink("fifo") && !chdir("..") && !rmdir(name));
    } else {
        ends[0] = posix_openpt(O_RDWR | O_NOCTTY);
        assert(ends[0] >= 0 && !grantpt(ends[0]) && !unlockpt(ends[0]));
        ends[1] = open(ptsname(ends[0]), O_RDWR | O_NOCTTY);
        struct termios t;
        assert(!tcgetattr(ends[1], &t));
        cfmakeraw(&t);
        assert(!tcsetattr(ends[1], TCSANOW, &t));
    }
    assert(ends[0] >= 0 && ends[1] >= 0);
    reader = ends[0];
    streams[0] = ends[1];
    streams[1] = dup(ends[1]);
    assert(streams[1] >= 0);
}

static int others(void) {
    int n = 0;
    for (int fd = 0; fd < 256; ++fd) n += fd != reader && fcntl(fd, F_GETFD) >= 0;
    return n;
}

static void run(uint8_t (*body)(Word, Word, Word), Word width, int flags) {
    Word params[][2] = {{4, 0}, {5, 0}, {9, 0}};
    Word input[40] = {64 << 20, [5] = 1 << 4 | 1 << 5 | 1 << 9,
        [6] = body == logged ? ~(Word)0 : (Word)streams[0] | (Word)streams[1] << 32, [7] = (Word)params, [8] = 3, [35] = width};
    for (int i = 0; i < 2; ++i) assert(!fcntl(streams[i], F_SETFL, flags));
    int open = others(), before[2];
    for (int i = 0; i < 2; ++i) before[i] = fcntl(streams[i], F_GETFL);
    assert(!hirsel_core_os_run(input, 0, body));
    // The description belongs to other processes too, and the run keeps no descriptor.
    for (int i = 0; i < 2; ++i) assert(fcntl(streams[i], F_GETFL) == before[i]);
    assert(others() == open);
}

static void done(void) {
    assert(!close(streams[0]) && !close(streams[1]));
}

int main(void) {
    alarm(60);
    got = malloc(4 * LONG);
    assert(got);
    for (kind = 0; kind < KINDS; ++kind) {
        for (int flags = 0; flags <= O_NONBLOCK; flags += O_NONBLOCK) {
            open_stream();
            run(slow, 1, flags);
            done();

            size_t all = LONG;
            pthread_t thread;
            open_stream();
            taken = 0;
            assert(!pthread_create(&thread, NULL, collect, &all));
            run(alone, 1, flags);
            assert(!pthread_join(thread, NULL) && run_of(0, 'a') == LONG);

            all = WRITERS * PIECES * PIECE;
            taken = 0;
            assert(!pthread_create(&thread, NULL, collect, &all));
            run(workers, 4, flags);
            assert(!pthread_join(thread, NULL) && taken == all);
            for (size_t at = 0; at < all; at += PIECE)
                for (size_t i = 1; i < PIECE; ++i) assert(got[at + i] == got[at]);
            assert(!close(reader));
            done();
        }
        int other[2], unread;
        open_stream();
        unread = reader;
        assert(!close(streams[0]) && !pipe(other));
        streams[0] = other[1];
        run(apart, 1, 0);
        char answer[6];
        assert(read(other[0], answer, 6) == 6 && !memcmp(answer, "answer", 6));
        assert(!close(other[0]) && !close(unread));
        done();
    }
    kind = PIPE;
    open_stream();
    int errors = dup(2);
    assert(errors >= 0 && dup2(streams[1], 2) == 2);
    run(logged, 1, 0);
    assert(dup2(errors, 2) == 2 && !close(errors) && !close(reader));
    done();
    free(got);
    puts("Slow readers of pipes, sockets and terminals passed");
}
