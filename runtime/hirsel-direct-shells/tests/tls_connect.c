#include "tls_api.h"
#define TLS(code) (9 | ((Word)(code) << 32))
enum Case { PUBLIC, HYBRID, BRIDGE, PRIVATE, PLAIN, PRESENT, PRESENT_RESUMED, PRESENT_TLS12, MISMATCH, GROUP, CIPHER, AUTH, FLAGS,
            SHORT, FAILED, BAD_INDEX, BAD_NAME, DUPLICATE, BAD_ROOTS, BAD_PIN, BAD_PORT,
            BAD_HOST, WRONG_NET, NO_TLS, BAD_PROFILE, EXPIRED, SCOPE, EMPTY_CHAIN, END };
static const Word error[END] = {
    [PRESENT_RESUMED]=TLS(11), [PRESENT_TLS12]=TLS(11), [MISMATCH]=TLS(11), [GROUP]=TLS(11), [CIPHER]=TLS(11), [AUTH]=TLS(11),
    [FLAGS]=TLS(11), [SHORT]=TLS(11), [FAILED]=5, [BAD_INDEX]=5,
    [BAD_NAME]=TLS(1), [DUPLICATE]=TLS(2), [BAD_ROOTS]=TLS(3), [BAD_PIN]=1,
    [BAD_PORT]=1, [BAD_HOST]=1, [WRONG_NET]=1, [NO_TLS]=1, [BAD_PROFILE]=TLS(11), [EXPIRED]=6, [SCOPE]=1, [EMPTY_CHAIN]=TLS(7)
};
static const Word peer[4] = {UINT64_C(0xfedcba9876543210), 2, 3, UINT64_C(0x0123456789abcdef)};

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static Buffer text(char *s) { return (Buffer){s, strlen(s), 0}; }

static Word profile(int i) {
    if (i == PLAIN) return 0;
    if (i == PUBLIC || i == PRESENT_RESUMED || i == PRESENT_TLS12) return 0x100;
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
    int presenting = i == PRESENT || i == PRESENT_RESUMED || i == PRESENT_TLS12;
    Word call = next(ctx, port, presenting ? 30 : 6);
    assert(word(ctx, call, 5) == (presenting ? 14 : 0));
    if (presenting) {
        field(ctx, call, 4, "\x0a\0\0\0\x30\x08\x30\0\x30\0\x03\x02\0\1", 14);
        assert(!word(ctx, call, 7) && !word(ctx, call, 8));
    }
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
    if (i == FLAGS || i == PRESENT_RESUMED) receipt[4] |= 0x100;
    if (i == PRESENT_RESUMED || i == PRESENT_TLS12) receipt[2] = 29;
    if (i == PRESENT_TLS12) { receipt[1] = 0x303; receipt[3] = 0xc02b; }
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

typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
typedef struct { Word count, probes; } Cost;
typedef struct { Word ptr, requested, available; } Allocation;
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);
extern Address hirsel_core_host_accept(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_join(Word, Word, Word, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern Outcome hirsel_core_tls_accept_verified_v2(Word, Word, void *, Word);
extern Cost hirsel_core_test_index_probes(Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);

enum { SERVE, TICKETS, PROFILED, DECLINE, WRONG_USE, EXPIRED_HELLO, BAD_SNI, BAD_OFFER,
       BAD_SELECTION, REJECT, SCENARIOS };

static void released(Word ctx, Word port, Word socket, Word part) {
    Word call = next(ctx, port, 8);
    assert(word(ctx, call, 1) == socket && word(ctx, call, 2) == part);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 0, 0,0,0,0,0,0,0)));
}

// Selected client names, from the served half of tls.accept_verified.
enum { ANY_NAME, NAMED, NAMED_PROFILE, WRONG_NAME, NONCANONICAL, NO_NAME, BAD_RECEIPT, UNCOVERED,
       CERT_FAILED, OTHER_PIN, OTHER_PORT, OTHER_NET, NO_ROOTS, WILDCARD, VERIFIED };
static const struct { char *expected, *staged; Word error; int net; } verified[VERIFIED] = {
    [ANY_NAME]={0, "beta.test", 0, 0},
    [NAMED]={"192.0.2.7", "192.0.2.7", 0, 1},
    [NAMED_PROFILE]={"BETA.TEST.", "beta.test", 0, 1},
    [WRONG_NAME]={"beta.test", "alpha.test", 5, 0},
    [NONCANONICAL]={0, "Beta.test", 5, 0},
    [NO_NAME]={0, "", 5, 0},
    [BAD_RECEIPT]={"beta.test", "beta.test", TLS(11), 0},
    [UNCOVERED]={0, "gamma.test", 5, 1},
    [CERT_FAILED]={0, "", TLS(4<<8), 0},
    [OTHER_PIN]={0, 0, 1, 2},
    [OTHER_PORT]={0, 0, 1, 3},
    [OTHER_NET]={0, 0, 1, 4},
    [NO_ROOTS]={0, 0, TLS(3), 0},
    [WILDCARD]={"*.test", 0, TLS(1), 0}
};
static Word client_nets[5];
static Buffer client_roots;

static void verified_peer(Word ctx, Word port, int i) {
    static const char big[] = "\x0a\0\0\0\x30\x08\x30\0\x30\0\x03\x02\0\1";
    Word call = next(ctx, port, 3);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 9, 77,0,0,0x7f000001,5000,0,0)));
    call = next(ctx, port, 26);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 3, 0,0,0,0,0,0,0)));
    if (verified[i].staged) {
        char *want = i == NAMED ? "192.0.2.7" : verified[i].expected ? "beta.test" : "";
        char pem[4096];
        Buffer roots = {pem, 0, sizeof pem};
        Word shape = i == NAMED_PROFILE || i == BAD_RECEIPT ? 0x101 : 0;
        call = next(ctx, port, 28);
        assert(word(ctx, call, 1) == 77 && word(ctx, call, 2) == 14 && word(ctx, call, 3) == 3);
        assert(word(ctx, call, 4) == client_roots.len && word(ctx, call, 5) == 253);
        assert(word(ctx, call, 6) == shape && word(ctx, call, 7) == strlen(want) && !word(ctx, call, 8));
        field(ctx, call, 1, (char *)big, 14);
        field(ctx, call, 2, "\002h2", 3);
        assert(!ok(hirsel_core_call_payload(ctx, call, 3, &roots, 0)));
        assert(roots.len == client_roots.len && !memcmp(pem, client_roots.data, roots.len));
        field(ctx, call, 4, want, strlen(want));
        if (shape) {
            uint16_t receipt[] = {0x101,0x304,i == BAD_RECEIPT ? 0x1d : 0x11ec,0x1302,2};
            Buffer data = {receipt,10,0};
            assert(ok(hirsel_core_port_fill(ctx, port, call, &data, 0)) == 10);
        }
        Buffer name = text(verified[i].staged);
        assert(ok(hirsel_core_port_fill(ctx, port, call, &name, 0)) == name.len);
        Outcome reply = i == CERT_FAILED ? hirsel_core_port_reply(ctx, port, call, 1,9,4<<8,0,0,0,0,0) :
            hirsel_core_port_reply(ctx, port, call, 11,1,0,peer[0],peer[1],peer[2],peer[3],0);
        if (verified[i].error == 5) {
            Word causes = hirsel_core_causes_take(ctx);
            assert(reply.status && causes);
            hirsel_core_causes_drop(causes);
        } else assert(!ok(reply));
    }
    if (verified[i].error) released(ctx, port, 77, 0);
    else {
        released(ctx, port, 77, 1);
        released(ctx, port, 77, 2);
    }
}

static uint8_t scripted_peer(Word ctx, Word *result, Word *input) {
    Word port = *input, call = next(ctx, port, 2);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 10, 7,0,0,0x7f000001,443,0,0)));
    for (int i = 0; i < SCENARIOS; i++) {
        call = next(ctx, port, 3);
        assert(word(ctx, call, 1) == 7);
        assert(!ok(hirsel_core_port_reply(ctx, port, call, 9, 77,0,0,0x7f000001,5000,0,0)));
        if (i != EXPIRED_HELLO) {
            call = next(ctx, port, 26);
            assert(word(ctx, call, 1) == 77 && word(ctx, call, 2) == 65788);
            Buffer name = text(i == BAD_SNI ? "Alpha.test" : "alpha.test");
            Buffer alpn = text(i == BAD_OFFER ? "\003h2" : "\002h2\010http/1.1");
            assert(ok(hirsel_core_port_fill(ctx, port, call, &name, 0)) == name.len);
            assert(ok(hirsel_core_port_fill(ctx, port, call, &alpn, 0)) == alpn.len);
            Outcome reply = hirsel_core_port_reply(ctx, port, call, 3, name.len,0,0,0,0,0,0);
            if (i == BAD_SNI || i == BAD_OFFER) {
                Word causes = hirsel_core_causes_take(ctx);
                assert(reply.status && causes);
                hirsel_core_causes_drop(causes);
            } else assert(!ok(reply));
        }
        if (i <= PROFILED || i == BAD_SELECTION || i == REJECT) {
            call = next(ctx, port, 27);
            assert(word(ctx, call, 1) == 77 && word(ctx, call, 2) == 14 && word(ctx, call, 3) == 12);
            for (Word j = 4; j < 11; j++) assert(word(ctx, call, j) == (j == 6 && i == PROFILED ? 0x101 : 0));
            field(ctx, call, 1, "\x0a\0\0\0\x30\x08\x30\0\x30\0\x03\x02\0\1", 14);
            field(ctx, call, 2, "\010http/1.1\002h2", 12);
            if (i == PROFILED) {
                uint16_t receipt[] = {0x101,0x304,0x11ec,0x1302,3};
                Buffer data = {receipt,10,0};
                assert(ok(hirsel_core_port_fill(ctx, port, call, &data, 0)) == 10);
            }
            Outcome reply = i == REJECT ? hirsel_core_port_reply(ctx, port, call, 1,9,7,0,0,0,0,0) :
                hirsel_core_port_reply(ctx, port, call, 19,1,i == BAD_SELECTION ? 2 : 1,0,0,0,0,0);
            if (i == BAD_SELECTION) {
                Word causes = hirsel_core_causes_take(ctx);
                assert(reply.status && causes);
                hirsel_core_causes_drop(causes);
            } else assert(!ok(reply));
        }
        if (i <= PROFILED) {
            released(ctx, port, 77, 1);
            released(ctx, port, 77, 2);
        } else released(ctx, port, 77, 0);
    }
    for (int i = 0; i < VERIFIED; i++) verified_peer(ctx, port, i);
    released(ctx, port, 7, 0);
    *result = SCENARIOS;
    return 0;
}

static Word narrow_client(Word ctx, Word net, char *pattern, Word port, unsigned char *pin) {
    Buffer names = text(pattern), digest = {pin, 32, 0};
    Word row[15] = {4, (Word)&names, port, port, (Word)&digest};
    Buffer rules = {row, 1, 0};
    return ok(hirsel_core_host_io(ctx, 24, net, &rules, 0, 0));
}

static void gone(Word ctx, Outcome r) {
    Word causes = hirsel_core_causes_take(ctx);
    assert(r.status == 1 && !r.value && !r.error && !r.written && causes);
    hirsel_core_causes_drop(causes);
}

static void check_verified(Word ctx, Word net, Word listener, Word clock, unsigned char *pin) {
    unsigned char other[32] = {0};
    client_nets[0] = net;
    client_nets[1] = narrow_client(ctx, net, "beta.test,192.0.2.7", 443, pin);
    client_nets[2] = narrow_client(ctx, net, "*", 443, other);
    client_nets[3] = narrow_client(ctx, net, "*", 5000, pin);
    client_nets[4] = ok(hirsel_core_provide_net(ctx, 128, 0));
    for (int i = 0; i < VERIFIED; i++) {
        Address a = hirsel_core_host_accept(ctx, listener, 0,0,0,0);
        assert(!a.status && !a.error);
        Word input[] = {a.value, 0,0,0};
        Word h = ok(hirsel_core_host_io(ctx, 224, 0, input, 0, 0));
        Buffer cert = {"\x30\x08\x30\0\x30\0\x03\x02\0\1",10,0}, *parts[] = {&cert};
        Buffer chain = {parts,1,0}, material = text("key"), policy = text("tls_serve");
        Buffer h2 = text("h2"), *list[] = {&h2}, alpn = {list,1,0}, bad = text("invalid");
        Buffer name = text(verified[i].expected ? verified[i].expected : "");
        Word key = ok(hirsel_core_secret_seal(ctx, &material, &policy, 0));
        Word shape = i == NAMED_PROFILE || i == BAD_RECEIPT ? 0x101 : 0;
        Word args[] = {h,(Word)&chain,key,(Word)&alpn,1,clock,1000,shape,99,client_nets[verified[i].net],
                       (Word)(i == NO_ROOTS ? &bad : &client_roots),verified[i].expected != NULL,(Word)&name,99,99,99,99};
        Outcome r = hirsel_core_host_io(ctx, 224, 0, args, 5, 0);
        hirsel_core_secret_drop(ctx, key);
        if (r.error != verified[i].error) fprintf(stderr, "verified %d: %lx\n", i, r.error);
        assert(!r.status && r.error == verified[i].error);
        if (r.error) {
            assert(!r.value && !args[8] && !args[13] && !args[14] && !args[15] && !args[16]);
            gone(ctx, hirsel_core_net_split(ctx, a.value, 0));
            continue;
        }
        assert(r.value == a.value && r.written == 1 && !memcmp(args + 13, peer, sizeof peer));
        assert(args[8] == (shape ? UINT64_C(0x0402130211ec0304) : 0));
        Outcome halves = hirsel_core_net_split(ctx, r.value, 0);
        named(ctx, halves.written, verified[i].staged);
        char *scope[] = {i == NAMED ? "tls_send(192.0.2.7)" : "tls_send(beta.test)", "tls_send(alpha.test)"};
        for (int j = 0; j < 2; j++) {
            Buffer password = text("pencil"), use = text(scope[j]);
            Buffer first = text("n,,n=user,r=rOprNGfwEbeRWgbNEkqO");
            Buffer last = text("r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096");
            Buffer bound = text("p=tls-server-end-point,,n=user,r=rOprNGfwEbeRWgbNEkqO"), none = {0};
            Word secret = ok(hirsel_core_secret_seal(ctx, &password, &use, 0));
            Word proof[] = {halves.written, secret, (Word)&first, (Word)&last, (Word)&none, (Word)&none, 4096, 1000000, 1, clock, 10};
            proof[2] = (Word)&bound;
            assert(hirsel_core_host_io(ctx, 238, 0, proof, 0, 0).error == (j ? 1u : 4u));
            proof[2] = (Word)&first;
            // An admitted name reaches the send, whose deadline has passed.
            Outcome sent = hirsel_core_host_io(ctx, 238, 0, proof, 0, 0);
            assert(!sent.status && sent.error == (j ? 1u : 5u) && sent.written == (j ? 0u : 6u));
            if (j == 0) {
                Outcome blocked = hirsel_core_host_send_pair(ctx, halves.written, &none, &none, 0, 0, 0, 0);
                assert(!blocked.status && blocked.error == 5 && !blocked.value && !blocked.written);
            }
            hirsel_core_secret_drop(ctx, secret);
        }
        hirsel_core_socket_drop(ctx, halves.value);
        hirsel_core_socket_drop(ctx, halves.written);
    }
}

static void served_listener(Word ctx, Word net, Word port, Word clock, unsigned char *pin) {
    Value v = {8,8,8,0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port, scripted_peer, (Layout){v,v}, 0);
    assert(s.task && !s.status);
    Address listener = hirsel_core_host_listen(ctx, net, 0,0,0x7f000001,443,4,0);
    assert(!listener.error && !listener.status);
    for (int i = 0; i < SCENARIOS; i++) {
        Address a = hirsel_core_host_accept(ctx, listener.value, 0,0,0,0);
        assert(!a.status && !a.error);
        Word input[] = {a.value, 1, clock, i == EXPIRED_HELLO ? 10 : 1000};
        Outcome hello = hirsel_core_host_io(ctx, 224, 0, input, 0, 0);
        if (i == EXPIRED_HELLO || i == BAD_SNI || i == BAD_OFFER) {
            assert(!hello.status && hello.error == (i == EXPIRED_HELLO ? 6u : 5u));
            continue;
        }
        Buffer b = {0};
        Word h = ok(hello), view[] = {h, (Word)&b};
        assert(h && hirsel_core_net_split(ctx, a.value, 0).error == 1);
        assert(ok(hirsel_core_host_io(ctx, 224, 0, view, 1, 0)) == (Word)&b);
        assert(b.len == 10 && !b.cap && !memcmp(b.data, "alpha.test", 10));
        assert(ok(hirsel_core_host_io(ctx, 224, 0, view, 2, 0)) == (Word)&b);
        Buffer **items = b.data;
        assert(b.len == 2 && !b.cap && items[0]->len == 2 && !memcmp(items[0]->data, "h2", 2));
        assert(items[1]->len == 8 && !memcmp(items[1]->data, "http/1.1", 8));
        if (i == DECLINE) {
            hirsel_core_hostfile_drop(ctx, h);
        } else {
            Buffer cert = {"\x30\x08\x30\0\x30\0\x03\x02\0\1",10,0}, *parts[] = {&cert};
            Buffer chain = {parts,1,0}, material = text("key"), policy = text(i == WRONG_USE ? "mac" : "tls_serve");
            Word key = ok(hirsel_core_secret_seal(ctx, &material, &policy, 0));
            Buffer h2 = text("h2"), http = text("http/1.1"), *list[] = {&http, &h2};
            Buffer alpn = {list,2,0}, keys = {0};
            Word args[] = {h,(Word)&chain,key,(Word)&alpn,1,clock,1000,i == PROFILED ? 0x101 : 0,0,(Word)&keys};
            Outcome r = hirsel_core_host_io(ctx, 224, 0, args, i == TICKETS ? 4 : 3, 0);
            hirsel_core_secret_drop(ctx, key);
            if (i <= PROFILED) {
                assert(ok(r) == a.value && r.written == 2);
                assert(args[8] == (i == PROFILED ? UINT64_C(0x0003130211ec0304) : 0));
                Outcome halves = hirsel_core_net_split(ctx, r.value, 0);
                named(ctx, halves.written, "");
                assert(hirsel_core_net_join(ctx, ok(halves), halves.written, 0).error == 1);
                hirsel_core_socket_drop(ctx, halves.value);
                hirsel_core_socket_drop(ctx, halves.written);
            } else assert(!r.status && r.error == (i == WRONG_USE ? 1 : i == REJECT ? TLS(7) : 5));
        }
        assert(hirsel_core_host_io(ctx, 224, 0, view, 1, 0).error == 1);
        hirsel_core_hostfile_drop(ctx, h);
    }
    check_verified(ctx, net, listener.value, clock, pin);
    hirsel_core_socket_drop(ctx, listener.value);
    Word done = 0;
    Join j = hirsel_core_join(ctx, s.task, &done, 0);
    assert(!j.status && !j.kind && !j.causes && done == SCENARIOS);
}

static Word narrow(Word ctx, Word net, char *pattern, Word port, unsigned char *pin) {
    Buffer names = text(pattern), digest = {pin, 32, 0};
    Word row[15] = {1, (Word)&names, port, port, pin != NULL, (Word)&digest};
    Buffer rules = {row, 1, 0};
    return ok(hirsel_core_host_io(ctx, 24, net, &rules, 0, 0));
}

static uint8_t tunnel_server(Word ctx, Word *result, Word *input) {
    Word port = *input;
    Word call = next(ctx, port, 0);
    assert(word(ctx, call, 4) == 443);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 9, 88, 0, 0, 0, 8443, 0, 0)));
    static const char *const names[2] = {"outer.test", "inner.test"};
    for (int i = 0; i < 2; ++i) {
        call = next(ctx, port, 6);
        assert(word(ctx, call, 1) == 88 && word(ctx, call, 2) == strlen(names[i]));
        field(ctx, call, 1, (char *)names[i], strlen(names[i]));
        assert(!ok(hirsel_core_port_reply(ctx, port, call, 11, 0, 0, peer[0], peer[1], peer[2], peer[3], 0)));
    }
    released(ctx, port, 88, 1);
    released(ctx, port, 88, 2);
    *result = 2;
    return 0;
}

static void check_tunnel_reregister(Word ctx, Word net, Word port, Word clock) {
    Value v = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port, tunnel_server, (Layout){v, v}, 0);
    assert(s.task && !s.status);
    Word scope = narrow(ctx, net, "*.test", 443, NULL);
    Word base = hirsel_core_test_index_probes(ctx, 3).count;
    Word socket = ok(hirsel_core_host_connect(ctx, net, 0, 0, 0x7f000001, 443, 0, 0, 0, 0));
    Buffer outer_name = text("outer.test"), inner_name = text("inner.test"), offers = {0};
    Word outer_req[16] = {socket, (Word)&outer_name, 0, 0, (Word)&offers, 0, clock, 1000, 0};
    Outcome r = hirsel_core_host_io(ctx, 220, scope, outer_req, 0, 0);
    assert(ok(r) == socket && !r.written);
    assert(hirsel_core_test_index_probes(ctx, 3).count == base + 1);
    Outcome halves = hirsel_core_net_split(ctx, socket, 0);
    Word read_half = ok(halves), write_half = halves.written;
    named(ctx, write_half, "outer.test");
    Word inner_req[16] = {read_half, (Word)&inner_name, 0, 0, (Word)&offers, 0, clock, 1000, 0,
                          0, 0, 0, 0, 0, write_half, 0};
    r = hirsel_core_host_io(ctx, 220, scope, inner_req, 2, 0);
    assert(ok(r) == socket && !r.written);
    assert(hirsel_core_test_index_probes(ctx, 3).count == base + 1);
    halves = hirsel_core_net_split(ctx, socket, 0);
    read_half = ok(halves);
    write_half = halves.written;
    named(ctx, write_half, "inner.test");
    // A third nested tunnel must be denied and drop both halves, releasing the inner writer.
    Word third_req[16] = {read_half, (Word)&inner_name, 0, 0, (Word)&offers, 0, clock, 1000, 0,
                          0, 0, 0, 0, 0, write_half, 0};
    Outcome denied_third = hirsel_core_host_io(ctx, 220, scope, third_req, 2, 0);
    assert(!denied_third.status && denied_third.error == 1 && !denied_third.value && !denied_third.written);
    assert(hirsel_core_test_index_probes(ctx, 3).count == base);
    Buffer absent = {0};
    assert(hirsel_core_host_io(ctx, 224, 0, (Word[]){write_half, (Word)&absent}, 6, 0).error == 1);
    Word done = 0;
    Join j = hirsel_core_join(ctx, s.task, &done, 0);
    assert(!j.status && !j.kind && !j.causes && done == 2);
}

static uint8_t duplicate_accept_server(Word ctx, Word *result, Word *input) {
    Word port = *input;
    Word call = next(ctx, port, 2);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 10, 9, 0, 0, 0x7f000001, 443, 0, 0)));
    call = next(ctx, port, 3);
    assert(word(ctx, call, 1) == 9);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 9, 99, 0, 0, 0x7f000001, 5000, 0, 0)));
    call = next(ctx, port, 26);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 3, 0, 0, 0, 0, 0, 0, 0)));
    call = next(ctx, port, 28);
    Buffer name = text("beta.test");
    assert(ok(hirsel_core_port_fill(ctx, port, call, &name, 0)) == name.len);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 11, 1, 0, peer[0], peer[1], peer[2], peer[3], 0)));
    // Duplicate accept_verified_v2 must be rejected before dispatch_until, so the next ops are releases.
    released(ctx, port, 99, 1);
    released(ctx, port, 99, 2);
    released(ctx, port, 9, 0);
    *result = 1;
    return 0;
}

static void check_duplicate_accept_verified(Word ctx, Word net, Word port, Word clock) {
    Value v = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port, duplicate_accept_server, (Layout){v, v}, 0);
    assert(s.task && !s.status);
    Address listener = hirsel_core_host_listen(ctx, net, 0, 0, 0x7f000001, 443, 4, 0);
    assert(!listener.error && !listener.status);
    Address a = hirsel_core_host_accept(ctx, listener.value, 0, 0, 0, 0);
    assert(!a.status && !a.error);
    Word base = hirsel_core_test_index_probes(ctx, 3).count;
    Word input[] = {a.value, 0, 0, 0};
    Word h = ok(hirsel_core_host_io(ctx, 224, 0, input, 0, 0));
    Buffer cert = {"\x30\x08\x30\0\x30\0\x03\x02\0\1", 10, 0}, *parts[] = {&cert};
    Buffer chain = {parts, 1, 0}, material = text("key"), policy = text("tls_serve");
    Buffer h2 = text("h2"), *list[] = {&h2}, alpn = {list, 1, 0}, empty = text("");
    Word key = ok(hirsel_core_secret_seal(ctx, &material, &policy, 0));
    Word args[] = {h, (Word)&chain, key, (Word)&alpn, 1, clock, 1000, 0, 99, net,
                   (Word)&client_roots, 0, (Word)&empty, 99, 99, 99, 99};
    Outcome first = hirsel_core_host_io(ctx, 224, 0, args, 5, 0);
    assert(ok(first) == a.value && first.written == 1);
    Word dup_args[] = {a.value, (Word)&chain, key, (Word)&alpn, 1, clock, 1000, 0, 99, net,
                       (Word)&client_roots, 0, (Word)&empty, 99, 99, 99, 99};
    Outcome dup = hirsel_core_tls_accept_verified_v2(ctx, a.value, dup_args, 0);
    assert(!dup.status && dup.error == 1 && !dup.value && !dup.written);
    hirsel_core_secret_drop(ctx, key);
    assert(hirsel_core_test_index_probes(ctx, 3).count == base + 1);
    Outcome halves = hirsel_core_net_split(ctx, a.value, 0);
    named(ctx, halves.written, "beta.test");
    hirsel_core_socket_drop(ctx, ok(halves));
    hirsel_core_socket_drop(ctx, halves.written);
    assert(hirsel_core_test_index_probes(ctx, 3).count == base);
    hirsel_core_socket_drop(ctx, listener.value);
    Word done = 0;
    Join j = hirsel_core_join(ctx, s.task, &done, 0);
    assert(!j.status && !j.kind && !j.causes && done == 1);
}

static uint8_t withdrawn_verified_server(Word ctx, Word *result, Word *input) {
    Word port = *input;
    Word call = next(ctx, port, 2);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 10, 11, 0, 0, 0x7f000001, 443, 0, 0)));
    call = next(ctx, port, 3);
    assert(word(ctx, call, 1) == 11);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 9, 111, 0, 0, 0x7f000001, 5000, 0, 0)));
    call = next(ctx, port, 26);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 3, 0, 0, 0, 0, 0, 0, 0)));
    call = next(ctx, port, 28);
    Buffer name = text("withdrawn.test");
    assert(ok(hirsel_core_port_fill(ctx, port, call, &name, 0)) == name.len);
    assert(!ok(hirsel_core_port_reply(ctx, port, call, 11, 1, 0, peer[0], peer[1], peer[2], peer[3], 0)));
    *result = 1;
    return 0;
}

static void check_post_withdrawal_verified_name(Word ctx, Word clock) {
    Word base = hirsel_core_test_index_probes(ctx, 3).count;
    assert(hirsel_core_limit_enter(ctx, 262144).ptr);
    Outcome port = hirsel_core_provide_net(ctx, 128, 0);
    Word net = ok(port);
    Value v = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &port.written, withdrawn_verified_server, (Layout){v, v}, 0);
    assert(s.task && !s.status);
    Address listener = hirsel_core_host_listen(ctx, net, 0, 0, 0x7f000001, 443, 4, 0);
    assert(!listener.error && !listener.status);
    Address a = hirsel_core_host_accept(ctx, listener.value, 0, 0, 0, 0);
    assert(!a.status && !a.error);
    Word input[] = {a.value, 0, 0, 0};
    Word h = ok(hirsel_core_host_io(ctx, 224, 0, input, 0, 0));
    Buffer cert = {"\x30\x08\x30\0\x30\0\x03\x02\0\1", 10, 0}, *parts[] = {&cert};
    Buffer chain = {parts, 1, 0}, material = text("key"), policy = text("tls_serve");
    Buffer h2 = text("h2"), *list[] = {&h2}, alpn = {list, 1, 0}, empty = text("");
    Word key = ok(hirsel_core_secret_seal(ctx, &material, &policy, 0));
    Word args[] = {h, (Word)&chain, key, (Word)&alpn, 1, clock, 1000, 0, 99, net,
                   (Word)&client_roots, 0, (Word)&empty, 99, 99, 99, 99};
    Outcome r = hirsel_core_host_io(ctx, 224, 0, args, 5, 0);
    hirsel_core_secret_drop(ctx, key);
    assert(ok(r) == a.value && r.written == 1);
    Outcome halves = hirsel_core_net_split(ctx, a.value, 0);
    Word read_half = ok(halves), write_half = halves.written;
    Word done = 0;
    Join j = hirsel_core_join(ctx, s.task, &done, 0);
    assert(!j.status && !j.kind && !j.causes && done == 1);
    assert(hirsel_core_test_index_probes(ctx, 3).count == base + 1);
    // Exiting the limit withdraws the port and removes its socket row; the kind-17 writer must outlive it.
    hirsel_core_limit_exit(ctx);
    Buffer none = {0};
    gone(ctx, hirsel_core_host_send_pair(ctx, write_half, &none, &none, 0, 0, 0, 0));
    named(ctx, write_half, "withdrawn.test");
    hirsel_core_socket_drop(ctx, read_half);
    named(ctx, write_half, "withdrawn.test");
    assert(hirsel_core_test_index_probes(ctx, 3).count == base + 1);
    hirsel_core_socket_drop(ctx, write_half);
    assert(hirsel_core_test_index_probes(ctx, 3).count == base);
    Buffer absent = {0};
    assert(hirsel_core_host_io(ctx, 224, 0, (Word[]){write_half, (Word)&absent}, 6, 0).error == 1);
    hirsel_core_socket_drop(ctx, listener.value);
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
        Buffer cert = {"\x30\x08\x30\0\x30\0\x03\x02\0\1",10,0}, *parts[] = {&cert};
        Buffer chain = {parts, i == EMPTY_CHAIN ? 0 : 1, 0}, material = text("local credential");
        Buffer policy = text(i == SCOPE ? "mac mtls_client_id(beta.test)" : "mac mtls_client_id(alpha.test)");
        Word key = ok(hirsel_core_secret_seal(ctx, &material, &policy, 0));
        Word request[16] = {socket, (Word)&name, trust, trust ? (Word)(i == BAD_ROOTS ? &bad : &roots) : 0,
                            (Word)&offers, i != PLAIN, clock, i == EXPIRED ? 10 : 1000, profile(i),
                            99,99,99,99,99,(Word)&chain,key};
        Outcome r = hirsel_core_host_io(ctx, 220, scope, request, (i >= PRESENT && i <= PRESENT_TLS12) || i >= SCOPE, 0);
        hirsel_core_secret_drop(ctx, key);
        assert(!r.status && r.error == error[i]);
        if (error[i]) {
            assert(!r.value && !r.written);
            for (int j = 9; j < 14; ++j) assert(!request[j]);
            gone(ctx, hirsel_core_net_split(ctx, socket, 0));
        } else {
            assert(r.value == socket && r.written == (i == PUBLIC ? 0 : 2));
            Word group = i == PUBLIC ? 0x1d : i == HYBRID ? 0x11ec : 0x202;
            Word receipt = 0x304 | group << 16 | (Word)0x1302 << 32 | (trust + 1) << 48;
            if (i == PRESENT) receipt |= (Word)1 << 58;
            assert(request[9] == (i == PLAIN ? 0 : receipt));
            assert(!memcmp(request + 10, peer, sizeof peer));
            Outcome halves = hirsel_core_net_split(ctx, socket, 0);
            named(ctx, halves.written, i == PUBLIC ? "127.0.0.1" : i == HYBRID ? "2001:db8::1" : "alpha.test");
            hirsel_core_socket_drop(ctx, ok(halves));
            hirsel_core_socket_drop(ctx, halves.written);
            Buffer gone;
            assert(hirsel_core_host_io(ctx, 224, 0, (Word[]){halves.written, (Word)&gone}, 6, 0).error == 1);
        }
    }
    Word done = 0;
    Join j = hirsel_core_join(ctx, s.task, &done, 0);
    assert(!j.status && !j.kind && !j.causes && done == END);
    digest[0] ^= 1;
    client_roots = roots;
    served_listener(ctx, net, port.written, clock, digest);
    check_tunnel_reregister(ctx, net, port.written, clock);
    check_duplicate_accept_verified(ctx, net, port.written, clock);
    check_post_withdrawal_verified_name(ctx, clock);
    return 0;
}

int main(void) {
    Word tasks[] = {9,0}, input[40] = {1048576, [5]=512, [7]=(Word)tasks, [8]=1};
    assert(!hirsel_core_os_run(input, 0, exercise));
    puts("Served TLS profiles, ALPN, peer, roots, narrowed grants, deadlines and socket ownership passed");
}
