unsigned run(unsigned n) {
    if (n < 2) return n;
    unsigned a = run(n - 1);
    return a + run(n - 2);
}
