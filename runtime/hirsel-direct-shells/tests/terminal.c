#define _GNU_SOURCE
#include <assert.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/ioctl.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word ptr, requested, available; } Allocation;
typedef struct {
    Word next, family, lock, reserved[4], closed, id, hand, kind, a, b, boot, length, pending, held;
} Cell;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern uint8_t hirsel_core_os_run_with_sources(Word *, Word, Word, Entry);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_provide_stdout(Word, Word, Word, Word);
extern Outcome hirsel_core_provide_stderr(Word, Word, Word, Word);
extern void hirsel_core_hostfile_drop(Word, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);

static const Word terminal = 1UL << 32;
static const Word sized = (1UL << 32) | (37UL << 16) | 101;
static int slave, channel[2];
static unsigned runs;

static void check(Word ctx, Word id, Word operand, uint8_t mode, Word value, Word error) {
    Outcome r = hirsel_core_host_io(ctx, 233, id, operand, mode, 7);
    assert(!r.status && !r.kind && !r.written && r.error == error && r.value == value);
}

static void provided(Word ctx, uint8_t mode, Word word) {
    Outcome r = (mode == 8 ? hirsel_core_provide_stdout : hirsel_core_provide_stderr)(ctx, 0, word, 7);
    assert(!r.status && !r.error && r.value && r.written);
    Cell *cell = (Cell *)r.value;
    assert(cell->id == r.value && cell->hand == r.written);
    check(ctx, r.value, 0, mode, word, 0);
    check(ctx, r.value, 0, 17 - mode, 0, 1);
    check(ctx, r.value, 1, mode, 0, 1);
    // The allocator currently gives the stream and serving hand the same number.
    cell->id = r.value + 1;
    check(ctx, r.written, 0, mode, 0, 1);
    check(ctx, cell->id, 0, mode, word, 0);
    cell->family = 2;
    check(ctx, cell->id, 0, mode, 0, 1);
    cell->family = 0x636f7265;
    assert(!cell->pending && !cell->held && !cell->closed);
    hirsel_core_hostfile_drop(ctx, r.written);
    assert(cell->closed && hirsel_core_limit_enter(ctx, 0).ptr);
    check(ctx, cell->id, 0, mode, word, 0);
    hirsel_core_limit_exit(ctx);
}

static void resize(unsigned short rows, unsigned short cols) {
    struct winsize size = {.ws_row = rows, .ws_col = cols};
    assert(!ioctl(slave, TIOCSWINSZ, &size));
}

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    for (uint8_t mode = 8; mode <= 9; mode++) {
        provided(ctx, mode, 0);
        provided(ctx, mode, sized);
        provided(ctx, mode, terminal);
        provided(ctx, mode, terminal | 101);
        check(ctx, UINTPTR_MAX, 0, mode, 0, 1);
        check(ctx, 0, 1, mode, 0, 1);
        int fd = mode - 7, saved = dup(fd);
        assert(saved >= 0 && dup2(channel[1], fd) == fd);
        check(ctx, 0, 0, mode, 0, 0);
        assert(dup2(slave, fd) == fd);
        resize(0, 0);
        check(ctx, 0, 0, mode, terminal, 0);
        resize(37, 101);
        check(ctx, 0, 0, mode, sized, 0);
        assert(dup2(saved, fd) == fd);
        close(saved);
    }
    check(ctx, 0, 0, 7, 0, 1);
    check(ctx, 0, 0, 10, 0, 1);
    runs++;
    return 0;
}

static uint8_t configured(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    check(ctx, 0, 0, 8, 0, 0);
    check(ctx, 0, 0, 9, sized, 0);
    runs++;
    return 0;
}

int main(void) {
    int master = posix_openpt(O_RDWR | O_NOCTTY);
    assert(master >= 0 && !grantpt(master) && !unlockpt(master));
    slave = open(ptsname(master), O_RDWR | O_NOCTTY);
    assert(slave >= 0 && !pipe(channel));
    Word input[40] = {1048576};
    assert(!hirsel_core_os_run(input, 0, exercise));
    Word params[][2] = {{4, 0}, {5, 0}};
    Word streams[40] = {1048576, [5] = (1UL << 4) | (1UL << 5),
        [6] = (Word)channel[1] | ((Word)slave << 32), [7] = (Word)params, [8] = 2};
    assert(!hirsel_core_os_run_with_sources(streams, 0, 0, configured));
    assert(runs == 2);
    close(channel[1]);
    char byte;
    assert(read(channel[0], &byte, 1) == 0);
    close(channel[0]);
    close(slave);
    close(master);
    puts("Provided and live Direct terminal queries passed");
    return 0;
}
