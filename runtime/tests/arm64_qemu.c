#define _GNU_SOURCE
#include "hirsel_rt.h"
#include <arpa/inet.h>
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/timerfd.h>
#include <unistd.h>
#include <unwind.h>

typedef uint64_t word;
typedef unsigned char byte;
#include "../hirsel-rt-tls/tests/xxh3.h"

#define host(name) hirsel_core_host_##name
word hirsel_core_test_pipe(int *);
word hirsel_core_test_ticket(word *);
void hirsel_core_test_lock(word *);
void hirsel_core_test_unlock(word *);
word host(epoll)(void);
word host(ctl)(word, word, word, word, word, void *);
word host(wait)(word, void *, word, struct timespec *);
word host(write)(word, const void *, word);
word host(read)(word, void *, word);
word host(socket)(word, word, word);
word host(accept4)(word, void *, void *, word);
word host(socket_send)(word, const void *, word, word);
word host(recv)(word, void *, word, word);
word host(sendto)(word, const void *, word, word, const void *, word);
word host(recvfrom)(word, void *, word, word, void *, void *);
word host(pair)(int *);
word host(send)(word, const void *, word, const int *, word, void *);
word host(receive)(word, void *, word, void *);
word host(memfd)(const char *);
word host(seal)(word);
word host(timerfd_create)(word, word);
word host(timerfd_settime)(word, word, const void *, void *);
word host(eventfd2)(word, word);
word host(getrandom)(void *, word, word);
word host(mkdirat)(word, const char *, word);
word host(statx)(word, const char *, word, word, void *);
word host(unlinkat)(word, const char *, word);

static void dispose(word fd) {
    assert(host(close)(fd) == 0);
}

static void descriptors(void) {
    int p[2], pair[2];
    assert(!hirsel_core_test_pipe(p) && !host(pair)(pair));
    word ep = host(epoll)(), event = host(eventfd2)(0, 0);
    word timer = host(timerfd_create)(CLOCK_MONOTONIC, 0);
    assert((int64_t)(ep | event | timer) >= 0);
    word buf[28] = {0}, val = 7, got = 0;
    const word event_id = 0x12345678abcde000;
    assert(!host(ctl)(ep, 1, p[0], 1, event_id, buf));
    assert(!host(ctl)(ep, 1, event, 1, event_id + 1, buf));
    assert(host(send)(pair[0], "x", 1, &p[1], 1, buf) == 1);
    byte c;
    assert(host(receive)(pair[1], &c, 1, buf) == 1 && c == 'x' && buf[19] == 1);
    int fd = (int)buf[20];
    assert(fd != p[1] && fcntl(fd, F_GETFD) == FD_CLOEXEC);
    dispose(p[1]);
    assert(host(write)(fd, &val, 8) == 8 && host(write)(event, &val, 8) == 8);
    struct timespec ts = {1, 0};
    struct __attribute__((packed)) { uint32_t mask; word id; } events[2];
    assert(host(wait)(ep, buf, 2, &ts) == 2);
    memcpy(events, buf, sizeof events);
    assert(events[0].mask == 1 && events[1].mask == 1);
    assert((events[0].id | events[1].id) == event_id + 1 && (events[0].id & events[1].id) == event_id);
    assert(host(read)(p[0], &got, 8) == 8 && got == val);
    got = 0;
    assert(host(read)(event, &got, 8) == 8 && got == val);
    ts = (struct timespec){0, 1};
    assert(!host(wait)(ep, buf, 2, &ts));
    ts.tv_nsec = 1000000000;
    assert(host(wait)(ep, buf, 2, &ts) == (word)-EINVAL);
    struct itimerspec spec = {.it_value.tv_nsec = 1000000};
    assert(!host(timerfd_settime)(timer, 0, &spec, NULL));
    assert(host(read)(timer, &got, 8) == 8 && got == 1);
    dispose(timer); dispose(event); dispose(ep); dispose(fd);
    dispose(p[0]); dispose(pair[0]); dispose(pair[1]);
    puts("pipe2, SCM_RIGHTS, epoll (two packed tokens), eventfd and timerfd passed");
}

static void network(int kind) {
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t len = sizeof addr;
    word s = host(socket)(AF_INET, kind, 0), client = host(socket)(AF_INET, kind, 0);
    assert(!host(bind)(s, &addr, len) && !host(getsockname)(s, &addr, &len) && addr.sin_port);
    char data[4] = {0};
    if (kind == SOCK_STREAM) {
        assert(!hirsel_core_host_sys_listen(s, 1) && !hirsel_core_host_sys_connect(client, &addr, len));
        word conn = host(accept4)(s, NULL, NULL, SOCK_CLOEXEC);
        assert(host(socket_send)(client, "ping", 4, 0) == 4);
        assert(host(recv)(conn, data, 4, MSG_WAITALL) == 4);
        dispose(conn);
    } else {
        assert(host(sendto)(client, "ping", 4, 0, &addr, len) == 4);
        struct sockaddr_in src = {0};
        assert(host(recvfrom)(s, data, 4, 0, &src, &len) == 4);
        assert(src.sin_addr.s_addr == addr.sin_addr.s_addr && src.sin_port);
    }
    assert(!memcmp(data, "ping", 4));
    dispose(s); dispose(client);
}

static void files(void) {
    word fd = host(memfd)("test"), data[4] = {0};
    assert(host(getrandom)(data, 32, 0) == 32 && (data[0] | data[1] | data[2] | data[3]));
    assert(host(write)(fd, data, 32) == 32 && host(seal)(fd) == 15);
    assert(host(write)(fd, data, 1) == (word)-EPERM);
    struct statx st;
    assert(!host(statx)(fd, "", AT_EMPTY_PATH, STATX_SIZE, &st) && st.stx_size == 32);
    dispose(fd);
    int dir = open(".", O_DIRECTORY);
    assert(dir >= 0 && !host(mkdirat)(dir, "child", 0700));
    assert(!host(statx)(dir, "child", 0, STATX_TYPE, &st) && S_ISDIR(st.stx_mode));
    assert(!host(unlinkat)(dir, "child", AT_REMOVEDIR));
    assert(host(statx)(dir, "child", 0, STATX_TYPE, &st) == (word)-ENOENT);
    dispose(dir);
    puts("TCP/UDP loopback, getrandom, memfd seals, mkdirat/statx/unlinkat passed");
}

enum { THREADS = 4, ROUNDS = 10000 };
static word tickets, lock, count;
static byte seen[THREADS * ROUNDS];
static pthread_barrier_t start;
static void *worker(void *arg) {
    pthread_barrier_wait(&start);
    for (int i = 0; i < ROUNDS; i++) {
        word id = hirsel_core_test_ticket(&tickets);
        hirsel_core_test_lock(&lock);
        assert(id < sizeof seen && !seen[id]);
        seen[id] = 1;
        count++;
        hirsel_core_test_unlock(&lock);
    }
    return arg;
}

static void concurrent(void) {
    pthread_t workers[THREADS];
    assert(!pthread_barrier_init(&start, NULL, THREADS));
    for (int i = 0; i < THREADS; i++) assert(!pthread_create(&workers[i], NULL, worker, NULL));
    for (int i = 0; i < THREADS; i++) assert(!pthread_join(workers[i], NULL));
    assert(!pthread_barrier_destroy(&start));
    assert(count == sizeof seen && tickets == count && !lock);
    printf("ldar/stlr/casal/ldaddal: %d threads, %lu unique tickets passed\n", THREADS, count);
}

static void hashes(void) {
    byte b[10240];
    for (unsigned i = 0; i < sizeof b; i++) b[i] = i % 251;
    assert(hash(b, 240) == 0x375a384d957fe865 && hash(b, 241) == 0x02e8cd95421c6d02);
    assert(hash(b, sizeof b) == 0xbcd63266df6e2244);
    assert(hirsel_core_crc32(0, (byte *)"123456789", 9) == 0xcbf43926);
    assert(hirsel_core_crc32c(0, (byte *)"123456789", 9) == 0xe3069283);
    byte block[64] = {'a', 'b', 'c', 128, [63] = 24};
    uint32_t h[] = {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                    0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19};
    const uint32_t expected[] = {0xba7816bf, 0x8f01cfea, 0x414140de, 0x5dae2223,
                                 0xb00361a3, 0x96177a9c, 0xb410ff61, 0xf20015ad};
    hirsel_core_sha256_blocks(h, block, 1);
    assert(!memcmp(h, expected, sizeof h));
    hirsel_core_zero_bytes(b, b + 2, 9);
    assert(b[1] == 1 && b[11] == 11 && !memcmp(b + 2, (byte[9]){0}, 9));
    assert(hirsel_core_compare_bytes(b + 2, 9, b + 2, 9) == 0);
    assert(hirsel_core_compare_bytes(b + 2, 9, b, 9) == -1);
    assert(hirsel_core_compare_bytes(b, 9, b + 2, 9) == 1);
    puts("XXH3 short/stripes/blocks, CRC32/C, SHA256, wipe and compare passed");
}

static void post_quantum(void) {
    // ACVP-Server FIPS 203 group 2 (keygen, encaps) and group 5 (decaps).
    byte row[3651], ek[1184], dk[2400], cipher[1088], key[32], digest[64];
    FILE *f = fopen("keygen.bin", "rb");
    assert(f);
    for (int i = 0; i < 25; i++) {
        assert(fread(row, sizeof row, 1, f) == 1 && row[0] == 'G' && row[1] == i + 26);
        hirsel_core_mlkem768_keygen(row + 3, ek, dk);
        assert(!memcmp(row + 67, ek, sizeof ek) && !memcmp(row + 1251, dk, sizeof dk));
    }
    fclose(f);
    f = fopen("encapsulation.bin", "rb");
    assert(f);
    for (int i = 0; i < 25; i++) {
        assert(fread(row, 2371, 1, f) == 1 && row[0] == 'E' && row[1] == i + 26);
        hirsel_core_sha3_256(row + 35, sizeof ek, digest);
        assert(!memcmp(row + 1219, digest, 32));
        assert(hirsel_core_mlkem768_encaps(row + 35, row + 3, cipher, key));
        assert(!memcmp(row + 1251, cipher, sizeof cipher) && !memcmp(row + 2339, key, 32));
    }
    fclose(f);
    f = fopen("decapsulation.bin", "rb");
    assert(f);
    for (int i = 0; i < 10; i++) {
        assert(fread(row, 3523, 1, f) == 1 && row[0] == 'D' && row[1] == i + 86);
        assert(hirsel_core_mlkem768_decaps(row + 3, row + 2403, key));
        assert(!memcmp(row + 3491, key, sizeof key));
    }
    fclose(f);
    hirsel_core_shake128(NULL, 0, digest, 64);
    assert(!memcmp(digest, "\x7f\x9c\x2b\xa4\xe8\x8f\x82\x7d\x61\x60\x45\x50\x76\x05\x85\x3e", 16));
    hirsel_core_shake256(NULL, 0, digest, 64);
    assert(!memcmp(digest, "\x46\xb9\xdd\x2b\x0b\xa8\x8d\x13\x23\x3b\x3f\xeb\x74\x3e\xeb\x24", 16));
    hirsel_core_sha3_512((const byte *)"abc", 3, digest);
    assert(!memcmp(digest, "\xb7\x51\x85\x0b\x1a\x57\x16\x8a\x56\x93\xcd\x92\x4b\x6b\x09\x6e", 16));
    byte seed[96] = {0}, server[64] = {0}, offer[1216], reply[1120], state[2432], a[64], b[64];
    server[50] = 17;
    hirsel_core_hybrid_offer(seed, offer, state);
    assert(!memcmp(offer + 1184, "\x2f\xe5\x7d\xa3\x47\xcd\x62\x43\x15\x28\xda\xac\x5f\xbb\x29\x07"
                                 "\x30\xff\xf6\x84\xaf\xc4\xcf\xc2\xed\x90\x99\x5f\x58\xcb\x3b\x74", 32));
    assert(hirsel_core_hybrid_answer(server, offer, sizeof offer, reply, b));
    assert(hirsel_core_hybrid_finish(state, reply, sizeof reply, a));
    assert(!memcmp(a, b, 64) && !memcmp(state, (byte[2432]){0}, 2432));
    puts("SHA3/SHAKE, 60 ML-KEM-768 ACVP vectors and X25519MLKEM768 round trip passed");
}

static _Unwind_Reason_Code visit(struct _Unwind_Context *ctx, void *arg) {
    unsigned *depth = arg;
    uintptr_t pc = _Unwind_GetRegionStart(ctx);
    if (*depth == 0 && pc == (uintptr_t)hirsel_core_tls_advance) *depth = 1;
    else if (*depth == 1) {
        assert(pc == (uintptr_t)hirsel_core_tls_pump);
        *depth = 2;
    }
    return _URC_NO_REASON;
}

static ht_result drain(ht_connection *c, ht_output out) {
    assert(!c && out.n == 32);
    return (ht_result){.status = HT_READY};
}

static unsigned unwound;

static ht_result handshake(ht_connection *c, ht_input in, ht_output out) {
    unsigned depth = 0;
    _Unwind_Backtrace(visit, &depth);
    assert(depth == 2 && !in.n);
    unwound++;
    puts(".eh_frame: _Unwind_Backtrace -> hirsel_core_tls_advance -> hirsel_core_tls_pump passed");
    return drain(c, out);
}

int main(void) {
    setbuf(stdout, NULL);
    descriptors();
    network(SOCK_STREAM);
    network(SOCK_DGRAM);
    files();
    concurrent();
    hashes();
    post_quantum();
    byte rx[32], tx[32];
    hirsel_tls_stream s = {.token = 1, .rx = {rx, sizeof rx}, .tx = {tx, sizeof tx},
                           .drain = drain, .handshake = handshake};
    assert(!hirsel_core_tls_pump(NULL, &s, HIRSEL_HANDSHAKE, (ht_output){0}, NULL));
    assert(s.status == HT_READY && unwound == 1);
}
