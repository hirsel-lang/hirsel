// Compile the unmodified public pow here so the untimed oracle can also call
// its internal two-part logarithm. The measured loops live in a separate TU.
#include "pow.c"

#if !HAVE_FAST_FMA || EXP_TABLE_BITS != 7 || EXP_POLY_ORDER != 5
#error Expected the scalar Arm FMA and 128-cell exponential tables
#endif

double shared_log(double x, int base_two)
{
    double lo;
    double hi = log_inline(asuint64(x), &lo);
    if (!base_two)
        return hi;
    const double factor = 0x1.71547652b82fep0;
    return fma(hi, factor, hi * 0x1.777d0ffda0d24p-56 + lo * factor);
}

// Base-two reduction with Arm's exp coefficients, distinct from arm exp2_poly.
double shared_exp2(double x)
{
    int64_t k = (int64_t)nearbyint(x * 128);
    double r = (x - k / 128.0) * 0x1.62e42fefa39efp-1;
    const double *a = __exp_data.poly;
    const uint64_t *cell = __exp_data.tab + 2 * ((uint64_t)k & 127);
    double scale = asdouble(cell[1] + ((uint64_t)k << 45));
    double r2 = r * r;
    double correction = asdouble(cell[0]) + r + r2 * (a[0] + r * a[1])
                        + r2 * r2 * (a[2] + r * a[3]);
    return scale + scale * correction;
}
