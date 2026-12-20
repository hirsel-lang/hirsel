#include "tls_api.h"

typedef struct { Word ptr, requested, available; } Allocation;
typedef struct { Word sender, receiver, available; uint8_t status; } Channel;
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Channel hirsel_core_channel_new(Word, Word, Value, Word);
extern uint8_t hirsel_core_try_send(Word, Word *);
extern uint8_t hirsel_core_try_receive(Word, Word *);
extern void hirsel_core_sender_drop(Word);
extern uint8_t hirsel_core_receiver_drop(Word, Word);

static Word call(Word ctx, uint8_t mode, Word *args) {
    Outcome r = hirsel_core_host_io(ctx, 239, 0, args, mode, 7);
    assert(!r.error && !r.written && !r.status && !r.kind);
    return r.value;
}

static void denied(Word ctx, Word handle, uint8_t mode, Word *args) {
    Outcome r = hirsel_core_host_io(ctx, 239, handle, args, mode, 7);
    assert(r.error == 1 && !r.value && !r.written && !r.status && !r.kind);
}

static void room(Word ctx, Word n) {
    Allocation a = hirsel_core_limit_enter(ctx, n + 1);
    assert(!a.ptr && a.requested == n + 1 && a.available == n);
}

static void resource(Word ctx) {
    Word args[] = {16, 64, 24, 64};
    assert(hirsel_core_limit_enter(ctx, 119).ptr);
    Outcome r = hirsel_core_host_io(ctx, 239, 0, args, 0, 7);
    assert(r.error == 2 && r.value == 120 && r.written == 119 && !r.status && !r.kind);
    room(ctx, 119);
    hirsel_core_limit_exit(ctx);

    assert(hirsel_core_limit_enter(ctx, 128).ptr);
    Word p = call(ctx, 0, args);
    assert(p && !(p & 63));
    memset((void *)p, 42, 16);
    room(ctx, 8);
    assert(!call(ctx, 2, &p));
    room(ctx, 64);
    assert(((uint8_t *)p)[15] == 42);
    assert(!call(ctx, 3, &p));
    room(ctx, 72);
    assert(!call(ctx, 1, (Word[]){p, 24}));
    room(ctx, 128);

    // Freeing before finalization must also refund the unused grant.
    p = call(ctx, 0, args);
    assert(!call(ctx, 1, (Word[]){p, 24}));
    room(ctx, 128);
    hirsel_core_limit_exit(ctx);
}

static void sender(Word ctx) {
    Channel c = hirsel_core_channel_new(ctx, 1, (Value){8, 8, 8, 0}, 7);
    assert(!c.status && c.sender && c.receiver);
    Word copy = call(ctx, 4, &c.sender), sent = 99, received = 0;
    assert(copy == c.sender);
    hirsel_core_sender_drop(c.sender);
    assert(hirsel_core_try_receive(c.receiver, &received) == 1);
    assert(!hirsel_core_try_send(copy, &sent));
    assert(!hirsel_core_try_receive(c.receiver, &received) && received == sent);
    hirsel_core_sender_drop(copy);
    assert(hirsel_core_try_receive(c.receiver, &received) == 2);
    assert(!hirsel_core_receiver_drop(ctx, c.receiver));
}

static unsigned runs;
static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    Word args[] = {16, 8, 24, 64};
    denied(ctx, 1, 0, args);
    denied(ctx, 0, 5, args);
    denied(ctx, 0, 0, (Word[]){16, 3, 24, 64});
    for (unsigned mode = 0; mode <= 4; mode++) {
        denied(ctx, 0, mode, NULL);
        if (mode) denied(ctx, 0, mode, (Word[]){0});
    }
    resource(ctx);
    sender(ctx);
    runs++;
    return 0;
}

int main(void) {
    Word input[40] = {65536, [5]=512};
    assert(!hirsel_core_os_run(input, 0, exercise) && runs == 1);
    puts("Direct resource admission, finalizer grants, refunds, sender ownership and refusals passed");
    return 0;
}
