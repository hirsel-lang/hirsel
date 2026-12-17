#ifndef HIRSEL_COMPUTE_V2_TYPES
#define HIRSEL_COMPUTE_V2_TYPES
#include <stdint.h>
typedef struct HcInstance HcInstance;
typedef struct {
    uint32_t version, phase, input_offset, input_length, result_offset, result_length;
    uint32_t detail_tag, detail_site, held_low, held_high;
} HcControl;
typedef struct {
    uint32_t kind, site;
    uint64_t a, b;
    uint32_t message_offset, message_bytes;
} HcDetail;

/* Serialize operations per instance. Only the staged input span is writable.
 * Consume result and diagnostic bytes before release. A status of 3 or 8
 * retires the instance. Destroy it without calling release. */
typedef struct {
    uint32_t abi, size;
    uint64_t memory_bytes;
    const uint8_t *descriptor;
    uint64_t descriptor_length;
    HcInstance *(*create)(void);
    void (*destroy)(HcInstance *);
    uint8_t *(*memory)(HcInstance *);
    const HcControl *(*control)(HcInstance *);
    uint32_t (*begin)(HcInstance *, uint32_t entry, uint32_t length,
                      uint64_t bytes, uint64_t steps, uint64_t lo, uint64_t hi);
    uint32_t (*run)(HcInstance *);
    uint32_t (*detail)(HcInstance *, uint32_t index);
    uint32_t (*release)(HcInstance *);
    uint32_t (*close)(HcInstance *);
} HcApi;
#endif

#undef HC_STACK_BYTES
#define HC_STACK_BYTES @STACK@
#undef HC_PRODUCT
#define HC_PRODUCT @SYMBOL@
#ifdef __cplusplus
extern "C" {
#endif
const HcApi *HC_PRODUCT(void);
#ifdef __cplusplus
}
#endif
#ifndef HIRSEL_COMPUTE_V2_DEFAULT
#define HIRSEL_COMPUTE_V2_DEFAULT
static inline const HcApi *hirsel_compute(void) { return HC_PRODUCT(); }
#endif
