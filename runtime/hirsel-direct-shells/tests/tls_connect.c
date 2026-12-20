#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { void *data; Word len, cap; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, void *, uint8_t, Word);
extern Outcome hirsel_core_host_connect(Word, Word, uint8_t, Word, Word, uint16_t, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_split(Word, Word, Word);
extern void hirsel_core_socket_drop(Word, Word);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern Outcome hirsel_core_provide_net(Word, Word, Word);
extern Outcome hirsel_core_provide_clock(Word, Word, Word, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
extern Outcome hirsel_core_call_word(Word, Word, Word, Word);
extern Outcome hirsel_core_call_payload(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_fill(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_reply(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);

#define TLS(code) (9 | ((Word)(code) << 32))
enum Case { PUBLIC, HYBRID, BRIDGE, PRIVATE, PLAIN, MISMATCH, GROUP, CIPHER, AUTH, FLAGS,
            SHORT, FAILED, BAD_INDEX, BAD_NAME, DUPLICATE, BAD_ROOTS, BAD_PIN, BAD_PORT,
            BAD_HOST, WRONG_NET, NO_TLS, BAD_PROFILE, EXPIRED, END };
static const Word error[END] = {
    [MISMATCH]=TLS(11), [GROUP]=TLS(11), [CIPHER]=TLS(11), [AUTH]=TLS(11),
    [FLAGS]=TLS(11), [SHORT]=TLS(11), [FAILED]=5, [BAD_INDEX]=5,
    [BAD_NAME]=TLS(1), [DUPLICATE]=TLS(2), [BAD_ROOTS]=TLS(3), [BAD_PIN]=1,
    [BAD_PORT]=1, [BAD_HOST]=1, [WRONG_NET]=1, [NO_TLS]=1, [BAD_PROFILE]=TLS(11), [EXPIRED]=6
};
static const Word peer[4] = {UINT64_C(0xfedcba9876543210), 2, 3, UINT64_C(0x0123456789abcdef)};

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static Buffer text(char *s) { return (Buffer){s, strlen(s), 0}; }

static Word profile(int i) {
    if (i == PLAIN) return 0;
    if (i == PUBLIC) return 0x100;
    if (i == HYBRID) return 0x101;
    if (i == BAD_PROFILE) return 0x103;
    return 0x102;
}

static Word word(Word ctx, Word call, Word index) {
    return ok(hirsel_core_call_word(ctx, call, index, 0));
}

static Word next(Word ctx, Word port, Word op) {
    Word call = ok(hirsel_core_port_next(ctx, port, 0));
    assert(call && word(ctx, call, 0) == op);
    return call;
}

static void field(Word ctx, Word call, Word index, char *want, Word n) {
    char buf[64];
    Buffer out = {buf, 0, sizeof buf};
    assert(!ok(hirsel_core_call_payload(ctx, call, index, &out, 0)));
    assert(out.len == n && !memcmp(buf, want, n));
}

static void secure(Word ctx, Word port, int i) {
    Word call = next(ctx, port, 6);
    char *name = i == PUBLIC ? "127.0.0.1" : i == HYBRID ? "2001:db8::1" : "alpha.test";
    assert(word(ctx, call, 1) == 77 && word(ctx, call, 2) == strlen(name));
    assert(word(ctx, call, 3) == (i == PUBLIC ? 0 : 12));
    assert(word(ctx, call, 4) == (i != PRIVATE) && word(ctx, call, 6) == profile(i));
    field(ctx, call, 1, name, strlen(name));
    field(ctx, call, 2, "\002h2\010http/1.1", i == PUBLIC ? 0 : 12);
    if (i == FAILED) {
        assert(!ok(hirsel_core_port_reply(ctx, port, call, 1, 5,0,0,0,0,0,0)));
        return;
    }
    uint16_t receipt[] = {profile(i), 0x304, 0x202, 0x1302, 1};
    if (i == PUBLIC) receipt[2] = 0x1d;
    if (i == HYBRID || i == GROUP) receipt[2] = 0x11ec;
    if (i == MISMATCH) receipt[0] = 0x101;
    if (i == CIPHER) receipt[3] = 0x1301;
    if (i == AUTH || i == PRIVATE) receipt[4] = 2;
    if (i == FLAGS) receipt[4] |= 0x100;
    Buffer part = {receipt, 3, 0};
    assert(ok(hirsel_core_port_fill(ctx, port, call, &part, 0)) == (i == PLAIN ? 0 : 3));
    part.data = (char *)receipt + 3;
    part.len = i == SHORT ? 6 : 7;
    assert(ok(hirsel_core_port_fill(ctx, port, call, &part, 0)) == (i == PLAIN ? 0 : part.len));
    Word some = i != PUBLIC, index = i == BAD_INDEX ? 2 : some;
    Outcome reply = hirsel_core_port_reply(ctx, port, call, 11, some, index,
                                          peer[0], peer[1], peer[2], peer[3], 0);
    if (i == BAD_INDEX) {
        Word causes = hirsel_core_causes_take(ctx);
        assert(reply.status == 1 && causes);
        hirsel_core_causes_drop(causes);
    } else assert(!ok(reply));
}

static uint8_t server(Word ctx, Word *result, Word *input) {
    Word port = *input;
    for (int i = 0; i < END; ++i) {
        Word call = next(ctx, port, 0);
        assert(word(ctx, call, 4) == 443);
        assert(!ok(hirsel_core_port_reply(ctx, port, call, 9, 77,0,0,0,8443,0,0)));
        if (i <= BAD_INDEX) secure(ctx, port, i);
        for (Word half = error[i] ? 0 : 1; half <= (error[i] ? 0u : 2u); ++half) {
            call = next(ctx, port, 8);
            assert(word(ctx, call, 1) == 77 && word(ctx, call, 2) == half);
            assert(!ok(hirsel_core_port_reply(ctx, port, call, 0, 0,0,0,0,0,0,0)));
        }
    }
    *result = END;
    return 0;
}

static Word narrow(Word ctx, Word net, char *pattern, Word port, unsigned char *pin) {
    Buffer names = text(pattern), digest = {pin, 32, 0};
    Word row[15] = {1, (Word)&names, port, port, pin != NULL, (Word)&digest};
    Buffer rules = {row, 1, 0};
    return ok(hirsel_core_host_io(ctx, 24, net, &rules, 0, 0));
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    char pem[4096];
    FILE *f = fopen("ca.pem", "rb");
    assert(f);
    Buffer roots = {pem, fread(pem, 1, sizeof pem, f), 0};
    assert(feof(f) && !fclose(f));
    unsigned char digest[32] = {
        0xd4,0xc5,0x60,0x07,0x0b,0x96,0x2c,0x76,0x6d,0xec,0x95,0x1c,0x8c,0xe6,0xa9,0xfb,
        0xa6,0x86,0x9a,0xd8,0x62,0xf8,0x4e,0x34,0x9c,0xd9,0x76,0x26,0xd5,0xc8,0x3c,0xc7
    };
    Outcome port = hirsel_core_provide_net(ctx, 128, 0);
    Word net = ok(port), clock = ok(hirsel_core_provide_clock(ctx, 10, 0, 0));
    Value v = {8,8,8,0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port.written, server, (Layout){v,v}, 0);
    assert(s.task && !s.status);
    for (int i = 0; i < END; ++i) {
        Word socket = ok(hirsel_core_host_connect(ctx, net, 0, 0, 0x7f000001, 443, 0, 0, 0, 0));
        Word trust = i == PRIVATE || i == BAD_ROOTS || i == BAD_PIN;
        Buffer name = text(i == PUBLIC ? "127.0.0.1" : i == HYBRID ? "2001:0DB8::1" :
                           i == BAD_NAME ? "bad..test" : "Alpha.Test.");
        Buffer h2 = text("h2"), http = text("http/1.1"), bad = text("invalid");
        Buffer *items[] = {&h2, i == DUPLICATE ? &h2 : &http};
        Buffer offers = {items, i == PUBLIC ? 0 : 2, 0};
        unsigned char *pin = trust ? digest : NULL;
        if (i == BAD_PIN) digest[0] ^= 1;
        Word scope = narrow(ctx, net, i == BAD_HOST ? "other.test" : "*.test,127.0.0.1,2001:db8::1",
                            i == BAD_PORT ? 8443 : 443, pin);
        scope = narrow(ctx, scope, "*", 443, pin);
        if (i == WRONG_NET) scope = ok(hirsel_core_provide_net(ctx, 128, 0));
        if (i == NO_TLS) scope = ok(hirsel_core_host_io(ctx, 24, net, &(Buffer){0}, 0, 0));
        Word request[14] = {socket, (Word)&name, trust, trust ? (Word)(i == BAD_ROOTS ? &bad : &roots) : 0,
                            (Word)&offers, i != PLAIN, clock, i == EXPIRED ? 10 : 1000, profile(i),
                            99,99,99,99,99};
        Outcome r = hirsel_core_host_io(ctx, 220, scope, request, 0, 0);
        assert(!r.status && r.error == error[i]);
        if (error[i]) {
            assert(!r.value && !r.written);
            for (int j = 9; j < 14; ++j) assert(!request[j]);
            assert(hirsel_core_net_split(ctx, socket, 0).error == 1);
        } else {
            assert(r.value == socket && r.written == (i == PUBLIC ? 0 : 2));
            Word group = i == PUBLIC ? 0x1d : i == HYBRID ? 0x11ec : 0x202;
            Word receipt = 0x304 | group << 16 | (Word)0x1302 << 32 | (trust + 1) << 48;
            assert(request[9] == (i == PLAIN ? 0 : receipt));
            assert(!memcmp(request + 10, peer, sizeof peer));
            Outcome halves = hirsel_core_net_split(ctx, socket, 0);
            hirsel_core_socket_drop(ctx, ok(halves));
            hirsel_core_socket_drop(ctx, halves.written);
        }
    }
    Word done = 0;
    Join j = hirsel_core_join(ctx, s.task, &done, 0);
    assert(!j.status && !j.kind && !j.causes && done == END);
    return 0;
}

int main(void) {
    Word tasks[] = {9,0}, input[40] = {1048576, [5]=512, [7]=(Word)tasks, [8]=1};
    assert(!hirsel_core_os_run(input, 0, exercise));
    puts("Served TLS profiles, ALPN, peer, roots, narrowed grants, deadlines and socket ownership passed");
}
