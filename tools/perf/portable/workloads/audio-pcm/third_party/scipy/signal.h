/* C specialization of scipy.signal 1.14.1 _apply_impl and _sosfilt_float.
 * Copyright Motorola and the SciPy developers. See LICENSE. */
static void upfirdn(const double *restrict x, int n, const double *restrict phases,
                    int width, int up, int down, int delay, double *restrict out, int count) {
    int pos = delay / up, t = delay % up;
    int advance = down / up, step = down % up;
    for (int i = 0; i < count; ++i) {
        int first = pos - width + 1;
        const double *h = phases + t * width;
        int skip = first < 0 ? -first : 0;
        int stop = pos < n ? width : n - first;
        double y = 0;
        #pragma omp simd reduction(+:y)
        for (int j = skip; j < stop; ++j)
            y += x[first + j] * h[j];
        if (!isfinite(y)) abort();
        out[i] = y;
        t += step;
        pos += advance;
        if (t >= up) { t -= up; pos++; }
    }
}

static void sosfilt(const double *restrict x, double *restrict out, int n, const double *sos) {
    double z1 = 0, z2 = 0;
    for (int i = 0; i < n; ++i) {
        double y = sos[0] * x[i] + z1;
        z1 = sos[1] * x[i] - sos[4] * y + z2;
        z2 = sos[2] * x[i] - sos[5] * y;
        out[i] = y;
    }
    if (!isfinite(z1) || !isfinite(z2)) abort();
}
