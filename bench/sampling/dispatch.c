#define _POSIX_C_SOURCE 200809L
#include "native.h"
#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

enum { EV_TURN = 1, EV_REPLACE = 2, SPIN_NS = 50000, SLEEP_SLICE_NS = 10000000 };

struct config {
    uint64_t start, end, sessions, reserved_hot, skew_clients, churn_per_s, seed, replacements;
    double rate, burst_at, burst_len, burst_x;
};

struct event {
    uint64_t kind, slot, id, intended, offered;
};

static pthread_mutex_t g_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_t g_thread;
static _Atomic int g_stop;
static _Atomic uint64_t g_next_target;
static struct config g_cfg;
static struct event *g_queue;
static size_t g_head, g_tail, g_cap;
static uint64_t g_issued;
static int g_running, g_done, g_oom;

static uint64_t now_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

static uint64_t splitmix(uint64_t z) {
    z += 0x9E3779B97F4A7C15ULL;
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ULL;
    z = (z ^ (z >> 27)) * 0x94D049BB133111EBULL;
    return z ^ (z >> 31);
}

static void spin_pause(void) {
#if defined(__x86_64__)
    __builtin_ia32_pause();
#elif defined(__aarch64__)
    __asm__ volatile("yield" ::: "memory");
#endif
}

static int wait_for(uint64_t target) {
    atomic_store_explicit(&g_next_target, target, memory_order_release);
    for (;;) {
        if (atomic_load_explicit(&g_stop, memory_order_acquire)) return 0;
        uint64_t now = now_ns();
        if (now >= target) return 1;
        if (target > now + SPIN_NS) {
            uint64_t d = target - now - SPIN_NS;
            if (d > SLEEP_SLICE_NS) d = SLEEP_SLICE_NS;
            struct timespec req = {(time_t)(d / 1000000000ULL), (long)(d % 1000000000ULL)};
            nanosleep(&req, NULL);
        } else {
            while (now_ns() < target) {
                if (atomic_load_explicit(&g_stop, memory_order_acquire)) return 0;
                spin_pause();
            }
            return 1;
        }
    }
}

static int push_event(uint64_t kind, uint64_t slot, uint64_t id, uint64_t intended,
                      uint64_t offered) {
    pthread_mutex_lock(&g_lock);
    if (g_tail == g_cap) {
        if (g_head > 0) {
            size_t count = g_tail - g_head;
            memmove(g_queue, g_queue + g_head, count * sizeof *g_queue);
            g_tail = count;
            g_head = 0;
        } else {
            size_t ncap = g_cap ? g_cap * 2 : 1024;
            if (ncap > SIZE_MAX / sizeof *g_queue) {
                g_oom = 1;
                pthread_mutex_unlock(&g_lock);
                return 0;
            }
            struct event *nb = realloc(g_queue, ncap * sizeof *g_queue);
            if (!nb) {
                g_oom = 1;
                pthread_mutex_unlock(&g_lock);
                return 0;
            }
            g_queue = nb;
            g_cap = ncap;
        }
    }
    g_queue[g_tail++] = (struct event){kind, slot, id, intended, offered};
    if (kind == EV_TURN) ++g_issued;
    pthread_mutex_unlock(&g_lock);
    return 1;
}

static void *dispatch_main(void *unused) {
    (void)unused;
    struct config c = g_cfg;
    uint64_t x = splitmix(c.seed ^ 0x5EEDULL);
    double t = (double)c.start;
    uint64_t id = 0, replaced = 0;
    for (;;) {
        if (atomic_load_explicit(&g_stop, memory_order_acquire)) break;
        x = splitmix(x);
        double u = ((double)(x >> 11) + 0.5) / 9007199254740992.0;
        double rel = (t - (double)c.start) / 1e9;
        double r = (rel >= c.burst_at && rel < c.burst_at + c.burst_len) ? c.rate * c.burst_x
                                                                         : c.rate;
        t += -log(u) / r * 1e9;
        if (!(t >= 0.0 && t < 18446744073709551616.0)) break;
        uint64_t t_u64 = (uint64_t)t;
        while (replaced < c.replacements) {
            uint64_t offset =
                (uint64_t)(((__uint128_t)replaced * 1000000000ULL) / c.churn_per_s);
            uint64_t at = c.start + offset;
            if (at > t_u64) break;
            if (!wait_for(at)) goto finish;
            if (!push_event(EV_REPLACE, replaced % c.sessions, c.sessions + replaced, at, now_ns()))
                goto finish;
            ++replaced;
        }
        if (t_u64 >= c.end) break;
        x = splitmix(x);
        uint64_t slot;
        if (c.skew_clients == 0) {
            slot = c.reserved_hot + x % (c.sessions - c.reserved_hot);
        } else if ((x & 1) == 0) {
            slot = (x >> 1) % c.skew_clients;
        } else {
            slot = c.skew_clients + (x >> 1) % (c.sessions - c.skew_clients);
        }
        if (!wait_for(t_u64)) goto finish;
        if (!push_event(EV_TURN, slot, id, t_u64, now_ns())) goto finish;
        ++id;
    }
finish:
    atomic_store_explicit(&g_next_target, 0, memory_order_release);
    pthread_mutex_lock(&g_lock);
    g_done = 1;
    pthread_mutex_unlock(&g_lock);
    return NULL;
}

static double bits_to_f64(uint64_t bits) {
    double v;
    memcpy(&v, &bits, sizeof v);
    return v;
}

uint8_t hsm_dispatch_start(const uint64_t *params, uint64_t len) {
    if (len != 11) return 0;
    struct config c = {
        .start = params[0],
        .end = params[1],
        .sessions = params[2],
        .reserved_hot = params[3],
        .skew_clients = params[4],
        .churn_per_s = params[5],
        .seed = params[6],
        .rate = bits_to_f64(params[7]),
        .burst_at = bits_to_f64(params[8]),
        .burst_len = bits_to_f64(params[9]),
        .burst_x = bits_to_f64(params[10]),
    };
    if (c.end < c.start || c.sessions == 0 || c.reserved_hot >= c.sessions ||
        c.skew_clients >= c.sessions || (c.reserved_hot && c.skew_clients) ||
        (c.churn_per_s && c.reserved_hot) || !isfinite(c.rate) || c.rate <= 0.0 ||
        !isfinite(c.burst_at) || !isfinite(c.burst_len) || !isfinite(c.burst_x) ||
        c.burst_x <= 0.0) {
        return 0;
    }
    __uint128_t rep = ((__uint128_t)(c.end - c.start) * c.churn_per_s) / 1000000000ULL;
    if (rep > UINT64_MAX - c.sessions) return 0;
    c.replacements = (uint64_t)rep;

    pthread_mutex_lock(&g_lock);
    if (g_running) {
        pthread_mutex_unlock(&g_lock);
        return 0;
    }
    free(g_queue);
    g_queue = NULL;
    g_head = g_tail = g_cap = 0;
    g_issued = 0;
    g_done = 0;
    g_oom = 0;
    g_cfg = c;
    atomic_store_explicit(&g_stop, 0, memory_order_release);
    atomic_store_explicit(&g_next_target, c.start, memory_order_release);
    int rc = pthread_create(&g_thread, NULL, dispatch_main, NULL);
    if (rc == 0) g_running = 1;
    pthread_mutex_unlock(&g_lock);
    return rc == 0 ? 1 : 0;
}

uint64_t hsm_dispatch_poll(uint64_t *out, uint64_t len) {
    if (len == 0) return UINT64_MAX;
    uint64_t max_events = (len - 1) / 5;
    pthread_mutex_lock(&g_lock);
    if (!g_running) {
        out[0] = 0;
        pthread_mutex_unlock(&g_lock);
        return UINT64_MAX;
    }
    size_t avail = g_tail - g_head;
    if (avail == 0) {
        if (g_done) {
            out[0] = g_oom ? 1 : 0;
            pthread_mutex_unlock(&g_lock);
            return UINT64_MAX;
        }
        pthread_mutex_unlock(&g_lock);
        out[0] = atomic_load_explicit(&g_next_target, memory_order_acquire);
        return 0;
    }
    uint64_t take = avail < max_events ? (uint64_t)avail : max_events;
    for (uint64_t i = 0; i < take; ++i) {
        struct event ev = g_queue[g_head + i];
        uint64_t base = 1 + i * 5;
        out[base + 0] = ev.kind;
        out[base + 1] = ev.slot;
        out[base + 2] = ev.id;
        out[base + 3] = ev.intended;
        out[base + 4] = ev.offered;
    }
    g_head += (size_t)take;
    size_t rem = g_tail - g_head;
    if (rem == 0) g_head = g_tail = 0;
    out[0] = (uint64_t)rem;
    pthread_mutex_unlock(&g_lock);
    return take;
}

uint64_t hsm_dispatch_stop(void) {
    pthread_mutex_lock(&g_lock);
    if (!g_running) {
        pthread_mutex_unlock(&g_lock);
        return 0;
    }
    pthread_t th = g_thread;
    atomic_store_explicit(&g_stop, 1, memory_order_release);
    pthread_mutex_unlock(&g_lock);

    pthread_join(th, NULL);

    pthread_mutex_lock(&g_lock);
    uint64_t issued = g_issued;
    free(g_queue);
    g_queue = NULL;
    g_head = g_tail = g_cap = 0;
    g_issued = 0;
    g_done = 0;
    g_oom = 0;
    g_running = 0;
    pthread_mutex_unlock(&g_lock);
    return issued;
}
