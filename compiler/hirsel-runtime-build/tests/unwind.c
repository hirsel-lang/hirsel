#include <stdint.h>
#include <stdio.h>
#include <unwind.h>

extern uint64_t hirsel_core_inner(void);
extern uint64_t hirsel_core_middle(void);
extern uint64_t hirsel_core_outer(void);

static _Unwind_Reason_Code visit(struct _Unwind_Context *ctx, void *arg) {
    const uintptr_t expected[] = {(uintptr_t)hirsel_core_inner,
                                  (uintptr_t)hirsel_core_middle,
                                  (uintptr_t)hirsel_core_outer};
    unsigned *seen = arg;
    uintptr_t pc = _Unwind_GetRegionStart(ctx);
    if (*seen < 3 && pc == expected[*seen])
        ++*seen;
    else if (*seen && *seen < 3)
        return _URC_FATAL_PHASE1_ERROR;
    return _URC_NO_REASON;
}

uint64_t trace(void) {
    unsigned seen = 0;
    return _Unwind_Backtrace(visit, &seen) == _URC_END_OF_STACK && seen == 3;
}

int main(void) {
    if (!hirsel_core_outer()) return 1;
    puts("_Unwind_Backtrace resolved inner -> middle -> outer, reached end of stack");
}
