#include "tls_api.h"

typedef struct { Word ptr, requested, available; } Allocation;
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern void hirsel_core_cancel(Word, Word);
extern Outcome hirsel_core_provide_random_tape(Word, Buffer *, Word);
extern Outcome hirsel_core_secret_key_share(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_hmac_sha256(Word, Word, Buffer *, uint8_t *, Word);
extern Outcome hirsel_core_schedule_tls13(Word, Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern void hirsel_core_media_drop(Word, Word);

// RFC 7748 section 6.1
static const char alice[] = "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a";
static const char bob[] = "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb";
static uint8_t point_a[32], point_b[32];
static Buffer a = {point_a, 32, 0}, b = {point_b, 32, 0}, mac = {"mac", 3, 0};
static unsigned runs;

static void hex(uint8_t *dst, const char *src) {
    for (unsigned i = 0; i < 32; ++i) assert(sscanf(src + 2*i, "%2hhx", dst+i) == 1);
}

static Word ok(Outcome r) {
    assert(!r.error && !r.status && !r.kind && !r.written);
    return r.value;
}

static void refused(Outcome r, Word error) {
    assert(r.error == error && !r.status && !r.kind && !r.value && !r.written);
}

static Word share(Word ctx, const char *scalar) {
    uint8_t bytes[32], point[32];
    hex(bytes, scalar);
    Buffer tape = {bytes, 32, 0}, out = {point, 0, 32};
    Word rng = ok(hirsel_core_provide_random_tape(ctx, &tape, 0));
    Word id = ok(hirsel_core_secret_key_share(ctx, rng, 0, &out, 0));
    assert(id && out.len == 32 && !memcmp(point, scalar == alice ? point_a : point_b, 32));
    return id;
}

static Outcome agree(Word ctx, Word id, Buffer *peer, Buffer *policy) {
    Buffer *args[] = {peer, policy};
    return hirsel_core_host_io(ctx, 237, id, args, 0, 7);
}

static void consumed(Word ctx, Word id) {
    refused(agree(ctx, id, &b, &mac), 1);
}

static Outcome schedule(Word ctx, Word id, Buffer *peer, Word side) {
    uint8_t transcript[32] = {0};
    Buffer hash = {transcript, 32, 0};
    return hirsel_core_schedule_tls13(ctx, 2, 0, side, id, peer, &hash, 0);
}

static void agreement(Word ctx) {
    Word left = share(ctx, alice), right = share(ctx, bob), third = share(ctx, alice);
    Word x = ok(agree(ctx, left, &b, &mac));
    Word y = ok(agree(ctx, right, &a, &(Buffer){"mac kdf", 7, 0}));
    assert(x && y && x != y);
    consumed(ctx, left);
    consumed(ctx, right);
    consumed(ctx, x); // A Secret cannot stand in for a share or be consumed by mistake.
    Buffer data = {"agreement", 9, 0};
    uint8_t expected[32], tx[32], rx[32];
    hex(expected, "ff0ac2f7b8cd6fe1dec8a494cd2fad72bc50b200e09b51ec6408e89d99dae5f3");
    assert(!ok(hirsel_core_secret_hmac_sha256(ctx, x, &data, tx, 0)));
    assert(!ok(hirsel_core_secret_hmac_sha256(ctx, y, &data, rx, 0)));
    assert(!memcmp(tx, expected, 32) && !memcmp(rx, expected, 32));
    hirsel_core_secret_drop(ctx, x);
    hirsel_core_secret_drop(ctx, y);
    refused(schedule(ctx, third, &b, 0), 3);
    consumed(ctx, third);

    left = share(ctx, alice);
    right = share(ctx, bob);
    third = share(ctx, alice);
    assert(hirsel_core_limit_enter(ctx, 559).ptr);
    Outcome short_schedule = schedule(ctx, left, &b, 0);
    assert(!short_schedule.status && short_schedule.error == 0x100000005UL);
    assert(short_schedule.value == 560 && short_schedule.written == 559);
    hirsel_core_limit_exit(ctx);
    assert(hirsel_core_limit_enter(ctx, 560).ptr);
    Word client = ok(schedule(ctx, left, &b, 0));
    hirsel_core_media_drop(ctx, client);
    Allocation held = hirsel_core_limit_enter(ctx, 513);
    assert(!held.ptr && held.available == 512);
    hirsel_core_limit_exit(ctx);
    refused(agree(ctx, right, &a, &mac), 1);
    consumed(ctx, right);
    Word server = ok(schedule(ctx, third, &b, 1));
    hirsel_core_media_drop(ctx, server);
}

static uint8_t cancelled(Word ctx, Word *out, Word *input) {
    (void)out;
    Outcome r = agree(ctx, *input, &b, &mac);
    assert(r.status == 1 && !r.error && !r.value && !r.written);
    return r.status;
}

static void failures(Word ctx) {
    consumed(ctx, 0);
    consumed(ctx, UINTPTR_MAX);
    Buffer *args[] = {&b, &mac};
    Word id = share(ctx, alice);
    refused(hirsel_core_host_io(ctx, 237, id, args, 1, 0), 1);
    consumed(ctx, id);
    id = share(ctx, alice);
    refused(hirsel_core_host_io(ctx, 237, id, NULL, 0, 0), 1);
    consumed(ctx, id);
    uint8_t zero[32] = {0}, one[32] = {1};
    Buffer bad[] = {{point_b, 31, 0}, {point_b, 33, 0}, {NULL, 32, 0}, {zero, 32, 0}, {one, 32, 0}};
    for (unsigned i = 0; i < sizeof bad / sizeof *bad; i++) {
        id = share(ctx, alice);
        refused(agree(ctx, id, &bad[i], &mac), 2);
        consumed(ctx, id);
    }
    Buffer invalid[] = {{"", 0, 0}, {"mac mac", 7, 0}, {"wrap", 4, 0}, {"tls_send(*)", 11, 0}, {NULL, 3, 0}};
    for (unsigned i = 0; i < sizeof invalid / sizeof *invalid; i++) {
        id = share(ctx, alice);
        refused(agree(ctx, id, &b, &invalid[i]), 2);
        consumed(ctx, id);
    }
    id = share(ctx, alice);
    refused(agree(ctx, id, NULL, &mac), 1);
    consumed(ctx, id);
    id = share(ctx, alice);
    refused(agree(ctx, id, &b, NULL), 1);
    consumed(ctx, id);
    id = share(ctx, alice);
    assert(hirsel_core_limit_enter(ctx, 111).ptr);
    Outcome r = agree(ctx, id, &b, &mac);
    assert(!r.status && r.error == 4 && r.value == 112 && r.written == 111);
    hirsel_core_limit_exit(ctx);
    consumed(ctx, id);
    id = share(ctx, alice);
    Value word = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 10, 4096, &id, cancelled, (Layout){word, word}, 0);
    assert(s.task && !s.status);
    hirsel_core_cancel(ctx, s.task);
    Word value;
    Join j = hirsel_core_join(ctx, s.task, &value, 0);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
    consumed(ctx, id);
}

static Word reusable(Word ctx, const char *scalar) {
    uint8_t bytes[32], point[32];
    hex(bytes, scalar);
    Buffer tape = {bytes, 32, 0}, out = {point, 0, 32};
    Word rng = ok(hirsel_core_provide_random_tape(ctx, &tape, 0));
    Word args[] = {0, (Word)&out};
    refused(hirsel_core_host_io(ctx, 236, 0, args, 6, 0), 1);
    Word id = ok(hirsel_core_host_io(ctx, 236, rng, args, 6, 0));
    assert(id && out.len == 32 && !memcmp(point, scalar == alice ? point_a : point_b, 32));
    return id;
}

static Outcome again(Word ctx, Word id, Buffer *peer, Buffer *policy) {
    Buffer *args[] = {peer, policy};
    return hirsel_core_host_io(ctx, 236, id, args, 7, 0);
}

static void reuse(Word ctx) {
    uint8_t zero[32] = {0}, tag[32], expected[32];
    Buffer low = {zero, 32, 0}, data = {"agreement", 9, 0};
    hex(expected, "ff0ac2f7b8cd6fe1dec8a494cd2fad72bc50b200e09b51ec6408e89d99dae5f3");
    Word key = reusable(ctx, alice);
    // No failure or one-shot operation may consume the key.
    refused(again(ctx, key, &low, &mac), 2);
    refused(again(ctx, key, &b, &(Buffer){"wrap", 4, 0}), 2);
    refused(again(ctx, key, &b, NULL), 1);
    refused(agree(ctx, key, &b, &mac), 1);
    refused(schedule(ctx, key, &b, 0), 2);
    assert(hirsel_core_limit_enter(ctx, 111).ptr);
    Outcome r = again(ctx, key, &b, &mac);
    assert(!r.status && r.error == 4 && r.value == 112 && r.written == 111);
    hirsel_core_limit_exit(ctx);
    for (int i = 0; i < 2; i++) {
        Word shared = ok(again(ctx, key, &b, &mac));
        assert(!ok(hirsel_core_secret_hmac_sha256(ctx, shared, &data, tag, 0)));
        assert(!memcmp(tag, expected, 32));
        hirsel_core_secret_drop(ctx, shared);
    }
    // A one-shot share is not reusable, and stays usable.
    Word once = share(ctx, alice);
    refused(again(ctx, once, &b, &mac), 1);
    Word shared = ok(again(ctx, key, &b, &mac));
    hirsel_core_secret_drop(ctx, shared);
    refused(schedule(ctx, once, &b, 0), 3); // This key already released the same secret.
    once = share(ctx, alice);
    hirsel_core_media_drop(ctx, key);
    refused(again(ctx, key, &b, &mac), 1);

    key = reusable(ctx, alice);
    Word client = ok(schedule(ctx, once, &b, 0));
    refused(again(ctx, key, &b, &mac), 1);
    // Only a share can start a schedule, and none is left. The schedule's own
    // reservation stays behind the key without holding this agreement's bytes.
    assert(hirsel_core_limit_enter(ctx, 112).ptr);
    for (int i = 0; i < 2; i++) hirsel_core_secret_drop(ctx, ok(again(ctx, key, &a, &mac)));
    hirsel_core_limit_exit(ctx);
    refused(again(ctx, key, &b, &mac), 1);
    hirsel_core_media_drop(ctx, client);
    hirsel_core_media_drop(ctx, key);
}

// Each side computes the P-384 secret from the other's point, one with a
// reusable key and one with a share.
static void p384(Word ctx) {
    uint8_t scalars[96], points[2][97], tags[2][32];
    for (unsigned i = 0; i < 96; i++) scalars[i] = 1 + i;
    Buffer tape = {scalars, 96, 0}, data = {"agreement", 9, 0};
    Buffer out[] = {{points[0], 0, 97}, {points[1], 0, 97}};
    Word rng = ok(hirsel_core_provide_random_tape(ctx, &tape, 0));
    Word args[] = {2, (Word)&out[0]};
    Word key = ok(hirsel_core_host_io(ctx, 236, rng, args, 6, 0));
    Word once = ok(hirsel_core_secret_key_share(ctx, rng, 2, &out[1], 0));
    Word shared[] = {ok(again(ctx, key, &out[1], &mac)), ok(agree(ctx, once, &out[0], &mac))};
    for (unsigned i = 0; i < 2; i++) {
        assert(!ok(hirsel_core_secret_hmac_sha256(ctx, shared[i], &data, tags[i], 0)));
        hirsel_core_secret_drop(ctx, shared[i]);
    }
    assert(!memcmp(tags[0], tags[1], 32));
    hirsel_core_media_drop(ctx, key);
}

static void retirement(Word ctx) {
    Word anchor = share(ctx, bob), ids[17];
    for (unsigned i = 0; i < 17; i++) ids[i] = share(ctx, alice);
    assert(hirsel_core_limit_enter(ctx, 16 * 48 + 112).ptr);
    for (unsigned i = 0; i < 17; i++) {
        Word key = ok(agree(ctx, ids[i], &b, &mac));
        hirsel_core_secret_drop(ctx, key);
    }
    Allocation full = hirsel_core_limit_enter(ctx, 65);
    assert(!full.ptr && full.available == 64);
    hirsel_core_media_drop(ctx, anchor);
    assert(hirsel_core_limit_enter(ctx, 16 * 48 + 112).ptr);
    hirsel_core_limit_exit(ctx);
    hirsel_core_limit_exit(ctx);

    Word last = share(ctx, alice);
    assert(hirsel_core_limit_enter(ctx, 112).ptr);
    Word key = ok(agree(ctx, last, &b, &mac));
    hirsel_core_secret_drop(ctx, key);
    assert(hirsel_core_limit_enter(ctx, 112).ptr);
    hirsel_core_limit_exit(ctx);
    hirsel_core_limit_exit(ctx);
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    agreement(ctx);
    failures(ctx);
    reuse(ctx);
    p384(ctx);
    retirement(ctx);
    runs++;
    return 0;
}

int main(void) {
    hex(point_a, "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a");
    hex(point_b, "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f");
    Word tasks[] = {9, 0}, input[40] = {1048576, [5]=512, [7]=(Word)tasks, [8]=1};
    assert(!hirsel_core_os_run(input, 0, exercise) && runs == 1);
    puts("Direct X25519 agreement, reusable keys, ownership, refusals and TLS schedule exclusion passed");
    return 0;
}
