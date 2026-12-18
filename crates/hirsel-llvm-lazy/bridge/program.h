#pragma once
#include "builder.h"
#include "core_passes.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct { uint8_t *data; size_t len; uint8_t failed; } HirselLlvmOutput;
typedef struct { const uint8_t *data; size_t len; LLVMModuleRef module; } HirselLlvmUnit;
typedef int (*HirselLlvmReuse)(void *, const char *, size_t, const char *, size_t, const uint8_t *, size_t);
typedef void (*HirselLlvmDeliver)(void *, const uint8_t *, size_t);
typedef int (*HirselLlvmFindTail)(void *, const char *, size_t, const uint8_t *, size_t, const uint8_t **, size_t *);
typedef void (*HirselLlvmKeepTail)(void *, const char *, size_t, const uint8_t *, size_t, const uint8_t *, size_t,
                                   const uint8_t *, size_t);
typedef void (*HirselLlvmCode)(void *, const char *, size_t, int, const uint8_t *, size_t);

const HirselLlvmBuilderApi *hirsel_llvm_builder_v2(void);
void hirsel_llvm_output_free_v1(uint8_t *data);
void hirsel_llvm_program_v16(const HirselLlvmUnit *units, size_t count,
                          const char *const *exports, size_t export_count,
                          uint8_t profile, uint8_t verify, uint64_t frame_limit, const char *triple, const char *cpu,
                          const char *features, unsigned jobs, const char *spool_directory,
                          HirselLlvmFindTail find, HirselLlvmKeepTail keep,
                          HirselLlvmReuse reuse, HirselLlvmDeliver deliver,
                          HirselLlvmCounterRangeReport report, HirselLlvmSourceRemark source, void *receiver,
                          const uint8_t *lent, size_t lent_len, size_t lend_limit, const char *own,
                          HirselLlvmDeliver lend, HirselLlvmCode code, HirselLlvmOutput *out);

#ifdef __cplusplus
}
#endif
