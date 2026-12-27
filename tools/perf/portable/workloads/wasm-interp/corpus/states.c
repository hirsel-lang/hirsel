unsigned run(unsigned n) {
    unsigned x = 17;
    for (unsigned i = 0; i < n; ++i) {
        switch (((x ^ i) * 2654435761u) >> 28) {
        case 0: x += 17; break;
        case 1: x ^= x << 13; break;
        case 2: x *= 31; break;
        case 3: x -= i; break;
        case 4: x ^= 0xfeed; break;
        case 5: x = __builtin_rotateleft32(x, 11); break;
        case 6: x += i * 7; break;
        case 7: x = x * x + 1; break;
        case 8: x ^= x >> 5; break;
        case 9: x = ~x + i; break;
        case 10: x += x >> 13; break;
        case 11: x -= i ^ 37; break;
        case 12: x = __builtin_bswap32(x); break;
        case 13: x = x * 33 - i; break;
        case 14: x = i ^ (x + 53); break;
        default: x = x * 3 + 97;
        }
    }
    return x;
}
