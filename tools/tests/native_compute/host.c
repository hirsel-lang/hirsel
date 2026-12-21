/* Native Compute consumer test host.
 *
 * Links two Compute archives through their generated headers and drives the raw HcApi table
 * one command per stdin line, answering exactly one stdout line per command. It holds no
 * model of phases, roles or charges: it reports what the library did, and the Hirsel CI check owns every
 * expectation. Spans are checked against the instance extent before any read or write, and a
 * contract breach it can see (moved arena, span outside the arena, mismatched detail row) is
 * answered with an `err` line rather than a guess.
 *
 * Commands (N is an instance slot, P is `tally` or `digest`):
 *   meta P                      abi size-ok memory_bytes descriptor-hex
 *   new P                       slot number, or `null` when create fails
 *   destroy N
 *   begin N entry len bytes steps lo hi
 *   write N HEX|-               fill the staged input span exactly
 *   run N | release N | close N | detail N idx      the raw status
 *   ctl N                       the ten control words
 *   result N                    the result span as hex, `-` when empty
 *   copy N cap                  copy the result into a cap-byte destination: hex or `short LEN`
 *   details N                   every detail row in order, then the terminating status
 *   mem N                       arena base address and extent
 *   parallel P threads pushes open push snapshot
 *                               one instance per thread, run concurrently; snapshot hex per thread
 */
#include <inttypes.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "hirsel_compute.h"

_Static_assert(sizeof(HcControl) == 40, "HcControl is the 40-byte control record");
_Static_assert(sizeof(HcDetail) == 32, "HcDetail is the 32-byte detail projection");

const HcApi *hc_test_tally(void);
const HcApi *hc_test_digest(void);

enum { SLOTS = 256, LINE = 1 << 20 };

typedef struct {
    const HcApi *api;
    HcInstance *inst;
    uint8_t *mem;
    const HcControl *control;
} Slot;

static Slot slots[SLOTS];
static char line[LINE];
static char out[LINE];

static const HcApi *product(const char *name) {
    if (name && strcmp(name, "tally") == 0) return hc_test_tally();
    if (name && strcmp(name, "digest") == 0) return hc_test_digest();
    return NULL;
}

static int hexval(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

/* Decodes `-` (empty) or an even-length hex string; returns the byte count or -1. */
static long unhex(const char *text, uint8_t *dst, size_t cap) {
    if (!text) return -1;
    if (strcmp(text, "-") == 0) return 0;
    size_t n = strlen(text);
    if (n % 2 || n / 2 > cap) return -1;
    for (size_t i = 0; i < n / 2; i++) {
        int hi = hexval(text[2 * i]), lo = hexval(text[2 * i + 1]);
        if (hi < 0 || lo < 0) return -1;
        dst[i] = (uint8_t)(hi << 4 | lo);
    }
    return (long)(n / 2);
}

static void hex(char *dst, const uint8_t *src, uint64_t n) {
    static const char digits[] = "0123456789abcdef";
    if (n == 0) {
        strcpy(dst, "-");
        return;
    }
    for (uint64_t i = 0; i < n; i++) {
        dst[2 * i] = digits[src[i] >> 4];
        dst[2 * i + 1] = digits[src[i] & 15];
    }
    dst[2 * n] = 0;
}

/* True when [offset, offset + length) lies inside the arena, computed at full width. */
static int inside(const HcApi *api, uint64_t offset, uint64_t length) {
    return offset <= api->memory_bytes && length <= api->memory_bytes - offset;
}

static Slot *slot(const char *text, const char **why) {
    if (!text) {
        *why = "missing slot";
        return NULL;
    }
    long n = strtol(text, NULL, 10);
    if (n < 0 || n >= SLOTS || !slots[n].inst) {
        *why = "no such instance";
        return NULL;
    }
    Slot *s = &slots[n];
    if (s->api->memory(s->inst) != s->mem) {
        *why = "arena moved";
        return NULL;
    }
    if (s->api->control(s->inst) != s->control) {
        *why = "control record moved";
        return NULL;
    }
    return s;
}

static uint64_t num(const char *text) {
    return text ? strtoull(text, NULL, 0) : 0;
}

/* Runs one frame on a private instance; returns 0 or a message. Used by worker threads only. */
static const char *frame(const HcApi *api, HcInstance *inst, uint32_t entry, const uint8_t *input,
                         uint32_t length, uint8_t *result, uint32_t cap, uint32_t *produced) {
    uint8_t *mem = api->memory(inst);
    if (api->begin(inst, entry, length, 1u << 20, 1000000, 0, 0) != 0) return "begin refused";
    const HcControl *c = api->control(inst);
    if (c->phase != 1 || c->input_length != length || !inside(api, c->input_offset, length))
        return "bad staged span";
    memcpy(mem + c->input_offset, input, length);
    if (api->run(inst) != 0) return "run failed";
    if (!inside(api, c->result_offset, c->result_length) || c->result_length > cap)
        return "bad result span";
    memcpy(result, mem + c->result_offset, c->result_length);
    *produced = c->result_length;
    if (api->release(inst) != 0) return "release refused";
    return NULL;
}

typedef struct {
    const HcApi *api;
    uint32_t index, pushes, open, push, snapshot;
    const char *error;
    uint8_t snap[8192];
    uint32_t snap_len;
} Worker;

static void le64(uint8_t *dst, uint64_t x) {
    for (int i = 0; i < 8; i++) dst[i] = (uint8_t)(x >> (8 * i));
}

static void *work(void *arg) {
    Worker *w = arg;
    uint8_t in[8], res[64];
    uint32_t n;
    HcInstance *inst = w->api->create();
    if (!inst) {
        w->error = "create failed";
        return NULL;
    }
    le64(in, w->index + 1);
    w->error = frame(w->api, inst, w->open, in, 8, res, sizeof res, &n);
    for (uint32_t j = 0; !w->error && j < w->pushes; j++) {
        le64(in, (uint64_t)w->index * 1000 + j);
        w->error = frame(w->api, inst, w->push, in, 8, res, sizeof res, &n);
    }
    if (!w->error)
        w->error = frame(w->api, inst, w->snapshot, in, 0, w->snap, sizeof w->snap, &w->snap_len);
    w->api->destroy(inst);
    return NULL;
}

static void command(void) {
    const char *why = NULL;
    char *verb = strtok(line, " \t\r\n");
    char *args[8] = {0};
    for (int i = 0; i < 8; i++) args[i] = strtok(NULL, " \t\r\n");
    if (!verb) {
        puts("err empty");
        return;
    }
    if (strcmp(verb, "meta") == 0) {
        const HcApi *api = product(args[0]);
        if (!api) {
            puts("err product");
            return;
        }
        if (api->descriptor_length > (LINE - 128) / 2) {
            puts("err descriptor too long for this host");
            return;
        }
        hex(out, api->descriptor, api->descriptor_length);
        printf("%" PRIu32 " %d %" PRIu64 " %s\n", api->abi, api->size == sizeof(HcApi),
               api->memory_bytes, out);
        return;
    }
    if (strcmp(verb, "new") == 0) {
        const HcApi *api = product(args[0]);
        if (!api) {
            puts("err product");
            return;
        }
        int n = 0;
        while (n < SLOTS && slots[n].inst) n++;
        if (n == SLOTS) {
            puts("err slots");
            return;
        }
        HcInstance *inst = api->create();
        if (!inst) {
            puts("null");
            return;
        }
        uint8_t *mem = api->memory(inst);
        const HcControl *control = api->control(inst);
        if (!mem || !control) {
            api->destroy(inst);
            puts("err create published no arena or control record");
            return;
        }
        slots[n] = (Slot){api, inst, mem, control};
        printf("%d\n", n);
        return;
    }
    if (strcmp(verb, "parallel") == 0) {
        const HcApi *api = product(args[0]);
        uint32_t threads = (uint32_t)num(args[1]);
        if (!api || threads == 0 || threads > 64) {
            puts("err parallel");
            return;
        }
        static Worker workers[64];
        pthread_t ids[64];
        for (uint32_t t = 0; t < threads; t++) {
            workers[t] = (Worker){api, t, (uint32_t)num(args[2]), (uint32_t)num(args[3]),
                                  (uint32_t)num(args[4]), (uint32_t)num(args[5]), NULL, {0}, 0};
            if (pthread_create(&ids[t], NULL, work, &workers[t]) != 0) {
                puts("err pthread_create");
                exit(3);
            }
        }
        for (uint32_t t = 0; t < threads; t++) pthread_join(ids[t], NULL);
        char *at = out;
        for (uint32_t t = 0; t < threads; t++) {
            if (workers[t].error) {
                printf("err thread %" PRIu32 ": %s\n", t, workers[t].error);
                return;
            }
            hex(at, workers[t].snap, workers[t].snap_len);
            at += strlen(at);
            *at++ = ' ';
        }
        at[-1] = 0;
        puts(out);
        return;
    }

    Slot *s = slot(args[0], &why);
    if (!s) {
        printf("err %s\n", why);
        return;
    }
    const HcApi *api = s->api;
    const HcControl *c = s->control;
    if (strcmp(verb, "destroy") == 0) {
        api->destroy(s->inst);
        memset(s, 0, sizeof *s);
        puts("ok");
    } else if (strcmp(verb, "begin") == 0) {
        printf("%" PRIu32 "\n", api->begin(s->inst, (uint32_t)num(args[1]), (uint32_t)num(args[2]),
                                           num(args[3]), num(args[4]), num(args[5]), num(args[6])));
    } else if (strcmp(verb, "write") == 0) {
        static uint8_t input[LINE / 2];
        long n = unhex(args[1], input, sizeof input);
        if (n < 0) {
            puts("err hex");
        } else if (c->phase != 1 || c->input_length != (uint64_t)n) {
            printf("err staged span is %" PRIu32 " bytes in phase %" PRIu32 ", not %ld\n",
                   c->input_length, c->phase, n);
        } else if (!inside(api, c->input_offset, c->input_length)) {
            puts("err input span outside the arena");
        } else {
            memcpy(s->mem + c->input_offset, input, (size_t)n);
            puts("ok");
        }
    } else if (strcmp(verb, "run") == 0) {
        printf("%" PRIu32 "\n", api->run(s->inst));
    } else if (strcmp(verb, "release") == 0) {
        printf("%" PRIu32 "\n", api->release(s->inst));
    } else if (strcmp(verb, "close") == 0) {
        printf("%" PRIu32 "\n", api->close(s->inst));
    } else if (strcmp(verb, "detail") == 0) {
        printf("%" PRIu32 "\n", api->detail(s->inst, (uint32_t)num(args[1])));
    } else if (strcmp(verb, "ctl") == 0) {
        printf("%" PRIu32 " %" PRIu32 " %" PRIu32 " %" PRIu32 " %" PRIu32 " %" PRIu32 " %" PRIu32
               " %" PRIu32 " %" PRIu32 " %" PRIu32 "\n",
               c->version, c->phase, c->input_offset, c->input_length, c->result_offset,
               c->result_length, c->detail_tag, c->detail_site, c->held_low, c->held_high);
    } else if (strcmp(verb, "result") == 0 || strcmp(verb, "copy") == 0) {
        uint64_t len = c->result_length;
        if (!inside(api, c->result_offset, len)) {
            puts("err result span outside the arena");
        } else if (len > (LINE - 16) / 2) {
            puts("err result too long for this host");
        } else if (strcmp(verb, "copy") == 0 && len > num(args[1])) {
            /* A consumer's destination is too short: nothing is copied, the span stays live. */
            printf("short %" PRIu64 "\n", len);
        } else {
            static uint8_t dest[LINE / 2];
            memcpy(dest, s->mem + c->result_offset, len);
            hex(out, dest, len);
            puts(out);
        }
    } else if (strcmp(verb, "details") == 0) {
        char *at = out;
        uint32_t status, i = 0;
        while ((status = api->detail(s->inst, i)) == 0) {
            HcDetail d;
            if (c->result_length != sizeof d || !inside(api, c->result_offset, sizeof d)) {
                printf("err detail %" PRIu32 " span %" PRIu32 "+%" PRIu32 "\n", i,
                       c->result_offset, c->result_length);
                return;
            }
            memcpy(&d, s->mem + c->result_offset, sizeof d);
            if (d.kind != c->detail_tag || d.site != c->detail_site) {
                printf("err detail %" PRIu32 " row disagrees with the control record\n", i);
                return;
            }
            if (!inside(api, d.message_offset, d.message_bytes) || d.message_bytes > 4096) {
                printf("err detail %" PRIu32 " message span\n", i);
                return;
            }
            at += sprintf(at, "%" PRIu32 ":%" PRIu32 ":%" PRIu64 ":%" PRIu64 ":", d.kind, d.site,
                          d.a, d.b);
            hex(at, s->mem + d.message_offset, d.message_bytes);
            at += strlen(at);
            *at++ = ' ';
            if (++i > 64) {
                puts("err more than 64 details");
                return;
            }
        }
        sprintf(at, "end=%" PRIu32, status);
        puts(out);
    } else if (strcmp(verb, "mem") == 0) {
        printf("%" PRIuPTR " %" PRIu64 "\n", (uintptr_t)s->mem, api->memory_bytes);
    } else {
        puts("err verb");
    }
}

int main(void) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    while (fgets(line, sizeof line, stdin)) {
        command();
        fflush(stdout);
    }
    for (int n = 0; n < SLOTS; n++)
        if (slots[n].inst) slots[n].api->destroy(slots[n].inst);
    return 0;
}
