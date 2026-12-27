#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { void *data; Word len, cap; } Buffer;
typedef struct { uint8_t tag; union { uint8_t v4[4]; uint16_t v6[8]; }; } Ip;
_Static_assert(sizeof(Ip) == 18, "Ip layout");
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_host_resolve(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_narrow_begin(Word, Word, Word);
extern Outcome hirsel_core_net_narrow_resolve(Word, Word, Buffer *, Word);
extern Outcome hirsel_core_net_narrow_end(Word, Word, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_causes_drop(Word);
extern bool hirsel_core_direct_yield(Word);
extern void hirsel_core_cancel(Word, Word);
extern Outcome hirsel_core_provide_net(Word, Word, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
extern Outcome hirsel_core_call_word(Word, Word, Word, Word);
extern Outcome hirsel_core_call_payload(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_fill(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_reply(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static Buffer text(char *s) { return (Buffer){s, strlen(s), 0}; }

static Outcome lookup(Word ctx, Word net, char *s, Buffer *out) {
    Buffer name = text(s);
    Outcome r = hirsel_core_host_resolve(ctx, net, &name, out, 0, 0, 0, 0);
    assert(!r.status && !r.written);
    return r;
}

static Outcome narrow(Word ctx, Word net, char *s) {
    Word builder = ok(hirsel_core_net_narrow_begin(ctx, net, 0));
    Buffer pattern = text(s);
    ok(hirsel_core_net_narrow_resolve(ctx, builder, &pattern, 0));
    if (*s) *s = 'x';
    Outcome r = hirsel_core_net_narrow_end(ctx, builder, 0);
    assert(hirsel_core_net_narrow_end(ctx, builder, 0).error == 1);
    assert(hirsel_core_net_narrow_resolve(ctx, builder, &pattern, 0).error == 1);
    return r;
}

static Word layer(Word ctx, Word net, char *first, char *second) {
    Buffer a = text(first), b = text(second);
    Word rows[2][15] = {{2, (Word)&a}, {2, (Word)&b}};
    Buffer rules = {rows, 2, 2};
    return ok(hirsel_core_host_io(ctx, 24, net, &rules, 0, 0));
}

static void layered_resolve(Word ctx, Word net) {
    Ip ips[2] = {0};
    Buffer out = {ips, 0, 2};
    Word parent = layer(ctx, net, "beta.test", "ALPHA.TEST.,outside.example");
    Word child = layer(ctx, parent, "gamma.test", "alpha.test,outside.example");
    Word leaf = layer(ctx, child, "*", "other.test");
    Buffer empty = {0};
    Word none = ok(hirsel_core_host_io(ctx, 24, leaf, &empty, 0, 0));
    assert(lookup(ctx, none, "Alpha.Test", &out).error == 1);
    assert(lookup(ctx, leaf, "gamma.test", &out).error == 1);
    assert(lookup(ctx, leaf, "beta.test", &out).error == 1);
    if (net == 2) assert(lookup(ctx, leaf, "outside.example", &out).error == 1);
    char any[] = "*";
    Word mixed = ok(narrow(ctx, leaf, any));
    assert(lookup(ctx, mixed, "gamma.test", &out).error == 1);
    assert(!out.len);
    assert(ok(lookup(ctx, leaf, "Alpha.Test", &out)) == 2 && out.len == 2);
    assert(!ips[0].tag && ips[0].v4[3] == 7 && ips[1].tag == 1 && ips[1].v6[0] == 0x2001);
}

static void addresses(Word ctx, Word net) {
    layered_resolve(ctx, net);
    Ip ips[3] = {{.v4 = {127,0,0,1}}};
    Buffer out = {ips, 1, 3};
    char rules[] = "*.Test,example.org", exact[] = "ALPHA.TEST.", any[] = "*", bad[] = "foo,,bar";
    assert(narrow(ctx, net, bad).error == 1);
    Word parent = ok(narrow(ctx, net, rules));
    Word child = ok(narrow(ctx, parent, exact));
    Word leaf = ok(narrow(ctx, child, any));
    assert(lookup(ctx, parent, "test", &out).error == 1);
    assert(lookup(ctx, leaf, "beta.test", &out).error == 1);
    assert(lookup(ctx, leaf, "example.org", &out).error == 1);
    assert(lookup(ctx, net, "bad..test", &out).error == 1);
    assert(lookup(ctx, net, "a.0xFF", &out).error == 1);
    assert(lookup(ctx, 3, "Alpha.Test", &out).error == 1);
    assert(out.len == 1);
    assert(ok(lookup(ctx, leaf, "Alpha.Test", &out)) == 2 && out.len == 3);
    assert(!ips[0].tag && !memcmp(ips[0].v4, (uint8_t[]){127,0,0,1}, 4));
    assert(!ips[1].tag && !memcmp(ips[1].v4, (uint8_t[]){192,0,2,7}, 4));
    assert(ips[2].tag == 1 && !memcmp(ips[2].v6, (uint16_t[]){0x2001,0xdb8,0,0,0,0,0,1}, 16));
}

static int request(int channel, char *name, Word capacity) {
    uint8_t service;
    struct iovec iov = {&service, 1};
    union { struct cmsghdr align; char bytes[CMSG_SPACE(sizeof(int))]; } rights;
    struct msghdr msg = {.msg_iov=&iov, .msg_iovlen=1, .msg_control=rights.bytes,
                         .msg_controllen=sizeof rights.bytes};
    assert(recvmsg(channel, &msg, 0) == 1 && service == 1 && !(msg.msg_flags & MSG_CTRUNC));
    struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
    assert(c && c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_RIGHTS);
    assert(c->cmsg_len == CMSG_LEN(sizeof(int)) && !CMSG_NXTHDR(&msg, c));
    int reply;
    memcpy(&reply, CMSG_DATA(c), sizeof reply);
    assert(!(fcntl(reply, F_GETFL) & O_NONBLOCK));
    uint16_t n;
    uint8_t buf[280];
    assert(recv(channel, &n, 2, MSG_WAITALL) == 2 && n == 25 + strlen(name));
    assert(recv(channel, buf, n, MSG_WAITALL) == n);
    for (unsigned i = 0; i < 16; ++i) assert(buf[i] == 17 * i);
    assert(!memcmp(buf + 16, &capacity, 8) && buf[24] == strlen(name));
    assert(!memcmp(buf + 25, name, strlen(name)));
    return reply;
}

static void answer(int channel, char *name, Word capacity, const uint8_t *bytes, size_t n) {
    int fd = request(channel, name, capacity);
    assert(write(fd, bytes, n) == (ssize_t)n);
    close(fd);
}

static void launcher(int channel) {
    const uint8_t ips[] = {0,4,192,0,2,7,6,0x20,1,13,184,0,0,0,0,0,0,0,0,0,0,0,1,0};
    answer(channel, "localhost", 1, (uint8_t[]){0,4,127,0,0,1,0}, 7);
    answer(channel, "Alpha.Test", 2, ips, sizeof ips);
    answer(channel, "Alpha.Test", 2, ips, sizeof ips);
    answer(channel, "blocked.test", 1, (uint8_t[]){2}, 1);
    answer(channel, "again.test", 1, (uint8_t[]){1,253,255,255,255}, 5);
    answer(channel, "io.test", 1, (uint8_t[]){3,EIO,0,0,0}, 5);
    answer(channel, "over.test", 1, ips, sizeof ips);
    answer(channel, "short.test", 1, ips, 4);
    int abandoned = request(channel, "cancel.test", 1);
    uint8_t ignored;
    assert(read(abandoned, &ignored, 1) == 0);
    close(abandoned);
    answer(channel, "empty.test", 1, (uint8_t[]){0,0}, 2);
    char extra;
    assert(read(channel, &extra, 1) == 0);
}

static uint8_t pending(Word ctx, Word *result, Word *input) {
    (void)result;
    Ip ip;
    Buffer buf = {&ip, 0, 1}, name = text("cancel.test");
    Outcome r = hirsel_core_host_resolve(ctx, *input, &name, &buf, 0, 0, 0, 0);
    assert(!buf.len && (r.status == 1 || (!r.status && r.error == 7)));
    return r.status;
}

static uint8_t live(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    assert(fcntl(4, F_GETFD) & FD_CLOEXEC);
    Ip loopback;
    Buffer one = {&loopback, 0, 1};
    assert(lookup(ctx, 2, "other.localhost", &one).error == 1 && !one.len);
    assert(ok(lookup(ctx, 2, "localhost", &one)) == 1 && one.len == 1);
    assert(!loopback.tag && !memcmp(loopback.v4, (uint8_t[]){127,0,0,1}, 4));
    addresses(ctx, 2);
    Ip ip;
    Buffer buf = {&ip, 0, 1}, name = text("late.test");
    char any[] = "*";
    Word wide = ok(narrow(ctx, 2, any));
    assert(lookup(ctx, wide, "outside.example", &buf).error == 1);
    assert(hirsel_core_host_resolve(ctx, 2, &name, &buf, 1, 3, 0, 0).error == 6);
    assert(lookup(ctx, 2, "blocked.test", &buf).error == 1);
    assert(lookup(ctx, 2, "again.test", &buf).error == 3);
    assert(lookup(ctx, 2, "io.test", &buf).error == (8 | (Word)EIO << 32));
    assert(lookup(ctx, 2, "over.test", &buf).error == (8 | (Word)EPROTO << 32));
    assert(lookup(ctx, 2, "short.test", &buf).error == (8 | (Word)EIO << 32));
    Value word = {8,8,8,0};
    // The launcher sees one request: the first cancel arrives before issue.
    for (int issued = 0; issued < 2; ++issued) {
        Spawn s = hirsel_core_spawn(ctx, 10, 65536, &wide, pending, (Layout){word,word}, 0);
        assert(s.task && !s.status && (!issued || hirsel_core_direct_yield(ctx)));
        hirsel_core_cancel(ctx, s.task);
        Word value;
        Join j = hirsel_core_join(ctx, s.task, &value, 0);
        assert(!j.status && j.kind == (issued ? 0 : 2) && (j.causes == 0) == issued);
        if (j.causes) hirsel_core_causes_drop(j.causes);
    }
    assert(ok(lookup(ctx, 2, "empty.test", &buf)) == 0 && !buf.len);
    assert(ok(lookup(ctx, 2, "2001:DB8::1", &buf)) == 1 && buf.len == 1);
    assert(ip.tag == 1 && ip.v6[0] == 0x2001 && ip.v6[7] == 1);
    assert(ok(lookup(ctx, 2, "2001:DB8::1", &buf)) == 0);
    return 0;
}

static uint8_t server(Word ctx, Word *result, Word *input) {
    Word port = *input;
    for (unsigned i = 0; i < 4; ++i) {
        Word call = ok(hirsel_core_port_next(ctx, port, 0));
        assert(call && ok(hirsel_core_call_word(ctx, call, 0, 0)) == 1);
        assert(ok(hirsel_core_call_word(ctx, call, 1, 0)) == 10);
        assert(ok(hirsel_core_call_word(ctx, call, 2, 0)) == 34);
        char bytes[16];
        Buffer name = {bytes, 0, sizeof bytes};
        assert(!ok(hirsel_core_call_payload(ctx, call, 0, &name, 0)));
        assert(name.len == 10 && !memcmp(bytes, "Alpha.Test", 10));
        if (i != 2) {
            uint8_t ips[51] = {[13]=192,0,2,7,1,0x20,1,13,184,[33]=1};
            if (i == 3) memcpy(ips + 17, ips, 17);
            Buffer records = {ips, sizeof ips, 0};
            assert(ok(hirsel_core_port_fill(ctx, port, call, &records, 0)) == 34);
        }
        Outcome r = hirsel_core_port_reply(ctx, port, call, i == 2 ? 1 : 3, i == 2 ? 3 : 2, 0,0,0,0,0,0);
        if (i == 3) { assert(r.status == 1); return r.status; }
        assert(!ok(r));
    }
    *result = 1;
    return 0;
}

static uint8_t served(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Ip ips[2];
    Buffer buf = {ips, 0, 2};
    assert(lookup(ctx, 2, "localhost", &buf).error == 1);
    assert(hirsel_core_net_narrow_begin(ctx, 2, 0).error == 1);
    Outcome port = hirsel_core_provide_net(ctx, 128, 0);
    Value word = {8,8,8,0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port.written, server, (Layout){word,word}, 0);
    assert(s.task && !s.status);
    addresses(ctx, ok(port));
    assert(lookup(ctx, port.value, "Alpha.Test", &buf).error == 3);
    assert(lookup(ctx, port.value, "Alpha.Test", &buf).error == 5 && !buf.len);
    Word value;
    Join j = hirsel_core_join(ctx, s.task, &value, 0);
    assert(!j.status && j.kind == 1 && j.causes);
    hirsel_core_causes_drop(j.causes);
    return 0;
}

static unsigned queries;

int getaddrinfo(const char *name, const char *service, const struct addrinfo *hints,
                struct addrinfo **all) {
    static struct sockaddr_in v4 = {.sin_family = AF_INET};
    static struct sockaddr_in6 v6 = {.sin6_family = AF_INET6};
    static struct addrinfo rows[3];
    __atomic_fetch_add(&queries, 1, __ATOMIC_SEQ_CST);
    assert(!service && hints->ai_family == AF_UNSPEC && hints->ai_socktype == SOCK_STREAM);
    if (!strcmp(name, "absent.test")) return EAI_NONAME;
    if (!strcmp(name, "again.test")) return EAI_AGAIN;
    assert(!strcmp(name, "Alpha.Test") || !strcmp(name, "a.wild.test"));
    memcpy(&v4.sin_addr, (uint8_t[]){192,0,2,7}, 4);
    memcpy(&v6.sin6_addr, (uint8_t[]){0x20,1,13,184,[15]=1}, 16);
    rows[0] = rows[1] = (struct addrinfo){.ai_family = AF_INET, .ai_addr = (void *)&v4};
    rows[2] = (struct addrinfo){.ai_family = AF_INET6, .ai_addr = (void *)&v6};
    rows[0].ai_next = &rows[1];
    rows[1].ai_next = &rows[2];
    *all = rows;
    return 0;
}

void freeaddrinfo(struct addrinfo *all) { assert(all); }

static uint8_t standalone(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Ip ips[3];
    Buffer buf = {ips, 0, 3};
    assert(lookup(ctx, 2, "other.test", &buf).error == 1);
    assert(lookup(ctx, 2, "sub.alpha.test", &buf).error == 1);
    assert(lookup(ctx, 2, "alpha..test", &buf).error == 1);
    assert(lookup(ctx, 2, "alpha.test/", &buf).error == 1);
    assert(lookup(ctx, 2, "", &buf).error == 1);
    assert(!queries && !buf.len);
    assert(ok(lookup(ctx, 2, "Alpha.Test", &buf)) == 2 && buf.len == 2 && queries == 1);
    assert(!ips[0].tag && !memcmp(ips[0].v4, (uint8_t[]){192,0,2,7}, 4));
    assert(ips[1].tag == 1 && !memcmp(ips[1].v6, (uint16_t[]){0x2001,0xdb8,0,0,0,0,0,1}, 16));
    assert(ok(lookup(ctx, 2, "absent.test", &buf)) == 0 && buf.len == 2);
    assert(lookup(ctx, 2, "again.test", &buf).error == 3 && queries == 3);
    assert(lookup(ctx, 2, "wild.test", &buf).error == 1 && queries == 3);
    buf.len = 0;
    assert(ok(lookup(ctx, 2, "a.wild.test", &buf)) == 2 && queries == 4);
    return 0;
}

static uint8_t standalone_any(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Ip ips[2];
    Buffer buf = {ips, 0, 2};
    assert(lookup(ctx, 2, "alpha..test", &buf).error == 1 && !queries);
    assert(ok(lookup(ctx, 2, "Alpha.Test", &buf)) == 2 && queries == 1);
    return 0;
}

typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);

// A Place's Prepare and Install children keep the Net grant and lose its rules.
static uint8_t ruleless(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Ip ips[2];
    Buffer buf = {ips, 0, 2};
    Outcome name = lookup(ctx, 2, "Alpha.Test", &buf);
    Address bound = hirsel_core_host_listen(ctx, 2, 0, 0, 0x7f000001, 0, 1, 0);
    fprintf(stderr, "lookup %zu after %u queries, listen %zu\n", name.error, queries, bound.error);
    assert(name.error == 1 && !queries && !buf.len && bound.error == 1 && !bound.status);
    return 0;
}

static uint8_t unreachable(Word ctx, Word cfg, Word out) {
    (void)ctx; (void)cfg; (void)out;
    assert(0);
    return 0;
}

// A lookup thread may outlive its run and still own a descriptor, so a standalone run gets its
// own process.
static void alone(Word *input, Entry entry) {
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) _exit(hirsel_core_os_run(input, 0, entry));
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && !WEXITSTATUS(status));
}

int main(void) {
    char patterns[] = "*.test,2001:db8:0:0:0:0:0:1";
    Word rules[][11] = {
        {1,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)},
        {0,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)},
        {3, [4]=(Word)"localhost", [5]=9},
        {3, [4]=(Word)patterns, [5]=sizeof patterns - 1}
    };
    Word params[] = {1,0,2,0,9,0};
    Word input[40] = {1048576, [5]=518, [7]=(Word)params, [8]=3, [9]=(Word)rules, [10]=4};
    const char *key = "HIRSEL_RESOLVER_INSTANCE";
    char instance[33];
    for (unsigned i = 0; i < 16; ++i)
        assert(snprintf(instance + 2*i, 3, "%x%X", i, i) == 2);
    assert(!unsetenv(key));
    char granted[] = "alpha.test,absent.test,again.test,*.wild.test", any[] = "*";
    Word named[][11] = {{3, [4]=(Word)granted, [5]=sizeof granted - 1}};
    Word solo[40] = {1048576, [5]=518, [7]=(Word)params, [8]=3, [9]=(Word)named, [10]=1};
    alone(solo, standalone);
    named[0][4] = (Word)any;
    named[0][5] = 1;
    alone(solo, standalone_any);
#define ID "0123456789abcdef0000000000000001"
#define DIGEST "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    const char *children[][5] = {
        {"--hirsel-prepare", "/granted", ID, DIGEST, "ff00"},
        {"--hirsel-store-id=" ID, "--hirsel-install-predecessor=" DIGEST, "--hirsel-install-child=42"},
    };
    Word open[][11] = {{3, [4]=(Word)any, [5]=1}, {1,0,0x7f000001,32 | (65535UL<<32)}};
    Word dir[] = {(Word)"/granted", 8};
    for (unsigned i = 0; i < 2; ++i) {
        Word views[10], n = 0;
        for (; n < 5 && children[i][n]; ++n) {
            views[2*n] = (Word)children[i][n];
            views[2*n + 1] = strlen(children[i][n]);
        }
        Word child[40] = {1048576, (Word)views, n, (Word)dir, 1, 518, [7]=(Word)params, [8]=3,
            [9]=(Word)open, [10]=2, [28]=1};
        alone(child, ruleless);
    }
    Word tasks[] = {9,0};
    Word sim[40] = {1048576, [5]=512, [7]=(Word)tasks, [8]=1};
    assert(!hirsel_core_os_run(sim, 0, served));
    assert(!setenv(key, instance, 1));
    close(4);
    assert(hirsel_core_os_run(input, 0, unreachable) == 103);
    assert(hirsel_core_os_run(sim, 0, unreachable) == 103);
    int wrong = socket(AF_UNIX, SOCK_DGRAM, 0);
    assert(wrong >= 0 && dup2(wrong, 4) == 4);
    if (wrong != 4) close(wrong);
    assert(hirsel_core_os_run(input, 0, unreachable) == 103);
    int pair[2];
    assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, pair));
    if (pair[0] == 4) { pair[0] = dup(pair[0]); assert(pair[0] >= 0); }
    assert(dup2(pair[1], 4) == 4);
    if (pair[1] != 4) close(pair[1]);
    assert(!setenv(key, "xyz", 1));
    assert(hirsel_core_os_run(input, 0, unreachable) == 103);
    assert(!setenv(key, instance, 1));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) { close(4); launcher(pair[0]); _exit(0); }
    close(pair[0]);
    assert(!hirsel_core_os_run(input, 0, live));
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && !WEXITSTATUS(status));
    assert(!queries);
    puts("Launcher resolver frames, authority, address delivery, errors and served Net passed");
}
