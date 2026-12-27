static unsigned table[256];

unsigned run(unsigned n) {
    for (unsigned i = 0; i < 256; ++i) {
        unsigned r = i;
        for (int j = 0; j < 8; ++j) r = (r >> 1) ^ ((0 - (r & 1)) & 0xedb88320);
        table[i] = r;
    }
    unsigned crc = ~0u;
    for (unsigned i = 0; i < n; ++i)
        crc = table[(crc ^ i) & 255] ^ (crc >> 8);
    return ~crc;
}
