// A Place started to serve in its own process: fd 4 lifecycle, fd 7 Front, cwd scratch.
#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { unsigned char *data; Word len, cap; } Bytes;
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_seed_read(Word, Word, Word, Bytes *, Word);
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Outcome hirsel_core_host_op(Word, uint8_t, Word, Bytes *, uint8_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_host_resolve(Word, Word, Bytes *, Bytes *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_split(Word, Word, Word);
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Bytes *, Word, uint8_t, Word, Word, Word);
extern void hirsel_core_live_socket_drop(Word, Word);
extern uint8_t hirsel_core_place_enter(Word, uint8_t *, Word, Word, Word, Word, Word);
extern uint8_t hirsel_core_place_leave(Word);
extern Word hirsel_core_serving_entry(Word, Word);
extern void hirsel_core_serving_fields(Word, Bytes *, Word);
extern Word hirsel_core_front_session(Word, Word);
extern Word hirsel_core_lifecycle_session(Word, Word);
extern Word hirsel_core_startup_scratch(Word, Word);
extern Word hirsel_core_prepare_session(Word);
extern uint8_t hirsel_core_installed_bindings(Word, Word *, Word, Word, Word, Word, Word, Word);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);

// The rows are split off before anything else can call them.
typedef struct { Word marker, fact, release, refusal, rows; } Table;
static Word fact_word, release_word, transfer_word, dispatch_word;
static Word refusal;
static unsigned entered, released, dropped;
static int front, control, compiler_peer;

static void refused(Word ctx, uint8_t status, const char *text) {
    assert(status == 1);
    Word *cause = (Word *)hirsel_core_causes_take(ctx);
    assert(cause && cause[1] == strlen(text) && !memcmp((void *)cause[0], text, cause[1]));
    hirsel_core_causes_drop((Word)cause);
}

// The numbers and operands compiled startup hooks use.
static Outcome startup(Word ctx, uint8_t op, Word entry, Word operand) {
    Outcome r = hirsel_core_host_io(ctx, op, entry, operand, 0, 0);
    assert(!r.error && !r.kind && !r.written);
    return r;
}

static Word right(Word ctx, uint8_t op, Word entry) {
    Outcome r = startup(ctx, op, entry, 0);
    assert(!r.status);
    return r.value;
}

static uint8_t dispatch(Word ctx, Word *out, Word *rows, Word row, Word a, Word b) {
    assert(ctx && !b);
    if (row) return 3;
    *out = *rows + a;
    return 0;
}

static uint8_t fact(Word ctx, Word *out, Table *t, Word row, Word field) {
    assert(ctx && !row && !field && t->marker == 321);
    *out = t->refusal;
    return 0;
}

static bool drop_rows(Word ctx, Word *rows, Word *cursor, Word *work) {
    assert(ctx && *rows == 40 && !*cursor && work);
    dropped++;
    return true;
}

static uint8_t release(Word ctx, Word *out, Table *t) {
    assert(ctx && out && t->marker == 321);
    dropped += t->rows != 0;
    released++;
    return 0;
}

static bool fail_transfer;
static uint8_t transfer(Word ctx, Word *out, Table *t) {
    assert(ctx && t->marker == 321 && t->rows);
    if (fail_transfer) return 4;
    Word rows = t->rows;
    Word shape[7] = {(Word)drop_rows, 0, 0, 0, sizeof rows, 8, (Word)drop_rows};
    t->rows = 0;
    Outcome adopted = startup(ctx, 128, (Word)&rows, (Word)shape);
    assert(!adopted.status);
    out[0] = (Word)t;
    out[1] = adopted.value;
    return 0;
}

static uint8_t call_row(Word ctx, Word *out, Word handle, Word row, Word a) {
    Word request[9] = {(Word)out, row, a, 0, (Word)&dispatch_word, (Word)drop_rows};
    return startup(ctx, 116, handle, (Word)request).status;
}

static uint8_t activate(Word ctx, Table *t, Word allowance) {
    assert(ctx && !((Word)t & 63));
    *t = (Table){allowance, (Word)&fact_word, (Word)&release_word, refusal, 40};
    return 0;
}

static uint8_t enter(Word ctx, uint8_t *factory) {
    return hirsel_core_place_enter(ctx, factory, (Word)activate, sizeof(Table), 64,
                                   offsetof(Table, fact), offsetof(Table, release));
}

static bool open_end(int fd) {
    char byte;
    ssize_t n = recv(fd, &byte, 1, MSG_DONTWAIT);
    assert(n == 0 || (n < 0 && errno == EAGAIN));
    return n != 0;
}

static const unsigned char fields[] = {
    1, 0, 0, 0,  65, 1, 0, 0, 0, 0, 0, 0,             // explicit, n_place 321
    32, 0, 0, 0,  0x7f, [47] = 0xff,                  // revision
    0, 0, 0, 0,  5, 0, 0, 0, 'l', 'i', 'n', 'u', 'x', // no digests, target
    1, 0, 0, 0,  12, 0, 0, 0, 0, 0, 0, 0,             // idle
    1, 0, 0, 0,  0xef, 0xcd, 0xab, 0x89, 0x67, 0x45, 0x23, 1,  1, 0, 0, 0, 0, 0, 0, 0,
    77, 0, 0, 0, 0, 0, 0, 0,                          // witness
    1, 0, 0, 0,  2, 0, 0, 0,  0, 0xfe,                // envelope
    7, 0, 0, 0, 0, 0, 0, 0,                           // generation
    0, 0, 0, 0,  1,  0, 0, 0, 0,  0,                  // seat, wake, supervision, places
    0, 0, 0, 0,  8, 0, 0, 0,                          // retention, window
};

// Not the digest of this program: the Place reports what its launcher checked.
#define IMAGE "a5" "000000000000000000000000000000000000000000000000000000000000" "5a"
#define OP "00000000000004d2"
#define GENERATION "3c" "00000000000000000000000000000000000000000000000000000000000000"
static unsigned char want[sizeof fields + 104];
static size_t want_len;

// The image and the asset generation the start names. The retention names that
// generation too, after a count of no policies and an absent recipe.
static void want_release(bool assets) {
    unsigned char digests[68] = {assets ? 2 : 1, [4] = 0xa5, [35] = 0x5a, [36] = 0x3c};
    size_t n = assets ? 68 : 36;
    memcpy(want, fields, 48);
    memcpy(want + 48, digests, n);
    memcpy(want + 48 + n, fields + 52, sizeof fields - 52);
    want_len = sizeof fields - 4 + n;
    if (assets) {
        const unsigned char retention[44] = {40, [12] = 0x3c};
        memcpy(want + want_len - 8, retention, sizeof retention);
        memcpy(want + want_len + 36, fields + sizeof fields - 4, 4);
        want_len += 40;
    }
}

static uint8_t serve(Word ctx, Word cfg, Word ignored) {
    (void)cfg, (void)ignored;
    entered++;
    assert((fcntl(4, F_GETFD) & FD_CLOEXEC) && (fcntl(7, F_GETFD) & FD_CLOEXEC));
    assert(!getenv("HIRSEL_CONTROL_FD") && !getenv("HIRSEL_HOST_IMAGE") && !getenv("HIRSEL_LOG"));
    Word transfer_at = (Word)&transfer_word, out[2] = {0};
    Bytes view;
    uint8_t factory = 9;
    assert(!hirsel_core_serving_entry(ctx, 4));
    assert(!enter(ctx, &factory) && factory == 1);
    assert(!hirsel_core_serving_entry(ctx, 3));
    Word entry = hirsel_core_serving_entry(ctx, 4);
    assert(entry && !hirsel_core_serving_entry(ctx, 4));

    assert(!hirsel_core_front_session(ctx, entry + 8) && !hirsel_core_lifecycle_session(ctx, entry + 8));
    assert(!hirsel_core_startup_scratch(ctx, entry + 8));
    hirsel_core_serving_fields(ctx, &view, entry + 8);
    assert(!view.data && !view.len);
    refused(ctx, hirsel_core_installed_bindings(ctx, out, entry + 8, transfer_at, 0, 0, 0, 0), "NoEntry");

    assert(!startup(ctx, 114, entry, (Word)&view).status);
    assert(view.len == want_len && !view.cap && !memcmp(view.data, want, want_len));
    hirsel_core_serving_fields(ctx, &view, entry);
    assert(!view.data && !view.len);

    assert(!right(ctx, 110, entry + 8) && !right(ctx, 112, entry + 8) && !right(ctx, 113, entry + 8));
    Word stream = right(ctx, 110, entry), life = right(ctx, 112, entry);
    Word scratch = right(ctx, 113, entry);
    assert(stream && life && scratch && stream != life);
    assert(!hirsel_core_front_session(ctx, entry) && !hirsel_core_lifecycle_session(ctx, entry));
    assert(!hirsel_core_startup_scratch(ctx, entry));
    hirsel_core_live_socket_drop(ctx, stream);
    assert(!open_end(front) && open_end(control));
    hirsel_core_live_socket_drop(ctx, life);
    assert(!open_end(control));
    Bytes name = {(unsigned char *)"made", 4, 0};
    Outcome file = hirsel_core_host_op(ctx, 0, scratch, &name, 4, 0);
    assert(!file.status && !file.error && file.value);

    Word lent[] = {(Word)out, transfer_at, 0, 0, 0};
    refused(ctx, startup(ctx, 115, entry + 8, (Word)lent).status, "NoEntry");
    assert(!startup(ctx, 115, entry, (Word)lent).status);
    assert(((Table *)out[0])->marker == 321);
    Word sum = 0, handle = out[1];
    assert(!call_row(ctx, &sum, handle, 0, 2) && sum == 42);
    assert(call_row(ctx, &sum, handle, 1, 2) == 3);
    refused(ctx, hirsel_core_installed_bindings(ctx, out, entry, transfer_at, 0, 0, 0, 0), "NoEntry");
    refused(ctx, enter(ctx, &factory), "NoEntry");
    assert(!factory && !released && !dropped);
    // The program releases the table it adopted. Leaving releases only the registration.
    assert(!hirsel_core_place_leave(ctx) && released == 1 && !dropped);
    assert(!call_row(ctx, &sum, handle, 0, 2) && sum == 42);
    assert(!startup(ctx, 129, handle, 0).status && dropped == 1);
    refused(ctx, call_row(ctx, &sum, handle, 0, 2), "NoEntry");
    assert(!hirsel_core_place_leave(ctx) && released == 1);
    return 0;
}

// Nothing is taken. After leaving, the entry answers nothing, yet both streams stay open.
static uint8_t untaken(Word ctx, Word cfg, Word ignored) {
    (void)cfg, (void)ignored;
    entered++;
    uint8_t factory;
    assert(!enter(ctx, &factory) && factory);
    Word entry = hirsel_core_serving_entry(ctx, 4);
    assert(entry && !hirsel_core_place_leave(ctx));
    assert(!hirsel_core_front_session(ctx, entry) && !hirsel_core_lifecycle_session(ctx, entry));
    assert(open_end(front) && open_end(control));
    return 0;
}

static uint8_t rejected(Word ctx, Word cfg, Word ignored) {
    (void)cfg, (void)ignored;
    entered++;
    uint8_t factory = 9;
    refused(ctx, enter(ctx, &factory), "runner: place registration refused: InvalidBinding");
    assert(!factory && released == 1 && !hirsel_core_serving_entry(ctx, 4));
    return 0;
}

static uint8_t ordinary(Word ctx, Word cfg, Word ignored) {
    (void)cfg, (void)ignored;
    entered++;
    uint8_t factory = 9;
    assert(!enter(ctx, &factory) && !factory && !hirsel_core_serving_entry(ctx, 4));
    return 0;
}

// The factory installs its table and returns, fails while installing it, or fails afterwards.
// The root end releases an adopted table, and leaving releases one that was never split off.
static uint8_t outcome;
static uint8_t kept(Word ctx, Word cfg, Word ignored) {
    (void)cfg, (void)ignored;
    entered++;
    uint8_t factory;
    Word out[2] = {0};
    assert(!enter(ctx, &factory) && factory);
    Word lent[] = {(Word)out, (Word)&transfer_word, 0, 0, 0};
    assert(startup(ctx, 115, hirsel_core_serving_entry(ctx, 4), (Word)lent).status == (fail_transfer ? 4 : 0));
    assert(!dropped && !hirsel_core_place_leave(ctx) && released == 1 && dropped == fail_transfer);
    return outcome;
}

// Only a start whose launcher sent a Places stream takes incoming links.
static bool intake;
static int link_peer;

static void frames(Word ctx, Word entry) {
    unsigned char stamp[64], bytes[8192], received[8192];
    Bytes out = {stamp, 0, sizeof stamp};
    Word args[] = {sizeof bytes, (Word)&out}, handle;
    Outcome accepted = hirsel_core_host_io(ctx, 240, entry, (Word)args, 3, 0);
    assert(!accepted.status && !accepted.error && !accepted.value && out.len == 18);
    memcpy(&handle, stamp, sizeof handle);
    const Word lengths[] = {8192, 0, 17, 4097};
    for (size_t i = 0; i < sizeof lengths / sizeof *lengths; i++) {
        Word n = lengths[i], header;
        memset(bytes, 13 + i, n);
        Bytes send = {bytes, n, n}, reply = {received, 0, sizeof received};
        Outcome sent = hirsel_core_host_io(ctx, 240, handle, (Word)&send, 0, 0);
        assert(!sent.status && !sent.error && !sent.value);
        assert(recv(link_peer, &header, 8, MSG_WAITALL) == 8 && header == n);
        assert(!n || recv(link_peer, received, n, MSG_WAITALL) == (ssize_t)n);
        assert(!memcmp(received, bytes, n));
        assert(write(link_peer, &header, 8) == 8 && write(link_peer, bytes, n) == (ssize_t)n);
        memset(received, 0, sizeof received);
        Outcome got = hirsel_core_host_io(ctx, 240, handle, (Word)&reply, 1, 0);
        assert(!got.status && !got.error && !got.value && reply.len == n && !memcmp(received, bytes, n));
    }
    assert(!hirsel_core_host_io(ctx, 240, handle, 3, 2, 0).value);
}

static void offer_rights(int fd, void *data, size_t n, int *fds, size_t size) {
    struct iovec vec = {data, n};
    union { struct cmsghdr align; unsigned char data[CMSG_SPACE(2 * sizeof(int))]; } rights = {0};
    struct msghdr msg = {.msg_iov=&vec, .msg_iovlen=1, .msg_control=rights.data, .msg_controllen=CMSG_SPACE(size)};
    struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = SCM_RIGHTS;
    c->cmsg_len = CMSG_LEN(size);
    memcpy(CMSG_DATA(c), fds, size);
    assert(sendmsg(fd, &msg, 0) == (ssize_t)n);
}

static void offer_link(int fd) {
    int pair[2];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    link_peer = fcntl(pair[1], F_DUPFD, 40);
    assert(link_peer >= 0);
    unsigned char offer[28] = {20, [8]=129, [9]=1, [18]=2, [27]=2};
    offer_rights(fd, offer, sizeof offer, pair, sizeof(int));
    close(pair[0]);
    close(pair[1]);
}

static uint8_t links(Word ctx, Word cfg, Word ignored) {
    (void)cfg, (void)ignored;
    entered++;
    uint8_t factory;
    Bytes out = {0};
    Word args[] = {100, (Word)&out};
    assert(!enter(ctx, &factory) && factory);
    Word entry = hirsel_core_serving_entry(ctx, 4);
    if (intake) frames(ctx, entry);
    Outcome r = hirsel_core_host_io(ctx, 240, entry, (Word)args, 3, 0);
    assert(!r.status && !r.error && r.value == (intake ? 3 : 5));
    return hirsel_core_place_leave(ctx);
}

// Its declared output is a record for each line on the host's error stream, and so is a Secret
// that a rule lets out. A Place without the grant writes nothing.
static bool declared;
static uint8_t says(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    entered++;
    uint8_t factory;
    assert(!enter(ctx, &factory) && factory);
    int ends[2], stream = dup(2);
    assert(!pipe(ends) && dup2(ends[1], 2) == 2);
    Bytes text = {(unsigned char *)"one\nt\033wo", 8, 8}, wire = {(unsigned char *)"<>", 2, 2};
    Outcome said = hirsel_core_host_io(ctx, 12, 5, (Word)&text, 0, 0), sent[2];
    for (Word i = 0; i < 2; i++) {
        Word secret = hirsel_core_entry_grant(cfg, 11, i), mark = 1;
        Bytes ids = {(unsigned char *)&secret, 1, 1}, marks = {(unsigned char *)&mark, 1, 1};
        Word words[] = {(Word)&wire, (Word)&ids, (Word)&marks, 0, 0, 0};
        sent[i] = hirsel_core_host_io(ctx, 254, 5, (Word)words, 13, 7);
    }
    assert(dup2(stream, 2) == 2 && !close(stream) && !close(ends[1]));
    char got[256] = {0};
    const char *want = declared ? "place[" OP "] stdout: one\nplace[" OP "] stdout: t.wo\nplace[" OP "] stdout: <marker>\n" : "";
    assert(read(ends[0], got, sizeof got) == (ssize_t)strlen(want) && !strcmp(got, want));
    close(ends[0]);
    assert(!said.status && !said.error == declared && !sent[0].error == declared && sent[1].error == 1);
    return hirsel_core_place_leave(ctx);
}

static uint8_t leaf(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    entered++;
    Word seed = hirsel_core_entry_grant(cfg, 18, 0);
    assert(seed && !hirsel_core_entry_grant(cfg, 17, 0));
    assert(hirsel_core_host_io(ctx, 231, seed, 8192, 1, 0).error);
    unsigned char frame[] = {21, 1, 0, 0, 0, 0, 0, 0, 0, 42}, data[128];
    Bytes input = {frame, sizeof frame, 0}, output = {data, 0, sizeof data};
    Word args[] = {(Word)&input, (Word)&output};
    for (Word i = 0; i < 3; i++) {
        Outcome got = hirsel_core_seed_read(ctx, seed, i, &output, 0);
        assert(!got.error && !got.status && output.len == (i == 0 ? 80 : 1));
        assert(data[0] == 'a' + i);
        output.len = 0;
    }
    assert(hirsel_core_host_io(ctx, 250, seed, (Word)args, 2, 0).value == 4);
    for (unsigned op = 0; op < 256; op++) {
        if (op == 21) continue;
        frame[0] = op;
        assert(hirsel_core_host_io(ctx, 250, seed, (Word)args, 7, 0).value == 4);
    }
    frame[0] = 21;
    for (input.len = 0; input.len < sizeof frame; input.len++)
        assert(hirsel_core_host_io(ctx, 250, seed, (Word)args, 7, 0).value == 4);
    frame[1] = 0;
    assert(hirsel_core_host_io(ctx, 250, seed, (Word)args, 7, 0).value == 4);
    frame[1] = 1;
    Outcome got = hirsel_core_host_io(ctx, 250, seed, (Word)args, 7, 0);
    assert(!got.error && !got.status && !got.value && output.len == 2 && !memcmp(data, "ok", 2));
    return 0;
}

// A program that is no Place has no entry to serve. Its streams stay open until it ends.
static uint8_t program(Word ctx, Word cfg, Word ignored) {
    (void)cfg, (void)ignored;
    entered++;
    assert(!getenv("HIRSEL_CONTROL_FD") && !getenv("HIRSEL_HOST_IMAGE") && !getenv("HIRSEL_LOG"));
    assert(!hirsel_core_serving_entry(ctx, 4) && !hirsel_core_prepare_session(ctx));
    assert(open_end(front) && open_end(control));
    return 0;
}

static const char *plain[] = {"--hirsel-n-place=321", "--hirsel-generation=7", NULL};

static void lifecycle_byte(Word ctx, Word reader, unsigned char expected) {
    unsigned char byte;
    Bytes buf = {&byte, 0, 1};
    Outcome r = hirsel_core_host_recv_bounded(ctx, reader, &buf, 1, 0, 0, 0, 0);
    assert(!r.status && !r.error && r.value == 1 && buf.len == 1 && byte == expected);
}

// A Prepare gets the lifecycle stream once, and takes no serving entry.
static uint8_t prepares(Word ctx, Word cfg, Word ignored) {
    (void)cfg, (void)ignored;
    entered++;
    assert(!hirsel_core_serving_entry(ctx, 4));
    Word session = hirsel_core_prepare_session(ctx);
    assert(session && !hirsel_core_prepare_session(ctx));
    Outcome halves = hirsel_core_net_split(ctx, session, 0);
    assert(!halves.status && !halves.error && write(control, "p", 1) == 1);
    lifecycle_byte(ctx, halves.value, 'p');
    return 0;
}

static uint8_t lookup(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    assert(write(1, "guest", 5) == 5);
    uint8_t factory;
    assert(!enter(ctx, &factory) && factory);
    Word life = hirsel_core_lifecycle_session(ctx, hirsel_core_serving_entry(ctx, 4));
    Outcome halves = hirsel_core_net_split(ctx, life, 0);
    assert(!halves.status && !halves.error);
    Word net = hirsel_core_entry_grant(cfg, 1, 0);
    lifecycle_byte(ctx, halves.value, 'a');
    for (unsigned i = 0; i < 2; i++) {
        uint16_t address[9];
        Bytes name = {(unsigned char *)"a.test", 6, 0}, ip = {(unsigned char *)address, 0, 1};
        Outcome r = hirsel_core_host_resolve(ctx, net, &name, &ip, 0, 0, 0, 0);
        assert(!r.status && !r.error && r.value == 1 && ip.len == 1);
        assert(!ip.data[0] && !memcmp(ip.data + 2, (uint8_t[]){192, 0, 2, 7 + i}, 4));
        lifecycle_byte(ctx, halves.value, 'b' + i);
    }
    return hirsel_core_place_leave(ctx);
}

static void answer_lookup(int dns, int life, unsigned i) {
    unsigned char tag, frame[33];
    struct iovec vec = {&tag, 1};
    union { struct cmsghdr align; unsigned char data[CMSG_SPACE(sizeof(int))]; } rights;
    struct msghdr msg = {.msg_iov=&vec, .msg_iovlen=1, .msg_control=rights.data, .msg_controllen=sizeof rights};
    assert(recvmsg(dns, &msg, 0) == 1 && tag == 1 && !(msg.msg_flags & MSG_CTRUNC));
    struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
    assert(c && c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_RIGHTS && c->cmsg_len == CMSG_LEN(sizeof(int)));
    int reply;
    memcpy(&reply, CMSG_DATA(c), sizeof reply);
    assert(recv(dns, frame, sizeof frame, MSG_WAITALL) == sizeof frame);
    assert(frame[0] == 31 && !frame[1] && frame[26] == 6 && !memcmp(frame + 27, "a.test", 6));
    for (unsigned j = 0; j < 16; ++j) assert(frame[2 + j] == 17 * j);
    unsigned char result[] = {0, 4, 192, 0, 2, 7 + i, 0};
    assert(write(reply, result, 3) == 3);
    if (!i) assert(write(life, "b", 1) == 1);
    assert(write(reply, result + 3, 4) == 4);
    close(reply);
    if (i) assert(write(life, "c", 1) == 1);
}

enum Scenario { Combined, BadHandoff, Aliased, BadConfirmation };

static void bootstrap(enum Scenario mode, const char *diagnostic) {
    FILE *out = tmpfile(), *err = tmpfile();
    int channel[2], other[2], life[2], dns[2];
    assert(out && err && !socketpair(AF_UNIX, SOCK_STREAM, 0, channel));
    bool serving = mode != BadConfirmation;
    assert(!socketpair(AF_UNIX, serving ? SOCK_STREAM : SOCK_DGRAM, 0, other));
    if (serving) {
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, life) && !socketpair(AF_UNIX, SOCK_STREAM, 0, dns));
        int streams[] = {life[1], mode == Aliased ? life[1] : dns[1]};
        unsigned char version = mode == BadHandoff ? 2 : 1;
        offer_rights(channel[0], &version, 1, streams, sizeof streams);
        close(life[1]), close(dns[1]);
        if (mode == Combined) assert(write(life[0], "a", 1) == 1);
    } else {
        unsigned char challenge[22] = {1, 2}; // Wrong child PID.
        assert(write(other[0], challenge, sizeof challenge) == sizeof challenge);
    }
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        alarm(10);
        assert(dup2(fileno(out), 1) == 1 && dup2(fileno(err), 2) == 2);
        fclose(out), fclose(err);
        close(channel[0]), close(other[0]);
        int target = serving ? 7 : 3;
        assert(dup2(channel[1], 4) == 4 && dup2(other[1], target) == target);
        if (channel[1] != target && channel[1] != 4) close(channel[1]);
        if (other[1] != target && other[1] != 4) close(other[1]);
        Word params[] = {1, 0}, rule[11] = {3, [4]=(Word)"a.test", 6};
        Word input[40] = {1048576, [5]=2, [7]=(Word)params, 1, (Word)rule, 1};
        Word args[] = {(Word)plain[0], strlen(plain[0]), (Word)plain[1], strlen(plain[1])};
        if (serving) {
            close(life[0]), close(dns[0]);
            assert(!setenv("HIRSEL_CONTROL_FD", "4", 1) && !setenv("HIRSEL_HOST_IMAGE", IMAGE, 1) && !setenv("HIRSEL_LOG", OP, 1));
            assert(!setenv("HIRSEL_RESOLVER_INSTANCE", "00112233445566778899aabbccddeeff", 1));
            input[1] = (Word)args, input[2] = 2, input[28] = 1;
        } else {
            char owner[32];
            snprintf(owner, sizeof owner, "%d:3:4", getppid());
            assert(!setenv("HIRSEL_INGRESS", owner, 1));
            rule[0] = 1, rule[2] = 0x7f000001, rule[3] = 32 | (1UL << 16) | (65535UL << 32);
            rule[4] = rule[5] = 0;
        }
        _exit(hirsel_core_os_run(input, 0, lookup));
    }
    close(channel[0]), close(channel[1]), close(other[1]);
    if (mode == Combined) {
        answer_lookup(dns[0], life[0], 0);
        answer_lookup(dns[0], life[0], 1);
    }
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status));
    assert(WEXITSTATUS(status) == (mode == Combined ? 0 : 103));
    char text[256];
    rewind(out), rewind(err);
    assert(fread(text, 1, sizeof text, out) == (mode == Combined ? 5u : 0u));
    if (mode == Combined) assert(!memcmp(text, "guest", 5));
    assert(fread(text, 1, sizeof text, err) == strlen(diagnostic) && !memcmp(text, diagnostic, strlen(diagnostic)));
    fclose(out), fclose(err);
    if (serving) close(life[0]), close(dns[0]);
    close(other[0]);
}

static void answer_compiler(int peer) {
    unsigned char tag = 0;
    struct iovec vec = {&tag, 1};
    union { struct cmsghdr align; unsigned char data[CMSG_SPACE(sizeof(int))]; } rights;
    struct msghdr msg = {.msg_iov=&vec, .msg_iovlen=1, .msg_control=rights.data, .msg_controllen=sizeof rights};
    assert(recvmsg(peer, &msg, 0) == 1 && tag == 1 && !(msg.msg_flags & MSG_CTRUNC));
    struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
    assert(c && c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_RIGHTS && c->cmsg_len == CMSG_LEN(sizeof(int)));
    int call_fd;
    memcpy(&call_fd, CMSG_DATA(c), sizeof call_fd);
    assert(write(call_fd, "ok", 2) == 2);
    close(call_fd);
}

static void compiler_roundtrip(Word ctx, Word cfg, int peer) {
    assert(!getenv("HIRSEL_COMPILER") && (fcntl(6, F_GETFD) & FD_CLOEXEC));
    Word grant = hirsel_core_entry_grant(cfg, 15, 0);
    assert(grant == 16);
    Outcome opened = hirsel_core_host_io(ctx, 252, grant, 0, 1, 0);
    assert(!opened.status && !opened.error && opened.value && !opened.written);
    if (peer >= 0) answer_compiler(peer);
    Outcome halves = hirsel_core_net_split(ctx, opened.value, 0);
    assert(!halves.status && !halves.error && halves.value && halves.written);
    unsigned char buf[4] = {0};
    Bytes out = {buf, 0, sizeof buf};
    Outcome got = hirsel_core_host_recv_bounded(ctx, halves.value, &out, 2, 0, 0, 0, 0);
    assert(!got.status && !got.error && got.value == 2 && out.len == 2 && !memcmp(buf, "ok", 2));
    hirsel_core_live_socket_drop(ctx, halves.value);
    hirsel_core_live_socket_drop(ctx, halves.written);
}

static uint8_t compiles_place(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    entered++;
    uint8_t factory = 9;
    assert(!enter(ctx, &factory) && factory == 1);
    Word entry = hirsel_core_serving_entry(ctx, 4);
    assert(entry);
    compiler_roundtrip(ctx, cfg, compiler_peer);
    return hirsel_core_place_leave(ctx);
}

static uint8_t compiles_program(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    entered++;
    assert(!hirsel_core_serving_entry(ctx, 4) && !hirsel_core_prepare_session(ctx));
    compiler_roundtrip(ctx, cfg, compiler_peer);
    return 0;
}

static uint8_t compiles_prepare(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    entered++;
    assert(!hirsel_core_serving_entry(ctx, 4));
    Word session = hirsel_core_prepare_session(ctx);
    assert(session && !hirsel_core_prepare_session(ctx));
    hirsel_core_live_socket_drop(ctx, session);
    compiler_roundtrip(ctx, cfg, compiler_peer);
    return 0;
}

static uint8_t lookup_and_compile(Word ctx, Word cfg, Word ignored) {
    (void)ignored;
    assert(write(1, "guest", 5) == 5);
    uint8_t factory;
    assert(!enter(ctx, &factory) && factory);
    Word entry = hirsel_core_serving_entry(ctx, 4);
    Word life = hirsel_core_lifecycle_session(ctx, entry);
    Outcome halves = hirsel_core_net_split(ctx, life, 0);
    assert(!halves.status && !halves.error);
    Word net = hirsel_core_entry_grant(cfg, 1, 0);
    lifecycle_byte(ctx, halves.value, 'a');
    for (unsigned i = 0; i < 2; i++) {
        uint16_t address[9];
        Bytes name = {(unsigned char *)"a.test", 6, 0}, ip = {(unsigned char *)address, 0, 1};
        Outcome r = hirsel_core_host_resolve(ctx, net, &name, &ip, 0, 0, 0, 0);
        assert(!r.status && !r.error && r.value == 1 && ip.len == 1);
        assert(!ip.data[0] && !memcmp(ip.data + 2, (uint8_t[]){192, 0, 2, 7 + i}, 4));
        lifecycle_byte(ctx, halves.value, 'b' + i);
    }
    compiler_roundtrip(ctx, cfg, -1);
    return hirsel_core_place_leave(ctx);
}

static void serving_compiler_cases(const char *cwd) {
    // 1. Hosted serving Place with Compiler on fd 6.
    {
        int comp[2];
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, comp));
        compiler_peer = fcntl(comp[1], F_DUPFD, 30);
        int child_end = fcntl(comp[0], F_DUPFD, 30);
        close(comp[0]), close(comp[1]);
        assert(compiler_peer >= 0 && child_end >= 0 && dup2(child_end, 6) == 6);
        close(child_end);
        assert(!setenv("HIRSEL_COMPILER", "6", 1));
        int a[2], b[2];
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, a) && !socketpair(AF_UNIX, SOCK_STREAM, 0, b));
        control = fcntl(a[1], F_DUPFD, 20);
        front = fcntl(b[1], F_DUPFD, 20);
        int left = fcntl(a[0], F_DUPFD, 20), right = fcntl(b[0], F_DUPFD, 20);
        for (int i = 0; i < 2; i++) close(a[i]), close(b[i]);
        assert(dup2(left, 4) == 4 && dup2(right, 7) == 7);
        close(left), close(right);
        assert(!setenv("HIRSEL_CONTROL_FD", "4", 1) && !setenv("HIRSEL_HOST_IMAGE", IMAGE, 1) && !setenv("HIRSEL_LOG", OP, 1));
        Word views[] = {(Word)plain[0], strlen(plain[0]), (Word)plain[1], strlen(plain[1])};
        Word params[] = {15, 0}, names[] = {(Word)"judge", 5};
        Word input[40] = {1048576, (Word)views, 2, [5]=(Word)1 << 15, [7]=(Word)params, 1, [28]=1};
        entered = released = dropped = 0;
        assert(hirsel_core_os_run(input, (Word)names, compiles_place) == 0 && entered == 1);
        assert(!open_end(front) && !open_end(control) && !open_end(compiler_peer));
        close(4), close(6), close(7), close(front), close(control), close(compiler_peer);
    }

    // 2. Hosted serving non-Place program with Compiler on fd 6.
    {
        int comp[2];
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, comp));
        compiler_peer = fcntl(comp[1], F_DUPFD, 30);
        int child_end = fcntl(comp[0], F_DUPFD, 30);
        close(comp[0]), close(comp[1]);
        assert(compiler_peer >= 0 && child_end >= 0 && dup2(child_end, 6) == 6);
        close(child_end);
        assert(!setenv("HIRSEL_COMPILER", "6", 1));
        int a[2], b[2];
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, a) && !socketpair(AF_UNIX, SOCK_STREAM, 0, b));
        control = fcntl(a[1], F_DUPFD, 20);
        front = fcntl(b[1], F_DUPFD, 20);
        int left = fcntl(a[0], F_DUPFD, 20), right = fcntl(b[0], F_DUPFD, 20);
        for (int i = 0; i < 2; i++) close(a[i]), close(b[i]);
        assert(dup2(left, 4) == 4 && dup2(right, 7) == 7);
        close(left), close(right);
        assert(!setenv("HIRSEL_CONTROL_FD", "4", 1) && !setenv("HIRSEL_HOST_IMAGE", IMAGE, 1) && !setenv("HIRSEL_LOG", OP, 1));
        Word views[] = {(Word)plain[0], strlen(plain[0]), (Word)plain[1], strlen(plain[1])};
        Word params[] = {15, 0}, names[] = {(Word)"judge", 5};
        Word input[40] = {1048576, (Word)views, 2, [5]=(Word)1 << 15, [7]=(Word)params, 1, [28]=0};
        entered = 0;
        assert(hirsel_core_os_run(input, (Word)names, compiles_program) == 0 && entered == 1);
        assert(!open_end(front) && !open_end(control) && !open_end(compiler_peer));
        close(4), close(6), close(7), close(front), close(control), close(compiler_peer);
    }

    // 3. Hosted Prepare on a Place with Compiler on fd 6.
    {
        int comp[2];
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, comp));
        compiler_peer = fcntl(comp[1], F_DUPFD, 30);
        int child_end = fcntl(comp[0], F_DUPFD, 30);
        close(comp[0]), close(comp[1]);
        assert(compiler_peer >= 0 && child_end >= 0 && dup2(child_end, 6) == 6);
        close(child_end);
        assert(!setenv("HIRSEL_COMPILER", "6", 1));
        int a[2], b[2];
        assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, a) && !socketpair(AF_UNIX, SOCK_STREAM, 0, b));
        control = fcntl(a[1], F_DUPFD, 20);
        front = fcntl(b[1], F_DUPFD, 20);
        int left = fcntl(a[0], F_DUPFD, 20), right = fcntl(b[0], F_DUPFD, 20);
        for (int i = 0; i < 2; i++) close(a[i]), close(b[i]);
        assert(dup2(left, 4) == 4 && dup2(right, 7) == 7);
        close(left), close(right);
        assert(!setenv("HIRSEL_CONTROL_FD", "4", 1) && !setenv("HIRSEL_HOST_IMAGE", IMAGE, 1) && !setenv("HIRSEL_LOG", OP, 1));
        const char *prep_argv[] = {"--hirsel-n-place=321", "--hirsel-prepare", cwd,
            "0123456789abcdef0000000000000001", GENERATION, "ff00", NULL};
        Word views[12], count = 0;
        for (; prep_argv[count]; count++) {
            views[2 * count] = (Word)prep_argv[count];
            views[2 * count + 1] = strlen(prep_argv[count]);
        }
        Word dirs[] = {(Word)".", 1}, params[] = {15, 0}, names[] = {(Word)"judge", 5};
        Word input[40] = {1048576, (Word)views, count, (Word)dirs, 1, (Word)1 << 15, [7]=(Word)params, 1, [28]=1};
        entered = 0;
        assert(hirsel_core_os_run(input, (Word)names, compiles_prepare) == 0 && entered == 1);
        assert(!open_end(front) && !open_end(control) && !open_end(compiler_peer));
        close(4), close(6), close(7), close(front), close(control), close(compiler_peer);
    }

    // 4. Full Fleet Place layout: fd 4 lifecycle+resolver channel, fd 6 compiler, fd 7 front, fd 8 places.
    {
        FILE *out = tmpfile(), *err = tmpfile();
        int channel[2], fr[2], life[2], dns[2], comp[2], pl[2];
        assert(out && err
            && !socketpair(AF_UNIX, SOCK_STREAM, 0, channel)
            && !socketpair(AF_UNIX, SOCK_STREAM, 0, fr)
            && !socketpair(AF_UNIX, SOCK_STREAM, 0, life)
            && !socketpair(AF_UNIX, SOCK_STREAM, 0, dns)
            && !socketpair(AF_UNIX, SOCK_STREAM, 0, comp)
            && !socketpair(AF_UNIX, SOCK_STREAM, 0, pl));
        int streams[] = {life[1], dns[1]};
        unsigned char version = 1;
        offer_rights(channel[0], &version, 1, streams, sizeof streams);
        close(life[1]), close(dns[1]);
        assert(write(life[0], "a", 1) == 1);
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) {
            alarm(10);
            assert(dup2(fileno(out), 1) == 1 && dup2(fileno(err), 2) == 2);
            fclose(out), fclose(err);
            int c4 = fcntl(channel[1], F_DUPFD, 30), c6 = fcntl(comp[1], F_DUPFD, 30);
            int c7 = fcntl(fr[1], F_DUPFD, 30), c8 = fcntl(pl[1], F_DUPFD, 30);
            assert(c4 >= 0 && c6 >= 0 && c7 >= 0 && c8 >= 0);
            close(channel[0]), close(channel[1]), close(fr[0]), close(fr[1]);
            close(life[0]), close(dns[0]), close(comp[0]), close(comp[1]), close(pl[0]), close(pl[1]);
            assert(dup2(c4, 4) == 4 && dup2(c6, 6) == 6 && dup2(c7, 7) == 7 && dup2(c8, 8) == 8);
            close(c4), close(c6), close(c7), close(c8);
            assert(!setenv("HIRSEL_CONTROL_FD", "4", 1)
                && !setenv("HIRSEL_HOST_IMAGE", IMAGE, 1)
                && !setenv("HIRSEL_LOG", OP, 1)
                && !setenv("HIRSEL_COMPILER", "6", 1)
                && !setenv("HIRSEL_PLACES", "8:7", 1)
                && !setenv("HIRSEL_RESOLVER_INSTANCE", "00112233445566778899aabbccddeeff", 1));
            Word params[] = {1, 0, 15, 0}, rule[11] = {3, [4]=(Word)"a.test", 6};
            Word names[] = {(Word)"net", 3, (Word)"judge", 5};
            Word args[] = {(Word)plain[0], strlen(plain[0]), (Word)plain[1], strlen(plain[1])};
            Word input[40] = {1048576, (Word)args, 2, [5]=2 | ((Word)1 << 15),
                [7]=(Word)params, 2, (Word)rule, 1, [28]=1};
            _exit(hirsel_core_os_run(input, (Word)names, lookup_and_compile));
        }
        close(channel[0]), close(channel[1]), close(fr[1]), close(comp[1]), close(pl[1]);
        answer_lookup(dns[0], life[0], 0);
        answer_lookup(dns[0], life[0], 1);
        answer_compiler(comp[0]);
        int status;
        assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0);
        char text[256];
        rewind(out), rewind(err);
        assert(fread(text, 1, sizeof text, out) == 5u && !memcmp(text, "guest", 5));
        assert(fread(text, 1, sizeof text, err) == 0u);
        fclose(out), fclose(err);
        close(life[0]), close(dns[0]), close(fr[0]), close(comp[0]), close(pl[0]);
    }

    // 5. Refusals: compiler colliding with fd 4, fd 7, places fd 8, handover fd 18, unused or missing.
    static const struct {
        const char *comp_env;
        bool with_places;
        bool with_handover;
        bool granted;
        const char *want_err;
    } bad[] = {
        {"4", false, false, true, "not started: serving descriptors failed\n"},
        {"7", false, false, true, "not started: serving descriptors failed\n"},
        {"8", true, false, true, "not started: launcher descriptor separation failed\n"},
        {"18", false, true, true, "not started: handover descriptor failed\n"},
        {"6", false, false, false,
            "not started: the launcher's compiler worker is malformed: "
            "HIRSEL_COMPILER is set, but this program has no grant that uses it; "
            "start it with `hirsel launcher run IMAGE`\n"},
        {NULL, false, false, true,
            "not started: grant `judge` needs the launcher's compiler worker; "
            "start it with `hirsel launcher run IMAGE`\n"},
    };
    for (unsigned i = 0; i < sizeof bad / sizeof *bad; i++) {
        FILE *err = tmpfile();
        int a[2], b[2], extra[2];
        assert(err
            && !socketpair(AF_UNIX, SOCK_STREAM, 0, a)
            && !socketpair(AF_UNIX, SOCK_STREAM, 0, b)
            && !socketpair(AF_UNIX, SOCK_STREAM, 0, extra));
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) {
            alarm(10);
            assert(dup2(fileno(err), 2) == 2);
            fclose(err);
            int c4 = fcntl(a[1], F_DUPFD, 30), c7 = fcntl(b[1], F_DUPFD, 30), ce = fcntl(extra[1], F_DUPFD, 30);
            close(a[0]), close(a[1]), close(b[0]), close(b[1]), close(extra[0]), close(extra[1]);
            assert(dup2(c4, 4) == 4 && dup2(c7, 7) == 7);
            close(c4), close(c7);
            if (bad[i].with_places) {
                assert(dup2(ce, 8) == 8 && !setenv("HIRSEL_PLACES", "8:7", 1));
            } else if (bad[i].with_handover) {
                char h[32];
                snprintf(h, sizeof h, "%d:18:0", getppid());
                assert(dup2(ce, 18) == 18 && !setenv("HIRSEL_HANDOVER", h, 1));
            } else {
                assert(dup2(ce, 6) == 6);
            }
            close(ce);
            assert(!setenv("HIRSEL_CONTROL_FD", "4", 1)
                && !setenv("HIRSEL_HOST_IMAGE", IMAGE, 1)
                && !setenv("HIRSEL_LOG", OP, 1));
            if (bad[i].comp_env) assert(!setenv("HIRSEL_COMPILER", bad[i].comp_env, 1));
            else assert(!unsetenv("HIRSEL_COMPILER"));
            Word args[] = {(Word)plain[0], strlen(plain[0]), (Word)plain[1], strlen(plain[1])};
            Word params[] = {15, 0}, names[] = {(Word)"judge", 5};
            Word input[40] = {1048576, (Word)args, 2, [28]=1};
            if (bad[i].granted) {
                input[5] = (Word)1 << 15;
                input[7] = (Word)params;
                input[8] = 1;
            }
            _exit(hirsel_core_os_run(input, bad[i].granted ? (Word)names : 0, compiles_place));
        }
        close(a[1]), close(b[1]), close(extra[1]);
        int status;
        assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 103);
        close(a[0]), close(b[0]), close(extra[0]);
        char got[256] = {0};
        rewind(err);
        size_t n = fread(got, 1, sizeof got - 1, err);
        fclose(err);
        assert(n == strlen(bad[i].want_err) && !strcmp(got, bad[i].want_err));
    }
}

static const char *log_op = OP;
static void launch(Entry entry, const char *fd, const char *host, const char **argv, uint8_t expected) {
    static uint8_t revision[32] = {0x7f, [31] = 0xff};
    int a[2], b[2];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, a) && !socketpair(AF_UNIX, SOCK_STREAM, 0, b));
    control = fcntl(a[1], F_DUPFD, 20);
    front = fcntl(b[1], F_DUPFD, 20);
    int left = fcntl(a[0], F_DUPFD, 20), right = fcntl(b[0], F_DUPFD, 20);
    for (int i = 0; i < 2; i++) close(a[i]), close(b[i]);
    assert(dup2(left, 4) == 4 && dup2(right, 7) == 7);
    close(left), close(right);
    if (fd) setenv("HIRSEL_CONTROL_FD", fd, 1); else unsetenv("HIRSEL_CONTROL_FD");
    if (host) setenv("HIRSEL_HOST_IMAGE", host, 1); else unsetenv("HIRSEL_HOST_IMAGE");
    if (fd && log_op) setenv("HIRSEL_LOG", log_op, 1); else unsetenv("HIRSEL_LOG");
    Word views[24], count = 0;
    for (; argv[count]; count++) {
        views[2 * count] = (Word)argv[count];
        views[2 * count + 1] = strlen(argv[count]);
    }
    Word input[40] = {1048576, (Word)views, count, [11] = (Word)"linux", 5, [27] = (Word)revision, 1};
    Word params[] = {18, 0};
    Word dirs[] = {(Word)".", 1};
    if (entry == prepares) input[3] = (Word)dirs, input[4] = 1;
    if (entry == program) input[28] = 0;
    if (entry == leaf) input[7] = (Word)params, input[8] = 1;
    Word held[][2] = {{11, 0}, {11, 0}, {4, 0}}, names[] = {(Word)"k", 1, (Word)"m", 1, (Word)"out", 3};
    Word bound[] = {(Word)"k", 1, (Word)"file:key", 8, (Word)"stdout_plain", 12,
                    (Word)"m", 1, (Word)"file:key", 8, (Word)"mac", 3};
    struct { uint32_t recipient, sources; Word role[3]; } rule = {1, 64, {0}};
    Word rules[] = {1, (Word)&rule};
    if (entry == says) {
        input[5] = (Word)1 << 57 | (Word)declared << 4, input[6] = 1 | (Word)2 << 32;
        input[7] = (Word)held, input[8] = declared ? 3 : 2;
        input[16] = (Word)bound, input[17] = 2, input[29] = (Word)rules;
    }
    entered = released = dropped = 0;
    assert(hirsel_core_os_run(input, entry == says ? (Word)names : 0, entry) == expected && entered == (expected != 103));
    if (fd && !strcmp(fd, "4") && host) assert(!open_end(front) && !open_end(control));
    close(4), close(7), close(front), close(control);
}

int main(void) {
    fact_word = (Word)fact - (Word)&fact_word;
    release_word = (Word)release - (Word)&release_word;
    transfer_word = (Word)transfer - (Word)&transfer_word;
    dispatch_word = (Word)dispatch - (Word)&dispatch_word;
    char dir[] = "serving-XXXXXX";
    assert(mkdtemp(dir) && !chdir(dir) && !unsetenv("HIRSEL_RESOLVER_INSTANCE"));
    bootstrap(Combined, "");
    bootstrap(BadHandoff, "not started: lifecycle and resolver handoff failed\n");
    bootstrap(Aliased, "not started: lifecycle and resolver handoff failed\n");
    bootstrap(BadConfirmation, "not started: launcher confirmation failed\n");
    const char *full[] = {"--hirsel-n-place=321", "--hirsel-generation=7", "--hirsel-wake",
        "--hirsel-idle=12", "--hirsel-witness=77", "--hirsel-move-envelope=00fe",
        "--hirsel-store-id=0123456789abcdef0000000000000001", NULL, NULL};
    want_release(false);
    launch(serve, "4", IMAGE, full, 0);
    assert(!unlink("made"));
    // A dev session is a role of its own, without a wake flag or supervision.
    want[want_len - 18] = 3;
    memmove(want + want_len - 14, want + want_len - 9, 9);
    want_len -= 5;
    full[7] = "--hirsel-dev-session";
    launch(serve, "4", IMAGE, full, 0);
    assert(!unlink("made"));
    full[7] = "--hirsel-asset-generation=" GENERATION;
    launch(serve, "4", IMAGE, full, 103);
    int tree = open(".", O_RDONLY | O_DIRECTORY);
    char number[12];
    assert(tree >= 0 && snprintf(number, sizeof number, "%d", tree) > 0);
    assert(!setenv("HIRSEL_ASSETS", number, 1));
    want_release(true);
    launch(serve, "4", IMAGE, full, 0);
    assert(!unlink("made"));
    assert(released == 1 && dropped == 1);
    launch(untaken, "4", IMAGE, plain, 0);
    assert(released == 1 && dropped == 1);
    launch(kept, "4", IMAGE, plain, 0);
    assert(released == 1 && dropped == 1);
    outcome = 5;
    {
        int ends[2];
        assert(!pipe(ends));
        int read_end = fcntl(ends[0], F_DUPFD, 30), stream = fcntl(2, F_DUPFD, 30);
        assert(read_end >= 0 && stream >= 0 && dup2(ends[1], 2) == 2);
        close(ends[0]), close(ends[1]);
        launch(kept, "4", IMAGE, plain, 101);
        assert(dup2(stream, 2) == 2 && !close(stream));
        char got[128] = {0};
        const char *expect = "run failed: status 5 (no recorded cause)\n";
        assert(read(read_end, got, sizeof got) == (ssize_t)strlen(expect) && !strcmp(got, expect));
        close(read_end);
    }
    assert(released == 1 && dropped == 1);
    outcome = 0;
    fail_transfer = true;
    launch(kept, "4", IMAGE, plain, 0);
    assert(released == 1 && dropped == 1);
    refusal = 5;
    launch(rejected, "4", IMAGE, plain, 0);
    assert(released == 1 && dropped == 1);
    refusal = 0;
    launch(ordinary, NULL, NULL, plain, 0);
    int key = open("key", O_WRONLY | O_CREAT | O_EXCL, 0600);
    assert(key >= 0 && write(key, "marker", 6) == 6 && !close(key));
    launch(says, "4", IMAGE, plain, 0);
    declared = true;
    launch(says, "4", IMAGE, plain, 0);
    assert(!unlink("key"));
    char cwd[4096];
    assert(getcwd(cwd, sizeof cwd));
    launch(prepares, "4", IMAGE, (const char *[]){"--hirsel-n-place=321", "--hirsel-prepare", cwd,
        "0123456789abcdef0000000000000001", GENERATION, "ff00", NULL}, 0);
    launch(links, "4", IMAGE, plain, 0);
    launch(program, "4", IMAGE, full, 103);
    full[7] = NULL;
    launch(program, "4", IMAGE, full, 0);
    launch(program, "4", IMAGE, (const char *[]){"--hirsel-n-place=321", NULL}, 103);
    launch(program, "4", NULL, plain, 103);
    int places[2];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, places));
    int kept = fcntl(places[0], F_DUPFD, 30);
    offer_link(places[1]);
    close(places[0]), close(places[1]);
    char text[24];
    snprintf(text, sizeof text, "%d:7", kept);
    assert(!setenv("HIRSEL_PLACES", text, 1));
    intake = true;
    launch(links, "4", IMAGE, plain, 0);
    close(link_peer);

    launch(leaf, "4", IMAGE, plain, 103);
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, places));
    kept = fcntl(places[0], F_DUPFD, 30);
    int peer = fcntl(places[1], F_DUPFD, 30);
    close(places[0]), close(places[1]);
    snprintf(text, sizeof text, "%d:7", kept);
    assert(!setenv("HIRSEL_PLACES", text, 1));
    unsigned char answers[144] = {116, [8]=130, [9]=1, [18]=80, [26]='a', [106]=1, [114]='b',
                                  [115]=1, [123]='c', [124]=12, [132]=130, [133]=2,
                                  [142]='o', [143]='k'};
    assert(write(peer, answers, sizeof answers) == sizeof answers);
    launch(leaf, "4", IMAGE, plain, 0);
    unsigned char sent[61], want[61] = {26, [8]=27, [9]=1, [17]=4, [34]=19, [42]=27, [43]=2,
                                            [51]=21, [52]=1, [60]=42};
    assert(recv(peer, sent, sizeof sent, MSG_WAITALL) == sizeof sent);
    assert(!memcmp(sent, want, sizeof want) && read(peer, sent, 1) == 0);
    close(peer);

    // Denied or closed startup seed handshake must refuse start (103), never fault (101).
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, places));
    kept = fcntl(places[0], F_DUPFD, 30);
    peer = fcntl(places[1], F_DUPFD, 30);
    close(places[0]), close(places[1]);
    snprintf(text, sizeof text, "%d:7", kept);
    assert(!setenv("HIRSEL_PLACES", text, 1));
    unsigned char denied[18] = {10, [8]=130, [9]=1, [17]=4};
    assert(write(peer, denied, sizeof denied) == sizeof denied);
    launch(leaf, "4", IMAGE, plain, 103);
    close(peer);

    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, places));
    kept = fcntl(places[0], F_DUPFD, 30);
    close(places[0]), close(places[1]);
    snprintf(text, sizeof text, "%d:7", kept);
    assert(!setenv("HIRSEL_PLACES", text, 1));
    launch(leaf, "4", IMAGE, plain, 103);

    launch(serve, "5", IMAGE, plain, 103);
    launch(serve, "4", NULL, plain, 103);
    const char *wrong[] = {NULL, "", "0000000000000000", "4d2", OP "0"};
    for (unsigned i = 0; i < sizeof wrong / sizeof *wrong; i++) {
        log_op = wrong[i];
        launch(serve, "4", IMAGE, plain, 103);
    }
    log_op = OP;
    char digits[] = IMAGE "0";
    launch(serve, "4", digits, plain, 103);
    digits[63] = 0;
    launch(serve, "4", digits, plain, 103);
    launch(serve, "4", "g" "500000000000000000000000000000000000000000000000000000000000005a", plain, 103);
    launch(serve, "4", IMAGE, (const char *[]){"--hirsel-n-place=321", NULL}, 103);
    launch(serve, "4", IMAGE, (const char *[]){"--hirsel-generation=0", NULL}, 103);
    launch(serve, "4", IMAGE, (const char *[]){"--hirsel-generation=7", "--hirsel-describe", NULL}, 103);
    serving_compiler_cases(cwd);
    assert(!chdir("..") && !rmdir(dir));
    puts("Serving start rights, fields, bindings and refusals passed");
    return 0;
}
