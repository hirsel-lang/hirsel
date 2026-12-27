#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static const uint64_t ONE_E9 = 1000000000ULL;
static const uint64_t ONE_E18 = 1000000000000000000ULL;
static const uint64_t GAS_SCALE = 10ULL;
static const uint64_t GAS_BASE = 35000ULL;
static const uint64_t SEED = 0x243f6a8885a308d3ULL;
static const uint64_t SAT_GAS_NEAR = 18446744073709547515ULL;

static inline uint64_t rotl64(uint64_t x, unsigned n) {
    return (x << n) | (x >> (64u - n));
}

static inline uint64_t next_word(uint64_t x) {
    return x * 6364136223846793005ULL + 1442695040888963407ULL;
}

static inline uint64_t sat_mul_u64(uint64_t a, uint64_t b) {
    uint64_t out = 0;
    return __builtin_mul_overflow(a, b, &out) ? UINT64_MAX : out;
}

static inline uint64_t sat_add_u64(uint64_t a, uint64_t b) {
    uint64_t out = 0;
    return __builtin_add_overflow(a, b, &out) ? UINT64_MAX : out;
}

static inline uint64_t ceil_mul_div_1e9(uint64_t a, uint64_t b) {
    unsigned __int128 prod = (unsigned __int128)a * (unsigned __int128)b;
    if ((uint64_t)(prod >> 64) >= ONE_E9) {
        return UINT64_MAX;
    }
    uint64_t q = (uint64_t)(prod / ONE_E9);
    uint64_t r = (uint64_t)(prod % ONE_E9);
    if (r == 0) {
        return q;
    }
    return sat_add_u64(q, 1ULL);
}

static inline uint64_t sat_gas_cost(uint64_t gas) {
    return sat_add_u64(sat_mul_u64(gas, GAS_SCALE), GAS_BASE);
}

static inline uint64_t mul_wide_div_1e18(uint64_t a, uint64_t b) {
    unsigned __int128 prod = (unsigned __int128)a * (unsigned __int128)b;
    if ((uint64_t)(prod >> 64) >= ONE_E18) {
        return UINT64_MAX;
    }
    return (uint64_t)(prod / ONE_E18);
}

static uint64_t run_ceil_div_1e9(uint64_t ops) {
    uint64_t x = SEED;
    uint64_t acc = 0;
    for (uint64_t i = 0; i < ops; ++i) {
        x = next_word(x);
        uint64_t a, b;
        if ((i & 31ULL) == 0) {
            a = ((x & 0x1fffffULL) + 1ULL) * 1000000ULL;
            b = (((x >> 21) & 0x1fffffULL) + 1ULL) * 1000ULL;
        } else {
            a = (x & 0x00003fffffffffffULL) | 1ULL;
            b = ((x >> 18) ^ acc) & 0x00001fffffffffffULL;
        }
        uint64_t q = ceil_mul_div_1e9(a, b);
        acc = rotl64(acc, 7u) + q;
    }
    return acc;
}

static uint64_t run_sat_gas(uint64_t ops) {
    uint64_t x = SEED ^ 0x9e3779b97f4a7c15ULL;
    uint64_t acc = 0;
    for (uint64_t i = 0; i < ops; ++i) {
        x = next_word(x);
        uint64_t gas;
        if ((i & 15ULL) == 0) {
            gas = SAT_GAS_NEAR + ((x ^ acc) & 8191ULL);
        } else {
            gas = (x ^ acc) & 0x00000000ffffffffULL;
        }
        uint64_t cost = sat_gas_cost(gas);
        acc = rotl64(acc, 5u) + cost;
    }
    return acc;
}

static uint64_t run_mul_div_1e18(uint64_t ops) {
    uint64_t x = SEED ^ 0xbf58476d1ce4e5b9ULL;
    uint64_t acc = 0;
    for (uint64_t i = 0; i < ops; ++i) {
        x = next_word(x);
        uint64_t a = (x & 0x3fffffffffffffffULL) | 0x1000000000000000ULL;
        uint64_t b;
        if ((i & 3ULL) == 0) {
            b = ((x ^ acc) & 0x0000000000ffffffULL) | 1ULL;
        } else {
            b = ((x ^ acc) & 0x1fffffffffffffffULL) | 0x0800000000000000ULL;
        }
        uint64_t q = mul_wide_div_1e18(a, b);
        acc = rotl64(acc, 9u) + q;
    }
    return acc;
}

static uint64_t run_mixed(uint64_t ops) {
    uint64_t x = SEED ^ 0x94d049bb133111ebULL;
    uint64_t acc = 0;
    for (uint64_t i = 0; i < ops; ++i) {
        x = next_word(x);
        uint64_t gas;
        if ((i & 31ULL) == 0) {
            gas = SAT_GAS_NEAR + ((x ^ acc) & 8191ULL);
        } else {
            gas = (x ^ acc) & 0x000000003fffffffULL;
        }
        uint64_t cost = sat_gas_cost(gas);
        uint64_t price = ((x >> 16) & 0x00000fffffffffffULL) | 1ULL;
        uint64_t nano = ceil_mul_div_1e9(cost & 0x00003fffffffffffULL, price);
        uint64_t weight = ((x ^ (acc >> 3)) & 0x1fffffffffffffffULL) | 0x0800000000000000ULL;
        uint64_t settled = mul_wide_div_1e18((nano & 0x3fffffffffffffffULL) | 0x1000000000000000ULL, weight);
        acc = rotl64(acc, 11u) + (settled ^ nano ^ cost);
    }
    return acc;
}

static uint64_t mono_ns(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t) != 0) {
        abort();
    }
    return (uint64_t)t.tv_sec * 1000000000ULL + (uint64_t)t.tv_nsec;
}

static void perf_toggle(int argc, char **argv, int at, const char *command) {
    if (argc != at + 2) {
        return;
    }
    if (access(argv[at], F_OK) != 0) {
        return;
    }
    int out = open(argv[at], O_WRONLY);
    int in = open(argv[at + 1], O_RDONLY);
    ssize_t size = (ssize_t)strlen(command);
    char got[5] = {0};
    if (out < 0 || in < 0 || write(out, command, (size_t)size) != size) {
        abort();
    }
    for (ssize_t n = 0; n < 5;) {
        ssize_t more = read(in, got + n, (size_t)(5 - n));
        if (more <= 0) {
            abort();
        }
        n += more;
    }
    if (memcmp(got, "ack\n", 5) != 0) {
        abort();
    }
    close(out);
    close(in);
}

int main(int argc, char **argv) {
    const char *mode = argc > 1 ? argv[1] : "";
    if (strcmp(mode, "check") == 0) {
        printf("ceil-div-1e9 %016" PRIx64 "\n", run_ceil_div_1e9(10000ULL));
        printf("sat-gas %016" PRIx64 "\n", run_sat_gas(10000ULL));
        printf("mul-div-1e18 %016" PRIx64 "\n", run_mul_div_1e18(10000ULL));
        printf("mixed %016" PRIx64 "\n", run_mixed(10000ULL));
        return 0;
    }
    if (argc < 3) {
        return 2;
    }
    uint64_t ops = strtoull(argv[2], NULL, 10);
    if (ops == 0) {
        return 2;
    }
    perf_toggle(argc, argv, 3, "enable\n");
    uint64_t start = mono_ns();
    uint64_t digest_word = 0;
    if (strcmp(mode, "ceil-div-1e9") == 0) {
        digest_word = run_ceil_div_1e9(ops);
    } else if (strcmp(mode, "sat-gas") == 0) {
        digest_word = run_sat_gas(ops);
    } else if (strcmp(mode, "mul-div-1e18") == 0) {
        digest_word = run_mul_div_1e18(ops);
    } else if (strcmp(mode, "mixed") == 0) {
        digest_word = run_mixed(ops);
    } else {
        return 2;
    }
    uint64_t ns = mono_ns() - start;
    perf_toggle(argc, argv, 3, "disable\n");
    printf("{\"mode\":\"%s\",\"ops\":%" PRIu64 ",\"digest\":\"%016" PRIx64 "\",\"kernel_ns\":%" PRIu64 "}\n",
           mode, ops, digest_word, ns);
    return 0;
}
