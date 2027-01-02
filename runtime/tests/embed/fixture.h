#ifndef EMBED_FIXTURE_H
#define EMBED_FIXTURE_H
#include <stdint.h>

enum { FRAME = 524288, PLACE_BYTES = 65536 };
enum image { ECHO, ARGS, DIRECTORIES };
void install_image(enum image image, uint8_t fingerprint[32]);
int run_archive(void *cfg, void *report, uint64_t place, int transport);
extern unsigned ordinary_calls;
extern unsigned launches, stops, opens, closes, send_attempts;
extern int refuse_launch, allocate_send;
extern uint64_t last_sequence, guest_bytes;
// The host's allocator refuses blocks of at least host_limit bytes and, when
// host_refuse_at is set, that one allocation counted from now.
extern _Atomic uint64_t host_blocks, host_limit, host_refuse_at;
void hold_send(void);
void await_send(void);
void release_send(void);
void assert_idle(void);
#endif
