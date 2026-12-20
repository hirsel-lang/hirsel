#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <linux/io_uring.h>
#include <linux/sched.h>
#include <math.h>
#include <netinet/in.h>
#include <pthread.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/socket.h>

typedef uint64_t word;
typedef struct { word ptr, size; } Resize;
typedef struct { word ptr, size, owner; } Allocation;
extern int32_t hirsel_core_cross(int32_t);
extern int32_t hirsel_core_dispatch(int32_t (*)(int32_t), int32_t);
extern Resize hirsel_core_resize(Resize, word);
extern Allocation hirsel_core_allocate(Allocation, word);
extern word hirsel_core_step(int32_t, struct epoll_event *, word);
extern struct epoll_event hirsel_core_event(struct epoll_event);
extern void hirsel_core_layout(word *);
extern word hirsel_core_scratch(uint8_t *);
extern word hirsel_core_errno(void);
extern word hirsel_core_sys_errno(int64_t);
extern int64_t hirsel_core_narrow(int8_t, int16_t, int32_t, bool, uint8_t, uint16_t, uint32_t);
extern double hirsel_core_real(float, double, int32_t);
extern bool hirsel_core_less(double, double);
extern word hirsel_core_context(void);
extern void hirsel_core_install(word);
extern void hirsel_core_switch(word *, word);

typedef struct { int32_t (*run)(int32_t); } Ops;
extern int32_t hirsel_core_table(const Ops *, int32_t);
extern float hirsel_core_mixed(word, word, word, word, word, Resize, word,
                               double, double, double, double, double, double, double, double, double);
float mixed(word a, word b, word c, word d, word e, Resize p, word f,
            double g, double h, double i, double j, double k, double l, double m, double n, double o) {
    assert(a == 1 && b == 2 && c == 3 && d == 4 && e == 5 && p.ptr == 6 && p.size == 7 && f == 8);
    assert(g == 9 && h == 10 && i == 11 && j == 12 && k == 13 && l == 14 && m == 15 && n == 16 && o == 17);
    return 17.5f;
}

static int32_t twice(int32_t x) { return x * 2; }
Allocation allocate(Allocation p, word n) {
    assert(p.ptr == 1 && p.size == 2 && p.owner == 3 && n == 4);
    return (Allocation){n, p.ptr, p.size};
}
int32_t fail_call(int32_t x) {
    assert(x == -7);
    errno = EAGAIN;
    return -1;
}
double real_op(float a, double b, int32_t n) {
    assert(a == 3.5f && b == 4.25 && n == -3);
    return a + b + n;
}

static void *thread(void *unused) {
    assert(hirsel_core_context() == 0);
    hirsel_core_install(87);
    assert(hirsel_core_context() == 87);
    return unused;
}

static word initial, suspended;
static volatile int stage;
static _Alignas(16) word other[8192];
static void secondary(void) {
    volatile word local = 17;
    assert((word)&local >= (word)other && (word)&local < (word)(other + 8192));
    stage = 1;
    hirsel_core_switch(&suspended, initial);
    assert(stage == 2 && local == 17);
    stage = 3;
    hirsel_core_switch(&suspended, initial);
    abort();
}

int main(void) {
    assert(hirsel_core_cross(-4) == -3);
    assert(hirsel_core_dispatch(twice, -9) == -18);
    assert(hirsel_core_table(&(Ops){twice}, -8) == -16);
    assert(hirsel_core_mixed(1,2,3,4,5,(Resize){6,7},8,9,10,11,12,13,14,15,16,17) == 17.5f);
    Resize r = hirsel_core_resize((Resize){45, 99}, 7);
    assert(r.ptr == 45 && r.size == 106);
    Allocation a = hirsel_core_allocate((Allocation){1,2,3}, 4);
    assert(a.ptr == 4 && a.size == 1 && a.owner == 2);
    const word layouts[] = {
        sizeof(struct epoll_event), offsetof(struct epoll_event, data), _Alignof(struct epoll_event),
        sizeof(struct sockaddr_in), sizeof(struct msghdr), offsetof(struct msghdr, msg_flags),
        sizeof(struct clone_args), sizeof(struct io_uring_sqe), offsetof(struct io_uring_sqe, user_data),
    };
    word observed[sizeof layouts / sizeof *layouts] = {0};
    hirsel_core_layout(observed);
    assert(!memcmp(layouts, observed, sizeof layouts));
    struct epoll_event e = {0};
    word token = UINT64_C(0xaabbccddeeff1234);
    assert(hirsel_core_step(4, &e, token) == token && e.events == 5 && e.data.u64 == token);
    assert(hirsel_core_step(-9, &e, token) == (word)-9);
    e = hirsel_core_event(e);
    assert(e.events == 6 && e.data.u64 == token + 2);
    uint8_t buf[48];
    memset(buf, 255, sizeof buf);
    assert(hirsel_core_scratch(buf) == 77 && buf[47] == 77);
    for (size_t i = 0; i < 47; i++) assert(buf[i] == 0);
    assert(hirsel_core_errno() == EAGAIN);
    assert(hirsel_core_sys_errno(-4096) == 0 && hirsel_core_sys_errno(-4095) == 4095);
    assert(hirsel_core_sys_errno(-1) == 1 && hirsel_core_sys_errno(104) == 0);
    assert(hirsel_core_narrow(127, -400, -55, true, 250, 60000, UINT32_MAX)
        == INT64_C(-128) - 400 - 55 + 250 + 60000 + UINT32_MAX);
    assert(hirsel_core_narrow(0,0,0,false,0,0,0) == -1);
    assert(hirsel_core_real(1.75f, 4.25, -3) == 6.25);
    assert(hirsel_core_less(-0.2, 0) && !hirsel_core_less(NAN, 1));
    hirsel_core_install(11);
    pthread_t t;
    assert(!pthread_create(&t, NULL, thread, NULL) && !pthread_join(t, NULL));
    assert(hirsel_core_context() == 11);
    other[8190] = (word)secondary;
    hirsel_core_switch(&initial, (word)&other[8184]);
    assert(stage == 1);
    stage = 2;
    hirsel_core_switch(&initial, suspended);
    assert(stage == 3);
}
