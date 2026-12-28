#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { unsigned char *data; Word len, cap; } Buffer;
typedef struct { Word ptr, requested, available; } Allocation;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Outcome hirsel_core_provide_random(Word, Word, Word);
extern Outcome hirsel_core_provide_random_tape(Word, Buffer *, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word *, uint8_t, Word);
extern Outcome hirsel_core_secret_seal(Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_wrap(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_unwrap(Word, Word, Buffer *, Buffer *, Word);
extern Word hirsel_core_transcript_hash(Word, void *, Word, void *);
extern void hirsel_core_secret_drop(Word, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);

#define HSE(mode, handle, ...) hirsel_core_host_io(ctx, 222, handle, (Word[]){__VA_ARGS__}, mode, 0)
#define TEXT(s) {(unsigned char *)(s), sizeof(s) - 1, 0}
enum { HEADERS = 3528, CHUNK = 65536, SEALED = CHUNK + 16 };
static unsigned char wire[HEADERS + SEALED * 2 + 17], other[SEALED], wrong[HEADERS];
static unsigned char header[48], recipients[48], root[48], flipped[48], wrong_ids[48];
static unsigned char proofs[3][96], flipped_proof[96];
static Buffer restore = TEXT("store_restore"), kdf = TEXT("kdf");

static Word ok(Outcome r) {
    assert(!r.status && !r.kind && !r.error && !r.written);
    return r.value;
}

static void capacity(Outcome r, Word requested, Word available) {
    assert(!r.status && !r.kind && r.error == 4 && r.value == requested && r.written == available);
}

static Word secret(Word ctx, Buffer *policy, int start) {
    unsigned char seed[64];
    for (int i = 0; i < 64; ++i) seed[i] = start + i;
    Buffer input = {seed, 64, 64};
    Word key = ok(hirsel_core_secret_seal(ctx, &input, policy, 0));
    assert(key && !memcmp(seed, (unsigned char[64]){0}, 64));
    return key;
}

static void fields(Buffer *out) {
    unsigned char *p = out->data;
    p[0] = 5;
    p[8] = 9;
    p[16] = 13;
    Word n = 17;
    const char *ids[] = {"fixture-deployment", "tenant", "store", "chunks"};
    for (int i = 0; i < 4; ++i) {
        size_t len = strlen(ids[i]);
        p[n + 7] = len;
        memcpy(p + n + 8, ids[i], len);
        n += 8 + len;
    }
    out->len = n;
}

static void restore_seed(Word ctx, Word key, unsigned char *expected) {
    unsigned char data[1568] = {0};
    Buffer input = {data, 63, 0}, wrap = TEXT("wrap"), blob = {data, 0, sizeof data};
    assert(hirsel_core_secret_seal(ctx, &input, &restore, 0).error == 1);
    input.len = 65;
    assert(hirsel_core_secret_seal(ctx, &input, &restore, 0).error == 1);
    Word kek = secret(ctx, &wrap, 128);
    input.len = 32;
    Word short_key = ok(hirsel_core_secret_seal(ctx, &input, &kdf, 0));
    ok(hirsel_core_secret_wrap(ctx, kek, short_key, &blob, 0));
    assert(hirsel_core_secret_unwrap(ctx, kek, &blob, &restore, 0).error == 2);
    blob.len = 0;
    ok(hirsel_core_secret_wrap(ctx, kek, key, &blob, 0));
    Word restored = ok(hirsel_core_secret_unwrap(ctx, kek, &blob, &restore, 0));
    blob.len = 0;
    assert(ok(HSE(0, restored, (Word)&blob)) == 1568 && !memcmp(data, expected, 1568));
    hirsel_core_secret_drop(ctx, restored);
    hirsel_core_secret_drop(ctx, short_key);
    hirsel_core_secret_drop(ctx, kek);
}

static uint8_t vectors(Word ctx, Word cfg, Word result) {
    (void)cfg;
    (void)result;
    unsigned char raw[256] = {0}, keys[3137] = {42}, out[HEADERS + 1] = {99}, tape[128];
    Buffer f = {raw, 0, 0}, pubs = {keys, 1, 1568}, h = {out, 1, HEADERS};
    fields(&f);
    Word bad = secret(ctx, &kdf, 0), a = secret(ctx, &restore, 0), b = secret(ctx, &restore, 64);
    assert(HSE(0, bad, (Word)&pubs).error == 1 && pubs.len == 1);
    capacity(HSE(0, b, (Word)&pubs), 1568, 1567);
    pubs.cap = sizeof keys;
    assert(ok(HSE(0, b, (Word)&pubs)) == 1568);
    assert(ok(HSE(0, a, (Word)&pubs)) == 1568);
    assert(pubs.len == sizeof keys && keys[0] == 42);
    pubs = (Buffer){keys + 1, 3136, 0};
    restore_seed(ctx, b, pubs.data);
    for (int i = 0; i < 128; ++i) tape[i] = i + 32;
    Buffer draws = {tape, 128, 0};
    Word rng = ok(hirsel_core_provide_random_tape(ctx, &draws, 0));
#define SEAL(r) HSE(3, r, (Word)&f, (Word)&pubs, 131073, (Word)&h)
    assert(SEAL(4).error == 1);
    capacity(SEAL(rng), HEADERS, HEADERS - 1);
    h.cap++;
    assert(hirsel_core_limit_enter(ctx, 511).ptr);
    capacity(SEAL(rng), 512, 511);
    hirsel_core_limit_exit(ctx);
    pubs.len--;
    assert(SEAL(rng).error == 2 && h.len == 1);
    pubs.len++;
    assert(hirsel_core_limit_enter(ctx, 512).ptr);
    Word sealer = ok(SEAL(rng));
    assert(sealer && out[0] == 99 && h.len == sizeof out && !memcmp(out + 1, wire, HEADERS));
    h = (Buffer){out + 1, HEADERS, 0};
    unsigned char bytes[SEALED];
    Buffer chunk = {bytes, CHUNK - 1, SEALED};
    memset(bytes, 33, sizeof bytes);
    assert(HSE(4, sealer, (Word)&chunk).error == 2);
    chunk.len++;
    chunk.cap--;
    capacity(HSE(4, sealer, (Word)&chunk), 16, 15);
    assert(chunk.len == CHUNK && bytes[0] == 33);
    chunk.cap++;
    for (int i = 0; i < 3; ++i) {
        Word n = i == 2 ? 1 : CHUNK;
        chunk.len = n;
        for (Word j = 0; j < n; ++j) bytes[j] = (i * CHUNK + j) % 251;
        assert(ok(HSE(4, sealer, (Word)&chunk)) == n + 16 && chunk.len == n + 16);
        assert(!memcmp(bytes, wire + HEADERS + i * SEALED, chunk.len));
    }
    assert(HSE(4, sealer, (Word)&chunk).error == 2);
    hirsel_core_hostfile_drop(ctx, sealer);
    assert(HSE(4, sealer, (Word)&chunk).error == 2);
    assert(hirsel_core_limit_enter(ctx, 512).ptr);
    hirsel_core_limit_exit(ctx);
    hirsel_core_limit_exit(ctx);
    unsigned char *commit = raw + f.len;
    memcpy(commit, header, 48);
    memcpy(commit + 48, recipients, 48);
    memcpy(commit + 96, root, 48);
    f.len += 144;
#define OPEN(k) HSE(1, k, (Word)&f, (Word)&h)
    assert(OPEN(bad).error == 1);
    assert(hirsel_core_limit_enter(ctx, 66048).ptr);
    raw[16]++;
    assert(OPEN(a).error == 1);
    raw[16]--;
    h.data[HEADERS - 1] ^= 1;
    assert(OPEN(a).error == 1);
    h.data[HEADERS - 1] ^= 1;
    Word opening = ok(OPEN(a));
    capacity(OPEN(b), 66048, 0);
    Buffer proof = {proofs[1], 96, 0};
#define READ(i) HSE(2, opening, i, (Word)&proof, (Word)&chunk)
    assert(HSE(4, opening, (Word)&chunk).error == 2);
    memcpy(bytes, other, SEALED);
    chunk.len = SEALED;
    assert(READ(1).error == 1 && chunk.len == SEALED && !memcmp(bytes, other, SEALED));
    assert(READ(3).error == 2);
    proof.len--;
    assert(READ(1).error == 2);
    int order[] = {2, 0, 1, 1};
    for (int j = 0; j < 4; ++j) {
        int i = order[j];
        Word n = i == 2 ? 1 : CHUNK;
        chunk.len = n + 16;
        memcpy(bytes, wire + HEADERS + i * SEALED, chunk.len);
        proof = (Buffer){proofs[i], i == 2 ? 48 : 96, 0};
        if (i == 2) {
            proof.len += 48;
            assert(READ(i).error == 1 && chunk.len == 17);
            proof.len -= 48;
        }
        assert(ok(READ(i)) == n && chunk.len == n);
        for (Word k = 0; k < n; ++k) assert(bytes[k] == (i * CHUNK + k) % 251);
    }
    hirsel_core_hostfile_drop(ctx, opening);
    assert(READ(1).error == 2);
    memcpy(commit + 96, flipped, 48);
    opening = ok(OPEN(b));
    chunk.len = SEALED;
    memcpy(bytes, wire + HEADERS + SEALED, SEALED);
    bytes[0] ^= 1;
    assert(READ(1).error == 3 && chunk.len == SEALED);
    bytes[0] ^= 1;
    assert(!memcmp(bytes, wire + HEADERS + SEALED, SEALED));
    proof.data = flipped_proof;
    memcpy(bytes, wire + HEADERS, SEALED);
    assert(READ(0).error == 3 && !memcmp(bytes, wire + HEADERS, SEALED));
    hirsel_core_hostfile_drop(ctx, opening);
    memcpy(commit + 48, wrong_ids, 48);
    h.data = wrong;
    assert(OPEN(a).error == 3);
    hirsel_core_hostfile_drop(ctx, ok(OPEN(b)));
    hirsel_core_limit_exit(ctx);
    hirsel_core_secret_drop(ctx, a);
    hirsel_core_secret_drop(ctx, b);
    hirsel_core_secret_drop(ctx, bad);
    return 0;
}

static uint8_t empty(Word ctx, Word cfg, Word result) {
    (void)cfg;
    (void)result;
    unsigned char raw[384] = {0}, keys[3136], out[HEADERS], tag[16];
    Buffer f = {raw, 0, 0}, pubs = {keys, 0, 3136}, h = {out, 0, HEADERS}, chunk = {tag, 0, 16};
    fields(&f);
    Word key = secret(ctx, &restore, 4);
    ok(HSE(0, key, (Word)&pubs));
    Word rng = ok(hirsel_core_provide_random(ctx, 11, 0));
#define EMPTY(r) HSE(3, r, (Word)&f, (Word)&pubs, 0, (Word)&h)
    memcpy(keys + 1568, keys, 1568);
    pubs.len = 3136;
    assert(EMPTY(rng).error == 2);
    pubs.len = 1568;
    keys[0] = keys[1] = 255;
    memset(out, 42, sizeof out);
    assert(EMPTY(rng).error == 2 && !h.len && out[0] == 42);
    pubs.data += 1568;
    Buffer custom = TEXT("hse1.abcdefghijklmnopqrstuvwxyz_0123456789-abcdefghijklmnopqrstuvwxyz");
    assert(custom.len == 69);
    Word bound = secret(ctx, &custom, 4);
    Word ordinary = secret(ctx, &kdf, 4);
    assert(HSE(0, ordinary, (Word)&pubs).error == 1);
    hirsel_core_secret_drop(ctx, ordinary);
    Word original = f.len;
    for (int i = 0; i < 3; ++i) {
        h.len = chunk.len = 0;
        if (i == 2) {
            memset(raw + original, 0, 8);
            f.len += 8 + custom.len;
            raw[original + 7] = custom.len;
            memcpy(raw + original + 8, custom.data, custom.len);
            raw[f.len - 1] = '!';
            assert(EMPTY(rng).error == 2 && !h.len);
            raw[f.len - 1] = 'z';
            raw[original + 7]++;
            f.len++;
            assert(EMPTY(rng).error == 2 && !h.len);
            raw[original + 7]--;
            f.len--;
        }
        Word sealer = ok(EMPTY(i ? 4 : rng));
        assert(ok(HSE(4, sealer, (Word)&chunk)) == 16 && chunk.len == 16);
        hirsel_core_hostfile_drop(ctx, sealer);
        Word n = h.len - 1730;
        unsigned char prefixed[256] = "hirsel sealed header v1", leaf[73] = {0};
        unsigned char *commit = raw + f.len;
        memcpy(prefixed + 23, out, n);
        assert(hirsel_core_transcript_hash(1, prefixed, n + 23, commit));
        assert(hirsel_core_transcript_hash(1, out + n, 1730, commit + 48));
        memcpy(leaf + 1, commit, 48);
        memcpy(leaf + 57, tag, 16);
        assert(hirsel_core_transcript_hash(1, leaf, 73, commit + 96));
        f.len += 144;
        assert(OPEN(i == 2 ? key : bound).error == 1);
        Word opening = ok(OPEN(i == 2 ? bound : key));
        Buffer proof = {0};
        assert(ok(READ(0)) == 0 && !chunk.len);
        hirsel_core_hostfile_drop(ctx, opening);
        f.len -= 144;
    }
    hirsel_core_secret_drop(ctx, bound);
    hirsel_core_secret_drop(ctx, key);
    return 0;
}

static void binary(const char *name, void *out, size_t n) {
    FILE *f = fopen(name, "rb");
    assert(f && fread(out, 1, n, f) == n && fgetc(f) == EOF);
    fclose(f);
}

static void digest(FILE *f, const char *key, unsigned char *out, int n) {
    char name[32];
    assert(fscanf(f, "%31s", name) == 1 && !strcmp(name, key));
    for (int i = 0; i < n; ++i) assert(fscanf(f, "%2hhx", out + i) == 1);
}

int main(void) {
    binary("hse1-chunks.bin", wire, sizeof wire);
    binary("hse1-chunks-b1.bin", other, sizeof other);
    binary("hse1-wrong-wrap.bin", wrong, sizeof wrong);
    FILE *f = fopen("hse1-chunks.txt", "r");
    unsigned int n;
    assert(f && fscanf(f, "headers %x", &n) == 1 && n == HEADERS);
    digest(f, "header", header, 48);
    digest(f, "recipients", recipients, 48);
    digest(f, "root", root, 48);
    digest(f, "proof0", proofs[0], 96);
    digest(f, "proof1", proofs[1], 96);
    digest(f, "proof2", proofs[2], 48);
    digest(f, "flipped_root", flipped, 48);
    digest(f, "flipped_proof0", flipped_proof, 96);
    digest(f, "wrong_recipients", wrong_ids, 48);
    fclose(f);
    Word input[40] = {1048576};
    assert(!hirsel_core_os_run(input, 0, vectors));
    Word params[] = {3, 0};
    input[5] = 8;
    input[7] = (Word)params;
    input[8] = 1;
    assert(!hirsel_core_os_run(input, 0, empty));
    puts("HSE1 independent two-recipient wire, proofs, tamper, charges and drops passed");
}
