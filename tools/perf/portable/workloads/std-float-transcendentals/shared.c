// Compile Arm's unmodified pow separately from the timed loops. Near one,
// Hirsel uses its split table to keep ln within 0.501 ulp.
#include "pow.c"

#if !HAVE_FAST_FMA || EXP_TABLE_BITS != 7 || EXP_POLY_ORDER != 5 || EXP2_POLY_ORDER != 5 || \
    LOG_TABLE_BITS != 7 || LOG_POLY_ORDER != 6 || LOG2_TABLE_BITS != 6 || LOG2_POLY_ORDER != 7
#error Expected the scalar Arm FMA and matching exp2, log and log2 tables
#endif

double shared_log(double x, int base_two)
{
    if (base_two)
        return log2(x);
    if (x >= 0.125 && x < 8.0) {
        double lo;
        return log_inline(asuint64(x), &lo);
    }
    return log(x);
}

double shared_exp2(double x)
{
    return exp2(x);
}
