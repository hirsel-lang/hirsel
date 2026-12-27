static volatile float image[96 * 96];
static volatile double sum;

unsigned run(unsigned n) {
    double total = 0;
    for (unsigned i = 0; i < n * n; ++i) {
        double x = 0, y = 0;
        double a = (i % n) * (3.0 / n) - 2.0;
        double b = (i / n) * (2.5 / n) - 1.25;
        unsigned k = 0;
        while (k < 48 && x*x + y*y < 4) {
            double next = x*x - y*y + a;
            y = 2*x*y + b;
            x = next;
            ++k;
        }
        float shade = __builtin_wasm_min_f32((float)(x*x+y*y), 4.0f);
        image[i] = shade * (float)k;
        total += __builtin_wasm_max_f64(x, y);
    }
    sum = total;
    return __builtin_bit_cast(unsigned, (float)total);
}
