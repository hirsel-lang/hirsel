#include "hirsel_compute.h"

// A single stateless call. Each request owns its instance, including on traps.
uint32_t hirsel_distribution_query(const uint8_t *input, uint32_t length,
                                   uint8_t *result, uint32_t capacity) {
    const HcApi *api = hirsel_compute();
    if (api->abi != 2 || api->size < sizeof(HcApi)) return 0;
    HcInstance *instance = api->create();
    if (!instance) return 0;
    uint32_t written = 0;
    const HcControl *control = api->control(instance);
    uint8_t *memory = api->memory(instance);
    if (api->begin(instance, 0, length, UINT64_MAX, UINT64_MAX, 0, 0) == 0 &&
        control->phase == 1 && control->input_length == length &&
        (uint64_t)control->input_offset + length <= api->memory_bytes) {
        __builtin_memcpy(memory + control->input_offset, input, length);
        if (api->run(instance) == 0 && control->phase == 2 &&
            control->result_length <= capacity &&
            (uint64_t)control->result_offset + control->result_length <= api->memory_bytes) {
            written = control->result_length;
            __builtin_memcpy(result, memory + control->result_offset, written);
        }
    }
    api->destroy(instance);
    return written;
}
