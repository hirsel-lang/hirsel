// Faithful Sieve of Eratosthenes in C17 matching Dave Plummer's Primes Drag Race
// (algorithm=base, faithful=yes, bits=1 and bits=8, single- and multi-threaded).
#define _POSIX_C_SOURCE 200809L
#include <fcntl.h>
#include <inttypes.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static uint64_t isqrt_u64(uint64_t n) {
    if (n < 2) return n;
    uint64_t x = n;
    uint64_t y = (x + 1) >> 1;
    while (y < x) {
        x = y;
        y = (x + n / x) >> 1;
    }
    return x;
}

static int64_t expected_primes(uint64_t limit) {
    switch (limit) {
        case 10ULL: return 4;
        case 100ULL: return 25;
        case 1000ULL: return 168;
        case 10000ULL: return 1229;
        case 100000ULL: return 9592;
        case 1000000ULL: return 78498;
        case 10000000ULL: return 664579;
        case 100000000ULL: return 5761455;
        default: return -1;
    }
}

static uint64_t mono_ns(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t) != 0) abort();
    return (uint64_t)t.tv_sec * 1000000000ULL + (uint64_t)t.tv_nsec;
}

static uint64_t digest_mix(uint64_t primes, uint64_t prime_sum, uint64_t sample_acc) {
    uint64_t h = 0xcbf29ce484222325ULL;
    h = (h ^ primes) * 0x100000001b3ULL;
    h = (h ^ prime_sum) * 0x100000001b3ULL;
    h = (h ^ sample_acc) * 0x100000001b3ULL;
    return h;
}

// ---------------------------------------------------------------------------
// bits=1: 1 bit per odd candidate packed into uint64_t words (0=prime, 1=composite)
// ---------------------------------------------------------------------------
typedef struct {
    uint64_t limit;
    uint64_t half;
    uint64_t *words;
} BitSieve;

static BitSieve new_bit_sieve(uint64_t limit) {
    uint64_t half = (limit + 1) >> 1;
    uint64_t word_count = (half + 63) >> 6;
    uint64_t *words = (uint64_t *)calloc(word_count ? word_count : 1, sizeof(uint64_t));
    if (!words) abort();
    return (BitSieve){ .limit = limit, .half = half, .words = words };
}

static void free_bit_sieve(BitSieve *s) {
    free(s->words);
    s->words = NULL;
}

__attribute__((noinline))
static void run_bit_sieve(BitSieve *s) {
    uint64_t half = s->half;
    uint64_t qh = isqrt_u64(s->limit) >> 1;
    uint64_t *words = s->words;
    uint64_t factorh = 1;
    while (factorh <= qh) {
        uint64_t i = factorh;
        while (i <= qh) {
            if ((words[i >> 6] & (1ULL << (i & 63))) == 0) break;
            i++;
        }
        if (i > qh) break;
        uint64_t factor = (i << 1) + 1;
        factorh = i + 1;
        for (uint64_t idx = (factor * factor) >> 1; idx < half; idx += factor) {
            words[idx >> 6] |= (1ULL << (idx & 63));
        }
    }
}

static inline bool bit_is_prime_odd(const BitSieve *s, uint64_t idx) {
    return (s->words[idx >> 6] & (1ULL << (idx & 63))) == 0;
}

static uint64_t bit_sample(const BitSieve *s) {
    uint64_t half = s->half;
    if (half <= 1) return 0;
    uint64_t a = bit_is_prime_odd(s, 1) ? 1ULL : 0ULL;
    uint64_t b = bit_is_prime_odd(s, half / 3) ? 2ULL : 0ULL;
    uint64_t c = bit_is_prime_odd(s, (half * 2) / 3) ? 4ULL : 0ULL;
    uint64_t d = bit_is_prime_odd(s, half - 1) ? 8ULL : 0ULL;
    uint64_t e_idx = half > 9 ? half - 9 : 1;
    uint64_t e = bit_is_prime_odd(s, e_idx) ? 16ULL : 0ULL;
    return a | b | c | d | e;
}

static uint64_t count_bit_primes(const BitSieve *s) {
    if (s->limit < 2) return 0;
    uint64_t count = 1;
    for (uint64_t i = 1; i < s->half; i++) {
        if (bit_is_prime_odd(s, i)) count++;
    }
    return count;
}

static uint64_t sum_bit_primes(const BitSieve *s) {
    if (s->limit < 2) return 0;
    uint64_t total = 2;
    for (uint64_t i = 1; i < s->half; i++) {
        if (bit_is_prime_odd(s, i)) total += (i << 1) + 1;
    }
    return total;
}

// ---------------------------------------------------------------------------
// bits=8: 1 byte per odd candidate (0=prime, 1=composite)
// ---------------------------------------------------------------------------
typedef struct {
    uint64_t limit;
    uint64_t half;
    uint8_t *flags;
} ByteSieve;

static ByteSieve new_byte_sieve(uint64_t limit) {
    uint64_t half = (limit + 1) >> 1;
    uint8_t *flags = (uint8_t *)calloc(half ? half : 1, sizeof(uint8_t));
    if (!flags) abort();
    return (ByteSieve){ .limit = limit, .half = half, .flags = flags };
}

static void free_byte_sieve(ByteSieve *s) {
    free(s->flags);
    s->flags = NULL;
}

__attribute__((noinline))
static void run_byte_sieve(ByteSieve *s) {
    uint64_t half = s->half;
    uint64_t qh = isqrt_u64(s->limit) >> 1;
    uint8_t *flags = s->flags;
    uint64_t factorh = 1;
    while (factorh <= qh) {
        uint64_t i = factorh;
        while (i <= qh) {
            if (flags[i] == 0) break;
            i++;
        }
        if (i > qh) break;
        uint64_t factor = (i << 1) + 1;
        factorh = i + 1;
        for (uint64_t idx = (factor * factor) >> 1; idx < half; idx += factor) {
            flags[idx] = 1;
        }
    }
}

static inline bool byte_is_prime_odd(const ByteSieve *s, uint64_t idx) {
    return s->flags[idx] == 0;
}

static uint64_t byte_sample(const ByteSieve *s) {
    uint64_t half = s->half;
    if (half <= 1) return 0;
    uint64_t a = byte_is_prime_odd(s, 1) ? 1ULL : 0ULL;
    uint64_t b = byte_is_prime_odd(s, half / 3) ? 2ULL : 0ULL;
    uint64_t c = byte_is_prime_odd(s, (half * 2) / 3) ? 4ULL : 0ULL;
    uint64_t d = byte_is_prime_odd(s, half - 1) ? 8ULL : 0ULL;
    uint64_t e_idx = half > 9 ? half - 9 : 1;
    uint64_t e = byte_is_prime_odd(s, e_idx) ? 16ULL : 0ULL;
    return a | b | c | d | e;
}

static uint64_t count_byte_primes(const ByteSieve *s) {
    if (s->limit < 2) return 0;
    uint64_t count = 1;
    for (uint64_t i = 1; i < s->half; i++) {
        if (byte_is_prime_odd(s, i)) count++;
    }
    return count;
}

static uint64_t sum_byte_primes(const ByteSieve *s) {
    if (s->limit < 2) return 0;
    uint64_t total = 2;
    for (uint64_t i = 1; i < s->half; i++) {
        if (byte_is_prime_odd(s, i)) total += (i << 1) + 1;
    }
    return total;
}

typedef struct {
    uint64_t bits;
    uint64_t limit;
    uint64_t deadline_ns;
    uint64_t fixed_count;
    uint64_t passes;
    uint64_t sample_acc;
} WorkerArg;

static void toggle_perf(const char *ctl_path, const char *ack_path, const char *command) {
    int out = open(ctl_path, O_WRONLY);
    if (out < 0 || write(out, command, strlen(command)) != (ssize_t)strlen(command)) abort();
    if (close(out) != 0) abort();
    int in = open(ack_path, O_RDONLY);
    if (in < 0) abort();
    char got[5];
    size_t at = 0;
    while (at < sizeof(got)) {
        ssize_t n = read(in, got + at, sizeof(got) - at);
        if (n <= 0) abort();
        at += (size_t)n;
    }
    if (close(in) != 0 || memcmp(got, "ack\n\0", sizeof(got)) != 0) abort();
}

static void *worker_entry(void *ptr) {
    WorkerArg *arg = (WorkerArg *)ptr;
    uint64_t passes = 0;
    uint64_t acc = 0;
    if (arg->fixed_count > 0) {
        if (arg->bits == 1) {
            for (uint64_t p = 0; p < arg->fixed_count; p++) {
                BitSieve s = new_bit_sieve(arg->limit);
                run_bit_sieve(&s);
                acc += bit_sample(&s);
                free_bit_sieve(&s);
            }
        } else {
            for (uint64_t p = 0; p < arg->fixed_count; p++) {
                ByteSieve s = new_byte_sieve(arg->limit);
                run_byte_sieve(&s);
                acc += byte_sample(&s);
                free_byte_sieve(&s);
            }
        }
        passes = arg->fixed_count;
    } else {
        if (arg->bits == 1) {
            while (mono_ns() < arg->deadline_ns) {
                BitSieve s = new_bit_sieve(arg->limit);
                run_bit_sieve(&s);
                acc += bit_sample(&s);
                free_bit_sieve(&s);
                passes++;
            }
        } else {
            while (mono_ns() < arg->deadline_ns) {
                ByteSieve s = new_byte_sieve(arg->limit);
                run_byte_sieve(&s);
                acc += byte_sample(&s);
                free_byte_sieve(&s);
                passes++;
            }
        }
    }
    arg->passes = passes;
    arg->sample_acc = acc;
    return NULL;
}

static void verify_sieve(uint64_t bits, uint64_t limit, uint64_t *primes_out, uint64_t *sum_out) {
    uint64_t primes = 0, prime_sum = 0;
    if (bits == 1) {
        BitSieve s = new_bit_sieve(limit);
        run_bit_sieve(&s);
        primes = count_bit_primes(&s);
        prime_sum = sum_bit_primes(&s);
        free_bit_sieve(&s);
    } else {
        ByteSieve s = new_byte_sieve(limit);
        run_byte_sieve(&s);
        primes = count_byte_primes(&s);
        prime_sum = sum_byte_primes(&s);
        free_byte_sieve(&s);
    }
    int64_t exp = expected_primes(limit);
    if (exp >= 0 && primes != (uint64_t)exp) {
        fprintf(stderr, "prime count mismatch for limit %" PRIu64 ": got %" PRIu64 ", expected %" PRId64 "\n",
                limit, primes, exp);
        exit(1);
    }
    *primes_out = primes;
    *sum_out = prime_sum;
}

static void execute_run(uint64_t bits, uint64_t threads, uint64_t seconds, uint64_t passes,
                        uint64_t limit, const char *label, bool as_json,
                        const char *perf_ctl, const char *perf_ack) {
    uint64_t start_ns = mono_ns();
    uint64_t deadline_ns = start_ns + seconds * 1000000000ULL;
    uint64_t total_passes = 0;
    uint64_t total_acc = 0;
    if (perf_ctl) toggle_perf(perf_ctl, perf_ack, "enable\n");

    if (threads <= 1) {
        WorkerArg arg = {
            .bits = bits,
            .limit = limit,
            .deadline_ns = deadline_ns,
            .fixed_count = passes,
            .passes = 0,
            .sample_acc = 0,
        };
        worker_entry(&arg);
        total_passes = arg.passes;
        total_acc = arg.sample_acc;
    } else {
        pthread_t *tids = (pthread_t *)calloc(threads, sizeof(pthread_t));
        WorkerArg *wargs = (WorkerArg *)calloc(threads, sizeof(WorkerArg));
        if (!tids || !wargs) abort();
        uint64_t base = passes / threads;
        uint64_t rem = passes % threads;
        for (uint64_t i = 0; i < threads; i++) {
            wargs[i] = (WorkerArg){
                .bits = bits,
                .limit = limit,
                .deadline_ns = deadline_ns,
                .fixed_count = passes > 0 ? (base + (i < rem ? 1ULL : 0ULL)) : 0ULL,
                .passes = 0,
                .sample_acc = 0,
            };
            if (pthread_create(&tids[i], NULL, worker_entry, &wargs[i]) != 0) abort();
        }
        for (uint64_t i = 0; i < threads; i++) {
            pthread_join(tids[i], NULL);
            total_passes += wargs[i].passes;
            total_acc += wargs[i].sample_acc;
        }
        free(tids);
        free(wargs);
    }

    if (perf_ctl) toggle_perf(perf_ctl, perf_ack, "disable\n");

    uint64_t elapsed_ns = mono_ns() - start_ns;
    uint64_t primes = 0, prime_sum = 0;
    verify_sieve(bits, limit, &primes, &prime_sum);
    uint64_t dig = digest_mix(primes, prime_sum, total_acc);

    if (passes > 0 && as_json) {
        printf("{\"mode\":\"bits%" PRIu64 "\",\"bits\":%" PRIu64 ",\"threads\":%" PRIu64
               ",\"limit\":%" PRIu64 ",\"passes\":%" PRIu64 ",\"primes\":%" PRIu64
               ",\"prime_sum\":%" PRIu64 ",\"digest\":\"%016" PRIx64 "\",\"kernel_ns\":%" PRIu64 "}\n",
               bits, bits, threads, limit, total_passes, primes, prime_sum, dig, elapsed_ns);
    } else if (passes > 0) {
        printf("%s;%" PRIu64 ";%.6f;%" PRIu64 ";algorithm=base,faithful=yes,bits=%" PRIu64
               " primes=%" PRIu64 " prime_sum=%" PRIu64 " digest=%016" PRIx64 "\n",
               label, total_passes, (double)elapsed_ns / 1e9, threads, bits, primes, prime_sum, dig);
    } else {
        printf("%s;%" PRIu64 ";%.6f;%" PRIu64 ";algorithm=base,faithful=yes,bits=%" PRIu64 "\n",
               label, total_passes, (double)elapsed_ns / 1e9, threads, bits);
    }
}

int main(int argc, char **argv) {
    if (argc > 1 && strcmp(argv[1], "check") == 0) {
        const uint64_t bit_modes[2] = {1, 8};
        for (int k = 0; k < 2; k++) {
            uint64_t b = bit_modes[k];
            uint64_t primes = 0, prime_sum = 0;
            verify_sieve(b, 1000000ULL, &primes, &prime_sum);
            uint64_t acc = 0;
            if (b == 1) {
                BitSieve s = new_bit_sieve(1000000ULL);
                run_bit_sieve(&s);
                acc = bit_sample(&s);
                free_bit_sieve(&s);
            } else {
                ByteSieve s = new_byte_sieve(1000000ULL);
                run_byte_sieve(&s);
                acc = byte_sample(&s);
                free_byte_sieve(&s);
            }
            printf("bits%" PRIu64 " %" PRIu64 " %" PRIu64 " %016" PRIx64 "\n",
                   b, primes, prime_sum, digest_mix(primes, prime_sum, acc));
        }
        return 0;
    }

    uint64_t bits = 1;
    uint64_t threads = 1;
    uint64_t seconds = 5;
    uint64_t passes = 0;
    uint64_t limit = 1000000ULL;
    const char *label = NULL;
    const char *perf_ctl = NULL;
    const char *perf_ack = NULL;
    bool run_all = false;
    bool as_json = false;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--bits") == 0 && i + 1 < argc) {
            bits = strtoull(argv[++i], NULL, 10);
        } else if ((strcmp(argv[i], "--threads") == 0 || strcmp(argv[i], "-t") == 0) && i + 1 < argc) {
            threads = strtoull(argv[++i], NULL, 10);
        } else if ((strcmp(argv[i], "--seconds") == 0 || strcmp(argv[i], "-s") == 0) && i + 1 < argc) {
            seconds = strtoull(argv[++i], NULL, 10);
        } else if ((strcmp(argv[i], "--passes") == 0 || strcmp(argv[i], "-p") == 0) && i + 1 < argc) {
            passes = strtoull(argv[++i], NULL, 10);
        } else if ((strcmp(argv[i], "--limit") == 0 || strcmp(argv[i], "-l") == 0) && i + 1 < argc) {
            limit = strtoull(argv[++i], NULL, 10);
        } else if (strcmp(argv[i], "--label") == 0 && i + 1 < argc) {
            label = argv[++i];
        } else if (strcmp(argv[i], "--all") == 0) {
            run_all = true;
        } else if (strcmp(argv[i], "--json") == 0) {
            as_json = true;
        } else if (strcmp(argv[i], "--perf-fifo") == 0 && i + 2 < argc) {
            perf_ctl = argv[++i];
            perf_ack = argv[++i];
        } else {
            fprintf(stderr, "unknown argument: %s\n", argv[i]);
            return 2;
        }
    }

    if (run_all) {
        execute_run(1, 1, seconds, 0, limit, "c_bits1", false, NULL, NULL);
        execute_run(8, 1, seconds, 0, limit, "c_bits8", false, NULL, NULL);
        if (threads > 1) {
            execute_run(1, threads, seconds, 0, limit, "c_bits1_mt", false, NULL, NULL);
            execute_run(8, threads, seconds, 0, limit, "c_bits8_mt", false, NULL, NULL);
        }
        return 0;
    }

    char default_label[64];
    if (!label) {
        snprintf(default_label, sizeof(default_label), "c_bits%" PRIu64 "%s", bits, threads > 1 ? "_mt" : "");
        label = default_label;
    }
    execute_run(bits, threads, seconds, passes, limit, label, as_json, perf_ctl, perf_ack);
    return 0;
}
