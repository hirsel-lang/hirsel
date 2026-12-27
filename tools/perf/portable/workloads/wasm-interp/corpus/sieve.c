static unsigned char composite[49152];

unsigned run(unsigned n) {
    unsigned primes = 0;
    for (unsigned i = 2; i < n; ++i) {
        if (composite[i]) continue;
        ++primes;
        if (i * i < n)
            for (unsigned j = i * i; j < n; j += i) composite[j] = 1;
    }
    return primes;
}
