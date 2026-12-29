#define _GNU_SOURCE
#include "tls_api.h"
#include "tls_tickets.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <malloc.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdbool.h>
#include <stdlib.h>
#include <unistd.h>
#include <sys/inotify.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#if defined(__x86_64__)
#include <cpuid.h>
#elif defined(__aarch64__)
#include <sys/auxv.h>
#include <asm/hwcap.h>
#endif

extern Word hirsel_core_aes_mode(void);

static void check_aes_dispatch(void) {
    Word expected = 0;
#if defined(__x86_64__)
    unsigned a, b, c, d;
    if (__builtin_cpu_supports("aes") && __builtin_cpu_supports("pclmul")) {
        expected = 1;
        if (__builtin_cpu_supports("avx2") && __get_cpuid_count(7, 0, &a, &b, &c, &d)
            && (c & bit_VAES) && (c & bit_VPCLMULQDQ)) expected = 2;
    }
#elif defined(__aarch64__)
    Word caps = getauxval(AT_HWCAP);
    expected = (caps & HWCAP_AES) && (caps & HWCAP_PMULL);
#endif
    Word mode = hirsel_core_aes_mode();
    assert(mode == expected);
#if defined(__aarch64__)
    const char *path = mode ? "aes-pmull" : "portable";
#else
    const char *path = mode == 2 ? "vaes-vpclmul" : mode ? "aesni-pclmul" : "portable";
#endif
    printf("Direct AES-GCM dispatch %s\n", path);
}

typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);
extern Address hirsel_core_host_accept(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_join(Word, Word, Word, Word);
extern Outcome hirsel_core_host_send_secret(Word, Word, Buffer *, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
typedef struct { Outcome outcome; Word inode; } StatOutcome;
extern Outcome hirsel_core_host_op(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_host_dir_entry(Word, uint8_t, Word, Buffer *, void *, Word);
extern StatOutcome hirsel_core_host_stat(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_secret_hmac_sha256(Word, Word, Buffer *, unsigned char *, Word);
extern Outcome hirsel_core_secret_derive_hkdf_sha256(Word, Word, Buffer *, Buffer *, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_aead_seal(Word, Word, Word, uint8_t, Buffer *, Word, Word, Buffer *, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_sign(Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_sign_tls_server_verify(Word, Word, Word, Word, Buffer *, Buffer *, Word);

#define TLS(code) (9 | ((Word)(code) << 32))
static Word ok(Outcome r) {
    if (r.status || r.error) fprintf(stderr, "TLS outcome status=%u error=%lx\n", r.status, r.error);
    assert(!r.status && !r.error);
    return r.value;
}

static Buffer text(char *s) { return (Buffer){s, strlen(s), 0}; }

enum { SERVER, BEARER, MAC, SIGNER, KDF, SECRET_COUNT };
static Word handles[SECRET_COUNT];

static void denied(Outcome r) {
    assert(!r.status && r.error == 1 && !r.value && !r.written);
}

static void hex(unsigned char *dst, const char *src) {
    while (*src) {
        assert(sscanf(src, "%2hhx", dst++) == 1);
        src += 2;
    }
}

static void check_bindings(Word ctx, Word cfg) {
    unsigned char untouched[64], bytes[64], digest[32] = {0};
    memset(untouched, 0xa5, sizeof untouched);
    memcpy(bytes, untouched, sizeof bytes);
    Buffer out = {bytes, 0, sizeof bytes}, hash = {digest, sizeof digest, 0};
    Buffer data = text("Hi There"), empty = {0}, mac = text("mac");
    Word rng = hirsel_core_entry_grant(cfg, 3, 0);
    assert(rng && !hirsel_core_entry_grant(cfg, 11, SECRET_COUNT));
    for (int i = 0; i < SECRET_COUNT; ++i) {
        Word id = handles[i] = hirsel_core_entry_grant(cfg, 11, i);
        assert(id);
        for (int j = 0; j < i; ++j) assert(id != handles[j]);
        Outcome raw = hirsel_core_host_op(ctx, 1, id, &out, 0, 0);
        assert(!raw.status && raw.error == 4 && !raw.value && !raw.written);
        if (i != MAC) denied(hirsel_core_secret_hmac_sha256(ctx, id, &data, bytes, 0));
        if (i != KDF) denied(hirsel_core_secret_derive_hkdf_sha256(ctx, id, &empty, &empty, 32, &mac, 0));
        if (i != SIGNER) denied(hirsel_core_secret_sign(ctx, id, 0, rng, &empty, &out, 0));
        if (i != SERVER) denied(hirsel_core_secret_sign_tls_server_verify(ctx, id, 0, rng, &hash, &out, 0));
        assert(!out.len && !memcmp(bytes, untouched, sizeof bytes));
    }
    // RFC 4231 case 1 and RFC 8032 section 7.1 test 1 use different files.
    unsigned char expected[64];
    hex(expected, "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
    ok(hirsel_core_secret_hmac_sha256(ctx, handles[MAC], &data, bytes, 0));
    assert(!memcmp(bytes, expected, 32));
    hex(expected, "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155"
                  "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b");
    assert(ok(hirsel_core_secret_sign(ctx, handles[SIGNER], 0, rng, &empty, &out, 0)) == 64);
    assert(out.len == 64 && !memcmp(bytes, expected, 64));
    // The same file bound as kdf can derive a MAC key but cannot sign.
    Word child = ok(hirsel_core_secret_derive_hkdf_sha256(ctx, handles[KDF], &empty, &empty, 32, &mac, 0));
    ok(hirsel_core_secret_hmac_sha256(ctx, child, &data, bytes, 0));
    hex(expected, "fe5965b9bf0b0d2026cd5084a08f03a345b5c1d8734a5dddacde2c0efd2bbadd");
    assert(!memcmp(bytes, expected, 32));
    hirsel_core_secret_drop(ctx, child);
}

static void send_bearer(Word ctx, Word w) {
    Buffer wire = text("Bearer ");
    Word group[] = {wire.len, 0, 0, 0};
    Buffer marks = {group, 4, 0};
    for (int i = 0; i < SECRET_COUNT; ++i) {
        Buffer secret = {&handles[i], 1, 0};
        Outcome r = hirsel_core_host_send_secret(ctx, w, &wire, &secret, &marks, 0,0,0,0);
        if (i == BEARER) assert(!ok(r) && !r.written);
        else denied(r);
    }
}

static Buffer file(char *path, void *p) {
    FILE *f = fopen(path, "rb");
    assert(f);
    Buffer b = {p, fread(p, 1, 4096, f), 0};
    assert(b.len && feof(f) && !fclose(f));
    return b;
}

static Word seal(Word ctx, Buffer b, char *uses) {
    Buffer policy = text(uses);
    return ok(hirsel_core_secret_seal(ctx, &b, &policy, 0));
}

static void send_text(Word ctx, Word w, char *msg) {
    Buffer b = text(msg);
    assert(ok(hirsel_core_host_send_pair(ctx, w, &b, &(Buffer){0}, 0,0,0,0)) == b.len);
}

static void receive(Word ctx, Word r, char *msg) {
    char data[160];
    Buffer b = {data, 0, sizeof data};
    while (b.len < strlen(msg)) assert(ok(hirsel_core_host_recv_bounded(ctx, r, &b, 3, 0,0,0,0)));
    assert(b.len == strlen(msg) && !memcmp(data, msg, b.len));
}

static void send_secret(Word ctx, Word w) {
    Buffer wire = text("::||");
    Word ids[] = {seal(ctx, text("a b"), "tls_send(alpha.test) mac kdf digest"),
                  seal(ctx, text("\\\n"), "tls_send(beta.test) mac")};
    Word groups[] = {0,2,2,4, 1,3,2,4, 2,0,0,0, 3,1,0,0, 4,4,0,2, 4,5,1,0};
    Buffer secrets = {ids,2,0}, marks = {groups,24,0};
    Outcome r = hirsel_core_host_send_secret(ctx,w,&wire,&secrets,&marks,0,0,0,0);
    assert(r.error == 1 && !r.written);
    hirsel_core_secret_drop(ctx, ids[1]);
    ids[1] = seal(ctx, text("\\\n"), "tls_send(*.test) tls_serve");
    r = hirsel_core_host_send_secret(ctx,w,&wire,&secrets,&marks,0,0,0,0);
    assert(!ok(r) && !r.written);
    Buffer user = text("user:"), end = text("\n"), uses[] = {
        text("tls_send(alpha.test)"), text("tls_send(beta.test)"), text("mac")};
    Word args[] = {(Word)&user, (Word)&end, 0};
    for (int i = 2; i >= 0; i--) {
        args[2] = (Word)(uses + i);
        r = hirsel_core_host_io(ctx, 236, ids[0], args, 4, 0);
        if (i) denied(r);
    }
    Word basic = ok(r);
    Buffer head = text("Basic ");
    secrets = (Buffer){&basic, 1, 0};
    marks = (Buffer){(Word[]){head.len, 0, 0, 0}, 4, 0};
    assert(!ok(hirsel_core_host_send_secret(ctx,w,&head,&secrets,&marks,0,0,0,0)));
    hirsel_core_secret_drop(ctx, basic);
    hirsel_core_secret_drop(ctx, ids[0]);
    hirsel_core_secret_drop(ctx, ids[1]);
}

static Word rejoin(Word ctx, Word s) {
    Outcome halves = hirsel_core_net_split(ctx, s, 0);
    return ok(hirsel_core_net_join(ctx, ok(halves), halves.written, 0));
}

// NET-7 check 2: a TLS stream's halves come back unchanged. The callers go on to use them.
static Outcome stay_split(Word ctx, Word s) {
    Outcome halves = hirsel_core_net_split(ctx, s, 0);
    Outcome r = hirsel_core_net_join(ctx, ok(halves), halves.written, 0);
    assert(r.error == 1 && r.value == halves.value && r.written == halves.written);
    return halves;
}

static Word receipt(Word profile, Word auth) {
    Word group = profile == 0x101 ? 0x11ec : profile == 0x102 ? 0x202 : 29;
    return profile ? 0x304 | group << 16 | (Word)0x1302 << 32 | auth << 48 : 0;
}

// Both Hello's SNI and the verified DNS name borrow the live stream's name.
typedef struct {
    Word fd, outer, key, role, flags, protocol, suite, tls12_suite, group, selected, name_len;
    Word name[32], offers[3], bound, binding[4], session, offer, transcript[15], keys[270];
    Word in_pos, received, start, left, close_state, close_error, spent, sent, pending, update;
    Word incoming, plain, plain_cap, outgoing, outgoing_cap, stamp_flags, rx_stamp[2];
} Stream;

static Stream *stream_at(void *name) {
    Stream *s = (Stream *)((char *)name - offsetof(Stream, name));
    size_t size = malloc_usable_size(s);
    assert(size >= sizeof *s && size < 4096);
    assert(s->name_len == (s->role ? 10 : 11) && (s->protocol == 0x303 || s->protocol == 0x304));
    return s;
}

static Stream *client_stream(Word ctx, Word writer) {
    Buffer name = {0};
    Word args[] = {writer, (Word)&name};
    assert(ok(hirsel_core_host_io(ctx, 224, 0, args, 6, 0)) == (Word)&name);
    assert(name.len == 10 && !memcmp(name.data, "alpha.test", 10));
    return stream_at((char *)name.data - 1);
}

static void idle(const Stream *s) {
    assert(!s->incoming && !s->received && !s->in_pos);
    assert(!s->plain && !s->start && !s->left && !s->plain_cap);
    assert(!s->outgoing && !s->pending && !s->sent && !s->outgoing_cap);
}

static Stream *server_stream;
static Word client_read;
static Word held_transcript, held_client, held_server, held_session;

static void zero_tail(Word base, Word used, Word cap) {
    assert(base && used <= cap);
    for (Word i = used; i < cap; i++) assert(!((unsigned char *)base)[i]);
}

extern void *__real_calloc(size_t, size_t) __attribute__((weak));
static size_t refuse_size;
static _Thread_local void *plain_buffer;
static _Thread_local size_t plain_size;
static _Thread_local unsigned plain_mode, plain_calls, plain_wipes;
enum { COMPLETE = 1, SHORT, FAILED, PARTIAL, NO_PROGRESS, CANCEL_AFTER };

extern Word __real_hirsel_core_host_socket_send(Word, Word, Word, Word) __attribute__((weak));
Word __wrap_hirsel_core_host_socket_send(Word fd, Word data, Word n, Word flags) {
    if (plain_mode) {
        assert(data == (Word)plain_buffer + plain_size - 1 - n);
        ++plain_calls;
        if (plain_mode == FAILED || (plain_mode == PARTIAL && plain_calls == 2))
            return (Word)-32;
        if (plain_mode == NO_PROGRESS) return 0;
        if (plain_mode != COMPLETE && n > 3) n = 3;
    }
    return __real_hirsel_core_host_socket_send(fd, data, n, flags);
}

extern uint8_t __real_hirsel_core_cancel_visible(Word) __attribute__((weak));
static _Thread_local Stream *cancel_batch;
static _Thread_local unsigned send_checks;

uint8_t __wrap_hirsel_core_cancel_visible(Word ctx) {
    if (plain_mode == CANCEL_AFTER && plain_calls) return 1;
    if (cancel_batch && cancel_batch->pending && ++send_checks == 2) {
        cancel_batch = NULL;
        return 1;
    }
    return __real_hirsel_core_cancel_visible(ctx);
}

static void batch_cycles(Word ctx, Word reader, Stream *tx, Stream *rx) {
    static unsigned char payload[65536 + 127], data[sizeof payload];
    const size_t splits[] = {16380, 0, 16384, 32769, 65536, 65535};
    Word saved = 0;
    for (size_t round = 0; round < sizeof splits / sizeof *splits; ++round) {
        for (size_t i = 0; i < sizeof payload; ++i) payload[i] = (i * 31 + round) % 251;
        size_t split = splits[round];
        Buffer first = {payload, split, 0}, second = {payload + split, sizeof payload - split, 0};
        Buffer empty = {0}, dst = {data, 0, sizeof data};
        if (round == 2) tx->update = 1;
        if (round == 3 && __real_hirsel_core_cancel_visible) {
            send_checks = 0;
            cancel_batch = tx;
        }
        Outcome r = hirsel_core_host_send_pair(ctx, client_read + 1, &first, &second, 1,3,1,0);
        assert(!cancel_batch);
        assert(ok(r) == 65536 && r.written == 65536 && tx->pending == 65536 + 4 * 22);
        assert(r.kind == 1);
        assert(tx->sent && tx->sent < tx->pending && !tx->update);
        Word wire = tx->outgoing;
        assert(wire && (!saved || saved == wire));
        saved = wire;
        if (round == 4) tx->update = 1;
        Buffer rest = {payload + r.written, sizeof payload - r.written, 0};
        r = hirsel_core_host_send_pair(ctx, client_read + 1, &rest, &empty, 1,3,1,0);
        assert(!r.status && r.error == 6 && !r.value && !r.written);
        unsigned blocked = 0;
        while (tx->pending) {
            assert(tx->outgoing == wire || (round == 4 && tx->pending == 27));
            Word sent = tx->sent;
            do {
                r = hirsel_core_host_recv_bounded(ctx, reader, &dst, sizeof data, 1,3,1,0);
                assert(!r.status && (r.error == 6 || (!r.error && r.value == 16384)));
            } while (!r.error);
            assert(!memcmp(payload, data, dst.len));
            r = hirsel_core_host_send_pair(ctx, client_read + 1, &empty, &empty, 1,3,1,0);
            assert(!r.status && r.error == (tx->pending ? 6 : 0));
            assert(!tx->pending || tx->sent > sent || (round == 4 && tx->pending == 27));
            ++blocked;
        }
        assert(blocked > 1 && !tx->update);
        idle(tx);
        if (split % 16384) zero_tail(wire, 0, 65536 + 4 * 22);
        while (dst.len < 65536)
            assert(ok(hirsel_core_host_recv_bounded(ctx, reader, &dst, sizeof data, 0,0,0,0)) == 16384);
        r = hirsel_core_host_send_pair(ctx, client_read + 1, &rest, &empty, 0,0,0,0);
        assert(ok(r) == rest.len && !r.kind);
        while (dst.len < sizeof payload)
            assert(ok(hirsel_core_host_recv_bounded(ctx, reader, &dst, sizeof data, 0,0,0,0)));
        assert(!memcmp(payload, data, sizeof payload));
        idle(tx);
        idle(rx);
    }
    for (size_t len = 1; len <= 257; ++len) {
        Buffer src = {payload, len, 0}, empty = {0}, dst = {data, 0, sizeof data};
        assert(ok(hirsel_core_host_send_pair(ctx, client_read + 1, &src, &empty, 0,0,0,0)) == len);
        assert(ok(hirsel_core_host_recv_bounded(ctx, reader, &dst, len, 0,0,0,0)) == len);
        assert(!memcmp(data, payload, len));
    }
}

// Seals one record the way the peer of `s` would, under the stream's current read key.
static size_t forge(Word ctx, const Stream *s, unsigned char *out, unsigned char kind, const char *body, size_t n) {
    static char *const uses[] = {"aead(aes128-gcm)", "aead(aes256-gcm)", "aead(chacha20-poly1305)"};
    const unsigned char *key = (const unsigned char *)(s->keys + 6);
    int legacy = s->protocol == 0x303, explicit = legacy && s->suite < 2 ? 8 : 0;
    unsigned char seq[8], iv[12], aad[13], inner[16];
    for (int i = 0; i < 8; i++) seq[i] = s->keys[12] >> (56 - 8 * i);
    memcpy(iv, key + 32, sizeof iv);
    if (explicit) memcpy(iv + 4, seq, 8);
    else for (int i = 0; i < 8; i++) iv[4 + i] ^= seq[i];
    memcpy(inner, body, n);
    inner[n] = kind;
    size_t size = explicit + n + !legacy + 16;
    memcpy(out, (unsigned char[]){legacy ? kind : 23, 3, 3, 0, size}, 5);
    memcpy(out + 5, seq, explicit);
    memcpy(aad, seq, 8);
    memcpy(aad + 8, (unsigned char[]){kind, 3, 3, 0, n}, 5);
    Buffer raw = {(void *)key, s->suite ? 32 : 16, 0}, nonce = {iv, 12, 0}, text = {inner, n + !legacy, 0};
    Buffer bound = {legacy ? aad : out, legacy ? 13 : 5, 0}, dst = {out + 5 + explicit, 0, n + 17};
    Word id = seal(ctx, raw, uses[s->suite]);
    assert(ok(hirsel_core_secret_aead_seal(ctx, id, (s->suite + 1) % 3, 0, &nonce, 0, 0, &bound, &text, &dst, 0)) == dst.len);
    hirsel_core_secret_drop(ctx, id);
    return 5 + size;
}

// A peer that sends only empty records or only key updates. 32 of them may precede data.
static void control_records(Word ctx, Word reader, Stream *s, int updates) {
    enum { LIMIT = 32, FIRST_DATA = LIMIT, SECOND_DATA = 2 * LIMIT + 1, RECORDS = 3 * LIMIT + 4 };
    idle(s);
    const Stream saved = *s;
    int pair[2];
    assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0, pair));
    s->fd = pair[0];
    s->key = 0;
    const Stream start = *s;
    unsigned char wire[RECORDS * 40];
    char data[8];
    size_t size = 0, first = 0;
    // Each update changes the key, so read every record once to seal the next one.
    for (int i = 0; i < RECORDS; i++) {
        int full = i == FIRST_DATA || i == SECOND_DATA || i == RECORDS - 1;
        size_t n = full ? forge(ctx, s, wire + size, 23, "x", 1) :
                   updates ? forge(ctx, s, wire + size, 22, "\x18\0\0\1\0", 5) : forge(ctx, s, wire + size, 23, "", 0);
        assert(send(pair[1], wire + size, n, 0) == (ssize_t)n);
        size += n;
        if (i == FIRST_DATA) first = size;
        Buffer dst = {data, 0, sizeof data};
        Outcome r = hirsel_core_host_recv_bounded(ctx, reader, &dst, sizeof data, 1,3,1,0);
        assert(!r.status && r.error == (full ? 0 : 6) && dst.len == (Word)full);
        s->flags = start.flags;
    }
    idle(s);
    *s = start;
    assert(send(pair[1], wire, size, 0) == (ssize_t)size);
    receive(ctx, reader, "x");
    receive(ctx, reader, "x");
    for (int i = 0; i < 2; i++) {
        Buffer dst = {data, 0, sizeof data};
        Outcome r = hirsel_core_host_recv_bounded(ctx, reader, &dst, sizeof data, 0,0,0,0);
        assert(!r.status && r.error == TLS(4) && !dst.len);
    }
    idle(s);
    // The time has passed: the receive tries one record and leaves the rest.
    *s = start;
    assert(send(pair[1], wire, first, 0) == (ssize_t)first);
    Buffer dst = {data, 0, sizeof data};
    Outcome r = hirsel_core_host_recv_bounded(ctx, reader, &dst, sizeof data, 1,3,1,0);
    assert(!r.status && r.error == 6 && !dst.len);
    receive(ctx, reader, "x");
    idle(s);
    *s = saved;
    close(pair[0]);
    close(pair[1]);
}

static void record_cycles(Word ctx, Word reader) {
    Stream *tx = client_stream(ctx, client_read + 1), *rx = server_stream;
    idle(tx);
    idle(rx);
    zero_tail(held_transcript, 0, 8192);
    held_client = (Word)tx;
    held_server = (Word)rx;
    held_session = tx->session;
    assert(held_session && !tx->transcript[0] && !rx->transcript[0]);
    // Keep the negotiated streams, replacing the wire with a deterministic short sender.
    int pair[2], small = 2048;
    assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0, pair));
    assert(!setsockopt(pair[0], SOL_SOCKET, SO_SNDBUF, &small, sizeof small));
    Word tx_fd = tx->fd, rx_fd = rx->fd, tx_key = tx->key, rx_key = rx->key;
    tx->fd = pair[0];
    rx->fd = pair[1];
    tx->key = rx->key = 0;
    static unsigned char payload[16384], data[16384];
    send_text(ctx, client_read + 1, "first");
    unsigned char frame[64];
    ssize_t n = recv(rx->fd, frame, sizeof frame, 0);
    assert(n == 27 && send(tx->fd, frame, 3, 0) == 3);
    Buffer prefix = {data, 0, sizeof data};
    assert(hirsel_core_host_recv_bounded(ctx, reader, &prefix, 1, 1,3,1,0).error == 6);
    assert(rx->incoming && rx->received == 3 && !rx->plain);
    assert(send(tx->fd, frame + 3, n - 3, 0) == n - 3);
    send_text(ctx, client_read + 1, "second");
    assert(ok(hirsel_core_host_recv_bounded(ctx, reader, &prefix, 1, 0,0,0,0)) == 1);
    assert(prefix.len == 1 && data[0] == 'f' && rx->left == 4);
    assert(rx->start == rx->incoming + 6 && rx->received > rx->in_pos);
    receive(ctx, reader, "irst");
    assert(rx->incoming && rx->received > rx->in_pos && !rx->plain);
    zero_tail(rx->incoming, 0, rx->in_pos);
    receive(ctx, reader, "second");
    idle(rx);
    Buffer empty = {0}, src = {payload, sizeof payload, 0};
    if (__real_calloc) {
        refuse_size = 4 * (16384 + 22);
        Outcome r = hirsel_core_host_send_pair(ctx, client_read + 1, &src, &empty, 1,3,1,0);
        assert(!refuse_size && !r.status && r.error == 13 && !r.value && !r.written);
        idle(tx);
    }
    for (unsigned round = 0; round < 4; round++) {
        src.len = sizeof payload - 2048 * round;
        for (size_t i = 0; i < sizeof payload; i++) payload[i] = (i + round) % 251;
        Buffer dst = {data, 0, sizeof data};
        Outcome held = hirsel_core_host_send_pair(ctx, client_read + 1, &src, &empty, 1,3,1,0);
        assert(ok(held) == src.len && held.written == src.len && held.kind == 1);
        assert(tx->outgoing && tx->sent && tx->sent < tx->pending);
        zero_tail(tx->outgoing, tx->pending, 16648);
        Word wire = tx->outgoing, partial = 0;
        while (tx->pending) {
            assert(tx->outgoing == wire);
            Outcome r = hirsel_core_host_recv_bounded(ctx, reader, &dst, 1, 1,3,1,0);
            assert(!r.status && r.error == 6 && !dst.len);
            assert(rx->incoming && rx->received == tx->sent && !rx->plain);
            zero_tail(rx->incoming, rx->received, 16648);
            if (partial) assert(rx->incoming == partial);
            partial = rx->incoming;
            Word sent = tx->sent;
            r = hirsel_core_host_send_pair(ctx, client_read + 1, &empty, &empty, 1,3,1,0);
            assert(!r.status && r.error == (tx->pending ? 6 : 0));
            assert(!tx->pending || tx->sent > sent);
        }
        idle(tx);
        assert(ok(hirsel_core_host_recv_bounded(ctx, reader, &dst, 1, 0,0,0,0)) == 1);
        assert(!rx->incoming && rx->plain && rx->left == src.len - 1);
        zero_tail(rx->plain, rx->start - rx->plain + src.len, 16648);
        assert(ok(hirsel_core_host_recv_bounded(ctx, reader, &dst, sizeof data, 0,0,0,0)) == src.len - 1);
        assert(!memcmp(payload, data, src.len));
        idle(rx);
        send_text(ctx, reader + 1, "pong");
        receive(ctx, client_read, "pong");
        idle(rx);
        idle(tx);
    }
    batch_cycles(ctx, reader, tx, rx);
    control_records(ctx, reader, rx, 0);
    control_records(ctx, reader, rx, 1);
    tx->fd = tx_fd;
    rx->fd = rx_fd;
    tx->key = tx_key;
    rx->key = rx_key;
    close(pair[0]);
    close(pair[1]);
    hirsel_core_socket_drop(ctx, client_read + 1);
    Buffer dst = {data, 0, sizeof data};
    assert(!ok(hirsel_core_host_recv_bounded(ctx, reader, &dst, 1, 0,0,0,0)));
    assert(rx->close_state == 1);
    idle(rx);
    idle(tx);
    hirsel_core_socket_drop(ctx, reader + 1);
    hirsel_core_socket_drop(ctx, reader);
    hirsel_core_socket_drop(ctx, client_read);
    zero_tail(held_client, 0, sizeof(Stream));
    zero_tail(held_server, 0, sizeof(Stream));
    zero_tail(held_session, 0, 144);
    held_transcript = held_client = held_server = held_session = 0;
}

enum { PLAIN, PUBLIC, HYBRID, KEM, ED25519, NAME, BAD_SIGNATURE, DECLINE, UNREQUESTED, PRESENT, SIGNED, BAD_PEER, UNTRUSTED, WRONG_SCOPE };
static Word profile(int test) {
    return test == PLAIN ? 0 : test == HYBRID ? 0x101 : test == KEM ? 0x102 : 0x100;
}

static Buffer chain, roots, private_key;
static int scenario;
static const char *ca_hash;

static void bound_scram(Word ctx, Word w) {
    Buffer a = text("p=tls-server-end-point,,n=,r=A"), b = text("r=AB,s=c2FsdA==,i=4096");
    Word lengths[] = {w, (Word)&a, (Word)&b, 4096, 1000000};
    assert(ok(hirsel_core_host_io(ctx, 238, 0, lengths, 1, 0)) == strlen(BOUND_FINAL));
    Word secret = seal(ctx, text("pencil"), "tls_send(alpha.test)");
    Buffer empty = {0}, final = text("v=ez190Wxnpg83knwAZV4+wk2CS3ZFsktnrK1pGZaSL7o=");
    Word args[] = {w, secret, (Word)&a, (Word)&b, (Word)&empty, (Word)&empty, 4096, 1000000, 0,0,0};
    Word handle = ok(hirsel_core_host_io(ctx, 238, 0, args, 0, 0));
    hirsel_core_secret_drop(ctx, secret);
    Word verify[] = {(Word)&final};
    assert(ok(hirsel_core_host_io(ctx, 238, handle, verify, 2, 0)) == 1);
}

typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
typedef struct { uint8_t kind, status; } Transfer;
extern Channel hirsel_core_channel_new(Word, Word, Value, Word);
extern Transfer hirsel_core_receive(Word, Word, Word *, Word);
extern void hirsel_core_sender_drop(Word);
extern uint8_t hirsel_core_receiver_drop(Word, Word);
extern Outcome hirsel_core_host_shared_receive(Word, Word, Word, Word);

static void shared_request(Word ctx, Word reader) {
    Channel ch = hirsel_core_channel_new(ctx, 1, (Value){8,8,8,0}, 0);
    assert(!ch.status && ch.sender);
    Word set = ok(hirsel_core_host_shared_receive(ctx, ch.sender, 7, 0));
    Word lend[] = {reader, 41, 0}, credit[] = {41, 2}, note = 0;
    char data[16] = {'>'};
    Buffer b = {data, 1, sizeof data};
    Word stamp[] = {1, 1}, take[] = {(Word)&b, (Word)stamp};
    if (scenario == PUBLIC) {
        assert(!ok(hirsel_core_host_io(ctx, 221, set, lend, 2, 0)));
        assert(hirsel_core_host_io(ctx, 221, set, take, 6, 0).error == 6 && b.len == 1);
        assert(!ok(hirsel_core_host_io(ctx, 221, set, credit, 3, 0)));
        assert(hirsel_core_receive(ctx, ch.receiver, &note, 0).kind == 1 && note == 7);
        Word selected[] = {41, (Word)&b};
        Outcome first = hirsel_core_host_io(ctx, 221, set, selected, 8, 0);
        assert(ok(first) == 41 && first.written == 2 && b.len == 3 && !memcmp(data, ">qu", 3));
        assert(hirsel_core_host_io(ctx, 221, set, take, 6, 0).error == 6 && b.len == 3);
        credit[1] = 3;
        assert(!ok(hirsel_core_host_io(ctx, 221, set, credit, 3, 0)));
    } else {
        assert(ok(hirsel_core_host_recv_bounded(ctx, reader, &b, 2, 0,0,0,0)) == 2);
        assert(!ok(hirsel_core_host_io(ctx, 221, set, lend, 1, 0)));
    }
    // The peer waits for the reply. No new fd edge can announce this suffix.
    assert(hirsel_core_receive(ctx, ch.receiver, &note, 0).kind == 1 && note == 7);
    Outcome last = hirsel_core_host_io(ctx, 221, set, take, 9, 0);
    assert(ok(last) == 41 && last.written == 3 && !stamp[0] && !stamp[1]);
    assert(b.len == 6 && !memcmp(data, ">query", 6));
    assert(!ok(hirsel_core_host_io(ctx, 221, set, credit, 4, 0)));
    hirsel_core_socket_drop(ctx, set);
    hirsel_core_sender_drop(ch.sender);
    assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
}

static uint8_t serve(Word ctx, Word *result, Word *arg) {
    Address a = hirsel_core_host_accept(ctx, *arg, 0,0,0,0);
    assert(!a.status && !a.error);
    Word hello[] = {rejoin(ctx, a.value), 0,0,0};
    Word h = ok(hirsel_core_host_io(ctx, 224, 0, hello, 0, 0));
    assert(h && hirsel_core_net_split(ctx, a.value, 0).error == 1);
    Buffer b;
    Word view[] = {h, (Word)&b};
    assert(ok(hirsel_core_host_io(ctx, 224, 0, view, 1, 0)) == (Word)&b);
    assert(b.len == 10 && !memcmp(b.data, scenario == NAME ? "wrong.test" : "alpha.test", 10));
    if (scenario == PLAIN) {
        server_stream = stream_at(b.data);
        held_transcript = server_stream->transcript[0];
        assert(held_transcript && server_stream->transcript[1] == 8192);
    }
    assert(ok(hirsel_core_host_io(ctx, 224, 0, view, 2, 0)) == (Word)&b);
    Buffer **offers = b.data;
    assert(b.len == 2 && offers[0]->len == 2 && !memcmp(offers[0]->data, "h2", 2));
    assert(offers[1]->len == 8 && !memcmp(offers[1]->data, "http/1.1", 8));
    *result = 1;
    if (scenario == DECLINE) {
        hirsel_core_hostfile_drop(ctx, h);
        assert(hirsel_core_host_io(ctx, 224, 0, view, 1, 0).error == 1);
        return 0;
    }
    Buffer http = text("http/1.1"), *items[] = {&http}, list = {items, 1, 0};
    Word key = scenario == ED25519 ? handles[SERVER] : seal(ctx, private_key, "tls_serve");
    Word req[] = {h, (Word)&chain, key, (Word)&list, 0,0,0,profile(scenario),0};
    Outcome r = hirsel_core_host_io(ctx, 224, 0, req, 3, 0);
    if (scenario != ED25519) hirsel_core_secret_drop(ctx, key);
    assert(hirsel_core_host_io(ctx, 224, 0, view, 1, 0).error == 1);
    if (scenario == NAME || scenario == BAD_SIGNATURE || scenario == UNREQUESTED) {
        assert(r.error && !r.value);
        return 0;
    }
    assert(ok(r) == a.value && r.written == 1 && req[8] == receipt(profile(scenario), 3));
    Outcome halves = stay_split(ctx, r.value);
    named(ctx, halves.written, ""); // The SNI above proves nothing about the client.
    receive(ctx, ok(halves), "ping");
    receive(ctx, halves.value, "20:14:a b|a+b|YSBiXAo=\\\\\\n");
    receive(ctx, halves.value, "Basic dXNlcjphIGIK");
    if (scenario == PLAIN) receive(ctx, halves.value, BOUND_FINAL);
    if (scenario == ED25519) receive(ctx, halves.value, "Bearer fixture-token");
    if (scenario == PUBLIC || scenario == HYBRID) shared_request(ctx, halves.value);
    send_text(ctx, halves.written, "reply");
    if (scenario == PLAIN) {
        *result = halves.value;
        return 0;
    }
    hirsel_core_socket_drop(ctx, halves.written);
    if (scenario != PUBLIC && scenario != HYBRID) hirsel_core_socket_drop(ctx, halves.value);
    return 0;
}

static Outcome next_reply(Word ctx, Word set, Word receiver, Buffer *buf) {
    Word take[] = {(Word)buf}, note = 0;
    Outcome r = hirsel_core_host_io(ctx, 221, set, take, 6, 0);
    while (r.error == 6) {
        assert(hirsel_core_receive(ctx, receiver, &note, 0).kind == 1 && note == 7);
        r = hirsel_core_host_io(ctx, 221, set, take, 6, 0);
    }
    return r;
}

static void shared_reply(Word ctx, Word reader, Word writer, Word limit) {
    Stream *stream = client_stream(ctx, writer);
    Channel ch = hirsel_core_channel_new(ctx, 1, (Value){8,8,8,0}, 0);
    assert(!ch.status && ch.sender);
    Word set = ok(hirsel_core_host_shared_receive(ctx, ch.sender, 7, 0));
    Word lend[] = {writer, 4};
    assert(!ok(hirsel_core_host_io(ctx, 221, set, lend, 10, 0)));
    Word read_half[] = {reader, 4, 5};
    assert(!ok(hirsel_core_host_io(ctx, 221, set, read_half, 2, 0)));
    char data[8];
    Buffer reply = {data, 0, sizeof data};
    Outcome piece = next_reply(ctx, set, ch.receiver, &reply);
    assert(ok(piece) == 4 && piece.written == 5 && reply.len == 5 && !memcmp(data, "reply", 5));
    Buffer head = text("do"), tail = text("ne");
    Word args[] = {4, (Word)&head, (Word)&tail};
    Word unsupported = 8 | (0x40000002UL << 32);
    assert(hirsel_core_host_io(ctx, 221, set, args, 13, 0).error == unsupported);
    assert(hirsel_core_host_io(ctx, 221, set, args, 15, 0).error == unsupported);
    assert(ok(hirsel_core_host_io(ctx, 221, set, args, 14, 0)) == 4);
    static unsigned char payload[262204];
    for (size_t i = 0; i < sizeof payload; i++) payload[i] = i % 251;
    head = (Buffer){payload, 73, 0};
    tail = (Buffer){payload + head.len, limit + 1 - head.len, 0};
    assert(hirsel_core_host_io(ctx, 221, set, args, 19, 0).error == (12 | (limit << 32)));
    tail.len = 17000 - head.len;
    assert(!ok(hirsel_core_host_io(ctx, 221, set, args, 19, 0)));
    head.len = tail.len = 0;
    assert(!ok(hirsel_core_host_io(ctx, 221, set, args, 14, 0)));
    assert(!ok(hirsel_core_host_io(ctx, 221, set, args, 11, 0)));
    Word take[] = {(Word)&reply}, credit[] = {4, 1};
    assert(hirsel_core_host_io(ctx, 221, set, take, 6, 0).error == 6);
    assert(!ok(hirsel_core_host_io(ctx, 221, set, credit, 3, 0)));
    Outcome end = next_reply(ctx, set, ch.receiver, &reply);
    assert(ok(end) == 4 && !end.written && reply.len == 5);
    idle(stream);
    assert(hirsel_core_host_io(ctx, 221, set, take, 6, 0).error == 6);
    assert(!ok(hirsel_core_host_io(ctx, 221, set, credit, 4, 0)));
    hirsel_core_socket_drop(ctx, set);
    hirsel_core_sender_drop(ch.sender);
    assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
}

static Word bad_peer;

static void client(Word ctx, uint16_t port, Word group) {
    Word socket = ok(hirsel_core_host_connect(ctx, 2, 0,0,0x7f000001, port, 0,0,0,0));
    Buffer name = text(scenario == NAME ? "wrong.test" : "Alpha.Test.");
    Buffer h2 = text("h2"), http = text("http/1.1"), *items[] = {&h2,&http}, list = {items, 2, 0};
    Word key = seal(ctx, private_key, scenario == WRONG_SCOPE ? "mac mtls_client_id(beta.test)" : "mac mtls_client_id(alpha.test)");
    Word req[] = {rejoin(ctx, socket), (Word)&name, scenario < SIGNED || scenario == WRONG_SCOPE, (Word)&roots, (Word)&list, 0,0,0,
                  profile(scenario), 0,0,0,0,0, (Word)&chain, key};
    Outcome r = hirsel_core_host_io(ctx, 220, 2, req, scenario >= UNREQUESTED, 0);
    hirsel_core_secret_drop(ctx, key);
    if (scenario == NAME || scenario == BAD_SIGNATURE || scenario == DECLINE || scenario == UNREQUESTED || scenario > SIGNED) {
        Word expected = scenario == NAME ? TLS(256) : scenario == BAD_SIGNATURE ? TLS(1024) :
                        scenario == BAD_PEER ? bad_peer : scenario == UNTRUSTED ? TLS(0) : scenario == DECLINE ? TLS(4 | 112<<8) :
                        scenario == WRONG_SCOPE ? 1 : TLS(10);
        assert(r.error == expected && !r.value && !req[9] && !req[10]);
        assert(hirsel_core_net_split(ctx, socket, 0).error == 1);
        return;
    }
    assert(ok(r) == socket && r.written == 2);
    if (scenario != SIGNED) assert(req[10] ==
           (scenario == ED25519 ? UINT64_C(0xb7ad36d7547bea23) : UINT64_C(0x8b3111cfc81c633c)));
    if (scenario >= PRESENT) assert(((req[9] >> 16) & 0xffff) == group && (req[9] >> 58) == 1);
    else assert(req[9] == receipt(profile(scenario), 2));
    Outcome halves = stay_split(ctx, r.value);
    named(ctx, halves.written, "alpha.test");
    send_text(ctx, halves.written, "ping");
    if (scenario < PRESENT) send_secret(ctx, halves.written);
    if (scenario == PLAIN) bound_scram(ctx, halves.written);
    if (scenario == ED25519) send_bearer(ctx, halves.written);
    if (scenario == PUBLIC || scenario == HYBRID) send_text(ctx, halves.written, "query");
    if (scenario == SIGNED) {
        // A client binds with the hash of the leaf signature or not at all.
        Buffer a = text("p=tls-server-end-point,,n=,r=A"), b = text("r=AB,s=c2FsdA==,i=4096");
        Word lengths[] = {halves.written, (Word)&a, (Word)&b, 4096, 1000000};
        Outcome bound = hirsel_core_host_io(ctx, 238, 0, lengths, 1, 0);
        assert(!bound.status && !bound.error == !strcmp(ca_hash, "SHA256"));
    }
    if (scenario >= PRESENT) shared_reply(ctx, ok(halves), halves.written, 262186);
    else {
        receive(ctx, ok(halves), "reply");
        if (scenario == PLAIN) {
            client_read = halves.value;
            return;
        }
        hirsel_core_socket_drop(ctx, halves.written);
        hirsel_core_socket_drop(ctx, halves.value);
    }
}

static pid_t start_peer(char **args, uint16_t *port) {
    int pair[2];
    assert(!pipe(pair));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        close(pair[0]);
        assert(dup2(pair[1], 1) == 1);
        close(pair[1]);
        execv(args[0], args);
        _exit(127);
    }
    close(pair[1]);
    assert(read(pair[0], port, 2) == 2);
    close(pair[0]);
    *port = ntohs(*port);
    return pid;
}

static void openssl_peer(Word ctx, int test, Word group, char **args) {
    int status;
    uint16_t port;
    pid_t pid = start_peer(args, &port);
    scenario = test;
    client(ctx, port, group);
    assert(waitpid(pid, &status, 0) == pid && status == 0);
}

// `error` is the expected refusal, or zero. Otherwise `suite` and `group` name
// the session and `limit` is the largest write its record slot can hold.
static void handshake_peer(Word ctx, char **args, Word policy, Word error, Word suite, Word group, Word limit) {
    int status;
    uint16_t port;
    pid_t pid = start_peer(args, &port);
    Word socket = ok(hirsel_core_host_connect(ctx, 2, 0,0,0x7f000001, port, 0,0,0,0));
    Buffer name = text("alpha.test"), h2 = text("h2"), http = text("http/1.1");
    Buffer *items[] = {&h2, &http}, list = {items, 2, 0};
    int presenting = policy != 0;
    Word key = presenting ? seal(ctx, private_key, "mtls_client_id(alpha.test)") : 0;
    Word req[] = {socket, (Word)&name, 0, 0, (Word)&list, 0,0,0, policy ? policy : 0x100, 0,0,0,0,0, (Word)&chain, key};
    Outcome r = hirsel_core_host_io(ctx, 220, 2, req, presenting, 0);
    if (presenting) hirsel_core_secret_drop(ctx, key);
    if (error) {
        if (r.error != error) fprintf(stderr, "%s %s: error=%lx\n", args[1], args[8], r.error);
        assert(r.error == error && !r.value && !req[9]);
    } else {
        assert(ok(r) == socket && r.written == 2);
        Word sent = presenting && strcmp(args[8], "no-request");
        Word version = suite == 0x1302 ? 0x304 : 0x303;
        assert(req[9] == (version | group << 16 | suite << 32 | (Word)1 << 48 | sent << 58));
        Outcome halves = hirsel_core_net_split(ctx, r.value, 0);
        control_records(ctx, ok(halves), client_stream(ctx, halves.written), 0);
        send_text(ctx, halves.written, "ping");
        if (limit) shared_reply(ctx, ok(halves), halves.written, limit);
        else {
            char data[8];
            Buffer b = {data, 0, sizeof data};
            r = hirsel_core_host_recv_bounded(ctx, ok(halves), &b, 8, 0,0,0,0);
            assert(r.error == TLS(4) && !b.len);
            hirsel_core_socket_drop(ctx, halves.written);
            hirsel_core_socket_drop(ctx, halves.value);
        }
    }
    assert(waitpid(pid, &status, 0) == pid && status == 0);
}

static const struct { char *name; Word id; } public_groups[] = {{"X25519", 29}, {"P-256", 23}, {"P-384", 24}};

static void check_legacy(Word ctx) {
    static const struct { char *name; Word suite, limit; } suites[] = {
        {"ECDHE-ECDSA-AES128-GCM-SHA256", 0xc02b, 262067}, {"ECDHE-RSA-AES128-GCM-SHA256", 0xc02f, 262067},
        {"ECDHE-ECDSA-AES256-GCM-SHA384", 0xc02c, 262067}, {"ECDHE-RSA-AES256-GCM-SHA384", 0xc030, 262067},
        {"ECDHE-ECDSA-CHACHA20-POLY1305", 0xcca9, 262203}, {"ECDHE-RSA-CHACHA20-POLY1305", 0xcca8, 262203}
    };
    static char *leaves[][2][2] = {
        {{"alpha", "ecdsa_secp256r1_sha256"}, {"alpha-rsa2048", "rsa_pkcs1_sha256"}},
        {{"alpha-ed25519", "ed25519"}, {"alpha-rsa2048", "rsa_pss_rsae_sha256"}},
        {{"alpha", "ECDSA+SHA384"}, {"rsa3072", "rsa_pkcs1_sha512"}}
    };
    char *args[] = {"./tls_request", 0, 0, 0, 0, "alpha", "SHA256", "", "none", NULL};
    assert(!setenv("SSL_CERT_FILE", "signature-ca.pem", 1));
    for (int i = 0; i < 18; i++) {
        int row = i % 6;
        args[1] = suites[row].name;
        args[2] = public_groups[i / 6].name;
        memcpy(args + 3, leaves[(row / 2 + i / 6) % 3][row & 1], 2 * sizeof *args);
        handshake_peer(ctx, args, 0, 0, suites[row].suite, public_groups[i / 6].id, suites[row].limit);
    }
    args[2] = "X25519";
    for (int legacy = 0; legacy <= 1; legacy++) {
        args[1] = legacy ? suites[0].name : "TLS_AES_256_GCM_SHA384";
        memcpy(args + 3, leaves[0][0], 2 * sizeof *args);
        Word suite = legacy ? suites[0].suite : 0x1302;
        Word limit = legacy ? suites[0].limit : 262186;
        args[8] = "mutual";
        handshake_peer(ctx, args, 0x104, 0, suite, 29, limit);
        args[8] = "no-request";
        handshake_peer(ctx, args, 0x10c, 0, suite, 29, limit);
        args[8] = "no-request-strict";
        handshake_peer(ctx, args, 0x104, TLS(10), 0, 0, 0);
        args[8] = "leaf";
        handshake_peer(ctx, args, 0x10c, TLS(4), 0, 0, 0);
        args[8] = "untrusted";
        assert(!setenv("SSL_CERT_FILE", "server/ca.pem", 1));
        handshake_peer(ctx, args, 0x10c, TLS(0), 0, 0, 0);
        assert(!setenv("SSL_CERT_FILE", "signature-ca.pem", 1));
        args[8] = "depth";
        handshake_peer(ctx, args, 0x9c, TLS(1024), 0, 0, 0);
        args[8] = "intermediate";
        handshake_peer(ctx, args, 0xac, 0, suite, 29, limit);
    }
    for (int rsa = 0; rsa < 2; rsa++) {
        args[1] = suites[rsa].name;
        memcpy(args + 3, leaves[0][rsa], 2 * sizeof *args);
        static char *faults[] = {"leaf", "downgrade", "ordinary"};
        for (int i = 0; i < 3; i++) {
            args[8] = faults[i];
            handshake_peer(ctx, args, 0, TLS(4), 0, 0, 0);
        }
        args[8] = "chain";
        handshake_peer(ctx, args, 0, TLS(1024), 0, 0, 0);
        args[8] = "presenting";
        handshake_peer(ctx, args, 0x100, TLS(4 | 70<<8), 0, 0, 0);
        args[8] = "renegotiate";
        handshake_peer(ctx, args, 0, 0, suites[rsa].suite, 29, 0);
        args[1] = rsa ? "ECDHE-RSA-AES128-SHA256" : "ECDHE-ECDSA-AES128-SHA256";
        args[8] = "cbc";
        handshake_peer(ctx, args, 0, TLS(4 | 40<<8), 0, 0, 0);
    }
    memcpy(args + 3, leaves[0][0], 2 * sizeof *args);
    for (int i = 0; i < 4; i++) {
        args[1] = i < 2 ? suites[0].name : "TLS_AES_128_GCM_SHA256";
        args[8] = i & 1 ? "group" : "suite";
        handshake_peer(ctx, args, 0, TLS(4), 0, 0, 0);
    }
    assert(!unlink("signature-ca.pem"));
}

// Present the peer's CA only at the selected system path, independent of the host.
static const char *const bundles[] = {
    "/etc/ssl/certs/ca-certificates.crt", "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
    "/etc/pki/tls/certs/ca-bundle.crt", "/etc/ssl/ca-bundle.pem", "/etc/pki/tls/cacert.pem",
    "/etc/ssl/cert.pem", "/opt/etc/ssl/certs/ca-certificates.crt", "/etc/ssl/certs/cacert.pem"
};
static size_t bundle_at, bundle_opens;
static int bundle_error;

int __wrap_open(const char *path, int flags, ...) {
    if (bundle_at && flags == O_RDONLY) {
        assert(bundle_opens < bundle_at && !strcmp(path, bundles[bundle_opens]));
        if (++bundle_opens < bundle_at || bundle_error) {
            errno = bundle_opens < bundle_at ? ENOENT : bundle_error;
            return -1;
        }
        path = "signature-ca.pem";
    }
    mode_t mode = 0;
    if (flags & O_CREAT || (flags & O_TMPFILE) == O_TMPFILE) {
        va_list args;
        va_start(args, flags);
        mode = va_arg(args, mode_t);
        va_end(args);
    }
    return openat(AT_FDCWD, path, flags, mode);
}

static void check_signatures(Word ctx) {
    static char *leaves[][2] = {
        {"alpha-rsa2048", "rsa_pss_rsae_sha256"}, {"rsa2049", "rsa_pss_rsae_sha384"},
        {"alpha-rsa2048", "rsa_pss_rsae_sha512"}, {"alpha-p384", "ecdsa_secp384r1_sha384"}
    };
    static char *issuers[][3] = {
        {"alpha-rsa2048", "SHA256", "pkcs1"}, {"alpha-rsa2048", "SHA384", "pkcs1"}, {"alpha-rsa2048", "SHA512", "pkcs1"},
        {"alpha-rsa2048", "SHA256", "pss"}, {"alpha-rsa2048", "SHA384", "pss"}, {"alpha-rsa2048", "SHA512", "pss"},
        {"alpha-p384", "SHA256", ""}, {"alpha-p384", "SHA384", ""}, {"alpha-p384", "SHA512", ""},
        {"alpha", "SHA384", ""}, {"alpha", "SHA512", ""}
    };
    char *args[] = {"./tls_request", "TLS_AES_128_GCM_SHA256", "X25519", 0,0,0,0,0, "none", NULL};
    assert(!setenv("SSL_CERT_FILE", "signature-ca.pem", 1));
    for (size_t i = 0; i < sizeof issuers / sizeof *issuers; i++) {
        memcpy(args + 3, leaves[i % 4], sizeof *leaves);
        memcpy(args + 5, issuers[i], sizeof *issuers);
        ca_hash = issuers[i][1];
        args[8] = "none";
        args[2] = i == 7 ? "P-384" : "X25519";
        openssl_peer(ctx, SIGNED, i == 7 ? 24 : 29, args);
        args[2] = "X25519";
        args[8] = "chain";
        bad_peer = TLS(1024);
        openssl_peer(ctx, BAD_PEER, 29, args);
        if (i < 4) {
            args[8] = "leaf";
            bad_peer = TLS(4);
            openssl_peer(ctx, BAD_PEER, 29, args);
        }
    }
    static char *large[][6] = {
        {"rsa3072", "rsa_pss_rsae_sha256", "rsa4096", "SHA256", "pkcs1", "none"},
        {"rsa4096", "rsa_pss_rsae_sha384", "rsa3072", "SHA384", "pss", "long"},
        {"alpha-rsa2048", "rsa_pss_rsae_sha512", "rsa4096", "SHA512", "pkcs1", "intermediate"}
    };
    for (size_t i = 0; i < sizeof large / sizeof *large; i++) {
        memcpy(args + 3, large[i], sizeof *large);
        ca_hash = large[i][3];
        openssl_peer(ctx, SIGNED, 29, args);
    }
    static const struct { char *mode; Word error; } paths[] = {
        {"path-cross", 0}, {"path-reordered", 0}, {"path-expired-bridge", 0},
        {"path-branch", 0}, {"path-crowded", 0}, {"path-overflow", TLS(1024)},
        {"path-missing", TLS(0)}, {"path-wrong-key", TLS(1024)}, {"path-expired", TLS(512)},
        {"path-usage", TLS(1024)}, {"path-not-ca", TLS(1024)}, {"path-pathlen", TLS(1024)},
        {"path-constrained", TLS(1024)}
    };
    char *path_args[] = {"./tls_request", "TLS_AES_128_GCM_SHA256", "X25519", "alpha",
                         "ecdsa_secp256r1_sha256", "alpha-p384", "SHA384", "", NULL, NULL};
    ca_hash = "SHA256";
    for (size_t i = 0; i < sizeof paths / sizeof *paths; i++) {
        path_args[8] = paths[i].mode;
        bad_peer = paths[i].error;
        openssl_peer(ctx, bad_peer ? BAD_PEER : SIGNED, 29, path_args);
    }
    path_args[1] = "TLS_AES_256_GCM_SHA384";
    path_args[8] = "path-nine";
    handshake_peer(ctx, path_args, 0x110, 0, 0x1302, 29, 262186);
    memcpy(args + 5, issuers[0], sizeof *issuers);
    args[8] = "untrusted";
    char *others[] = {"server/ca.pem", "", "missing-ca.pem", NULL};
    for (size_t i = 0; i < sizeof others / sizeof *others; i++) {
        assert(others[i] ? !setenv("SSL_CERT_FILE", others[i], 1) : !unsetenv("SSL_CERT_FILE"));
        openssl_peer(ctx, UNTRUSTED, 29, args);
    }
    bundle_at = 2;
    bundle_error = EACCES;
    openssl_peer(ctx, UNTRUSTED, 29, args);
    assert(bundle_opens == bundle_at);
    bundle_error = 0;
    args[8] = "none";
    for (bundle_at = 1; bundle_at <= sizeof bundles / sizeof *bundles; bundle_at++) {
        bundle_opens = 0;
        openssl_peer(ctx, SIGNED, 29, args);
        assert(bundle_opens == bundle_at);
    }
    bundle_at = 0;
    assert(!unlink("signature-ca.pem"));
}

// tls.accept_verified. The rule covers beta.test and 192.0.2.7 under
// server/client-ca.pem. Names and digests come from the fixtures.
enum { WHOLE, ADDRESS_ONLY, OTHER_PORT, PROVIDED, USAGE };
enum {
    DIRECT, NONE, OPENSSL, FORGED, NO_CERT, UNTRUSTED_CLIENT, TOO_DEEP,
    LEGACY, FORGED12, EMPTY12, UNTRUSTED12, TOO_DEEP12, REQUIRED12, NO_EMS, DEFAULT_MIN
};
static const struct { const char *mode; Word policy; } peers[] = {
    [OPENSSL] = {"honest", 0x10c}, [FORGED] = {"forged", 0x108}, [NO_CERT] = {"empty", 0x108},
    [UNTRUSTED_CLIENT] = {"untrusted", 0x108}, [TOO_DEEP] = {"deep", 0x98},
    [LEGACY] = {"honest", 0x104}, [FORGED12] = {"forged", 0x10c}, [EMPTY12] = {"empty", 0x10c},
    [UNTRUSTED12] = {"untrusted", 0x10c}, [TOO_DEEP12] = {"deep", 0x9c},
    [REQUIRED12] = {"required", 0x104}, [NO_EMS] = {"no-ems", 0x104}, [DEFAULT_MIN] = {"default-min", 0x100}
};
static const struct Verified {
    char *leaf, *expected, *bundle;
    int net, peer;
    Word error, alert, digest;
} verified[] = {
    {"client-singleton", 0, "client-ca", WHOLE, DIRECT, 0, 0, UINT64_C(0x9334df7ace134b7a)},
    {"client-multi", "BETA.test.", "client-ca", WHOLE, DIRECT, 0, 0, UINT64_C(0x0d8f3e96fb5d5ebd)},
    {"client-reordered", "beta.test", "client-ca", WHOLE, DIRECT, 0, 0, UINT64_C(0xe161eccf7600e660)},
    {"client-reordered", "192.0.2.7", "client-ca", ADDRESS_ONLY, DIRECT, 0, 0, UINT64_C(0xe161eccf7600e660)},
    {"client-singleton", 0, "client-ca", WHOLE, OPENSSL, 0, 0, UINT64_C(0x9334df7ace134b7a)},
    {"client-usage", 0, "client-usage-ca", USAGE, DIRECT, 0, 0, UINT64_C(0xf7664b3883a654ec)},
    {"client-singleton", 0, "client-ca", WHOLE, FORGED, TLS(4<<8), 51, 0},
    {0, 0, "client-ca", WHOLE, NO_CERT, 0, 0, 0},
    {"alpha", 0, "client-ca", WHOLE, UNTRUSTED_CLIENT, TLS(0), 48, 0},
    {"client-singleton", 0, "client-ca", WHOLE, TOO_DEEP, TLS(4<<8), 42, 0},
    {"client-singleton", 0, "client-ca", WHOLE, LEGACY, 0, 0, UINT64_C(0x9334df7ace134b7a)},
    {"client-singleton", 0, "client-ca", WHOLE, FORGED12, TLS(4<<8), 51, 0},
    {0, 0, "client-ca", WHOLE, EMPTY12, 0, 0, 0},
    {"alpha", 0, "client-ca", WHOLE, UNTRUSTED12, TLS(0), 48, 0},
    {"client-singleton", 0, "client-ca", WHOLE, TOO_DEEP12, TLS(4<<8), 42, 0},
    {0, 0, "client-ca", WHOLE, REQUIRED12, TLS(5<<8), 40, 0},
    {0, 0, "client-ca", WHOLE, NO_EMS, TLS(4), 40, 0},
    {0, 0, "client-ca", WHOLE, DEFAULT_MIN, TLS(4), 70, 0},
    {0, 0, "client-ca", WHOLE, NONE, TLS(5<<8), 116, 0},
    {"alpha", "alpha.test", "client-ca", WHOLE, DIRECT, TLS(0), 48, 0},
    {"client-server-eku", 0, "client-ca", WHOLE, DIRECT, TLS(4<<8), 42, 0},
    {"client-invalid-ip", "beta.test", "client-ca", WHOLE, DIRECT, TLS(4<<8), 42, 0},
    {"client-multi", 0, "client-ca", WHOLE, DIRECT, TLS(1<<8), 49, 0},
    {"client-multi", "alpha.test", "client-ca", WHOLE, DIRECT, TLS(1<<8), 49, 0},
    {"client-duplicate", "beta.test", "client-ca", WHOLE, DIRECT, TLS(1<<8), 49, 0},
    {"client-dns-ip", "192.0.2.7", "client-ca", WHOLE, DIRECT, TLS(1<<8), 49, 0},
    {"client-wildcard", "beta.test", "client-ca", WHOLE, DIRECT, TLS(1<<8), 49, 0},
    {"client-cn", 0, "client-ca", WHOLE, DIRECT, TLS(1<<8), 49, 0},
    {"client-singleton", 0, "client-ca", ADDRESS_ONLY, DIRECT, TLS(1<<8), 49, 0},
    {"client-singleton", 0, "client-ca", OTHER_PORT, DIRECT, 1, 80, 0},
    {"client-singleton", 0, "client-ca", PROVIDED, DIRECT, 1, 80, 0},
    {"client-singleton", 0, "ca", WHOLE, DIRECT, 1, 80, 0},
    {"client-singleton", 0, 0, WHOLE, DIRECT, TLS(3), 80, 0},
    {"client-singleton", "*.test", "client-ca", WHOLE, DIRECT, TLS(1), 80, 0}
}, *want;
static Word client_nets[5];
static unsigned char client_pin[] = {0xf7,0x0b,0xdc,0x5e,0xe7,0x34,0xda,0xc1,0xc0,0xe1,0x84,0xf5,0xaf,0x5a,0xcb,0xe1,
                                     0xc2,0x19,0x37,0xe7,0x82,0x55,0x69,0xea,0x8c,0x72,0x42,0xfe,0x41,0x58,0xb9,0xf8};
static unsigned char usage_pin[] = {0xb2,0xa9,0x4d,0x62,0xa5,0x2e,0x20,0x10,0xc9,0x39,0xba,0xfc,0xec,0x16,0x5c,0xb9,
                                    0xbc,0x8b,0x0e,0x59,0xab,0xa4,0x0a,0xbe,0x38,0xcb,0x94,0xe0,0x57,0x1b,0xd6,0x04};
// RFC 7677's exchange, sent by a server to a client it verified.
#define NONCE "rOprNGfwEbeRWgbNEkqO"
#define SCRAM_NONCE NONCE "%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0"
#define PROOF "c=biws,r=" SCRAM_NONCE ",p=dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ="

static uint8_t verify(Word ctx, Word *result, Word *arg) {
    char pem[4096], leaf[4096], doc[4096], path[64];
    Address a = hirsel_core_host_accept(ctx, *arg, 0,0,0,0);
    assert(!a.status && !a.error);
    Word hello[] = {a.value, 0,0,0};
    Word h = ok(hirsel_core_host_io(ctx, 224, 0, hello, 0, 0));
    Buffer cert = file("server/alpha.der", leaf), *certs[] = {&cert}, own = {certs, 1, 0};
    Buffer http = text("http/1.1"), *items[] = {&http}, list = {items, 1, 0}, bundle = {0};
    if (want->bundle) {
        snprintf(path, sizeof path, "server/%s.pem", want->bundle);
        bundle = file(path, pem);
    }
    Buffer name = text(want->expected ? want->expected : "");
    Word key = seal(ctx, file("server/alpha.p8", doc), "tls_serve");
    Word req[] = {h, (Word)&own, key, (Word)&list, 0,0,0, 0x100, 99, client_nets[want->net], (Word)&bundle,
                  want->expected != NULL, (Word)&name, 99,99,99,99};
    int legacy = want->peer >= LEGACY;
    if (want->peer >= OPENSSL) req[7] = peers[want->peer].policy;
    Outcome r = hirsel_core_host_io(ctx, 224, 0, req, 5, 0);
    hirsel_core_secret_drop(ctx, key);
    Buffer b;
    Word view[] = {h, (Word)&b};
    assert(hirsel_core_host_io(ctx, 224, 0, view, 1, 0).error == 1);
    if (r.error != want->error) fprintf(stderr, "%s %s: error=%lx\n", want->leaf, want->expected, r.error);
    assert(!r.status && r.error == want->error && req[13] == want->digest);
    if (r.error) {
        assert(!r.value && !r.written && !req[8] && !req[14] && !req[15] && !req[16]);
        assert(hirsel_core_net_split(ctx, a.value, 0).error == 1);
    } else {
        Word session = legacy ? 0x303 | (Word)29 << 16 | (Word)0xc02b << 32 : receipt(0x100, 0);
        Word auth = want->leaf ? (Word)2 << 48 | (Word)1 << 58 : (Word)3 << 48;
        assert(r.value == a.value && r.written == 1 && req[8] == (session | auth));
        if (!want->leaf) assert(!req[14] && !req[15] && !req[16]);
        Outcome halves = hirsel_core_net_split(ctx, r.value, 0);
        named(ctx, halves.written, !want->leaf ? "" : want->net == ADDRESS_ONLY ? "192.0.2.7" : "beta.test");
        receive(ctx, ok(halves), "ping");
        if (want->leaf && !strcmp(want->leaf, "client-multi")) {
            Buffer first = text("n,,n=user,r=" NONCE), none = {0};
            Buffer last = text("r=" SCRAM_NONCE ",s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096");
            Buffer bound = text("p=tls-server-end-point,,n=user,r=" NONCE);
            Word other = seal(ctx, text("pencil"), "tls_send(alpha.test)");
            Word good = seal(ctx, text("pencil"), "tls_send(beta.test)");
            Word proof[] = {halves.written, other, (Word)&first, (Word)&last, (Word)&none, (Word)&none, 4096, 1000000, 0,0,0};
            assert(hirsel_core_host_io(ctx, 238, 0, proof, 0, 0).error == 1);
            proof[1] = good;
            proof[2] = (Word)&bound;
            assert(hirsel_core_host_io(ctx, 238, 0, proof, 0, 0).error == 4);
            proof[2] = (Word)&first;
            Word pending = ok(hirsel_core_host_io(ctx, 238, 0, proof, 0, 0));
            assert(!ok(hirsel_core_host_io(ctx, 238, pending, NULL, 3, 0)));
            hirsel_core_secret_drop(ctx, other);
            hirsel_core_secret_drop(ctx, good);
        } else if (want->leaf && !strcmp(want->leaf, "client-reordered") && want->net == WHOLE) {
            Buffer wire = text("re");
            Word ids[] = {seal(ctx, text("ply"), "tls_send(alpha.test)"),
                          seal(ctx, text("ply"), "tls_send(beta.test)")};
            Buffer one = {ids, 1, 0}, marks = {(Word[]){2, 0, 0, 0}, 4, 0};
            Outcome sent = hirsel_core_host_send_secret(ctx, halves.written, &wire, &one, &marks, 0,0,0,0);
            assert(sent.error == 1 && !sent.written);
            one.data = ids + 1;
            assert(!ok(hirsel_core_host_send_secret(ctx, halves.written, &wire, &one, &marks, 0,0,0,0)));
            hirsel_core_secret_drop(ctx, ids[0]);
            hirsel_core_secret_drop(ctx, ids[1]);
        } else send_text(ctx, halves.written, "reply");
        hirsel_core_socket_drop(ctx, halves.written);
        hirsel_core_socket_drop(ctx, halves.value);
    }
    *result = 1;
    return 0;
}

static void present(Word ctx, uint16_t port) {
    char leaf[4096], doc[4096], path[64];
    Buffer cert = {0}, *certs[] = {&cert}, own = {certs, 1, 0};
    Word key = 0;
    if (want->leaf) {
        snprintf(path, sizeof path, "server/%s.der", want->leaf);
        cert = file(path, leaf);
        key = seal(ctx, file(strcmp(want->leaf, "alpha") ? "server/beta.p8" : "server/alpha.p8", doc),
                   "mtls_client_id(alpha.test)");
    }
    Buffer name = text("alpha.test"), http = text("http/1.1"), *items[] = {&http}, list = {items, 1, 0};
    Word socket = ok(hirsel_core_host_connect(ctx, 2, 0,0,0x7f000001, port, 0,0,0,0));
    Word req[] = {socket, (Word)&name, 1, (Word)&roots, (Word)&list, 0,0,0, 0x100, 0,0,0,0,0, (Word)&own, key};
    Outcome r = hirsel_core_host_io(ctx, 220, 2, req, key != 0, 0);
    if (key) hirsel_core_secret_drop(ctx, key);
    if (want->alert == 80) {
        assert(r.error == TLS(4 | 80<<8));
        return;
    }
    Outcome halves = hirsel_core_net_split(ctx, ok(r), 0);
    if (want->alert) {
        char data[8];
        Buffer b = {data, 0, sizeof data};
        r = hirsel_core_host_recv_bounded(ctx, ok(halves), &b, 8, 0,0,0,0);
        if (r.error != TLS(4 | want->alert<<8)) fprintf(stderr, "%s: alert=%lx\n", want->leaf, r.error);
        assert(r.error == TLS(4 | want->alert<<8) && !b.len);
    } else {
        send_text(ctx, halves.written, "ping");
        receive(ctx, ok(halves), strcmp(want->leaf, "client-multi") ? "reply" : PROOF);
    }
    hirsel_core_socket_drop(ctx, halves.written);
    hirsel_core_socket_drop(ctx, halves.value);
}

static Word narrow_client(Word ctx, char *pattern, Word low, Word high, unsigned char *pin) {
    Buffer names = text(pattern), digest = {pin, 32, 0};
    Word row[15] = {4, (Word)&names, low, high, (Word)&digest};
    Buffer rules = {row, 1, 0};
    return ok(hirsel_core_host_io(ctx, 24, 2, &rules, 0, 0));
}

static void check_verified(Word ctx, Word listener, uint16_t port) {
    Value v = {8,8,8,0};
    client_nets[WHOLE] = 2;
    client_nets[ADDRESS_ONLY] = narrow_client(ctx, "192.0.2.7", port, port, client_pin);
    client_nets[OTHER_PORT] = narrow_client(ctx, "*", 1, 1, client_pin);
    client_nets[USAGE] = narrow_client(ctx, "beta.test", port, port, usage_pin);
    client_nets[PROVIDED] = ok(hirsel_core_provide_net(ctx, 128, 0));
    for (size_t i = 0; i < sizeof verified / sizeof *verified; i++) {
        want = &verified[i];
        Spawn s = hirsel_core_spawn(ctx, 10, 262144, &listener, verify, (Layout){v,v}, 0);
        assert(!s.status && s.task);
        pid_t pid = 0;
        if (want->peer < OPENSSL) present(ctx, port);
        else {
            pid = fork();
            assert(pid >= 0);
            if (!pid) {
                char text[8];
                snprintf(text, sizeof text, "%u", port);
                int legacy = want->peer >= LEGACY;
                execl("./tls_ticket_peer", "./tls_ticket_peer", text, peers[want->peer].mode,
                      legacy ? "12" : "13", (char *)NULL);
                _exit(127);
            }
        }
        Word done = 0;
        Join j = hirsel_core_join(ctx, s.task, &done, 0);
        assert(!j.status && !j.kind && !j.causes && done);
        int status;
        if (pid) assert(waitpid(pid, &status, 0) == pid && status == 0);
    }
}

void *__wrap_calloc(size_t n, size_t size) {
    if (refuse_size && n == 1 && size == refuse_size) {
        refuse_size = 0;
        return NULL;
    }
    void *p = __real_calloc(n, size);
    if (plain_mode && n == 1 && size == plain_size) {
        assert(!plain_buffer && p);
        plain_buffer = p;
    }
    return p;
}

static void plain_sealed(Word ctx, Address listener) {
    Word socket = ok(hirsel_core_host_connect(ctx, 2, 0,0,0x7f000001, listener.port, 0,0,0,0));
    Address peer = hirsel_core_host_accept(ctx, listener.value, 0,0,0,0);
    assert(!peer.status && !peer.error);
    Outcome tx = hirsel_core_net_split(ctx, socket, 0);
    Outcome rx = hirsel_core_net_split(ctx, peer.value, 0);
    assert(ok(tx) && ok(rx));
    Word words[] = {1, 0, 0, 0}, id = seal(ctx, text("pencil"), "tls_send(alpha.test)");
    Buffer wire = text("[]"), secrets = {&id, 1, 0}, marks = {words, 4, 0};
#define PLAIN_SEND(w, kind) hirsel_core_host_send_secret(ctx, w, &wire, &secrets, &marks, kind,0,0,0)
    denied(PLAIN_SEND(tx.written, 128));
    hirsel_core_secret_drop(ctx, id);
    id = seal(ctx, text("pencil"), "tcp_send");
    denied(PLAIN_SEND(tx.written, 0));
    denied(PLAIN_SEND(tx.value, 128));
    words[0] = 3;
    denied(PLAIN_SEND(tx.written, 128));
    words[0] = 1;
    plain_size = sizeof "[pencil]";
    refuse_size = plain_size;
    assert(PLAIN_SEND(tx.written, 128).error == 13 && !refuse_size);
    for (unsigned mode = COMPLETE; mode <= CANCEL_AFTER; ++mode) {
        plain_mode = mode;
        plain_calls = plain_wipes = 0;
        Outcome r = PLAIN_SEND(tx.written, 128);
        plain_mode = 0;
        assert(plain_wipes == 1 && !plain_buffer && !r.value);
        if (mode == COMPLETE || mode == SHORT) {
            assert(!r.status && !r.error && !r.written);
            assert(plain_calls == (mode == SHORT ? 3u : 1u));
            receive(ctx, rx.value, "[pencil]");
        } else {
            assert(r.status || r.error);
            assert(r.written == (mode == PARTIAL || mode == CANCEL_AFTER));
            if (r.written) receive(ctx, rx.value, "[pe");
        }
    }
#undef PLAIN_SEND
    hirsel_core_secret_drop(ctx, id);
    hirsel_core_socket_drop(ctx, tx.value);
    hirsel_core_socket_drop(ctx, tx.written);
    hirsel_core_socket_drop(ctx, rx.value);
    hirsel_core_socket_drop(ctx, rx.written);
}

static void refuse_handshake_blocks(Word ctx, Address listener) {
    const size_t sizes[] = {144, sizeof(Stream), 8192, 16648};
    for (size_t i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        Word sock = ok(hirsel_core_host_connect(ctx, 2, 0,0,0x7f000001, listener.port, 0,0,0,0));
        Address peer = hirsel_core_host_accept(ctx, listener.value, 0,0,0,0);
        assert(!peer.status && !peer.error);
        hirsel_core_socket_drop(ctx, peer.value);
        Buffer name = text("alpha.test"), offers = {0};
        Word req[] = {sock, (Word)&name, 1, (Word)&roots, (Word)&offers, 0,0,0, 0,0,0,0,0,0,0,0};
        refuse_size = sizes[i];
        Outcome r = hirsel_core_host_io(ctx, 220, 2, req, 0, 0);
        assert(!refuse_size && !r.status && r.error == 13 && !r.value && !r.written);
        assert(hirsel_core_net_split(ctx, sock, 0).error == 1);
    }
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)out;
    check_bindings(ctx, cfg);
    char pem[4096], leaf[4096], doc[4096];
    roots = file("server/ca.pem", pem);
    Buffer cert = file("server/alpha.der", leaf), *items[] = {&cert};
    chain = (Buffer){items, 1, 0};
    private_key = file("server/alpha.p8", doc);
    Address a = hirsel_core_host_listen(ctx, 2, 0,0,0x7f000001, 0, 4, 0);
    assert(!a.status && !a.error && a.port);
    if (__real_calloc && __real_hirsel_core_host_socket_send) plain_sealed(ctx, a);
    if (__real_calloc) refuse_handshake_blocks(ctx, a);
    Value v = {8,8,8,0};
    for (scenario = PLAIN; scenario <= UNREQUESTED; ++scenario) {
        if (scenario == ED25519) {
            cert = file("server/alpha-ed25519.der", leaf);
            private_key = file("server/alpha-ed25519.p8", doc);
        } else if (scenario == NAME) {
            cert = file("server/alpha.der", leaf);
            private_key = file("server/alpha.p8", doc);
        }
        if (scenario == BAD_SIGNATURE) leaf[cert.len-1] ^= 1;
        if (__real_calloc && scenario == HYBRID) refuse_size = 22656;
        Spawn s = hirsel_core_spawn(ctx, 10, 262144, &a.value, serve, (Layout){v,v}, 0);
        assert(!s.status && s.task);
        client(ctx, a.port, 0);
        assert(!refuse_size);
        Word done = 0;
        Join j = hirsel_core_join(ctx, s.task, &done, 0);
        assert(!j.status && !j.kind && !j.causes && done);
        if (scenario == PLAIN) record_cycles(ctx, done);
        if (scenario == BAD_SIGNATURE) leaf[cert.len-1] ^= 1;
    }
    for (int i = 0; i < PUBLIC_SUITES * 3; i++) {
        char *args[] = {"./tls_request", (char *)public_suites[i % PUBLIC_SUITES], public_groups[i / PUBLIC_SUITES].name, NULL};
        openssl_peer(ctx, PRESENT, public_groups[i / PUBLIC_SUITES].id, args);
    }
    check_verified(ctx, a.value, a.port);
    check_signatures(ctx);
    check_legacy(ctx);
    scenario = WRONG_SCOPE;
    client(ctx, a.port, 0);
    hirsel_core_socket_drop(ctx, a.value);
    return 0;
}

typedef struct { const char *ptr; Word len; } View;
typedef struct { View name, source, policy; } Binding;
_Static_assert(sizeof(Binding) == 48, "Secret launch ABI");
#define VIEW(s) {s, sizeof(s) - 1}

static void fixture(const char *path, const void *bytes, size_t n) {
    FILE *f = fopen(path, "wbx");
    assert(f && fwrite(bytes, 1, n, f) == n && !fclose(f));
}

static uint8_t unreachable(Word ctx, Word cfg, Word out) {
    (void)ctx; (void)cfg; (void)out;
    assert(0 && "malformed bindings reached the entry");
    return 0;
}

static void bad_bindings(Word *input, View *names, Binding *rows) {
    Word counts[] = {0, SECRET_COUNT - 1, SECRET_COUNT + 1, UINTPTR_MAX};
    for (size_t i = 0; i < sizeof counts / sizeof *counts; ++i) {
        input[17] = counts[i];
        assert(hirsel_core_os_run(input, (Word)names, unreachable) == 103);
    }
    input[17] = SECRET_COUNT;
    input[16] = 0;
    assert(hirsel_core_os_run(input, (Word)names, unreachable) == 103);
    input[16] = UINTPTR_MAX - 47;
    assert(hirsel_core_os_run(input, (Word)names, unreachable) == 103);
    input[16] = (Word)rows;
    assert(hirsel_core_os_run(input, 0, unreachable) == 103);
    Binding saved = rows[SIGNER];
    rows[SIGNER] = rows[MAC];
    rows[MAC] = saved;
    assert(hirsel_core_os_run(input, (Word)names, unreachable) == 103);
    rows[MAC] = rows[SIGNER];
    names[6] = names[5];
    assert(hirsel_core_os_run(input, (Word)names, unreachable) == 103);
    names[6] = saved.name;
    Binding invalid[] = {
        {{NULL, 6}, saved.source, saved.policy},
        {saved.name, {NULL, 12}, saved.policy},
        {saved.name, VIEW("file:"), saved.policy},
        {saved.name, VIEW("file:signer.key\0extra"), saved.policy},
        {saved.name, VIEW("file:missing.key"), saved.policy},
        {saved.name, VIEW("file:empty.key"), saved.policy},
        {saved.name, VIEW("env:"), saved.policy}, {saved.name, VIEW("env:1A"), saved.policy},
        {saved.name, VIEW("env:A-B"), saved.policy}, {saved.name, VIEW("env:A="), saved.policy},
        {saved.name, VIEW("env:*"), saved.policy}, {saved.name, VIEW("env:A,B"), saved.policy},
        {saved.name, VIEW("env:A\0"), saved.policy}, {saved.name, VIEW("ENV:HOME"), saved.policy},
        {saved.name, VIEW("dotenv:signer.key"), saved.policy}, {saved.name, VIEW("dotenv:#KEY"), saved.policy},
        {saved.name, VIEW("dotenv:signer.key#"), saved.policy}, {saved.name, VIEW("dotenv:signer.key#1K"), saved.policy},
        {saved.name, VIEW("dotenv:signer.key#A#B-"), saved.policy}, {saved.name, VIEW("dotenv:signer.key\0#KEY"), saved.policy},
        {saved.name, saved.source, VIEW("mac verify")}, {saved.name, saved.source, VIEW("kdf digest")},
        {saved.name, saved.source, {NULL, 3}},
        {saved.name, saved.source, VIEW("")},
        {saved.name, saved.source, VIEW("tls_send")},
        {saved.name, saved.source, VIEW("tls_send(,)")},
        {saved.name, saved.source, VIEW("tls_serve sign(ed25519)")}
    };
    for (size_t i = 0; i < sizeof invalid / sizeof *invalid; ++i) {
        rows[SIGNER] = invalid[i];
        assert(hirsel_core_os_run(input, (Word)names, unreachable) == 103);
    }
    rows[SIGNER] = saved;
}

#define SLOT(s) {(Word)(s), sizeof(s) - 1}

static bool entered;

static uint8_t enter(Word ctx, Word cfg, Word out) {
    (void)ctx; (void)cfg; (void)out;
    entered = true;
    return 0;
}

static bool was_read(int watch) {
    char event[4096] __attribute__((aligned(8)));
    bool any = false;
    while (read(watch, event, sizeof event) > 0) any = true;
    return any;
}

static struct stat original;
static int borrowed[2];
static Word borrows;
static bool replaced;

// The entry wrapper runs here, after the check and the secret reads.
static uint8_t borrow(Word ctx, Word cfg, Word out) {
    Word *roots = (Word *)((Word *)cfg)[51];
    if (replaced) assert(!rename("roots/other", "roots/moved") && !symlink("app/keys", "roots/other"));
    for (Word i = 0; i < borrows; ++i) {
        struct stat held;
        assert(roots[i]);
        borrowed[i] = (int)roots[i] - 1;
        assert(fcntl(borrowed[i], F_GETFD) == FD_CLOEXEC && !fstat(borrowed[i], &held) && S_ISDIR(held.st_mode));
        assert(!replaced || (held.st_dev == original.st_dev && held.st_ino == original.st_ino));
        // No entry handle names the borrowed descriptor, in either right.
        for (Word j = 0; j < ((Word *)cfg)[4]; ++j) {
            Word handle = ((Word *)((Word *)cfg)[3])[j];
            assert(handle != roots[i] && (handle & ~(1UL << 32)) != roots[i] - 1);
        }
    }
    if (replaced) assert(!unlink("roots/other") && !rename("roots/moved", "roots/other"));
    return enter(ctx, cfg, out);
}

static uint8_t closed(Word ctx, Word cfg, Word out) {
    Word *roots = (Word *)((Word *)cfg)[51];
    assert(!roots[0] && roots[1]);
    return enter(ctx, cfg, out);
}

static void assert_hardlink_blocked(Word ctx, Word dir, const char *path, bool symlink_leaf) {
    Buffer name = {(void *)path, strlen(path), 0};
    for (uint8_t mode = 0; mode <= 7; ++mode) {
        Outcome r = hirsel_core_host_op(ctx, 0, dir, &name, mode, 0);
        assert(!r.status && !r.value && r.error == (mode == 3 ? 3 : 2));
    }
    Outcome reg = hirsel_core_host_dir_entry(ctx, 81, dir, &name, 0, 0);
    assert(!reg.status && !reg.value && reg.error == 2);
    if (symlink_leaf) return;
    StatOutcome st = hirsel_core_host_stat(ctx, 46, dir, &name, 0, 0);
    assert(!st.outcome.status && st.outcome.error == 2 && !st.inode);
    Word words[7] = {0};
    Outcome pst = hirsel_core_host_dir_entry(ctx, 87, dir, &name, words, 0);
    assert(!pst.status && pst.error == 2 && !words[0] && !words[1]);
    Outcome rm = hirsel_core_host_op(ctx, 8, dir, &name, 0, 0);
    assert(!rm.status && rm.error == 2);
    Outcome rmt = hirsel_core_host_op(ctx, 9, dir, &name, 0, 0);
    assert(!rmt.status && rmt.error == 2);
    Buffer moved = text("moved.key"), plain = text("plain.key");
    for (uint8_t op = 14; ; op = 214) {
        Outcome mv_src = hirsel_core_host_dir_entry(ctx, op, dir, &name, &moved, 0);
        assert(!mv_src.status && mv_src.error == 2);
        Outcome mv_dst = hirsel_core_host_dir_entry(ctx, op, dir, &plain, &name, 0);
        assert(!mv_dst.status && mv_dst.error == 2);
        if (op == 214) break;
    }
}

static uint8_t hardlink_denied(Word ctx, Word cfg, Word out) {
    Word dir = hirsel_core_entry_grant(cfg, 0, 1);
    assert(dir);
    assert_hardlink_blocked(ctx, dir, "hard.key", false);
    assert_hardlink_blocked(ctx, dir, "hard.env", false);
    assert_hardlink_blocked(ctx, dir, "sub/nested.key", false);
    assert_hardlink_blocked(ctx, dir, "sub_link/nested.key", false);
    assert_hardlink_blocked(ctx, dir, "sym.key", true);
    Buffer sub_name = text("sub"), deep_name = text("deep");
    Word sub = ok(hirsel_core_host_op(ctx, 43, dir, &sub_name, 0, 0));
    assert(sub);
    Buffer nested = text("nested.key"), moved = text("moved.key"), dummy = text("dummy.key");
    for (uint8_t mode = 0; mode <= 7; ++mode) {
        Outcome r = hirsel_core_host_op(ctx, 0, sub, &nested, mode, 0);
        assert(!r.status && !r.value && r.error == (mode == 3 ? 3 : 2));
    }
    Outcome sreg = hirsel_core_host_dir_entry(ctx, 81, sub, &nested, 0, 0);
    assert(!sreg.status && !sreg.value && sreg.error == 2);
    StatOutcome sst = hirsel_core_host_stat(ctx, 46, sub, &nested, 0, 0);
    assert(!sst.outcome.status && sst.outcome.error == 2 && !sst.inode);
    Word swords[7] = {0};
    Outcome spst = hirsel_core_host_dir_entry(ctx, 87, sub, &nested, swords, 0);
    assert(!spst.status && spst.error == 2 && !swords[0] && !swords[1]);
    assert(hirsel_core_host_op(ctx, 8, sub, &nested, 0, 0).error == 2);
    assert(hirsel_core_host_op(ctx, 9, sub, &nested, 0, 0).error == 2);
    assert(hirsel_core_host_dir_entry(ctx, 14, sub, &nested, &moved, 0).error == 2);
    assert(hirsel_core_host_dir_entry(ctx, 214, sub, &nested, &moved, 0).error == 2);
    assert(hirsel_core_host_dir_entry(ctx, 14, sub, &dummy, &nested, 0).error == 2);
    assert(hirsel_core_host_dir_entry(ctx, 214, sub, &dummy, &nested, 0).error == 2);
    StatOutcome dst = hirsel_core_host_stat(ctx, 46, sub, &dummy, 0, 0);
    assert(!dst.outcome.status && !dst.outcome.error && dst.outcome.value == 1);
    Outcome rmt_deep = hirsel_core_host_op(ctx, 9, sub, &deep_name, 0, 0);
    assert(!rmt_deep.status && rmt_deep.error == 2);
    Outcome rmt_sub = hirsel_core_host_op(ctx, 9, dir, &sub_name, 0, 0);
    assert(!rmt_sub.status && rmt_sub.error == 2);
    Buffer nested2 = text("sub/deep/nested2.key");
    assert(hirsel_core_host_stat(ctx, 46, dir, &nested2, 0, 0).outcome.error == 2);
    // Positive controls: a normal file in the same Dir still stats, reads, truncates, writes and renames.
    Buffer plain = text("plain.key"), plain2 = text("plain2.key");
    StatOutcome pst = hirsel_core_host_stat(ctx, 46, dir, &plain, 0, 0);
    assert(!pst.outcome.status && !pst.outcome.error && pst.outcome.value == 13 && pst.inode);
    Word words[7] = {0};
    ok(hirsel_core_host_dir_entry(ctx, 87, dir, &plain, words, 0));
    assert(words[1] == 13);
    Word rf = ok(hirsel_core_host_op(ctx, 0, dir, &plain, 0, 0));
    char bytes[32] = {0};
    Buffer rbuf = {bytes, 0, sizeof bytes};
    assert(ok(hirsel_core_host_op(ctx, 1, rf, &rbuf, 0, 0)) == 13 && !memcmp(bytes, "K=value-value", 13));
    ok(hirsel_core_host_op(ctx, 3, rf, 0, 0, 0));
    Word wf = ok(hirsel_core_host_op(ctx, 0, dir, &plain, 1, 0));
    StatOutcome trunc_st = hirsel_core_host_stat(ctx, 46, dir, &plain, 0, 0);
    assert(!trunc_st.outcome.status && !trunc_st.outcome.error && trunc_st.outcome.value == 0);
    Buffer restore = text("K=value-value");
    Outcome wr = hirsel_core_host_op(ctx, 2, wf, &restore, 0, 0);
    assert(!wr.status && !wr.error && wr.written == 13);
    ok(hirsel_core_host_op(ctx, 3, wf, 0, 0, 0));
    ok(hirsel_core_host_dir_entry(ctx, 14, dir, &plain, &plain2, 0));
    ok(hirsel_core_host_dir_entry(ctx, 14, dir, &plain2, &plain, 0));
    return enter(ctx, cfg, out);
}

static unsigned open_files(void) {
    unsigned n = 0;
    for (int fd = 0; fd < 1024; ++fd) n += fcntl(fd, F_GETFD) >= 0;
    return n;
}

static unsigned variable_reads;

extern char *__real_getenv(const char *);
char *__wrap_getenv(const char *name) {
    variable_reads += !strcmp(name, "ROOT") || !strcmp(name, "ABSENT");
    return __real_getenv(name);
}

#define SCRATCH "# scratch"
extern void __real_free(void *);
void __wrap_free(void *p) {
    if (p && p == plain_buffer) {
        zero_tail((Word)p, 0, plain_size);
        ++plain_wipes;
        plain_buffer = NULL;
    }
    assert(!p || ((Word)p != held_transcript && (Word)p != held_client &&
                  (Word)p != held_server && (Word)p != held_session));
    assert(!p || !memmem(p, malloc_usable_size(p), SCRATCH, sizeof SCRATCH - 1));
    __real_free(p);
}

static void refused(Word *input, View *names, const char *message) {
    char said[4096];
    int out[2], err = dup(2);
    assert(err >= 0 && !pipe2(out, O_CLOEXEC | O_NONBLOCK) && dup2(out[1], 2) == 2);
    unsigned status = hirsel_core_os_run(input, (Word)names, unreachable);
    assert(dup2(err, 2) == 2 && !close(err) && !close(out[1]));
    ssize_t n = read(out[0], said, sizeof said);
    assert(!close(out[0]) && status == 103 && n == (ssize_t)strlen(message) && !memcmp(said, message, n));
}

// The two secrets hold the same bytes.
static uint8_t alike(Word ctx, Word cfg, Word out) {
    unsigned char tags[2][32];
    Buffer data = text("Hi There");
    for (int i = 0; i < 2; ++i) ok(hirsel_core_secret_hmac_sha256(ctx, hirsel_core_entry_grant(cfg, 11, i), &data, tags[i], 0));
    assert(!memcmp(tags[0], tags[1], 32));
    return enter(ctx, cfg, out);
}

static void put(const char *path, View a, View b) {
    FILE *f = fopen(path, "wb");
    assert(f && fwrite(a.ptr, 1, a.len, f) == a.len && fwrite(b.ptr, 1, b.len, f) == b.len && !fclose(f));
}

static void source_grants(void) {
    Word secrets[] = {11,0, 11,0};
    View pair[] = {VIEW("plain"), VIEW("held")};
    Binding rows[] = {{pair[0], VIEW("file:value.key"), VIEW("mac")}, {pair[1], VIEW("env:ROOT"), VIEW("mac")}};
    Word input[40] = {1048576, [7]=(Word)secrets, [8]=2, [16]=(Word)rows, [17]=2};
    char value[] = " a='b' #\"$X\\\r\n\t\xff ";
    View bytes = {value, strlen(value)}, none = VIEW("");
    put("value.key", bytes, none);
    assert(!setenv("ROOT", value, 1) && !unsetenv("ABSENT"));
    entered = false;
    assert(!hirsel_core_os_run(input, (Word)pair, alike) && entered);
    rows[1].source = (View)VIEW("env:ABSENT");
    refused(input, pair, "SecretSource: env:ABSENT\n");
    assert(!setenv("ABSENT", "", 1));
    refused(input, pair, "SecretSource: env:ABSENT\n");

    // An Env grant that covers the variable refuses before anything is read, in either order.
    rows[1].source = (View)VIEW("env:ROOT");
    int watch = inotify_init1(IN_NONBLOCK | IN_CLOEXEC);
    assert(watch >= 0 && inotify_add_watch(watch, "value.key", IN_ACCESS | IN_OPEN) >= 0);
    struct { Word patterns[2]; bool covers; } env[] = {
        {SLOT("ROOT"), true}, {SLOT("A,ROOT"), true}, {SLOT("ROOT,A"), true}, {SLOT("ROO,ROOTS,ROOT"), true},
        {SLOT("RO*"), true}, {SLOT("ROOT*"), true}, {SLOT("*"), true}, {SLOT("A*,R*"), true},
        {SLOT("ROO"), false}, {SLOT("ROOTS"), false}, {SLOT("ROOTS*"), false}, {SLOT("AROOT"), false},
        {SLOT("root"), false}, {SLOT("A*,OOT*"), false}
    };
    Word other[2] = SLOT("A,B_*");
    for (size_t i = 0; i < sizeof env / sizeof *env; ++i) {
        Word a = (Word)env[i].patterns, b = (Word)other;
        Word params[][8] = {{7,a, 11,0, 11,0, 7,b}, {11,0, 11,0, 7,b, 7,a}, {11,0, 7,a, 11,0, 7,b}};
        View names[][4] = {{VIEW("a"), pair[0], pair[1], VIEW("b")}, {pair[0], pair[1], VIEW("a"), VIEW("b")},
                           {pair[0], VIEW("a"), pair[1], VIEW("b")}};
        input[8] = 4;
        for (size_t k = 0; k < 3; ++k) {
            input[7] = (Word)params[k];
            variable_reads = 0;
            if (env[i].covers) refused(input, names[k], "EnvSecretOverlap: ROOT\n");
            else assert(!hirsel_core_os_run(input, (Word)names[k], alike));
            assert((variable_reads != 0) == !env[i].covers && was_read(watch) == !env[i].covers);
        }
    }
    assert(!close(watch));
    input[7] = (Word)secrets;
    input[8] = 2;

    struct { View file, value; } good[] = {
        {VIEW("KEY=value\n"), VIEW("value")}, {VIEW("KEY=value"), VIEW("value")},
        {VIEW("KEY=value\r\nB=2\r\n"), VIEW("value")}, {VIEW("\n \t\r\n#KEY=no\n\t # KEY=no\nKEY=a\n"), VIEW("a")},
        {VIEW("KEY==a=b#c d \n"), VIEW("=a=b#c d ")}, {VIEW("KEY='a\"b'\n"), VIEW("a\"b")},
        {VIEW("KEY=\"it's # \"\r\n"), VIEW("it's # ")}, {VIEW("KEY=a'b\"\n"), VIEW("a'b\"")},
        {VIEW("KEY=\\n$HOME${B}\n"), VIEW("\\n$HOME${B}")}, {VIEW("KEY=\"a\\n\""), VIEW("a\\n")},
        {VIEW("KEY= 'v'\n"), VIEW(" 'v'")}, {VIEW("key=x\nKEY2=y\nKE=z\nKEY=v\n"), VIEW("v")},
        {VIEW("B=\nC=''\nKEY=v\nB=1\n_1=2"), VIEW("v")}, {VIEW("KEY=\xff\x01\t\n"), VIEW("\xff\x01\t")}
    };
    View bad[] = {
        VIEW(""), VIEW("B=1\n"), VIEW("#KEY=v\n"), VIEW("KEY=\n"), VIEW("KEY=\r\n"), VIEW("KEY=''\n"), VIEW("KEY=\"\""),
        VIEW("KEY=a\nKEY=a\n"), VIEW("KEY=a\nKEY=\n"), VIEW("KEY=\nKEY=a\n"), VIEW("KEY\n"), VIEW("KEY=v\nB"),
        VIEW("KEY=v\nexport B=1\n"), VIEW("KEY=v\n B=1\n"), VIEW(" KEY=v\n"), VIEW("KEY =v\n"), VIEW("KEY=v\n=x\n"),
        VIEW("KEY=v\n1B=x\n"), VIEW("KEY=v\nA.B=x\n"), VIEW("\xef\xbb\xbfKEY=v\n"), VIEW("KEY='v\n"), VIEW("KEY='v'x\n"),
        VIEW("KEY='v' \n"), VIEW("KEY='a'b'\n"), VIEW("KEY=\"v'\n"), VIEW("KEY='\n"), VIEW("KEY=v\nB='x\n"),
        VIEW("KEY=\"a\\\"b\"\n"), VIEW("KEY=v\rB=1\n"), VIEW("KEY=v\r"), VIEW("KEY=v\r\r\n"), VIEW("KEY=v\n#a\rb\n"),
        VIEW("KEY=v\0\n"), VIEW("KEY=v\n#\0\n"), VIEW("KEY=v\n\0")
    };
    View scratch = VIEW(SCRATCH "\n");
    rows[1].source = (View)VIEW("dotenv:a#b.env#KEY");
    rows[1].policy = (View)VIEW("mac");
    for (size_t i = 0; i < sizeof good / sizeof *good; ++i) {
        put("a#b.env", scratch, good[i].file);
        put("value.key", good[i].value, none);
        entered = false;
        assert(!hirsel_core_os_run(input, (Word)pair, alike) && entered);
    }
    for (size_t i = 0; i < sizeof bad / sizeof *bad; ++i) {
        put("a#b.env", scratch, bad[i]);
        refused(input, pair, "SecretSource: dotenv:a#b.env#KEY\n");
    }
    put("a#b.env", none, none);
    refused(input, pair, "SecretSource: dotenv:a#b.env#KEY\n");
    assert(!unlink("a#b.env") && !unlink("value.key") && !unsetenv("ROOT") && !unsetenv("ABSENT"));
}

static void file_grants(void) {
    assert(!mkdir("roots", 0700) && !mkdir("roots/app", 0700) && !mkdir("roots/app/keys", 0700)
           && !mkdir("roots/app/keys/below", 0700) && !mkdir("roots/other", 0700));
    fixture("roots/app/keys/secret.key", "K=value-value", 13);
    fixture("roots/other/plain.key", "K=value-value", 13);
    assert(!symlink("app", "roots/alias"));
    char cwd[2048], full[3000], held[3100];
    assert(getcwd(cwd, sizeof cwd));
    snprintf(full, sizeof full, "%s/roots/app", cwd);
    snprintf(held, sizeof held, "file:%s/roots/other/../alias/keys/secret.key", cwd);
    int watch = inotify_init1(IN_NONBLOCK | IN_CLOEXEC);
    assert(watch >= 0 && inotify_add_watch(watch, "roots/app/keys/secret.key", IN_ACCESS) >= 0
           && inotify_add_watch(watch, "roots/other/plain.key", IN_ACCESS) >= 0);
    struct { Word root[2]; bool overlaps; } roots[] = {
        {SLOT("roots/app/keys"), true}, {SLOT("roots/app"), true}, {SLOT("."), true},
        // QEMU redirects "/" to its library root.
        {SLOT("../../../../../../../../../../../../../../../../../../../.."), true},
        {SLOT("roots/alias/keys"), true}, {SLOT("roots/other/../app"), true}, {{(Word)full, strlen(full)}, true},
        {SLOT("\0ro:roots"), true}, {SLOT("\0view:ro:read_link_data:roots/alias/keys"), true},
        {SLOT("roots/other"), false}, {SLOT("\0ro:roots/app/keys/below"), false}
    };
    View sources[] = {VIEW("file:roots/app/keys/secret.key"), VIEW("file:roots/alias/keys/secret.key"),
                      {held, strlen(held)}, VIEW("dotenv:roots/app/keys/secret.key#K"),
                      VIEW("dotenv:roots/alias/keys/secret.key#K")};
    Word params[][8] = {{0,0, 0,1, 11,0, 11,0}, {11,0, 11,0, 0,0, 0,1}, {11,0, 0,1, 11,0, 0,0}};
    View names[][4] = {{VIEW("a"), VIEW("b"), VIEW("plain"), VIEW("held")},
                       {VIEW("plain"), VIEW("held"), VIEW("a"), VIEW("b")},
                       {VIEW("plain"), VIEW("b"), VIEW("held"), VIEW("a")}};
    Word dirs[4] = SLOT("roots/app/keys/below");
    Binding rows[] = {{VIEW("plain"), VIEW("file:roots/app/keys/secret.key"), VIEW("mac")},
                      {VIEW("held"), VIEW(""), VIEW("mac")}};
    Word input[40] = {1048576, [3]=(Word)dirs, [4]=2, [8]=4, [16]=(Word)rows, [17]=2};
    for (size_t i = 0; i < sizeof roots / sizeof *roots; ++i) {
        for (size_t j = 0; j < sizeof sources / sizeof *sources; ++j) {
            for (size_t k = 0; k < 3; ++k) {
                memcpy(dirs + 2, roots[i].root, sizeof roots[i].root);
                rows[1].source = sources[j];
                input[7] = (Word)params[k];
                entered = false;
                assert(hirsel_core_os_run(input, (Word)names[k], enter) == (roots[i].overlaps ? 103 : 0));
                assert(entered == !roots[i].overlaps && was_read(watch) == entered);
            }
        }
    }
    // Rows for the directories that the entry wrapper borrows.
    assert(!symlink("nowhere", "roots/dangling") && !symlink("other", "roots/link"));
    struct { Word root[2]; unsigned status; const char *made; } late[] = {
        {SLOT("roots/app"), 103, 0}, {SLOT("."), 103, 0}, {SLOT("roots/alias"), 103, 0},
        {SLOT("\0ro:roots/app/keys"), 103, 0},
        {SLOT("../../../../../../../../../../../../../../../../../../../.."), 103, 0}, {SLOT("\0in:roots/app"), 103, 0},
        {SLOT("\0in:."), 103, 0}, {SLOT("\0in:roots/missing"), 103, 0}, {SLOT("roots/other/plain.key"), 103, 0},
        {SLOT("\0view:ro::roots/other"), 103, 0}, {SLOT("\0ro:"), 103, 0}, {SLOT(""), 103, 0}, {SLOT("roots\0/other"), 103, 0},
        {SLOT("\0in:roots/link"), 103, 0}, {SLOT("\0in:roots/other/../other"), 103, 0}, {SLOT("\0in:roots/./other"), 103, 0},
        {SLOT("\0ro:roots/missing/below"), 103, 0}, {SLOT("roots/dangling"), 103, 0},
        {SLOT("roots/other/plain.key/made"), 103, 0},
        {SLOT("roots/alias/made"), 0, "roots/app/made"}, {SLOT("roots/app/../made"), 0, "roots/made"},
        {SLOT("roots/other"), 0, 0}, {SLOT("roots/link"), 0, 0}, {SLOT("\0ro:roots/app/keys/below"), 0, 0},
        {SLOT("\0in:roots/other"), 0, 0}, {SLOT("./roots/other//made/deep/"), 0, "roots/other/made/deep"},
        {SLOT("roots/app/keys/made"), 0, "roots/app/keys/made"}
    };
    Word safe[2] = SLOT("roots/other"), fresh[2] = SLOT("roots/other/new");
    rows[1].source = sources[1];
    input[4] = 0;
    unsigned files = open_files();
    for (size_t i = 0; i < sizeof late / sizeof *late; ++i) {
        for (borrows = 1; borrows < 3; ++borrows) {
            Word last[] = {11,0, 11,0, 26,(Word)(borrows == 2 ? safe : late[i].root), 26,(Word)late[i].root};
            input[7] = (Word)last;
            input[8] = 2 + borrows;
            entered = false;
            assert(hirsel_core_os_run(input, (Word)names[1], borrow) == late[i].status);
            assert(entered == !late[i].status && was_read(watch) == entered && open_files() == files);
            if (late[i].made) {
                struct stat made;
                assert(!stat(late[i].made, &made) && (made.st_mode & 07777) == 0700 && !rmdir(late[i].made));
            }
        }
    }
    assert(!rmdir("roots/other/made"));
    // An overlap refuses before any root is created.
    Word both[] = {11,0, 11,0, 26,(Word)fresh, 26,(Word)late[0].root};
    input[7] = (Word)both;
    assert(hirsel_core_os_run(input, (Word)names[1], unreachable) == 103 && access("roots/other/new", F_OK));
    // Another directory at the path after the check does not change the grant.
    both[5] = both[7] = (Word)safe;
    assert(!stat("roots/other", &original));
    replaced = true;
    borrows = 2;
    entered = false;
    assert(!hirsel_core_os_run(input, (Word)names[1], borrow) && entered && was_read(watch) && open_files() == files);
#if defined(__x86_64__)
    // QEMU reports the replacement as the running image.
    // The image's directory no longer holds the running image under its name.
    char image[4096], kept[4200];
    ssize_t length = readlink("/proc/self/exe", image, sizeof image - 1);
    assert(length > 0);
    image[length] = 0;
    snprintf(kept, sizeof kept, "%s.kept", image);
    Word installed[2] = SLOT("\0in:roots/other");
    both[5] = both[7] = (Word)installed;
    fixture("replacement", "x", 1);
    assert(!link(image, kept) && !rename("replacement", image));
    unsigned refused = hirsel_core_os_run(input, (Word)names[1], unreachable);
    assert(!rename(kept, image) && refused == 103 && !was_read(watch) && open_files() == files);
#endif
    replaced = false;
    assert(!unlink("roots/link"));
    input[4] = 2;
    input[8] = 4;
    assert(!unlink("roots/dangling"));
    // The directory table creates a missing root under the same rule.
    Word below[2];
    memcpy(below, dirs, sizeof below);
    memcpy(dirs, fresh, sizeof fresh);
    memcpy(dirs + 2, roots[1].root, sizeof roots[1].root);
    input[7] = (Word)params[1];
    assert(hirsel_core_os_run(input, (Word)names[1], unreachable) == 103 && !was_read(watch)
           && access("roots/other/new", F_OK));
    memcpy(dirs + 2, safe, sizeof safe);
    entered = false;
    assert(!hirsel_core_os_run(input, (Word)names[1], enter) && entered && was_read(watch) && !rmdir("roots/other/new"));
    memcpy(dirs, below, sizeof below);
    // A launch without a source creates and lends the same roots, after its other grants.
    Word bare[] = {26,(Word)fresh, 26,(Word)safe, 63,0};
    input[7] = (Word)bare;
    input[17] = 0;
    input[8] = 3;
    assert(hirsel_core_os_run(input, (Word)names[1], unreachable) == 103 && access("roots/other/new", F_OK));
    input[8] = 2;
    borrows = 2;
    entered = false;
    struct stat created;
    assert(!hirsel_core_os_run(input, (Word)names[1], borrow) && entered && open_files() == files);
    assert(!stat("roots/other/new", &created) && (created.st_mode & 07777) == 0700 && !rmdir("roots/other/new"));
    Word missing[2] = SLOT("\0ro:roots/missing"), present[2] = SLOT("\0ro:roots/app/keys"), over_root[2] = SLOT("roots/app");
    bare[1] = (Word)missing;
    assert(hirsel_core_os_run(input, (Word)names[1], unreachable) == 103);
    // A release snapshot and its dry run keep read-only roots closed and create none.
    Word table[2] = {(Word)full, strlen(full)};
    View args[2] = {VIEW("--hirsel-release-snapshot"), {full, strlen(full)}};
    Word sealed[] = {11,0, 11,0, 26,0, 26,0};
    struct { Word *first, *second; bool snapshot, passes; } folders[] = {
        {missing, safe, true, true}, {present, safe, true, true}, {fresh, safe, true, true},
        {missing, over_root, true, false}, {missing, safe, false, false}, {present, safe, false, false}
    };
    input[1] = (Word)args;
    input[3] = (Word)table;
    input[4] = 1;
    input[7] = (Word)sealed;
    input[8] = 4;
    input[17] = 2;
    input[28] = 1;
    for (int dry = 0; dry < 2; ++dry) {
        if (dry) args[0] = (View)VIEW("--hirsel-snapshot-dry-run");
        for (size_t i = 0; i < sizeof folders / sizeof *folders; ++i) {
            sealed[5] = (Word)folders[i].first;
            sealed[7] = (Word)folders[i].second;
            input[2] = folders[i].snapshot ? 2 : 0;
            entered = false;
            assert(hirsel_core_os_run(input, (Word)names[1], closed) == (folders[i].passes ? 0 : 103));
            assert(entered == folders[i].passes && was_read(watch) == entered && open_files() == files
                   && access("roots/other/new", F_OK));
        }
    }
    input[1] = input[2] = input[28] = 0;
    input[3] = (Word)dirs;
    input[4] = 2;
    // Only the second source is under the root.
    rows[0].source = (View)VIEW("file:roots/app/keys/secret.key");
    rows[1].source = (View)VIEW("file:roots/other/plain.key");
    memcpy(dirs + 2, roots[9].root, sizeof roots[9].root);
    input[7] = (Word)params[1];
    assert(hirsel_core_os_run(input, (Word)names[1], unreachable) == 103 && !was_read(watch));
    // The same inode outside the root has no ancestor in it, so launch succeeds,
    // while every file open, stat, truncate, unlink, remove_tree or rename on a
    // hardlinked secret inside the granted Dir is refused.
    assert(!link("roots/app/keys/secret.key", "roots/other/hard.key"));
    fixture("roots/app/keys/env.secret", "K=dotenv-secret", 15);
    assert(!link("roots/app/keys/env.secret", "roots/other/hard.env"));
    assert(!mkdir("roots/other/sub", 0700) && !mkdir("roots/other/sub/deep", 0700));
    assert(!link("roots/app/keys/secret.key", "roots/other/sub/nested.key"));
    assert(!link("roots/app/keys/env.secret", "roots/other/sub/deep/nested2.key"));
    assert(!symlink("sub", "roots/other/sub_link"));
    assert(!symlink("hard.key", "roots/other/sym.key"));
    fixture("roots/other/sub/dummy.key", "x", 1);
    fixture("roots/other/sub/deep/other.key", "y", 1);
    Word hard_dir[2] = SLOT("\0view:rw:classify_executable,read_posix_metadata:roots/other");
    memcpy(dirs + 2, hard_dir, sizeof hard_dir);
    rows[0].source = (View)VIEW("file:roots/app/keys/secret.key");
    rows[1].source = (View)VIEW("dotenv:roots/app/keys/env.secret#K");
    entered = false;
    assert(!hirsel_core_os_run(input, (Word)names[1], hardlink_denied)
           && entered && was_read(watch) && open_files() == files);
    {
        char check[32] = {0};
        FILE *f = fopen("roots/app/keys/secret.key", "rb");
        assert(f && fread(check, 1, sizeof check, f) == 13 && !memcmp(check, "K=value-value", 13) && !fclose(f));
        f = fopen("roots/app/keys/env.secret", "rb");
        assert(f && fread(check, 1, sizeof check, f) == 15 && !memcmp(check, "K=dotenv-secret", 15) && !fclose(f));
        struct stat st_hard, st_env, st_nested, st_nested2;
        assert(!stat("roots/other/hard.key", &st_hard) && st_hard.st_size == 13);
        assert(!stat("roots/other/hard.env", &st_env) && st_env.st_size == 15);
        assert(!stat("roots/other/sub/nested.key", &st_nested) && st_nested.st_size == 13);
        assert(!stat("roots/other/sub/deep/nested2.key", &st_nested2) && st_nested2.st_size == 15);
    }
    assert((!unlink("roots/other/sub/dummy.key") || errno == ENOENT)
           && (!unlink("roots/other/sub/deep/other.key") || errno == ENOENT));
    assert(!unlink("roots/other/sym.key") && !unlink("roots/other/sub_link")
           && !unlink("roots/other/sub/deep/nested2.key") && !rmdir("roots/other/sub/deep")
           && !unlink("roots/other/sub/nested.key") && !rmdir("roots/other/sub")
           && !unlink("roots/other/hard.env") && !unlink("roots/app/keys/env.secret"));
    memcpy(dirs + 2, roots[9].root, sizeof roots[9].root);
    rows[1].source = rows[0].source;
    assert(!hirsel_core_os_run(input, (Word)names[1], enter) && was_read(watch));

    Word one[] = {11, 0};
    View name[] = {VIEW("held")};
    Word lone[40] = {1048576, [7]=(Word)one, [8]=1, [16]=(Word)&rows[1], [17]=1};
    View taken[] = {VIEW("sign(p256)"), VIEW("sign(rs256)"), VIEW("sign(mldsa65)"), VIEW("mac kdf"),
                    VIEW("sign(p256) tls_send(a.test)")};
    View malformed[] = {VIEW("mac()"), VIEW("sign(p256"), VIEW("mac kdf mac"), VIEW("kdf  mac"),
                        VIEW("sign(p256) sign(p256)"), VIEW("sign(p256) sign(rs256)"), VIEW("sign(ed25519) sign(mldsa65)"),
                        VIEW("tls_serve kdf"), VIEW("digest"), VIEW("sign(p384)")};
    for (size_t i = 0; i < sizeof taken / sizeof *taken; ++i) {
        rows[1].policy = taken[i];
        entered = false;
        assert(!hirsel_core_os_run(lone, (Word)name, enter) && entered && was_read(watch));
    }
    for (size_t i = 0; i < sizeof malformed / sizeof *malformed; ++i) {
        rows[1].policy = malformed[i];
        assert(hirsel_core_os_run(lone, (Word)name, unreachable) == 103 && !was_read(watch));
    }
    assert(!close(watch) && !unlink("roots/other/hard.key") && !unlink("roots/other/plain.key")
           && !unlink("roots/app/keys/secret.key") && !unlink("roots/alias") && !rmdir("roots/other")
           && !rmdir("roots/app/keys/below") && !rmdir("roots/app/keys") && !rmdir("roots/app") && !rmdir("roots"));
}

int main(void) {
    check_aes_dispatch();
    file_grants();
    source_grants();
    Word grants[] = {9,0, 11,0, 1,0, 11,0, 3,0, 11,0, 11,0, 11,0, 2,0}, rules[6][11] = {
        {0,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)},
        {1,0,0x7f000001,32 | (1UL<<16) | (65535UL<<32)},
        {2,0,0,(1UL<<16) | (65535UL<<32),(Word)"*.test",6,1},
        {2,0,0,(1UL<<16) | (65535UL<<32),(Word)"*.test",6,0},
        {8,0,0,(1UL<<16) | (65535UL<<32),(Word)"beta.test,192.0.2.7",19,1},
        {8,0,0,(1UL<<16) | (65535UL<<32),(Word)"beta.test",9,1}
    };
    unsigned char pin[] = {0x92,0x4e,0xd5,0x61,0x7f,0x2b,0x56,0x74,0x9a,0x7b,0x1f,0x21,0x74,0xd9,0x51,0x09,
                           0xb7,0xd9,0xbd,0xde,0xa1,0x71,0x12,0x05,0x55,0x71,0xe7,0x14,0xf6,0xdc,0x7b,0x4e};
    memcpy((char *)rules[2]+49, pin, sizeof pin);
    memcpy((char *)rules[4]+49, client_pin, sizeof client_pin);
    memcpy((char *)rules[5]+49, usage_pin, sizeof usage_pin);
    View names[] = {VIEW("tasks"), VIEW("server"), VIEW("net"), VIEW("bearer"),
                    VIEW("rng"), VIEW("mac"), VIEW("signer"), VIEW("root"), VIEW("clock")};
    Binding rows[] = {
        {VIEW("server"), VIEW("file:server/alpha-ed25519.p8"), VIEW("tls_serve")},
        {VIEW("bearer"), VIEW("file:bearer.key"), VIEW("tls_send(alpha.test)")},
        {VIEW("mac"), VIEW("file:mac.key"), VIEW("mac")},
        {VIEW("signer"), VIEW("file:signer.key"), VIEW("sign(ed25519)")},
        {VIEW("root"), VIEW("file:signer.key"), VIEW("verify kdf")}
    };
    unsigned char mac[20], signer[48];
    memset(mac, 0x0b, sizeof mac);
    hex(signer, "302e020100300506032b657004220420"
                "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60");
    fixture("bearer.key", "fixture-token", sizeof "fixture-token" - 1);
    fixture("mac.key", mac, sizeof mac);
    fixture("signer.key", signer, sizeof signer);
    fixture("empty.key", "", 0);
    Word input[40] = {4194304, [5]=(1 << 9) | (1 << 1) | (1 << 2) | (1 << 3),
                      [7]=(Word)grants, [8]=sizeof names / sizeof *names, [9]=(Word)rules, [10]=6,
                      [16]=(Word)rows, [17]=SECRET_COUNT};
    bad_bindings(input, names, rows);
    assert(!hirsel_core_os_run(input, (Word)names, exercise));
    assert(!unlink("bearer.key") && !unlink("mac.key") && !unlink("signer.key") && !unlink("empty.key"));
    puts("Direct TLS client, Hello views, server, client certificates, profiles, plaintext, ordered file secrets, refusals and drop passed");
}
