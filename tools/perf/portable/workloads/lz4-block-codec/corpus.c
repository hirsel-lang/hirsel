#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { SIZE = 8 * 1024 * 1024 };
static uint8_t raw[SIZE + 1024];
static uint64_t state = 0x4c5a3431;

static uint64_t draw(void) {
    uint64_t z = (state += UINT64_C(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
    return z ^ (z >> 31);
}

static void save(const char *name) {
    FILE *f = fopen(name, "wb");
    if (!f || fwrite(raw, 1, SIZE, f) != SIZE || fclose(f)) exit(1);
}

static const char *noun(void) {
    static const char *names[] = {
        "client", "worker", "key", "header", "trace", "packet", "node", "output",
        "codec", "file", "offset", "cache", "event", "session", "token", "state",
        "task", "table", "pool", "stream", "user", "input", "reply", "frame",
        "buffer", "request", "route", "item", "record", "object", "page", "queue"
    };
    return names[draw() % 32];
}

int main(void) {
    for (unsigned i = 0, at = 0; at < SIZE; ++i) {
        const char *service = noun();
        const char *resource = noun();
        unsigned worker = draw() % 32;
        unsigned user = draw() % 200000;
        unsigned latency = draw() % 600;
        unsigned bytes = draw() % 65536;
        unsigned status = draw() % 10 == 0 ? 404 : 200;
        unsigned trace = draw();
        at += sprintf((char *)raw + at,
            "{\"ts\":%u,\"level\":\"%s\",\"service\":\"%s\",\"host\":\"web-%02u\","
            "\"method\":\"GET\",\"path\":\"/v1/%s/%u\",\"status\":%u,\"bytes\":%u,"
            "\"elapsed_ms\":%u,\"trace\":\"%08x\"}\n",
            1700000000 + i / 8, status == 200 ? "info" : "warn", service, worker,
            resource, user, status, bytes, latency, trace);
    }
    save("logs.raw");
    for (unsigned i = 0, at = 0; at < SIZE; ++i) {
        const char *a = noun();
        const char *b = noun();
        at += sprintf((char *)raw + at, "fn %s_%u(%s: u64, limit: u64) -> u64 {\n", a, i, b);
        unsigned lines = 2 + draw() % 8;
        for (unsigned j = 0; j < lines; ++j) {
            const char *x = noun();
            const char *y = noun();
            unsigned k = draw() % 256;
            switch (draw() % 4) {
                case 0: at += sprintf((char *)raw + at, "    if %s > %u { return %s }\n", b, k, b); break;
                case 1: at += sprintf((char *)raw + at, "    let %s = %s.%s(%s, limit)\n", x, a, y, b); break;
                case 2: at += sprintf((char *)raw + at, "    %s.set(mut %s, %s + %u)\n", x, y, b, k); break;
                default: at += sprintf((char *)raw + at, "    // Keep the %s for the next %s.\n", x, y);
            }
        }
        at += sprintf((char *)raw + at, "    order.min(%s, limit)\n}\n\n", b);
    }
    save("source.raw");
    for (unsigned at = 0; at < SIZE;) {
        unsigned run = 1 + draw() % 7;
        unsigned value = draw() % (1u << (8 + 4 * (at / 65536 % 5)));
        for (unsigned j = 0; j < run; ++j)
            for (unsigned k = 0; k < 4; ++k) raw[at++] = value >> (k * 8);
    }
    save("columns.raw");
    for (unsigned at = 0; at < SIZE;) {
        uint64_t v = draw();
        for (unsigned k = 0; k < 8; ++k) raw[at++] = v >> (k * 8);
    }
    save("noise.raw");
}
