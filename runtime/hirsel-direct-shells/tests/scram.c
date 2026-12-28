#include "tls_api.h"
#include <pthread.h>
#include <stdbool.h>
#include <time.h>

typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { bool caught; Word site; } Catch;
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern bool hirsel_core_step_enter(Word, Word, Word);
extern Word hirsel_core_step_remaining(Word);
extern void hirsel_core_step_leave(Word);
extern Catch hirsel_core_step_catch(Word);

// RFC 7677, with public framing outside the authentication transcript.
#define NONCE "rOprNGfwEbeRWgbNEkqO"
#define FIRST "n=user,r=" NONCE
#define LONG_NONCE NONCE "%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0"
#define SERVER "r=" LONG_NONCE ",s=W22ZaJ0SNY7soEsUEjb6gQ==,i="
#define PROOF "c=biws,r=" LONG_NONCE ",p=dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ="
#define FINAL "v=6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4="
// The same exchange with other counts, from Python: s = hashlib.pbkdf2_hmac("sha256", b"pencil",
// salt, count), then the proof and the server signature by RFC 5802 section 3 with hmac.digest.
#define PROOF_1000 "c=biws,r=" LONG_NONCE ",p=28arKBDLSB5HezE3mXcmD36MnUG8HPTRuHiG66i6T/o="
#define FINAL_1000 "v=k5zfSu6nzpe5x8uhcEjGnD9dKPcdU0P+NoOrpF9XBvk="
#define PROOF_1 "c=biws,r=" LONG_NONCE ",p=0HpZtX/KXXa0ywYK4tj43Y2SHpuAk6sib0z2ZmNk22Y="
#define FINAL_1 "v=XjTu3KBABgY/OKnhaQwxJb9Vbt2Fj1v+lPuMzeAcqSk="
static const char wire[] = "<[" PROOF "]>";
static const char *const wires[] = {
    wire, wire, wire, "<[" PROOF_1000 "]>", "<[" PROOF_1 "]>", wire,
};
static Buffer text(char *s) { return (Buffer){s, strlen(s), 0}; }

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static Word next(Word ctx, Word port, Word op) {
    Word call = ok(hirsel_core_port_next(ctx, port, 0));
    assert(call && ok(hirsel_core_call_word(ctx, call, 0, 0)) == op);
    return call;
}

static void reply(Word ctx, Word port, Word call, Word tag, Word value, Word code) {
    assert(!ok(hirsel_core_port_reply(ctx, port, call, tag, value, code, 0,0,0,0,0)));
}

static uint8_t server(Word ctx, Word *result, Word *arg) {
    Word port = *arg;
    for (int stream = 0; stream < 2; ++stream) {
        reply(ctx, port, next(ctx, port, 0), 9, 77, 0);
        reply(ctx, port, next(ctx, port, 6), 11, 0, 0);
        if (!stream) {
            for (int round = 0; round < 6; ++round) {
                Word offset = 0;
                while (offset < sizeof wire - 1) {
                    Word call = next(ctx, port, 5);
                    char bytes[sizeof wire];
                    Buffer prefix = {bytes, 0, sizeof bytes}, tail = {0};
                    assert(!ok(hirsel_core_call_payload(ctx, call, 1, &prefix, 0)));
                    assert(!ok(hirsel_core_call_payload(ctx, call, 2, &tail, 0)));
                    assert(!tail.len && prefix.len == sizeof wire - 1 - offset);
                    assert(!memcmp(bytes, wires[round] + offset, prefix.len));
                    if (round == 5) {
                        reply(ctx, port, call, 1, 9, 42);
                        break;
                    }
                    Word taken = offset ? prefix.len : 7;
                    reply(ctx, port, call, 3, taken, 0);
                    offset += taken;
                }
            }
        }
        for (int half = 1; half <= 2; ++half) reply(ctx, port, next(ctx, port, 8), 0, 0, 0);
    }
    *result = 1;
    return 0;
}

static Word seal(Word ctx, char *password, char *scope) {
    Buffer data = text(password), policy = text(scope);
    return ok(hirsel_core_secret_seal(ctx, &data, &policy, 0));
}

static Outcome start(Word ctx, Word *args) {
    return hirsel_core_host_io(ctx, 238, 0, args, 0, 77);
}

// What a host does to end a run: it sets the byte that sockets.hirsel pins in the root context.
static void *end(void *root) {
    nanosleep(&(struct timespec){.tv_nsec = 20000000}, NULL);
    __atomic_store_n((uint8_t *)root + 177, 2, __ATOMIC_RELEASE);
    return NULL;
}

static uint8_t ended(Word ctx, Word *dest, Word *input) {
    (void)dest;
    pthread_t host;
    assert(!pthread_create(&host, NULL, end, (void *)input[0]));
    Outcome r = start(ctx, (Word *)input[1]);
    assert(!pthread_join(host, NULL));
    __atomic_store_n((uint8_t *)input[0] + 177, 0, __ATOMIC_RELEASE);
    assert(r.status == 1 && !r.value && !r.error && !r.written);
    return r.status;
}

// The server names the most iterations it may. The cut call sends nothing, so the exchanges
// that follow still find an unused stream.
static void cut(Word ctx, Word *args) {
    Buffer most = text(SERVER "1000000");
    Word saved = args[3], input[] = {ctx, (Word)args}, value = 0;
    args[3] = (Word)&most;
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, input, ended, (Layout){{16, 8, 16, 0}, {8, 8, 8, 0}}, 0);
    assert(s.task && !s.status);
    Join j = hirsel_core_join(ctx, s.task, &value, 0);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
    args[3] = saved;
}

static Outcome within(Word ctx, Word key, char *client, char *server_first, Word floor, Word ceiling) {
    Buffer a = text(client), b = text(server_first);
    Word args[] = {key, (Word)&a, (Word)&b, floor, ceiling};
    return hirsel_core_host_io(ctx, 238, 0, args, 1, 0);
}

static Outcome length(Word ctx, Word key, char *client, char *server_first) {
    return within(ctx, key, client, server_first, 4096, 1000000);
}

static void check_inputs(Word ctx, Word *args, Word bad) {
    Word key = args[0], saved = args[1];
    args[1] = bad;
    assert(start(ctx, args).error == 1);
    args[1] = saved;
    assert(ok(length(ctx, key, "n,," FIRST, SERVER "4096")) == strlen(PROOF));
    assert(length(ctx, key - 1, "n,," FIRST, SERVER "4096").error == 1);
    assert(length(ctx, key, "n,,n==2D,r=" NONCE, SERVER "4096").error == 2);
    assert(length(ctx, key, "n,,n=,r=short", SERVER "4096").error == 2);
    assert(length(ctx, key, "n,," FIRST, "r=" LONG_NONCE ",s=AB==,i=4096").error == 2);
    assert(length(ctx, key, "n,," FIRST, SERVER "4096,x=").error == 2);
    assert(length(ctx, key, "n,," FIRST, SERVER "04096").error == 2);
    assert(length(ctx, key, "n,," FIRST, SERVER "4095").error == 3);
    assert(length(ctx, key, "p=tls-unique,," FIRST, SERVER "1000001").error == 3);
    assert(length(ctx, key, "p=tls-server-end-point,," FIRST, SERVER "4096").error == 4);
    assert(ok(length(ctx, key, "y,,n=,r=" NONCE, SERVER "1000000,x=one")) == strlen(PROOF));
    assert(ok(within(ctx, key, "n,," FIRST, SERVER "1000001", 4096, 1000001)) == strlen(PROOF));
    assert(length(ctx, key, "n,," FIRST, SERVER "1000").error == 3);
    assert(within(ctx, key, "n,," FIRST, SERVER "999", 1000, 1000).error == 3);
    assert(within(ctx, key, "n,," FIRST, SERVER "0", 1, 1000).error == 3);
    for (Word floor = 0; floor < 3; floor += 2)
        assert(within(ctx, key, "n,," FIRST, SERVER "1", floor, 1).error == 3);
    assert(within(ctx, key, "n,," FIRST, SERVER "0", 0, 1).error == 3);
    args[6] = 4097;
    assert(start(ctx, args).error == 3);
    args[6] = 4096;
    args[7] = 4095;
    assert(start(ctx, args).error == 3);
    args[7] = 4096;
    Word bound1[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound1, 4095));
    assert(start(ctx, args).status == 1);
    Catch c = hirsel_core_step_catch(ctx);
    assert(c.caught && c.site == 77);
    assert(hirsel_core_limit_enter(ctx, 31).ptr);
    Word bound2[6];
    assert(hirsel_core_step_enter(ctx, (Word)bound2, 4096));
    Outcome r = start(ctx, args);
    assert(!r.status && r.error == 6 && r.value == 32 && r.written == 31);
    assert(hirsel_core_step_remaining(ctx) == 0);
    hirsel_core_step_leave(ctx);
    hirsel_core_limit_exit(ctx);
    args[7] = 1000000;
}

static void exchanges(Word ctx, Word *args, Word prepared) {
    for (int i = 0; i < 3; ++i) {
        if (i == 1) args[1] = prepared;
        Word handle = ok(start(ctx, args));
        assert(handle);
        Outcome full = start(ctx, args);
        assert(!full.status && full.error == 6 && full.value == 32 && !full.written);
        char value[] = FINAL ",x=ok";
        if (i == 1) value[2] = '7';
        Buffer final = text(value);
        Word verify[] = {(Word)&final};
        if (i == 2) assert(!ok(hirsel_core_host_io(ctx, 238, handle, NULL, 3, 0)));
        else assert(ok(hirsel_core_host_io(ctx, 238, handle, verify, 2, 0)) == (Word)(i == 0));
        assert(hirsel_core_host_io(ctx, 238, handle, verify, 2, 0).error == 1);
        assert(hirsel_core_host_io(ctx, 238, handle, NULL, 3, 0).error == 1);
    }
    struct { char *server, *final; Word floor; } low[] = {
        {SERVER "1000", FINAL_1000, 1000}, {SERVER "1", FINAL_1, 1},
    };
    Word saved = args[3];
    for (int i = 0; i < 2; ++i) {
        Buffer first = text(low[i].server), final = text(low[i].final);
        Word verify[] = {(Word)&final};
        args[3] = (Word)&first;
        assert(start(ctx, args).error == 3);
        args[6] = low[i].floor;
        Word handle = ok(start(ctx, args));
        assert(ok(hirsel_core_host_io(ctx, 238, handle, verify, 2, 0)) == 1);
        args[6] = 4096;
    }
    args[3] = saved;
    Outcome failed = start(ctx, args);
    assert(!failed.status && failed.error == (5 | ((Word)42 << 32)) && failed.written == 9);
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Outcome port = hirsel_core_provide_net(ctx, 4096, 0);
    Word net = ok(port), clock = ok(hirsel_core_provide_clock(ctx, 10, 0, 0));
    Value v = {8,8,8,0};
    Spawn task = hirsel_core_spawn(ctx, 10, 65536, &port.written, server, (Layout){v,v}, 0);
    assert(task.task && !task.status);
    Word good = seal(ctx, "pencil", "tls_send(*) mac");
    // Fullwidth p and l, with a soft hyphen mapped away.
    Word prepared = seal(ctx, "\xef\xbd\x90" "en\xc2\xad" "ci\xef\xbd\x8c", "tls_send(*.test)");
    Word bad = seal(ctx, "pencil", "tls_send(beta.test) mac");
    for (int stream = 0; stream < 2; ++stream) {
        Word socket = ok(hirsel_core_host_connect(ctx, net, 0,0,0x7f000001,443,0,0,0,0));
        Buffer name = text("alpha.test"), empty = {0};
        Word req[14] = {socket, (Word)&name, 0, 0, (Word)&empty};
        Word tls = ok(hirsel_core_host_io(ctx, 220, net, req, 0, 0));
        Outcome halves = hirsel_core_net_split(ctx, tls, 0);
        Word read = ok(halves), key = halves.written;
        Buffer a = text("n,," FIRST), b = text(SERVER "4096"), before = text("<["), after = text("]>");
        Word args[] = {key, good, (Word)&a, (Word)&b, (Word)&before, (Word)&after, 4096, 1000000, 1, clock, 1000};
        if (!stream) {
            check_inputs(ctx, args, bad);
            cut(ctx, args);
        }
        assert(hirsel_core_limit_enter(ctx, 32).ptr);
        if (!stream) exchanges(ctx, args, prepared);
        else {
            args[10] = 10;
            Outcome late = start(ctx, args);
            assert(!late.status && late.error == 5 && late.written == 6);
        }
        Outcome spent = start(ctx, args);
        assert(!spent.status && spent.error == 5 && spent.written == 5);
        assert(hirsel_core_limit_enter(ctx, 32).ptr);
        hirsel_core_limit_exit(ctx);
        hirsel_core_limit_exit(ctx);
        hirsel_core_socket_drop(ctx, read);
        hirsel_core_socket_drop(ctx, key);
    }
    hirsel_core_secret_drop(ctx, good);
    hirsel_core_secret_drop(ctx, bad);
    hirsel_core_secret_drop(ctx, prepared);
    Word done = 0;
    Join j = hirsel_core_join(ctx, task.task, &done, 0);
    assert(!j.status && !j.kind && !j.causes && done);
    return 0;
}

int main(void) {
    Word tasks[] = {9,0}, input[40] = {1048576, [5]=512, [7]=(Word)tasks, [8]=1};
    assert(!hirsel_core_os_run(input, 0, exercise));
    puts("Direct SCRAM RFC 7677, SASLprep, partial sends, deadlines, refusals and refunds passed");
}
