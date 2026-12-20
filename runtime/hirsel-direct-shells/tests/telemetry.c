#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern bool hirsel_core_observers_install(const void *);

static unsigned calls;
static const Word large = UINT64_C(0x100000005);
static const uint8_t event[] = {7, 0, 9};
static uint8_t output[5];

static void emit(uint32_t name, Word data, Word len, Word time) {
    assert(calls++ == 0 && name == UINT32_MAX && time);
    assert(data == (Word)event && len == sizeof event);
}

static void open_span(Word span, Word time) {
    assert(calls++ == 1 && span == 0 && time);
}

static void close_span(Word span, uint32_t name, Word data, Word len, Word time) {
    assert(calls++ == 2 && span == large && name == 13 && time);
    assert(data == (Word)(event + 1) && len == 2);
}

static void add(uint32_t cell, Word n) {
    assert(calls++ == 3 && cell == 31 && n == large);
}

static Word drain(Word region, Word at, Word data, Word cap) {
    assert(calls++ == 4 && region == large && at == 17);
    assert(data == (Word)output && cap == sizeof output);
    memcpy((void *)data, event, sizeof event);
    return sizeof event;
}

static Word cell(Word region, Word at, Word id) {
    assert(calls++ == 5 && region == 77 && at == 4 && id == large);
    return large + 1;
}

static Word invoke(uint8_t mode, Word handle, const Word *args, Word error) {
    Outcome r = hirsel_core_host_io(0, 235, handle, (Word)args, mode, 11);
    assert(!r.status && !r.kind && !r.written && r.error == error);
    if (error) assert(!r.value);
    return r.value;
}

int main(void) {
    static const Word sink[10] = {(Word)emit, (Word)open_span, (Word)close_span,
                                 (Word)add, (Word)drain, (Word)cell};
    Word args[][4] = {
        {UINT32_MAX, (Word)event, sizeof event},
        {0},
        {large, 13, (Word)(event + 1), 2},
        {31, large},
        {large, 17, (Word)output, sizeof output},
        {77, 4, large},
    };
    for (uint8_t mode = 0; mode < 6; ++mode) assert(!invoke(mode, 0, args[mode], 0));
    assert(invoke(5, 0, (Word[]){UINT64_MAX, 0, 1}, 0));
    assert(hirsel_core_observers_install(sink));
    for (uint8_t mode = 0; mode < 6; ++mode) {
        invoke(mode, 1, args[mode], 1);
        invoke(mode, 0, NULL, 1);
    }
    invoke(6, 0, args[0], 1);
    invoke(255, 0, args[0], 1);
    invoke(0, 0, (Word[]){large, (Word)event, 1}, 1);
    invoke(2, 0, (Word[]){1, large, (Word)event, 1}, 1);
    invoke(3, 0, (Word[]){large, 1}, 1);
    invoke(0, 0, (Word[]){1, 0, 1}, 1);
    invoke(2, 0, (Word[]){1, 1, 0, 1}, 1);
    invoke(4, 0, (Word[]){1, 1, 0, 1}, 1);
    assert(!invoke(4, 0, (Word[]){1, 1, 0, 0}, 0));
    assert(!calls && !output[0]);
    for (uint8_t mode = 0; mode < 4; ++mode) assert(!invoke(mode, 0, args[mode], 0));
    assert(invoke(4, 0, args[4], 0) == sizeof event && !memcmp(output, event, sizeof event));
    assert(invoke(5, 0, args[5], 0) == large + 1 && calls == 6);
    puts("Direct telemetry: six observer operations, absent sink, clock and refusals passed");
}
