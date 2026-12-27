#define _POSIX_C_SOURCE 200809L

#include <fcntl.h>
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#if defined(__SSE2__)
#include <emmintrin.h>
#endif

#define NONE_IDX 0xffffffffu
#define CTRL_EMPTY 0x80u
#define CTRL_DELETED 0xfeu
#define FENCE_STRIDE 64u
#define BTREE_MAX 32
#define BTREE_MIN 16

typedef struct {
    uint64_t a, b, c, d;
} Payload4;

typedef struct {
    uint64_t a, b, c, d, e, f;
} Payload6;

typedef struct {
    Payload6 val;
    uint8_t is_live;
} LsmVal;

typedef struct {
    const char *mode;
    uint64_t ops;
    uint64_t matched;
    uint64_t inserted;
    uint64_t updated;
    uint64_t deleted;
    uint64_t scanned;
    uint64_t compactions;
    uint64_t live_keys;
    uint64_t acc_xor;
    uint64_t acc_sum;
    uint64_t rolling;
    uint64_t kernel_ns;
} Summary;

static inline uint64_t mix64(uint64_t x) {
    uint64_t z = x + 0x9e3779b97f4a7c15ull;
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
    return z ^ (z >> 31);
}

static inline uint64_t sat_add(uint64_t a, uint64_t b) {
    uint64_t rem = UINT64_MAX - a;
    return b > rem ? UINT64_MAX : a + b;
}

static inline Payload4 make_payload4(uint64_t key, uint64_t salt) {
    Payload4 p;
    p.a = mix64(key ^ salt);
    p.b = mix64(p.a ^ 0x11ull);
    p.c = mix64(p.b ^ 0x22ull);
    p.d = mix64(p.c ^ 0x33ull);
    return p;
}

static inline Payload4 make_payload4_reins(uint64_t key, uint64_t salt) {
    Payload4 p;
    p.a = mix64(key ^ salt);
    p.b = mix64(p.a ^ 0x44ull);
    p.c = mix64(p.b ^ 0x55ull);
    p.d = mix64(p.c ^ 0x66ull);
    return p;
}

static inline Payload6 make_payload6(uint64_t key, uint64_t salt) {
    Payload6 p;
    p.a = mix64(key ^ salt);
    p.b = mix64(p.a ^ 0x101ull);
    p.c = mix64(p.b ^ 0x202ull);
    p.d = mix64(p.c ^ 0x303ull);
    p.e = mix64(p.d ^ 0x404ull);
    p.f = mix64(p.e ^ 0x505ull);
    return p;
}

static inline uint64_t ordered_key_of(uint64_t id) {
    return mix64(id ^ 0x7777123456789abcull);
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static int perf_fifo_ready(const char *ctl, const char *ack) {
    struct stat st;
    return ctl && ack && stat(ctl, &st) == 0 && stat(ack, &st) == 0;
}

static int perf_toggle(const char *ctl, const char *ack, const char *cmd) {
    int wfd = open(ctl, O_WRONLY);
    if (wfd < 0) return -1;
    size_t len = strlen(cmd);
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(wfd, cmd + off, len - off);
        if (n <= 0) { close(wfd); return -1; }
        off += (size_t)n;
    }
    if (close(wfd) != 0) return -1;
    int rfd = open(ack, O_RDONLY);
    if (rfd < 0) return -1;
    unsigned char buf[5];
    size_t got = 0;
    while (got < 5) {
        ssize_t n = read(rfd, buf + got, 5 - got);
        if (n <= 0) { close(rfd); return -1; }
        got += (size_t)n;
    }
    if (close(rfd) != 0) return -1;
    if (memcmp(buf, "ack\n\0", 5) != 0) return -1;
    return 0;
}

static inline uint32_t rotr32(uint32_t x, uint32_t n) {
    return (x >> n) | (x << (32 - n));
}

static void sha256_hex(const uint8_t *msg, size_t len, char out[65]) {
    static const uint32_t K[64] = {
        0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u, 0x3956c25bu, 0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u,
        0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u, 0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u, 0xc19bf174u,
        0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu, 0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau,
        0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u, 0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u,
        0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu, 0x53380d13u, 0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
        0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u, 0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u,
        0x19a4c116u, 0x1e376c08u, 0x2748774cu, 0x34b0bcb5u, 0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
        0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u, 0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u
    };
    uint32_t h[8] = {
        0x6a09e667u, 0xbb67ae85u, 0x3c6ef372u, 0xa54ff53au,
        0x510e527fu, 0x9b05688cu, 0x1f83d9abu, 0x5be0cd19u
    };
    size_t padded_len = ((len + 9 + 63) / 64) * 64;
    uint8_t *buf = calloc(1, padded_len);
    memcpy(buf, msg, len);
    buf[len] = 0x80u;
    uint64_t bit_len = (uint64_t)len * 8ull;
    for (int i = 0; i < 8; i++) {
        buf[padded_len - 1 - i] = (uint8_t)(bit_len >> (i * 8));
    }
    uint32_t w[64];
    for (size_t off = 0; off < padded_len; off += 64) {
        for (int i = 0; i < 16; i++) {
            const uint8_t *p = buf + off + i * 4;
            w[i] = ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) | ((uint32_t)p[2] << 8) | p[3];
        }
        for (int i = 16; i < 64; i++) {
            uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
            uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16] + s0 + w[i - 7] + s1;
        }
        uint32_t a = h[0], b = h[1], c = h[2], d = h[3];
        uint32_t e = h[4], f = h[5], g = h[6], hh = h[7];
        for (int i = 0; i < 64; i++) {
            uint32_t s1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
            uint32_t ch = (e & f) ^ ((~e) & g);
            uint32_t t1 = hh + s1 + ch + K[i] + w[i];
            uint32_t s0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
            uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
            uint32_t t2 = s0 + maj;
            hh = g; g = f; f = e; e = d + t1;
            d = c; c = b; b = a; a = t1 + t2;
        }
        h[0] += a; h[1] += b; h[2] += c; h[3] += d;
        h[4] += e; h[5] += f; h[6] += g; h[7] += hh;
    }
    free(buf);
    for (int i = 0; i < 8; i++) {
        snprintf(out + i * 8, 9, "%08x", h[i]);
    }
    out[64] = '\0';
}

static void put_u64_le(uint8_t *dst, uint64_t v) {
    for (int i = 0; i < 8; i++) {
        dst[i] = (uint8_t)(v >> (i * 8));
    }
}

static void summary_sha256(const Summary *s, char out[65]) {
    uint8_t buf[88];
    uint64_t vals[11] = {
        s->ops, s->matched, s->inserted, s->updated, s->deleted, s->scanned,
        s->compactions, s->live_keys, s->acc_xor, s->acc_sum, s->rolling
    };
    for (int i = 0; i < 11; i++) {
        put_u64_le(buf + i * 8, vals[i]);
    }
    sha256_hex(buf, sizeof(buf), out);
}

typedef struct {
    size_t cap;
    size_t mask;
    size_t len;
    size_t growth_left;
    uint8_t *ctrl;
    uint64_t *keys;
    uint32_t *vals;
} SwissTable;

static inline uint64_t swiss_hash(uint64_t k) {
    uint64_t h = k * 0x9e3779b97f4a7c15ull;
    return h ^ (h >> 32);
}

static inline uint32_t match_group_byte(const uint8_t *ctrl, size_t pos, uint8_t byte) {
#if defined(__SSE2__)
    __m128i g = _mm_loadu_si128((const __m128i *)(ctrl + pos));
    __m128i t = _mm_set1_epi8((char)byte);
    return (uint32_t)_mm_movemask_epi8(_mm_cmpeq_epi8(g, t));
#else
    uint32_t m = 0;
    for (size_t i = 0; i < 16; i++) {
        if (ctrl[pos + i] == byte) m |= 1u << i;
    }
    return m;
#endif
}

static void swiss_init(SwissTable *t, size_t cap) {
    t->cap = cap;
    t->mask = cap - 1;
    t->len = 0;
    t->growth_left = (cap * 7) >> 3;
    t->ctrl = malloc(cap + 16);
    memset(t->ctrl, CTRL_EMPTY, cap + 16);
    t->keys = malloc(cap * sizeof(uint64_t));
    t->vals = malloc(cap * sizeof(uint32_t));
}

static void swiss_free(SwissTable *t) {
    free(t->ctrl);
    free(t->keys);
    free(t->vals);
}

static inline void swiss_set_ctrl(SwissTable *t, size_t idx, uint8_t tag) {
    t->ctrl[idx] = tag;
    if (idx < 16) t->ctrl[t->cap + idx] = tag;
}

static inline uint32_t swiss_insert_no_grow(SwissTable *t, uint64_t k, uint32_t v) {
    uint64_t h = swiss_hash(k);
    uint8_t tag = (uint8_t)(h & 0x7fu);
    size_t pos = (size_t)(h >> 7) & t->mask;
    size_t first_del = SIZE_MAX;
    size_t step = 0;
    for (;;) {
        uint32_t eq = match_group_byte(t->ctrl, pos, tag);
        while (eq) {
            size_t lane = (size_t)__builtin_ctz(eq);
            size_t idx = (pos + lane) & t->mask;
            if (t->keys[idx] == k) {
                uint32_t old = t->vals[idx];
                t->vals[idx] = v;
                return old;
            }
            eq &= eq - 1;
        }
        if (first_del == SIZE_MAX) {
            uint32_t dm = match_group_byte(t->ctrl, pos, CTRL_DELETED);
            if (dm) first_del = (pos + (size_t)__builtin_ctz(dm)) & t->mask;
        }
        uint32_t em = match_group_byte(t->ctrl, pos, CTRL_EMPTY);
        if (em) {
            size_t target;
            if (first_del != SIZE_MAX) {
                target = first_del;
            } else {
                t->growth_left--;
                target = (pos + (size_t)__builtin_ctz(em)) & t->mask;
            }
            swiss_set_ctrl(t, target, tag);
            t->keys[target] = k;
            t->vals[target] = v;
            t->len++;
            return NONE_IDX;
        }
        step += 16;
        pos = (pos + step) & t->mask;
    }
}

static void swiss_rehash(SwissTable *t, size_t new_cap) {
    SwissTable fresh;
    swiss_init(&fresh, new_cap);
    for (size_t i = 0; i < t->cap; i++) {
        if ((t->ctrl[i] & 0x80u) == 0) {
            swiss_insert_no_grow(&fresh, t->keys[i], t->vals[i]);
        }
    }
    swiss_free(t);
    *t = fresh;
}

static inline uint32_t swiss_upsert(SwissTable *t, uint64_t k, uint32_t v) {
    if (t->growth_left == 0) {
        size_t next_cap = (t->len * 2 < t->cap) ? t->cap : t->cap * 2;
        swiss_rehash(t, next_cap);
    }
    return swiss_insert_no_grow(t, k, v);
}

static inline uint32_t swiss_get(const SwissTable *t, uint64_t k) {
    uint64_t h = swiss_hash(k);
    uint8_t tag = (uint8_t)(h & 0x7fu);
    size_t pos = (size_t)(h >> 7) & t->mask;
    size_t step = 0;
    for (;;) {
        uint32_t eq = match_group_byte(t->ctrl, pos, tag);
        while (eq) {
            size_t lane = (size_t)__builtin_ctz(eq);
            size_t idx = (pos + lane) & t->mask;
            if (t->keys[idx] == k) return t->vals[idx];
            eq &= eq - 1;
        }
        if (match_group_byte(t->ctrl, pos, CTRL_EMPTY)) return NONE_IDX;
        step += 16;
        pos = (pos + step) & t->mask;
    }
}

static inline uint32_t swiss_remove(SwissTable *t, uint64_t k) {
    uint64_t h = swiss_hash(k);
    uint8_t tag = (uint8_t)(h & 0x7fu);
    size_t pos = (size_t)(h >> 7) & t->mask;
    size_t step = 0;
    for (;;) {
        uint32_t eq = match_group_byte(t->ctrl, pos, tag);
        while (eq) {
            size_t lane = (size_t)__builtin_ctz(eq);
            size_t idx = (pos + lane) & t->mask;
            if (t->keys[idx] == k) {
                uint32_t old = t->vals[idx];
                swiss_set_ctrl(t, idx, CTRL_DELETED);
                t->len--;
                return old;
            }
            eq &= eq - 1;
        }
        if (match_group_byte(t->ctrl, pos, CTRL_EMPTY)) return NONE_IDX;
        step += 16;
        pos = (pos + step) & t->mask;
    }
}

typedef struct {
    size_t build_n, delete_n, reinsert_n, probe_n;
    uint64_t *build_keys;
    Payload4 *build_rows;
    uint64_t *delete_keys;
    uint64_t *reinsert_keys;
    Payload4 *reinsert_rows;
    uint64_t *probe_keys;
    uint64_t *probe_weights;
} HashJoinInputs;

static HashJoinInputs gen_hash_join_inputs(bool full) {
    HashJoinInputs inp;
    uint64_t key_domain;
    if (full) {
        inp.build_n = 2097152u;
        key_domain = 1572864ull;
        inp.delete_n = 262144u;
        inp.reinsert_n = 262144u;
        inp.probe_n = 2097152u;
    } else {
        inp.build_n = 32768u;
        key_domain = 24576ull;
        inp.delete_n = 4096u;
        inp.reinsert_n = 4096u;
        inp.probe_n = 32768u;
    }
    inp.build_keys = malloc(inp.build_n * sizeof(uint64_t));
    inp.build_rows = malloc(inp.build_n * sizeof(Payload4));
    for (size_t i = 0; i < inp.build_n; i++) {
        uint64_t bucket = mix64(0x10000001ull ^ (uint64_t)i) % key_domain;
        uint64_t k = mix64(bucket ^ 0x517cc1b727220a95ull);
        inp.build_keys[i] = k;
        inp.build_rows[i] = make_payload4(k, (uint64_t)i);
    }
    inp.delete_keys = malloc(inp.delete_n * sizeof(uint64_t));
    for (size_t i = 0; i < inp.delete_n; i++) {
        uint64_t bucket = mix64(0x20000002ull ^ (uint64_t)i) % key_domain;
        inp.delete_keys[i] = mix64(bucket ^ 0x517cc1b727220a95ull);
    }
    inp.reinsert_keys = malloc(inp.reinsert_n * sizeof(uint64_t));
    inp.reinsert_rows = malloc(inp.reinsert_n * sizeof(Payload4));
    for (size_t i = 0; i < inp.reinsert_n; i++) {
        uint64_t iu = (uint64_t)i;
        uint64_t bucket = ((iu & 1ull) == 0)
            ? (mix64(0x20000002ull ^ (iu >> 1)) % key_domain)
            : (key_domain + (iu >> 1));
        uint64_t k = mix64(bucket ^ 0x517cc1b727220a95ull);
        inp.reinsert_keys[i] = k;
        inp.reinsert_rows[i] = make_payload4_reins(k, iu + (uint64_t)inp.build_n);
    }
    inp.probe_keys = malloc(inp.probe_n * sizeof(uint64_t));
    inp.probe_weights = malloc(inp.probe_n * sizeof(uint64_t));
    uint64_t half_reins = (uint64_t)inp.reinsert_n >> 1;
    for (size_t i = 0; i < inp.probe_n; i++) {
        uint64_t r = mix64(0x30000003ull ^ (uint64_t)i);
        uint64_t tag = r & 3ull;
        uint64_t bucket;
        if (tag == 0 || tag == 1) {
            bucket = (r >> 2) % key_domain;
        } else if (tag == 2) {
            bucket = key_domain + ((r >> 2) % half_reins);
        } else {
            bucket = key_domain + (uint64_t)inp.reinsert_n + (r >> 2);
        }
        inp.probe_keys[i] = mix64(bucket ^ 0x517cc1b727220a95ull);
        inp.probe_weights[i] = mix64(r ^ 0x99ull);
    }
    return inp;
}

static void free_hash_join_inputs(HashJoinInputs *inp) {
    free(inp->build_keys);
    free(inp->build_rows);
    free(inp->delete_keys);
    free(inp->reinsert_keys);
    free(inp->reinsert_rows);
    free(inp->probe_keys);
    free(inp->probe_weights);
}

static Summary run_hash_join_kernel(const HashJoinInputs *inp, const char *mode_name) {
    size_t total_rows = inp->build_n + inp->reinsert_n;
    SwissTable ht;
    swiss_init(&ht, 64);
    Payload4 *stored_rows = malloc(total_rows * sizeof(Payload4));
    uint32_t *next_row = malloc(total_rows * sizeof(uint32_t));

    uint64_t inserted = 0, updated = 0, deleted = 0, matched = 0;
    uint64_t acc_xor = 0, acc_sum = 0, rolling = 0xcbf29ce484222325ull;

    for (size_t i = 0; i < inp->build_n; i++) {
        uint32_t row_idx = (uint32_t)i;
        uint64_t k = inp->build_keys[i];
        stored_rows[i] = inp->build_rows[i];
        uint32_t prev = swiss_upsert(&ht, k, row_idx);
        next_row[i] = prev;
        if (prev == NONE_IDX) inserted++; else updated++;
    }

    for (size_t i = 0; i < inp->delete_n; i++) {
        uint64_t k = inp->delete_keys[i];
        uint32_t old_head = swiss_remove(&ht, k);
        if (old_head != NONE_IDX) {
            deleted++;
            acc_xor ^= mix64(k ^ (uint64_t)old_head);
        }
    }

    for (size_t i = 0; i < inp->reinsert_n; i++) {
        size_t pos = inp->build_n + i;
        uint32_t row_idx = (uint32_t)pos;
        uint64_t k = inp->reinsert_keys[i];
        stored_rows[pos] = inp->reinsert_rows[i];
        uint32_t prev = swiss_upsert(&ht, k, row_idx);
        next_row[pos] = prev;
        if (prev == NONE_IDX) inserted++; else updated++;
    }

    for (size_t i = 0; i < inp->probe_n; i++) {
        uint64_t k = inp->probe_keys[i];
        uint64_t w = inp->probe_weights[i];
        uint32_t cur = swiss_get(&ht, k);
        while (cur != NONE_IDX) {
            Payload4 r = stored_rows[cur];
            uint64_t h = mix64(k ^ r.a ^ (r.b * 3ull) ^ r.c ^ r.d ^ w);
            acc_xor ^= h;
            acc_sum += h;
            rolling = mix64(rolling ^ h ^ matched);
            matched++;
            cur = next_row[cur];
        }
    }

    uint64_t live_keys = (uint64_t)ht.len;
    swiss_free(&ht);
    free(stored_rows);
    free(next_row);

    Summary s = {
        .mode = mode_name,
        .ops = (uint64_t)(inp->build_n + inp->delete_n + inp->reinsert_n + inp->probe_n),
        .matched = matched,
        .inserted = inserted,
        .updated = updated,
        .deleted = deleted,
        .scanned = matched,
        .compactions = 0,
        .live_keys = live_keys,
        .acc_xor = acc_xor,
        .acc_sum = acc_sum,
        .rolling = rolling,
        .kernel_ns = 0
    };
    return s;
}

typedef struct BNode BNode;
struct BNode {
    uint8_t is_leaf;
    uint16_t count;
    uint64_t keys[BTREE_MAX];
};

typedef struct {
    BNode hdr;
    LsmVal vals[BTREE_MAX];
    BNode *next;
} BLeaf;

typedef struct {
    BNode hdr;
    BNode *children[BTREE_MAX + 1];
} BInner;

typedef struct {
    BNode *root;
    size_t len;
} BPlusTree;

static inline BLeaf *as_leaf(BNode *n) { return (BLeaf *)n; }
static inline const BLeaf *as_leaf_c(const BNode *n) { return (const BLeaf *)n; }
static inline BInner *as_inner(BNode *n) { return (BInner *)n; }
static inline const BInner *as_inner_c(const BNode *n) { return (const BInner *)n; }

static BNode *bnode_new(bool is_leaf) {
    if (is_leaf) {
        BLeaf *n = malloc(sizeof(BLeaf));
        n->hdr.is_leaf = 1;
        n->hdr.count = 0;
        n->next = NULL;
        return &n->hdr;
    }
    BInner *n = malloc(sizeof(BInner));
    n->hdr.is_leaf = 0;
    n->hdr.count = 0;
    return &n->hdr;
}

static void bnode_free(BNode *n) {
    if (!n) return;
    if (!n->is_leaf) {
        BInner *in = as_inner(n);
        for (int i = 0; i <= n->count; i++) {
            bnode_free(in->children[i]);
        }
    }
    free(n);
}

static void btree_init(BPlusTree *t) {
    t->root = NULL;
    t->len = 0;
}

static void btree_free(BPlusTree *t) {
    bnode_free(t->root);
    t->root = NULL;
    t->len = 0;
}

static inline int bnode_lower_bound(const uint64_t *keys, int count, uint64_t k) {
    int lo = 0, hi = count;
    while (lo < hi) {
        int mid = lo + ((hi - lo) >> 1);
        if (keys[mid] < k) lo = mid + 1;
        else hi = mid;
    }
    return lo;
}

static inline int bnode_upper_bound(const uint64_t *keys, int count, uint64_t k) {
    int lo = 0, hi = count;
    while (lo < hi) {
        int mid = lo + ((hi - lo) >> 1);
        if (keys[mid] <= k) lo = mid + 1;
        else hi = mid;
    }
    return lo;
}

static const LsmVal *btree_get(const BPlusTree *t, uint64_t k) {
    const BNode *n = t->root;
    if (!n) return NULL;
    while (!n->is_leaf) {
        int idx = bnode_upper_bound(n->keys, n->count, k);
        n = as_inner_c(n)->children[idx];
    }
    int idx = bnode_lower_bound(n->keys, n->count, k);
    if (idx < n->count && n->keys[idx] == k) return &as_leaf_c(n)->vals[idx];
    return NULL;
}

static bool bnode_insert_rec(
    BNode *n,
    uint64_t k,
    LsmVal v,
    bool *replaced,
    LsmVal *old_out,
    uint64_t *promo_key,
    BNode **right_out
) {
    if (n->is_leaf) {
        BLeaf *lf = as_leaf(n);
        int pos = bnode_lower_bound(n->keys, n->count, k);
        if (pos < n->count && n->keys[pos] == k) {
            *replaced = true;
            *old_out = lf->vals[pos];
            lf->vals[pos] = v;
            return false;
        }
        *replaced = false;
        if (n->count < BTREE_MAX) {
            memmove(&n->keys[pos + 1], &n->keys[pos], (size_t)(n->count - pos) * sizeof(uint64_t));
            memmove(&lf->vals[pos + 1], &lf->vals[pos], (size_t)(n->count - pos) * sizeof(LsmVal));
            n->keys[pos] = k;
            lf->vals[pos] = v;
            n->count++;
            return false;
        }
        uint64_t tmp_k[BTREE_MAX + 1];
        LsmVal tmp_v[BTREE_MAX + 1];
        memcpy(tmp_k, n->keys, (size_t)pos * sizeof(uint64_t));
        memcpy(tmp_v, lf->vals, (size_t)pos * sizeof(LsmVal));
        tmp_k[pos] = k;
        tmp_v[pos] = v;
        memcpy(tmp_k + pos + 1, n->keys + pos, (size_t)(BTREE_MAX - pos) * sizeof(uint64_t));
        memcpy(tmp_v + pos + 1, lf->vals + pos, (size_t)(BTREE_MAX - pos) * sizeof(LsmVal));

        int left_n = (BTREE_MAX + 1) / 2;
        int right_n = (BTREE_MAX + 1) - left_n;
        BNode *rn = bnode_new(true);
        BLeaf *rl = as_leaf(rn);
        memcpy(n->keys, tmp_k, (size_t)left_n * sizeof(uint64_t));
        memcpy(lf->vals, tmp_v, (size_t)left_n * sizeof(LsmVal));
        n->count = (uint16_t)left_n;
        memcpy(rn->keys, tmp_k + left_n, (size_t)right_n * sizeof(uint64_t));
        memcpy(rl->vals, tmp_v + left_n, (size_t)right_n * sizeof(LsmVal));
        rn->count = (uint16_t)right_n;
        rl->next = lf->next;
        lf->next = rn;
        *promo_key = rn->keys[0];
        *right_out = rn;
        return true;
    }

    BInner *in = as_inner(n);
    int cidx = bnode_upper_bound(n->keys, n->count, k);
    uint64_t child_promo = 0;
    BNode *child_right = NULL;
    if (!bnode_insert_rec(in->children[cidx], k, v, replaced, old_out, &child_promo, &child_right)) {
        return false;
    }
    if (n->count < BTREE_MAX) {
        memmove(&n->keys[cidx + 1], &n->keys[cidx], (size_t)(n->count - cidx) * sizeof(uint64_t));
        memmove(&in->children[cidx + 2], &in->children[cidx + 1], (size_t)(n->count - cidx) * sizeof(BNode *));
        n->keys[cidx] = child_promo;
        in->children[cidx + 1] = child_right;
        n->count++;
        return false;
    }
    uint64_t tmp_k[BTREE_MAX + 1];
    BNode *tmp_c[BTREE_MAX + 2];
    memcpy(tmp_k, n->keys, (size_t)cidx * sizeof(uint64_t));
    tmp_k[cidx] = child_promo;
    memcpy(tmp_k + cidx + 1, n->keys + cidx, (size_t)(BTREE_MAX - cidx) * sizeof(uint64_t));
    memcpy(tmp_c, in->children, (size_t)(cidx + 1) * sizeof(BNode *));
    tmp_c[cidx + 1] = child_right;
    memcpy(tmp_c + cidx + 2, in->children + cidx + 1, (size_t)(BTREE_MAX - cidx) * sizeof(BNode *));

    int mid = BTREE_MAX / 2;
    int right_k = BTREE_MAX - mid;
    BNode *rn = bnode_new(false);
    BInner *ri = as_inner(rn);
    memcpy(n->keys, tmp_k, (size_t)mid * sizeof(uint64_t));
    memcpy(in->children, tmp_c, (size_t)(mid + 1) * sizeof(BNode *));
    n->count = (uint16_t)mid;

    *promo_key = tmp_k[mid];
    memcpy(rn->keys, tmp_k + mid + 1, (size_t)right_k * sizeof(uint64_t));
    memcpy(ri->children, tmp_c + mid + 1, (size_t)(right_k + 1) * sizeof(BNode *));
    rn->count = (uint16_t)right_k;
    *right_out = rn;
    return true;
}

static bool btree_insert(BPlusTree *t, uint64_t k, LsmVal v, LsmVal *old_out) {
    if (!t->root) {
        t->root = bnode_new(true);
        t->root->keys[0] = k;
        as_leaf(t->root)->vals[0] = v;
        t->root->count = 1;
        t->len = 1;
        return false;
    }
    bool replaced = false;
    uint64_t promo = 0;
    BNode *right = NULL;
    if (bnode_insert_rec(t->root, k, v, &replaced, old_out, &promo, &right)) {
        BNode *nr = bnode_new(false);
        nr->count = 1;
        nr->keys[0] = promo;
        as_inner(nr)->children[0] = t->root;
        as_inner(nr)->children[1] = right;
        t->root = nr;
    }
    if (!replaced) t->len++;
    return replaced;
}

static bool bnode_remove_rec(BNode *n, uint64_t k) {
    if (n->is_leaf) {
        BLeaf *lf = as_leaf(n);
        int pos = bnode_lower_bound(n->keys, n->count, k);
        if (pos >= n->count || n->keys[pos] != k) return false;
        memmove(&n->keys[pos], &n->keys[pos + 1], (size_t)(n->count - pos - 1) * sizeof(uint64_t));
        memmove(&lf->vals[pos], &lf->vals[pos + 1], (size_t)(n->count - pos - 1) * sizeof(LsmVal));
        n->count--;
        return true;
    }

    BInner *in = as_inner(n);
    int cidx = bnode_upper_bound(n->keys, n->count, k);
    BNode *child = in->children[cidx];
    if (!bnode_remove_rec(child, k)) return false;

    if (child->count >= BTREE_MIN) return true;

    if (cidx > 0 && in->children[cidx - 1]->count > BTREE_MIN) {
        BNode *left = in->children[cidx - 1];
        if (child->is_leaf) {
            BLeaf *cl = as_leaf(child), *ll = as_leaf(left);
            memmove(&child->keys[1], &child->keys[0], (size_t)child->count * sizeof(uint64_t));
            memmove(&cl->vals[1], &cl->vals[0], (size_t)child->count * sizeof(LsmVal));
            child->keys[0] = left->keys[left->count - 1];
            cl->vals[0] = ll->vals[left->count - 1];
            left->count--;
            child->count++;
            n->keys[cidx - 1] = child->keys[0];
        } else {
            BInner *ci = as_inner(child), *li = as_inner(left);
            memmove(&child->keys[1], &child->keys[0], (size_t)child->count * sizeof(uint64_t));
            memmove(&ci->children[1], &ci->children[0], (size_t)(child->count + 1) * sizeof(BNode *));
            child->keys[0] = n->keys[cidx - 1];
            ci->children[0] = li->children[left->count];
            n->keys[cidx - 1] = left->keys[left->count - 1];
            left->count--;
            child->count++;
        }
        return true;
    }

    if (cidx < n->count && in->children[cidx + 1]->count > BTREE_MIN) {
        BNode *right = in->children[cidx + 1];
        if (child->is_leaf) {
            BLeaf *cl = as_leaf(child), *rl = as_leaf(right);
            child->keys[child->count] = right->keys[0];
            cl->vals[child->count] = rl->vals[0];
            child->count++;
            right->count--;
            memmove(&right->keys[0], &right->keys[1], (size_t)right->count * sizeof(uint64_t));
            memmove(&rl->vals[0], &rl->vals[1], (size_t)right->count * sizeof(LsmVal));
            n->keys[cidx] = right->keys[0];
        } else {
            BInner *ci = as_inner(child), *ri = as_inner(right);
            child->keys[child->count] = n->keys[cidx];
            ci->children[child->count + 1] = ri->children[0];
            child->count++;
            n->keys[cidx] = right->keys[0];
            right->count--;
            memmove(&right->keys[0], &right->keys[1], (size_t)right->count * sizeof(uint64_t));
            memmove(&ri->children[0], &ri->children[1], (size_t)(right->count + 1) * sizeof(BNode *));
        }
        return true;
    }

    if (cidx > 0) {
        BNode *left = in->children[cidx - 1];
        if (child->is_leaf) {
            BLeaf *cl = as_leaf(child), *ll = as_leaf(left);
            memcpy(&left->keys[left->count], child->keys, (size_t)child->count * sizeof(uint64_t));
            memcpy(&ll->vals[left->count], cl->vals, (size_t)child->count * sizeof(LsmVal));
            left->count = (uint16_t)(left->count + child->count);
            ll->next = cl->next;
        } else {
            BInner *ci = as_inner(child), *li = as_inner(left);
            left->keys[left->count] = n->keys[cidx - 1];
            memcpy(&left->keys[left->count + 1], child->keys, (size_t)child->count * sizeof(uint64_t));
            memcpy(&li->children[left->count + 1], ci->children, (size_t)(child->count + 1) * sizeof(BNode *));
            left->count = (uint16_t)(left->count + 1 + child->count);
        }
        free(child);
        memmove(&n->keys[cidx - 1], &n->keys[cidx], (size_t)(n->count - cidx) * sizeof(uint64_t));
        memmove(&in->children[cidx], &in->children[cidx + 1], (size_t)(n->count - cidx) * sizeof(BNode *));
        n->count--;
    } else {
        BNode *right = in->children[cidx + 1];
        if (child->is_leaf) {
            BLeaf *cl = as_leaf(child), *rl = as_leaf(right);
            memcpy(&child->keys[child->count], right->keys, (size_t)right->count * sizeof(uint64_t));
            memcpy(&cl->vals[child->count], rl->vals, (size_t)right->count * sizeof(LsmVal));
            child->count = (uint16_t)(child->count + right->count);
            cl->next = rl->next;
        } else {
            BInner *ci = as_inner(child), *ri = as_inner(right);
            child->keys[child->count] = n->keys[cidx];
            memcpy(&child->keys[child->count + 1], right->keys, (size_t)right->count * sizeof(uint64_t));
            memcpy(&ci->children[child->count + 1], ri->children, (size_t)(right->count + 1) * sizeof(BNode *));
            child->count = (uint16_t)(child->count + 1 + right->count);
        }
        free(right);
        memmove(&n->keys[cidx], &n->keys[cidx + 1], (size_t)(n->count - cidx - 1) * sizeof(uint64_t));
        memmove(&in->children[cidx + 1], &in->children[cidx + 2], (size_t)(n->count - cidx - 1) * sizeof(BNode *));
        n->count--;
    }
    return true;
}

static bool btree_remove(BPlusTree *t, uint64_t k) {
    if (!t->root) return false;
    if (!bnode_remove_rec(t->root, k)) return false;
    t->len--;
    if (!t->root->is_leaf && t->root->count == 0) {
        BNode *old = t->root;
        t->root = as_inner(old)->children[0];
        free(old);
    } else if (t->root->is_leaf && t->root->count == 0) {
        free(t->root);
        t->root = NULL;
    }
    return true;
}

static const BLeaf *btree_seek_leaf(const BPlusTree *t, uint64_t lo, int *pos_out) {
    const BNode *n = t->root;
    if (!n) return NULL;
    while (!n->is_leaf) {
        int idx = bnode_upper_bound(n->keys, n->count, lo);
        n = as_inner_c(n)->children[idx];
    }
    *pos_out = bnode_lower_bound(n->keys, n->count, lo);
    return as_leaf_c(n);
}

typedef struct {
    size_t init_n, get_n, upd_n, del_n, reins_n, range_n;
    uint64_t *init_keys;
    Payload6 *init_vals;
    uint64_t *get_keys;
    uint64_t *upd_keys;
    Payload6 *upd_vals;
    uint64_t *del_keys;
    uint64_t *reins_keys;
    Payload6 *reins_vals;
    uint64_t *range_los;
    uint64_t *range_his;
} OrderedIndexInputs;

static OrderedIndexInputs gen_ordered_index_inputs(bool full) {
    OrderedIndexInputs inp;
    uint64_t range_width;
    if (full) {
        inp.init_n = 1048576u;
        inp.get_n = 524288u;
        inp.upd_n = 262144u;
        inp.del_n = 262144u;
        inp.reins_n = 131072u;
        inp.range_n = 16384u;
        range_width = 0x0002db0000000000ull;
    } else {
        inp.init_n = 16384u;
        inp.get_n = 8192u;
        inp.upd_n = 4096u;
        inp.del_n = 4096u;
        inp.reins_n = 2048u;
        inp.range_n = 256u;
        range_width = 0x00b6c00000000000ull;
    }
    inp.init_keys = malloc(inp.init_n * sizeof(uint64_t));
    inp.init_vals = malloc(inp.init_n * sizeof(Payload6));
    for (size_t i = 0; i < inp.init_n; i++) {
        uint64_t k = ordered_key_of((uint64_t)i);
        inp.init_keys[i] = k;
        inp.init_vals[i] = make_payload6(k, (uint64_t)i);
    }
    inp.get_keys = malloc(inp.get_n * sizeof(uint64_t));
    for (size_t i = 0; i < inp.get_n; i++) {
        uint64_t iu = (uint64_t)i;
        uint64_t id = ((iu & 3ull) != 3ull)
            ? (mix64(0x4000ull ^ iu) % (uint64_t)inp.init_n)
            : ((uint64_t)inp.init_n + (uint64_t)inp.reins_n + iu);
        inp.get_keys[i] = ordered_key_of(id);
    }
    inp.upd_keys = malloc(inp.upd_n * sizeof(uint64_t));
    inp.upd_vals = malloc(inp.upd_n * sizeof(Payload6));
    for (size_t i = 0; i < inp.upd_n; i++) {
        uint64_t iu = (uint64_t)i;
        uint64_t id = mix64(0x5000ull ^ iu) % (uint64_t)inp.init_n;
        uint64_t k = ordered_key_of(id);
        inp.upd_keys[i] = k;
        inp.upd_vals[i] = make_payload6(k, iu + 0x90000000ull);
    }
    inp.del_keys = malloc(inp.del_n * sizeof(uint64_t));
    for (size_t i = 0; i < inp.del_n; i++) {
        uint64_t iu = (uint64_t)i;
        uint64_t id = iu * 4ull + (mix64(0x6000ull ^ iu) & 3ull);
        inp.del_keys[i] = ordered_key_of(id);
    }
    inp.reins_keys = malloc(inp.reins_n * sizeof(uint64_t));
    inp.reins_vals = malloc(inp.reins_n * sizeof(Payload6));
    for (size_t i = 0; i < inp.reins_n; i++) {
        uint64_t iu = (uint64_t)i;
        uint64_t id = (uint64_t)inp.init_n + iu;
        uint64_t k = ordered_key_of(id);
        inp.reins_keys[i] = k;
        inp.reins_vals[i] = make_payload6(k, iu + 0xa0000000ull);
    }
    inp.range_los = malloc(inp.range_n * sizeof(uint64_t));
    inp.range_his = malloc(inp.range_n * sizeof(uint64_t));
    for (size_t i = 0; i < inp.range_n; i++) {
        uint64_t lo = mix64(0x7000ull ^ (uint64_t)i);
        inp.range_los[i] = lo;
        inp.range_his[i] = sat_add(lo, range_width);
    }
    return inp;
}

static void free_ordered_index_inputs(OrderedIndexInputs *inp) {
    free(inp->init_keys);
    free(inp->init_vals);
    free(inp->get_keys);
    free(inp->upd_keys);
    free(inp->upd_vals);
    free(inp->del_keys);
    free(inp->reins_keys);
    free(inp->reins_vals);
    free(inp->range_los);
    free(inp->range_his);
}

static Summary run_ordered_index_kernel(const OrderedIndexInputs *inp) {
    BPlusTree tree;
    btree_init(&tree);
    uint64_t inserted = 0, updated = 0, deleted = 0, matched = 0, scanned = 0;
    uint64_t acc_xor = 0, acc_sum = 0, rolling = 0xcbf29ce484222325ull;
    LsmVal old_v;

    for (size_t i = 0; i < inp->init_n; i++) {
        LsmVal lv = { .val = inp->init_vals[i], .is_live = 1 };
        if (btree_insert(&tree, inp->init_keys[i], lv, &old_v)) updated++;
        else inserted++;
    }

    for (size_t i = 0; i < inp->get_n; i++) {
        uint64_t k = inp->get_keys[i];
        const LsmVal *v = btree_get(&tree, k);
        if (v) {
            uint64_t h = mix64(k ^ v->val.a ^ v->val.b ^ v->val.c ^ v->val.d ^ v->val.e ^ v->val.f);
            acc_xor ^= h;
            acc_sum += h;
            rolling = mix64(rolling ^ h ^ matched);
            matched++;
        }
    }

    for (size_t i = 0; i < inp->upd_n; i++) {
        uint64_t k = inp->upd_keys[i];
        LsmVal lv = { .val = inp->upd_vals[i], .is_live = 1 };
        if (btree_insert(&tree, k, lv, &old_v)) {
            uint64_t h = mix64(k ^ old_v.val.a ^ old_v.val.b ^ old_v.val.c ^ old_v.val.d ^ old_v.val.e ^ old_v.val.f);
            acc_xor ^= h;
            acc_sum += h;
            rolling = mix64(rolling ^ h ^ updated);
            updated++;
        } else {
            inserted++;
        }
    }

    for (size_t i = 0; i < inp->del_n; i++) {
        if (btree_remove(&tree, inp->del_keys[i])) deleted++;
    }

    for (size_t i = 0; i < inp->reins_n; i++) {
        LsmVal lv = { .val = inp->reins_vals[i], .is_live = 1 };
        if (btree_insert(&tree, inp->reins_keys[i], lv, &old_v)) updated++;
        else inserted++;
    }

    for (size_t i = 0; i < inp->range_n; i++) {
        uint64_t lo = inp->range_los[i];
        uint64_t hi = inp->range_his[i];
        int pos = 0;
        const BLeaf *leaf = btree_seek_leaf(&tree, lo, &pos);
        bool prev_set = false;
        uint64_t prev_k = 0;
        while (leaf) {
            while (pos < leaf->hdr.count) {
                uint64_t k = leaf->hdr.keys[pos];
                if (k > hi) { leaf = NULL; break; }
                if (prev_set && k <= prev_k) acc_xor ^= 0xdeadbeefdeadbeefull;
                prev_k = k;
                prev_set = true;
                const Payload6 *v = &leaf->vals[pos].val;
                uint64_t h = mix64(k ^ v->a ^ v->b ^ v->c ^ v->d ^ v->e ^ v->f);
                acc_xor ^= h;
                acc_sum += h;
                rolling = mix64(rolling ^ h ^ scanned);
                scanned++;
                pos++;
            }
            if (leaf) {
                leaf = leaf->next ? as_leaf_c(leaf->next) : NULL;
                pos = 0;
            }
        }
    }

    uint64_t live_keys = (uint64_t)tree.len;
    btree_free(&tree);
    Summary s = {
        .mode = "ordered-index-l3",
        .ops = (uint64_t)(inp->init_n + inp->get_n + inp->upd_n + inp->del_n + inp->reins_n + inp->range_n),
        .matched = matched,
        .inserted = inserted,
        .updated = updated,
        .deleted = deleted,
        .scanned = scanned,
        .compactions = 0,
        .live_keys = live_keys,
        .acc_xor = acc_xor,
        .acc_sum = acc_sum,
        .rolling = rolling,
        .kernel_ns = 0
    };
    return s;
}

typedef struct {
    size_t len;
    size_t fence_len;
    uint64_t *keys;
    LsmVal *vals;
    uint64_t *fence_keys;
    uint64_t min_key;
    uint64_t max_key;
} SortedRun;

static SortedRun build_run(uint64_t *keys, LsmVal *vals, size_t len) {
    SortedRun r;
    r.len = len;
    r.keys = keys;
    r.vals = vals;
    r.fence_len = (len + FENCE_STRIDE - 1) / FENCE_STRIDE;
    r.fence_keys = r.fence_len ? malloc(r.fence_len * sizeof(uint64_t)) : NULL;
    for (size_t i = 0, fi = 0; i < len; i += FENCE_STRIDE, fi++) {
        r.fence_keys[fi] = keys[i];
    }
    r.min_key = len ? keys[0] : 0;
    r.max_key = len ? keys[len - 1] : 0;
    return r;
}

static void free_run(SortedRun *r) {
    free(r->keys);
    free(r->vals);
    free(r->fence_keys);
    memset(r, 0, sizeof(*r));
}

static inline size_t run_lower_bound(const SortedRun *r, uint64_t target) {
    if (r->len == 0 || target <= r->min_key) return 0;
    if (target > r->max_key) return r->len;
    size_t flo = 0, fhi = r->fence_len;
    while (flo < fhi) {
        size_t mid = flo + ((fhi - flo) >> 1);
        if (r->fence_keys[mid] < target) flo = mid + 1;
        else fhi = mid;
    }
    size_t lo = flo > 0 ? (flo - 1) * FENCE_STRIDE : 0;
    size_t hi = lo + FENCE_STRIDE;
    if (hi > r->len) hi = r->len;
    while (lo < hi) {
        size_t mid = lo + ((hi - lo) >> 1);
        if (r->keys[mid] < target) lo = mid + 1;
        else hi = mid;
    }
    return lo;
}

static inline const LsmVal *run_get(const SortedRun *r, uint64_t k) {
    if (r->len == 0 || k < r->min_key || k > r->max_key) return NULL;
    size_t idx = run_lower_bound(r, k);
    if (idx < r->len && r->keys[idx] == k) return &r->vals[idx];
    return NULL;
}

static SortedRun merge_runs(const SortedRun *runs, size_t k_runs, bool drop_tombstones) {
    size_t total_est = 0;
    for (size_t i = 0; i < k_runs; i++) total_est += runs[i].len;
    size_t *pos = calloc(k_runs, sizeof(size_t));
    uint64_t *out_k = total_est ? malloc(total_est * sizeof(uint64_t)) : NULL;
    LsmVal *out_v = total_est ? malloc(total_est * sizeof(LsmVal)) : NULL;
    size_t out_n = 0;

    for (;;) {
        bool found = false;
        uint64_t min_k = 0;
        size_t best_r = 0;
        for (size_t ri = 0; ri < k_runs; ri++) {
            size_t p = pos[ri];
            if (p < runs[ri].len) {
                uint64_t rk = runs[ri].keys[p];
                if (!found || rk < min_k) {
                    found = true;
                    min_k = rk;
                    best_r = ri;
                }
            }
        }
        if (!found) break;
        LsmVal chosen = runs[best_r].vals[pos[best_r]];
        for (size_t ri = 0; ri < k_runs; ri++) {
            size_t p = pos[ri];
            if (p < runs[ri].len && runs[ri].keys[p] == min_k) {
                pos[ri] = p + 1;
            }
        }
        if (chosen.is_live || !drop_tombstones) {
            out_k[out_n] = min_k;
            out_v[out_n] = chosen;
            out_n++;
        }
    }
    free(pos);
    return build_run(out_k, out_v, out_n);
}

typedef struct {
    BPlusTree mem;
    SortedRun l0[16];
    size_t l0_len;
    SortedRun l1[16];
    size_t l1_len;
    SortedRun l2;
    bool has_l2;
    size_t l0_compact_at;
    size_t l1_compact_at;
    uint64_t compactions;
} LsmState;

static void lsm_drain_mem_to_l0(LsmState *s) {
    if (s->mem.len == 0) return;
    size_t n = s->mem.len;
    uint64_t *keys = malloc(n * sizeof(uint64_t));
    LsmVal *vals = malloc(n * sizeof(LsmVal));
    size_t idx = 0;
    const BNode *node = s->mem.root;
    while (node && !node->is_leaf) node = as_inner_c(node)->children[0];
    const BLeaf *leaf = node ? as_leaf_c(node) : NULL;
    while (leaf) {
        for (int i = 0; i < leaf->hdr.count; i++) {
            keys[idx] = leaf->hdr.keys[i];
            vals[idx] = leaf->vals[i];
            idx++;
        }
        leaf = leaf->next ? as_leaf_c(leaf->next) : NULL;
    }
    btree_free(&s->mem);
    s->l0[s->l0_len++] = build_run(keys, vals, idx);
}

static void lsm_flush(LsmState *s) {
    if (s->mem.len == 0) return;
    lsm_drain_mem_to_l0(s);

    if (s->l0_len >= s->l0_compact_at) {
        SortedRun ordered[16];
        memset(ordered, 0, sizeof(ordered));
        size_t cnt = 0;
        while (s->l0_len > 0) {
            ordered[cnt++] = s->l0[--s->l0_len];
        }
        SortedRun merged = merge_runs(ordered, cnt, false);
        for (size_t i = 0; i < cnt; i++) free_run(&ordered[i]);
        s->l1[s->l1_len++] = merged;
        s->compactions++;
    }

    if (s->l1_len >= s->l1_compact_at) {
        SortedRun ordered[17];
        memset(ordered, 0, sizeof(ordered));
        size_t cnt = 0;
        while (s->l1_len > 0) {
            ordered[cnt++] = s->l1[--s->l1_len];
        }
        if (s->has_l2) {
            ordered[cnt++] = s->l2;
            s->has_l2 = false;
        }
        SortedRun merged = merge_runs(ordered, cnt, true);
        for (size_t i = 0; i < cnt; i++) free_run(&ordered[i]);
        s->l2 = merged;
        s->has_l2 = true;
        s->compactions++;
    }
}

static void lsm_compact_all(LsmState *s) {
    if (s->mem.len > 0) lsm_drain_mem_to_l0(s);
    if (s->l0_len == 0 && s->l1_len == 0) return;
    SortedRun ordered[33];
    memset(ordered, 0, sizeof(ordered));
    size_t cnt = 0;
    while (s->l0_len > 0) ordered[cnt++] = s->l0[--s->l0_len];
    while (s->l1_len > 0) ordered[cnt++] = s->l1[--s->l1_len];
    if (s->has_l2) {
        ordered[cnt++] = s->l2;
        s->has_l2 = false;
    }
    SortedRun merged = merge_runs(ordered, cnt, true);
    for (size_t i = 0; i < cnt; i++) free_run(&ordered[i]);
    s->l2 = merged;
    s->has_l2 = true;
    s->compactions++;
}

static const Payload6 *lsm_get(const LsmState *s, uint64_t k) {
    const LsmVal *v = btree_get(&s->mem, k);
    if (v) return v->is_live ? &v->val : NULL;
    for (size_t i = s->l0_len; i > 0; i--) {
        v = run_get(&s->l0[i - 1], k);
        if (v) return v->is_live ? &v->val : NULL;
    }
    for (size_t i = s->l1_len; i > 0; i--) {
        v = run_get(&s->l1[i - 1], k);
        if (v) return v->is_live ? &v->val : NULL;
    }
    if (s->has_l2) {
        v = run_get(&s->l2, k);
        if (v) return v->is_live ? &v->val : NULL;
    }
    return NULL;
}

typedef struct {
    const uint64_t *keys;
    const LsmVal *vals;
    size_t pos;
    size_t end;
    bool owned;
} ScanStream;

static void lsm_scan(
    const LsmState *s,
    uint64_t lo,
    uint64_t hi,
    uint64_t *acc_xor,
    uint64_t *acc_sum,
    uint64_t *rolling,
    uint64_t *scanned
) {
    ScanStream streams[34];
    size_t n_streams = 0;
    uint64_t *mem_k = NULL;
    LsmVal *mem_v = NULL;

    if (s->mem.len > 0) {
        int pos = 0;
        const BLeaf *leaf = btree_seek_leaf(&s->mem, lo, &pos);
        size_t cap = 64, cnt = 0;
        mem_k = malloc(cap * sizeof(uint64_t));
        mem_v = malloc(cap * sizeof(LsmVal));
        while (leaf) {
            while (pos < leaf->hdr.count) {
                uint64_t k = leaf->hdr.keys[pos];
                if (k > hi) { leaf = NULL; break; }
                if (cnt == cap) {
                    cap *= 2;
                    mem_k = realloc(mem_k, cap * sizeof(uint64_t));
                    mem_v = realloc(mem_v, cap * sizeof(LsmVal));
                }
                mem_k[cnt] = k;
                mem_v[cnt] = leaf->vals[pos];
                cnt++;
                pos++;
            }
            if (leaf) { leaf = leaf->next ? as_leaf_c(leaf->next) : NULL; pos = 0; }
        }
        if (cnt > 0) {
            streams[n_streams++] = (ScanStream){ mem_k, mem_v, 0, cnt, true };
        } else {
            free(mem_k); free(mem_v);
            mem_k = NULL; mem_v = NULL;
        }
    }

    for (size_t i = s->l0_len; i > 0; i--) {
        const SortedRun *r = &s->l0[i - 1];
        if (r->len == 0 || hi < r->min_key || lo > r->max_key) continue;
        size_t start = run_lower_bound(r, lo);
        size_t end = start;
        while (end < r->len && r->keys[end] <= hi) end++;
        if (end > start) {
            streams[n_streams++] = (ScanStream){ r->keys, r->vals, start, end, false };
        }
    }
    for (size_t i = s->l1_len; i > 0; i--) {
        const SortedRun *r = &s->l1[i - 1];
        if (r->len == 0 || hi < r->min_key || lo > r->max_key) continue;
        size_t start = run_lower_bound(r, lo);
        size_t end = start;
        while (end < r->len && r->keys[end] <= hi) end++;
        if (end > start) {
            streams[n_streams++] = (ScanStream){ r->keys, r->vals, start, end, false };
        }
    }
    if (s->has_l2) {
        const SortedRun *r = &s->l2;
        if (r->len > 0 && hi >= r->min_key && lo <= r->max_key) {
            size_t start = run_lower_bound(r, lo);
            size_t end = start;
            while (end < r->len && r->keys[end] <= hi) end++;
            if (end > start) {
                streams[n_streams++] = (ScanStream){ r->keys, r->vals, start, end, false };
            }
        }
    }

    if (n_streams > 0) {
        for (;;) {
            bool found = false;
            uint64_t min_k = 0;
            size_t best_si = 0;
            for (size_t si = 0; si < n_streams; si++) {
                size_t p = streams[si].pos;
                if (p < streams[si].end) {
                    uint64_t sk = streams[si].keys[p];
                    if (!found || sk < min_k) {
                        found = true;
                        min_k = sk;
                        best_si = si;
                    }
                }
            }
            if (!found) break;
            LsmVal chosen = streams[best_si].vals[streams[best_si].pos];
            for (size_t si = 0; si < n_streams; si++) {
                size_t p = streams[si].pos;
                if (p < streams[si].end && streams[si].keys[p] == min_k) {
                    streams[si].pos = p + 1;
                }
            }
            if (chosen.is_live) {
                uint64_t h = mix64(min_k ^ chosen.val.a ^ chosen.val.b ^ chosen.val.c ^ chosen.val.d ^ chosen.val.e ^ chosen.val.f);
                *acc_xor ^= h;
                *acc_sum += h;
                *rolling = mix64(*rolling ^ h ^ *scanned);
                (*scanned)++;
            }
        }
    }
    free(mem_k);
    free(mem_v);
}

typedef struct {
    size_t epochs, writes_per_epoch, mem_limit, l0_compact_at, l1_compact_at;
    size_t lookups_per_epoch, scans_per_epoch;
    uint64_t *write_keys;
    uint8_t *write_is_del;
    Payload6 *write_vals;
    uint64_t *lookup_keys;
    uint64_t *scan_los;
    uint64_t *scan_his;
} LsmInputs;

static LsmInputs gen_lsm_inputs(bool full) {
    LsmInputs inp;
    uint64_t key_space, range_width;
    if (full) {
        inp.epochs = 48u;
        inp.writes_per_epoch = 32768u;
        inp.mem_limit = 32768u;
        inp.l0_compact_at = 4u;
        inp.l1_compact_at = 4u;
        inp.lookups_per_epoch = 8192u;
        inp.scans_per_epoch = 256u;
        key_space = 1310720ull;
        range_width = 0x0002800000000000ull;
    } else {
        inp.epochs = 12u;
        inp.writes_per_epoch = 1024u;
        inp.mem_limit = 1024u;
        inp.l0_compact_at = 4u;
        inp.l1_compact_at = 3u;
        inp.lookups_per_epoch = 256u;
        inp.scans_per_epoch = 32u;
        key_space = 8192ull;
        range_width = 0x0180000000000000ull;
    }
    size_t total_writes = inp.epochs * inp.writes_per_epoch;
    size_t total_lookups = inp.epochs * inp.lookups_per_epoch;
    size_t total_scans = inp.epochs * inp.scans_per_epoch;

    inp.write_keys = malloc(total_writes * sizeof(uint64_t));
    inp.write_is_del = malloc(total_writes);
    inp.write_vals = malloc(total_writes * sizeof(Payload6));
    for (size_t i = 0; i < total_writes; i++) {
        uint64_t iu = (uint64_t)i;
        uint64_t r = mix64(0x80000001ull ^ iu);
        uint64_t id = r % key_space;
        uint64_t k = ordered_key_of(id);
        inp.write_keys[i] = k;
        inp.write_is_del[i] = ((iu & 3ull) == 3ull) ? 1u : 0u;
        inp.write_vals[i] = make_payload6(k, iu + 0x55550000ull);
    }

    inp.lookup_keys = malloc(total_lookups * sizeof(uint64_t));
    for (size_t i = 0; i < total_lookups; i++) {
        uint64_t iu = (uint64_t)i;
        uint64_t r = mix64(0x90000002ull ^ iu);
        uint64_t id = ((iu & 3ull) != 3ull) ? (r % key_space) : (key_space + iu);
        inp.lookup_keys[i] = ordered_key_of(id);
    }

    inp.scan_los = malloc(total_scans * sizeof(uint64_t));
    inp.scan_his = malloc(total_scans * sizeof(uint64_t));
    for (size_t i = 0; i < total_scans; i++) {
        uint64_t lo = mix64(0xa0000003ull ^ (uint64_t)i);
        inp.scan_los[i] = lo;
        inp.scan_his[i] = sat_add(lo, range_width);
    }
    return inp;
}

static void free_lsm_inputs(LsmInputs *inp) {
    free(inp->write_keys);
    free(inp->write_is_del);
    free(inp->write_vals);
    free(inp->lookup_keys);
    free(inp->scan_los);
    free(inp->scan_his);
}

static Summary run_lsm_btree_kernel(const LsmInputs *inp) {
    LsmState state;
    memset(&state, 0, sizeof(state));
    btree_init(&state.mem);
    state.l0_compact_at = inp->l0_compact_at;
    state.l1_compact_at = inp->l1_compact_at;

    uint64_t inserted = 0, updated = 0, deleted = 0, matched = 0, scanned = 0;
    uint64_t acc_xor = 0, acc_sum = 0, rolling = 0xcbf29ce484222325ull;
    size_t w_off = 0, l_off = 0, s_off = 0;
    LsmVal old_v;

    for (size_t ep = 0; ep < inp->epochs; ep++) {
        for (size_t i = 0; i < inp->writes_per_epoch; i++) {
            uint64_t k = inp->write_keys[w_off];
            if (inp->write_is_del[w_off]) {
                LsmVal tomb = { .is_live = 0 };
                btree_insert(&state.mem, k, tomb, &old_v);
                deleted++;
            } else {
                LsmVal lv = { .val = inp->write_vals[w_off], .is_live = 1 };
                if (btree_insert(&state.mem, k, lv, &old_v)) updated++;
                else inserted++;
            }
            w_off++;
            if (state.mem.len >= inp->mem_limit) lsm_flush(&state);
        }
        lsm_flush(&state);

        for (size_t i = 0; i < inp->lookups_per_epoch; i++) {
            uint64_t k = inp->lookup_keys[l_off++];
            const Payload6 *v = lsm_get(&state, k);
            if (v) {
                uint64_t h = mix64(k ^ v->a ^ v->b ^ v->c ^ v->d ^ v->e ^ v->f);
                acc_xor ^= h;
                acc_sum += h;
                rolling = mix64(rolling ^ h ^ matched);
                matched++;
            }
        }

        for (size_t i = 0; i < inp->scans_per_epoch; i++) {
            uint64_t lo = inp->scan_los[s_off];
            uint64_t hi = inp->scan_his[s_off];
            s_off++;
            lsm_scan(&state, lo, hi, &acc_xor, &acc_sum, &rolling, &scanned);
        }
    }

    lsm_compact_all(&state);
    uint64_t live_keys = state.has_l2 ? (uint64_t)state.l2.len : 0ull;
    uint64_t compactions = state.compactions;

    btree_free(&state.mem);
    for (size_t i = 0; i < state.l0_len; i++) free_run(&state.l0[i]);
    for (size_t i = 0; i < state.l1_len; i++) free_run(&state.l1[i]);
    if (state.has_l2) free_run(&state.l2);

    Summary s = {
        .mode = "lsm-btree-l3",
        .ops = (uint64_t)(w_off + l_off + s_off),
        .matched = matched,
        .inserted = inserted,
        .updated = updated,
        .deleted = deleted,
        .scanned = scanned,
        .compactions = compactions,
        .live_keys = live_keys,
        .acc_xor = acc_xor,
        .acc_sum = acc_sum,
        .rolling = rolling,
        .kernel_ns = 0
    };
    return s;
}

int main(int argc, char **argv) {
    const char *pos[4];
    int npos = 0;
    const char *ctl = NULL, *ack = NULL;
    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--perf-fifo") == 0) {
            if (i + 2 >= argc) return 2;
            ctl = argv[i + 1];
            ack = argv[i + 2];
            i += 2;
        } else if (npos < 4) {
            pos[npos++] = argv[i];
        }
    }
    if (npos < 1) return 2;
    const char *mode = pos[0];
    bool full = true;
    if (npos >= 2) {
        if (strcmp(pos[1], "full") == 0) full = true;
        else if (strcmp(pos[1], "smoke") == 0) full = false;
        else return 2;
    }

    bool use_fifo = perf_fifo_ready(ctl, ack) != 0;
    Summary s;

    if (strcmp(mode, "hash-join-std") == 0 || strcmp(mode, "hash-join-swar") == 0) {
        HashJoinInputs inp = gen_hash_join_inputs(full);
        if (use_fifo && perf_toggle(ctl, ack, "enable\n") != 0) return 1;
        uint64_t t0 = mono_ns();
        s = run_hash_join_kernel(&inp, strcmp(mode, "hash-join-std") == 0 ? "hash-join-std" : "hash-join-swar");
        uint64_t ns = mono_ns() - t0;
        if (use_fifo && perf_toggle(ctl, ack, "disable\n") != 0) return 1;
        s.kernel_ns = ns;
        free_hash_join_inputs(&inp);
    } else if (strcmp(mode, "ordered-index-l3") == 0) {
        OrderedIndexInputs inp = gen_ordered_index_inputs(full);
        if (use_fifo && perf_toggle(ctl, ack, "enable\n") != 0) return 1;
        uint64_t t0 = mono_ns();
        s = run_ordered_index_kernel(&inp);
        uint64_t ns = mono_ns() - t0;
        if (use_fifo && perf_toggle(ctl, ack, "disable\n") != 0) return 1;
        s.kernel_ns = ns;
        free_ordered_index_inputs(&inp);
    } else if (strcmp(mode, "lsm-btree-l3") == 0) {
        LsmInputs inp = gen_lsm_inputs(full);
        if (use_fifo && perf_toggle(ctl, ack, "enable\n") != 0) return 1;
        uint64_t t0 = mono_ns();
        s = run_lsm_btree_kernel(&inp);
        uint64_t ns = mono_ns() - t0;
        if (use_fifo && perf_toggle(ctl, ack, "disable\n") != 0) return 1;
        s.kernel_ns = ns;
        free_lsm_inputs(&inp);
    } else {
        return 2;
    }

    char sha[65];
    summary_sha256(&s, sha);
    printf(
        "{\"mode\":\"%s\",\"ops\":%" PRIu64 ",\"matched\":%" PRIu64 ",\"inserted\":%" PRIu64 ",\"updated\":%" PRIu64 ",\"deleted\":%" PRIu64 ",\"scanned\":%" PRIu64 ",\"compactions\":%" PRIu64 ",\"live_keys\":%" PRIu64 ",\"digest\":\"%016" PRIx64 "\",\"sha256\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
        s.mode, s.ops, s.matched, s.inserted, s.updated, s.deleted, s.scanned,
        s.compactions, s.live_keys, s.rolling, sha, s.kernel_ns
    );
    return 0;
}
