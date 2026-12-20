#include "tls_api.h"

extern Outcome hirsel_core_secret_offer_client(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_answer_server(Word, Word, Buffer *, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_finish_client(Word, Word, Buffer *, Word);
extern Outcome hirsel_core_schedule_tls13_pq(Word, Word, Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_schedule_finished(Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_schedule_verify_finished(Word, Word, Word, Buffer *, Buffer *, Word);
extern void hirsel_core_media_drop(Word, Word);

static unsigned draws;

Word __wrap_hirsel_core_host_getrandom(uint8_t *dst, Word n, Word flags) {
    assert(!flags && (n == 64 || n == 32));
    for (Word i = 0; i < n; i++) dst[i] = (uint8_t)i;
    draws++;
    return n;
}

static Word ok(Outcome r) {
    assert(!r.status && !r.kind && !r.error && !r.written && r.value);
    return r.value;
}

static void short_output(Outcome r) {
    assert(!r.status && r.error == 4 && r.value == 1568 && r.written == 1567);
}

static uint8_t exchange(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    uint8_t ek[1569] = {0}, ct[1569] = {0}, transcript[48] = {0}, tag[48];
    Buffer a = {ek, 0, 1567}, b = {ct, 0, 1567};
    Buffer hash = {transcript, 48, 0}, finished = {tag, 0, 48};
    assert(hirsel_core_secret_offer_client(ctx, 1, 3, &a, 0).error == 1);
    assert(hirsel_core_secret_offer_client(ctx, 2, 4, &a, 0).error == 2);
    short_output(hirsel_core_secret_offer_client(ctx, 1, 4, &a, 0));
    assert(!a.len && !draws);
    a.cap = 1568;
    Word offer = ok(hirsel_core_secret_offer_client(ctx, 1, 4, &a, 0));
    assert(a.len == 1568 && draws == 1);
    assert(hirsel_core_secret_answer_server(ctx, 0, &a, 4, &b, 0).error == 2);
    short_output(hirsel_core_secret_answer_server(ctx, 1, &a, 4, &b, 0));
    b.cap = 1568;
    a.cap = sizeof ek;
    for (a.len = 1567; a.len <= 1569; a.len += 2)
        assert(hirsel_core_secret_answer_server(ctx, 1, &a, 4, &b, 0).error == 2);
    assert(!b.len && draws == 1);
    a.len = 1568;
    Word reply = ok(hirsel_core_secret_answer_server(ctx, 1, &a, 4, &b, 0));
    assert(b.len == 1568 && draws == 2);
    Word input = ok(hirsel_core_secret_finish_client(ctx, offer, &b, 0));
    assert(hirsel_core_secret_finish_client(ctx, offer, &b, 0).error == 2);
    Word client = ok(hirsel_core_schedule_tls13_pq(ctx, 2, 1, 0, input, &hash, 0));
    Word server = ok(hirsel_core_schedule_tls13_pq(ctx, 2, 1, 1, reply, &hash, 0));
    assert(hirsel_core_schedule_tls13_pq(ctx, 2, 1, 0, input, &hash, 0).error == 2);

    // RFC 8446 SHA-384 with d || z = 00..3f, m = 00..1f and a zero transcript hash.
    // A round trip alone would also accept both peers padding the 32-byte IKM.
    static const uint8_t expected[48] = {
        0xb1,0xf0,0x02,0xa7,0x99,0x73,0xed,0xd1,0xb9,0xc6,0x20,0xcb,0x18,0xf2,0xde,0x8d,
        0xd2,0x12,0x0c,0x13,0x10,0xd5,0xb8,0x70,0x49,0x79,0xa0,0x44,0x6f,0x1f,0xd1,0x5b,
        0xd4,0xc2,0xbb,0xde,0x98,0xed,0xe8,0x22,0x76,0x1d,0xdd,0x8c,0x23,0x86,0x11,0x0f
    };
    assert(ok(hirsel_core_schedule_finished(ctx, client, 0, &hash, &finished, 0)) == 48);
    assert(finished.len == 48 && !memcmp(tag, expected, 48));
    assert(ok(hirsel_core_schedule_verify_finished(ctx, server, 0, &hash, &finished, 0)) == 1);
    hirsel_core_media_drop(ctx, client);
    hirsel_core_media_drop(ctx, server);

    b.cap = sizeof ct;
    for (Word n = 1567; n <= 1569; n += 2) {
        a.len = 0;
        offer = ok(hirsel_core_secret_offer_client(ctx, 1, 4, &a, 0));
        b.len = n;
        assert(hirsel_core_secret_finish_client(ctx, offer, &b, 0).error == 2);
        b.len = 1568;
        assert(hirsel_core_secret_finish_client(ctx, offer, &b, 0).error == 2);
    }
    assert(draws == 4);
    ek[0] = ek[1] = 0xff;
    memset(ct, 0, sizeof ct);
    b.len = 0;
    assert(hirsel_core_secret_answer_server(ctx, 1, &a, 4, &b, 0).error == 2);
    assert(!b.len && !memcmp(ct, (uint8_t[1569]){0}, sizeof ct));
    return 0;
}

int main(void) {
    Word random[] = {3, 0}, input[40] = {1048576, [5] = 8, [7] = (Word)random, [8] = 1};
    assert(!hirsel_core_os_run(input, 0, exchange) && draws >= 4);
    puts("Direct ML-KEM-1024 exchange and TLS 1.3 Finished passed");
    return 0;
}
