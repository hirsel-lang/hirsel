#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <fstream>
#include <limits>
#include <string>
#include <time.h>
#include <unistd.h>
#include <vector>

#include "Ap4.h"
#include "Ap4Atom.h"
#include "Ap4AtomFactory.h"
#include "Ap4AtomSampleTable.h"
#include "Ap4ByteStream.h"
#include "Ap4Co64Atom.h"
#include "Ap4ContainerAtom.h"
#include "Ap4CttsAtom.h"
#include "Ap4File.h"
#include "Ap4FtypAtom.h"
#include "Ap4HdlrAtom.h"
#include "Ap4MdhdAtom.h"
#include "Ap4MehdAtom.h"
#include "Ap4MfhdAtom.h"
#include "Ap4MoovAtom.h"
#include "Ap4Movie.h"
#include "Ap4MovieFragment.h"
#include "Ap4MvhdAtom.h"
#include "Ap4Sample.h"
#include "Ap4SampleDescription.h"
#include "Ap4SegmentBuilder.h"
#include "Ap4SidxAtom.h"
#include "Ap4StcoAtom.h"
#include "Ap4StscAtom.h"
#include "Ap4StsdAtom.h"
#include "Ap4StssAtom.h"
#include "Ap4StszAtom.h"
#include "Ap4SttsAtom.h"
#include "Ap4SyntheticSampleTable.h"
#include "Ap4TfdtAtom.h"
#include "Ap4TfhdAtom.h"
#include "Ap4TkhdAtom.h"
#include "Ap4Track.h"
#include "Ap4TrakAtom.h"
#include "Ap4TrexAtom.h"
#include "Ap4TrunAtom.h"

namespace {

constexpr uint64_t CORPUS_SEED = 0x4d503431ULL;
constexpr uint64_t VOD_STANDARD = 20;
constexpr uint64_t VOD_FASTSTART = 20;
constexpr uint64_t VOD_TOTAL = VOD_STANDARD + VOD_FASTSTART; // clips 0..39
constexpr uint64_t FMP4_START = VOD_TOTAL;                   // clips 40..63
constexpr uint64_t FMP4_COUNT = 24;
constexpr uint64_t VALID_TOTAL = VOD_TOTAL + FMP4_COUNT;     // 64 clips
constexpr uint64_t BAD_VOD_COUNT = 64;                       // bad 0..63
constexpr uint64_t BAD_FMP4_COUNT = 64;                      // bad 64..127
constexpr uint64_t BAD_TOTAL = BAD_VOD_COUNT + BAD_FMP4_COUNT;
constexpr uint64_t MUX_CLIPS = 24;
constexpr uint64_t TOP_BOX_LIMIT = 2048;
constexpr uint64_t MAX_CONTAINER_DEPTH = 16;

constexpr uint32_t BOX_FTYP = 0x66747970U;
constexpr uint32_t BOX_MOOV = 0x6d6f6f76U;
constexpr uint32_t BOX_MVHD = 0x6d766864U;
constexpr uint32_t BOX_TRAK = 0x7472616bU;
constexpr uint32_t BOX_TKHD = 0x746b6864U;
constexpr uint32_t BOX_EDTS = 0x65647473U;
constexpr uint32_t BOX_ELST = 0x656c7374U;
constexpr uint32_t BOX_MDIA = 0x6d646961U;
constexpr uint32_t BOX_MDHD = 0x6d646864U;
constexpr uint32_t BOX_HDLR = 0x68646c72U;
constexpr uint32_t BOX_MINF = 0x6d696e66U;
constexpr uint32_t BOX_VMHD = 0x766d6864U;
constexpr uint32_t BOX_SMHD = 0x736d6864U;
constexpr uint32_t BOX_DINF = 0x64696e66U;
constexpr uint32_t BOX_DREF = 0x64726566U;
constexpr uint32_t BOX_URL  = 0x75726c20U;
constexpr uint32_t BOX_STBL = 0x7374626cU;
constexpr uint32_t BOX_STSD = 0x73747364U;
constexpr uint32_t BOX_STTS = 0x73747473U;
constexpr uint32_t BOX_CTTS = 0x63747473U;
constexpr uint32_t BOX_STSS = 0x73747373U;
constexpr uint32_t BOX_STSC = 0x73747363U;
constexpr uint32_t BOX_STSZ = 0x7374737aU;
constexpr uint32_t BOX_STCO = 0x7374636fU;
constexpr uint32_t BOX_CO64 = 0x636f3634U;
constexpr uint32_t BOX_MVEX = 0x6d766578U;
constexpr uint32_t BOX_TREX = 0x74726578U;
constexpr uint32_t BOX_SIDX = 0x73696478U;
constexpr uint32_t BOX_MOOF = 0x6d6f6f66U;
constexpr uint32_t BOX_MFHD = 0x6d666864U;
constexpr uint32_t BOX_TRAF = 0x74726166U;
constexpr uint32_t BOX_TFHD = 0x74666864U;
constexpr uint32_t BOX_TFDT = 0x74666474U;
constexpr uint32_t BOX_TRUN = 0x7472756eU;
constexpr uint32_t BOX_MDAT = 0x6d646174U;
constexpr uint32_t BOX_FREE = 0x66726565U;
constexpr uint32_t BOX_UDTA = 0x75647461U;
constexpr uint32_t BOX_UUID = 0x75756964U;
constexpr uint32_t BOX_AVC1 = 0x61766331U;
constexpr uint32_t BOX_AVCC = 0x61766343U;
constexpr uint32_t BOX_AV01 = 0x61763031U;
constexpr uint32_t BOX_AV1C = 0x61763143U;
constexpr uint32_t BOX_MP4A = 0x6d703461U;
constexpr uint32_t BOX_ESDS = 0x65736473U;
constexpr uint32_t BOX_OPUS = 0x4f707573U;
constexpr uint32_t BOX_DOPS = 0x644f7073U;
constexpr uint32_t BOX_COLR = 0x636f6c72U;
constexpr uint32_t BOX_CLLI = 0x636c6c69U;
constexpr uint32_t BOX_MDCV = 0x6d646376U;
constexpr uint32_t HANDLER_VIDE = 0x76696465U;
constexpr uint32_t HANDLER_SOUN = 0x736f756eU;

struct SplitMix64 {
    uint64_t state;
    explicit SplitMix64(uint64_t s) : state(s) {}
    uint64_t next() {
        uint64_t z = (state += 0x9e3779b97f4a7c15ULL);
        z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
        z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
        return z ^ (z >> 31);
    }
    uint64_t range(uint64_t lo, uint64_t hi) {
        return lo + (next() % (hi - lo + 1));
    }
};

// IEEE CRC32 matching Hirsel std.crc32.update
struct Crc32 {
    uint32_t table[256];
    Crc32() {
        for (uint32_t i = 0; i < 256; ++i) {
            uint32_t c = i;
            for (int k = 0; k < 8; ++k) {
                c = (c & 1) ? (0xedb88320U ^ (c >> 1)) : (c >> 1);
            }
            table[i] = c;
        }
    }
    uint32_t update(uint32_t crc, const uint8_t* data, size_t len) const {
        uint32_t c = ~crc;
        for (size_t i = 0; i < len; ++i) {
            c = table[(c ^ data[i]) & 0xffU] ^ (c >> 8);
        }
        return ~c;
    }
};

const Crc32 CRC32;

inline void put_u64_le(uint8_t* dst, uint64_t v) {
    for (int i = 0; i < 8; ++i) dst[i] = static_cast<uint8_t>((v >> (8 * i)) & 0xffU);
}

inline uint32_t crc_u64(uint32_t crc, uint64_t v) {
    uint8_t b[8];
    put_u64_le(b, v);
    return CRC32.update(crc, b, 8);
}

// Standalone SHA-256 matching Hirsel std.sha256
class Sha256 {
public:
    Sha256() { reset(); }
    void reset() {
        h_[0] = 0x6a09e667U; h_[1] = 0xbb67ae85U;
        h_[2] = 0x3c6ef372U; h_[3] = 0xa54ff53aU;
        h_[4] = 0x510e527fU; h_[5] = 0x9b05688cU;
        h_[6] = 0x1f83d9abU; h_[7] = 0x5be0cd19U;
        total_ = 0;
        buf_len_ = 0;
    }
    void add(const uint8_t* data, size_t len) {
        total_ += len;
        size_t i = 0;
        if (buf_len_ > 0) {
            size_t take = std::min(len, size_t(64 - buf_len_));
            std::memcpy(buf_ + buf_len_, data, take);
            buf_len_ += take;
            i += take;
            if (buf_len_ == 64) {
                compress(buf_);
                buf_len_ = 0;
            }
        }
        while (i + 64 <= len) {
            compress(data + i);
            i += 64;
        }
        if (i < len) {
            buf_len_ = len - i;
            std::memcpy(buf_, data + i, buf_len_);
        }
    }
    void add_byte(uint8_t b) { add(&b, 1); }
    void add_u64_le(uint64_t v) {
        uint8_t b[8];
        put_u64_le(b, v);
        add(b, 8);
    }
    std::string hex() {
        uint64_t bits = total_ * 8;
        uint8_t pad = 0x80;
        add(&pad, 1);
        uint8_t zero = 0;
        while (buf_len_ != 56) add(&zero, 1);
        uint8_t len_be[8];
        for (int i = 0; i < 8; ++i) len_be[i] = static_cast<uint8_t>((bits >> (56 - 8 * i)) & 0xffU);
        add(len_be, 8);
        static const char* kHex = "0123456789abcdef";
        std::string out(64, '0');
        for (int i = 0; i < 8; ++i) {
            for (int j = 0; j < 8; ++j) {
                out[i * 8 + j] = kHex[(h_[i] >> (28 - 4 * j)) & 0xfU];
            }
        }
        return out;
    }

private:
    static inline uint32_t rotr(uint32_t x, uint32_t n) { return (x >> n) | (x << (32 - n)); }
    void compress(const uint8_t blk[64]) {
        static const uint32_t K[64] = {
            0x428a2f98U,0x71374491U,0xb5c0fbcfU,0xe9b5dba5U,0x3956c25bU,0x59f111f1U,0x923f82a4U,0xab1c5ed5U,
            0xd807aa98U,0x12835b01U,0x243185beU,0x550c7dc3U,0x72be5d74U,0x80deb1feU,0x9bdc06a7U,0xc19bf174U,
            0xe49b69c1U,0xefbe4786U,0x0fc19dc6U,0x240ca1ccU,0x2de92c6fU,0x4a7484aaU,0x5cb0a9dcU,0x76f988daU,
            0x983e5152U,0xa831c66dU,0xb00327c8U,0xbf597fc7U,0xc6e00bf3U,0xd5a79147U,0x06ca6351U,0x14292967U,
            0x27b70a85U,0x2e1b2138U,0x4d2c6dfcU,0x53380d13U,0x650a7354U,0x766a0abbU,0x81c2c92eU,0x92722c85U,
            0xa2bfe8a1U,0xa81a664bU,0xc24b8b70U,0xc76c51a3U,0xd192e819U,0xd6990624U,0xf40e3585U,0x106aa070U,
            0x19a4c116U,0x1e376c08U,0x2748774cU,0x34b0bcb5U,0x391c0cb3U,0x4ed8aa4aU,0x5b9cca4fU,0x682e6ff3U,
            0x748f82eeU,0x78a5636fU,0x84c87814U,0x8cc70208U,0x90befffaU,0xa4506cebU,0xbef9a3f7U,0xc67178f2U
        };
        uint32_t w[64];
        for (int i = 0; i < 16; ++i) {
            w[i] = (uint32_t(blk[4 * i]) << 24) | (uint32_t(blk[4 * i + 1]) << 16) |
                   (uint32_t(blk[4 * i + 2]) << 8) | uint32_t(blk[4 * i + 3]);
        }
        for (int i = 16; i < 64; ++i) {
            uint32_t s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >> 3);
            uint32_t s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16] + s0 + w[i - 7] + s1;
        }
        uint32_t a = h_[0], b = h_[1], c = h_[2], d = h_[3];
        uint32_t e = h_[4], f = h_[5], g = h_[6], h = h_[7];
        for (int i = 0; i < 64; ++i) {
            uint32_t S1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
            uint32_t ch = (e & f) ^ ((~e) & g);
            uint32_t t1 = h + S1 + ch + K[i] + w[i];
            uint32_t S0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
            uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
            uint32_t t2 = S0 + maj;
            h = g; g = f; f = e; e = d + t1;
            d = c; c = b; b = a; a = t1 + t2;
        }
        h_[0] += a; h_[1] += b; h_[2] += c; h_[3] += d;
        h_[4] += e; h_[5] += f; h_[6] += g; h_[7] += h;
    }
    uint32_t h_[8];
    uint64_t total_;
    uint8_t buf_[64];
    size_t buf_len_;
};

inline uint64_t mono_ns() {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return uint64_t(ts.tv_sec) * 1000000000ULL + uint64_t(ts.tv_nsec);
}

void perf_ctl(const std::string& ctl_dir, const char* cmd) {
    if (ctl_dir.empty()) return;
    std::string ctl_path = ctl_dir + "/perf.ctl";
    std::string ack_path = ctl_dir + "/perf.ack";
    if (access(ctl_path.c_str(), F_OK) != 0) return;
    int wfd = open(ctl_path.c_str(), O_WRONLY);
    if (wfd < 0) { std::perror("open perf.ctl"); std::exit(1); }
    size_t n = std::strlen(cmd);
    if (write(wfd, cmd, n) != ssize_t(n)) { std::perror("write perf.ctl"); std::exit(1); }
    close(wfd);
    int rfd = open(ack_path.c_str(), O_RDONLY);
    if (rfd < 0) { std::perror("open perf.ack"); std::exit(1); }
    char ack[5] = {};
    size_t got = 0;
    while (got < 5) {
        ssize_t r = read(rfd, ack + got, 5 - got);
        if (r <= 0) { std::fprintf(stderr, "perf.ack closed\n"); std::exit(1); }
        got += size_t(r);
    }
    close(rfd);
    if (std::memcmp(ack, "ack\n\0", 5) != 0) {
        std::fprintf(stderr, "perf did not acknowledge\n");
        std::exit(1);
    }
}

std::vector<uint8_t> read_file(const std::string& path) {
    std::ifstream in(path, std::ios::binary | std::ios::ate);
    if (!in) {
        std::fprintf(stderr, "cannot open %s\n", path.c_str());
        std::exit(1);
    }
    std::streamsize sz = in.tellg();
    std::vector<uint8_t> buf(static_cast<size_t>(sz));
    in.seekg(0, std::ios::beg);
    if (sz > 0 && !in.read(reinterpret_cast<char*>(buf.data()), sz)) {
        std::fprintf(stderr, "cannot read %s\n", path.c_str());
        std::exit(1);
    }
    return buf;
}

void write_file(const std::string& path, const uint8_t* data, size_t len) {
    std::ofstream out(path, std::ios::binary | std::ios::trunc);
    if (!out) {
        std::fprintf(stderr, "cannot create %s\n", path.c_str());
        std::exit(1);
    }
    if (len > 0 && !out.write(reinterpret_cast<const char*>(data), std::streamsize(len))) {
        std::fprintf(stderr, "cannot write %s\n", path.c_str());
        std::exit(1);
    }
}

void write_text(const std::string& path, const std::string& text) {
    write_file(path, reinterpret_cast<const uint8_t*>(text.data()), text.size());
}

// --- Big-endian byte helpers ---
inline uint16_t rd16(const uint8_t* p) {
    return (uint16_t(p[0]) << 8) | uint16_t(p[1]);
}
inline uint32_t rd32(const uint8_t* p) {
    return (uint32_t(p[0]) << 24) | (uint32_t(p[1]) << 16) | (uint32_t(p[2]) << 8) | uint32_t(p[3]);
}
inline uint64_t rd64(const uint8_t* p) {
    return (uint64_t(rd32(p)) << 32) | uint64_t(rd32(p + 4));
}

struct Buf {
    std::vector<uint8_t> v;
    void u8(uint8_t x) { v.push_back(x); }
    void u16(uint16_t x) { v.push_back(uint8_t(x >> 8)); v.push_back(uint8_t(x)); }
    void u32(uint32_t x) {
        v.push_back(uint8_t(x >> 24)); v.push_back(uint8_t(x >> 16));
        v.push_back(uint8_t(x >> 8));  v.push_back(uint8_t(x));
    }
    void u64(uint64_t x) { u32(uint32_t(x >> 32)); u32(uint32_t(x)); }
    void zeros(size_t n) { v.insert(v.end(), n, 0); }
    void bytes(const uint8_t* p, size_t n) { v.insert(v.end(), p, p + n); }
    void bytes(const std::vector<uint8_t>& b) { v.insert(v.end(), b.begin(), b.end()); }
    void set_u32(size_t at, uint32_t x) {
        v[at] = uint8_t(x >> 24); v[at + 1] = uint8_t(x >> 16);
        v[at + 2] = uint8_t(x >> 8); v[at + 3] = uint8_t(x);
    }
    void set_u64(size_t at, uint64_t x) {
        set_u32(at, uint32_t(x >> 32));
        set_u32(at + 4, uint32_t(x));
    }
    size_t start_box(uint32_t kind) {
        size_t at = v.size();
        u32(0);
        u32(kind);
        return at;
    }
    size_t full_box(uint32_t kind, uint32_t vf) {
        size_t at = start_box(kind);
        u32(vf);
        return at;
    }
    void close_box(size_t at) { set_u32(at, uint32_t(v.size() - at)); }
};

void put_unity_matrix(Buf& b, uint32_t rot_deg) {
    // 0, 90, 180, 270 degree rotation matrices matching ISO BMFF
    uint32_t m[9] = {0x00010000U, 0, 0, 0, 0x00010000U, 0, 0, 0, 0x40000000U};
    if (rot_deg == 90) {
        m[0] = 0; m[1] = 0x00010000U; m[3] = 0xffff0000U; m[4] = 0;
    } else if (rot_deg == 180) {
        m[0] = 0xffff0000U; m[1] = 0; m[3] = 0; m[4] = 0xffff0000U;
    } else if (rot_deg == 270) {
        m[0] = 0; m[1] = 0xffff0000U; m[3] = 0x00010000U; m[4] = 0;
    }
    for (int i = 0; i < 9; ++i) b.u32(m[i]);
}

std::vector<uint8_t> make_avc1_entry(uint16_t w, uint16_t h, bool with_hdr) {
    Buf b;
    size_t box = b.start_box(BOX_AVC1);
    b.zeros(6);
    b.u16(1); // data_reference_index
    b.zeros(16);
    b.u16(w);
    b.u16(h);
    b.u32(0x00480000U); // horizresolution
    b.u32(0x00480000U); // vertresolution
    b.u32(0);
    b.u16(1); // frame_count
    b.zeros(32); // compressorname
    b.u16(0x0018); // depth
    b.u16(0xffff); // pre_defined
    // avcC box (valid High profile SPS + PPS)
    size_t avcc = b.start_box(BOX_AVCC);
    static const uint8_t kSps[] = {0x67, 0x64, 0x00, 0x28, 0xac, 0xd9, 0x40, 0x50, 0x05, 0xbb, 0x01, 0x10, 0x00, 0x00, 0x03, 0x00, 0x10, 0x00, 0x00, 0x03, 0x03, 0xc0, 0xf1, 0x83, 0x19, 0x60};
    static const uint8_t kPps[] = {0x68, 0xeb, 0xe3, 0xcb, 0x22, 0xc0};
    b.u8(1); // configurationVersion
    b.u8(0x64); // AVCProfileIndication
    b.u8(0x00); // profile_compatibility
    b.u8(0x28); // AVCLevelIndication
    b.u8(0xff); // lengthSizeMinusOne = 3
    b.u8(0xe1); // numOfSPS = 1
    b.u16(sizeof(kSps));
    b.bytes(kSps, sizeof(kSps));
    b.u8(1); // numOfPPS = 1
    b.u16(sizeof(kPps));
    b.bytes(kPps, sizeof(kPps));
    b.close_box(avcc);
    if (with_hdr) {
        size_t colr = b.start_box(BOX_COLR);
        b.u32(0x6e636c78U); // nclx
        b.u16(9);  // BT.2020
        b.u16(16); // PQ
        b.u16(9);  // BT.2020nc
        b.u8(0x00); // limited range
        b.close_box(colr);
        size_t clli = b.start_box(BOX_CLLI);
        b.u16(1000);
        b.u16(400);
        b.close_box(clli);
        size_t mdcv = b.start_box(BOX_MDCV);
        b.u16(13250); b.u16(34500);
        b.u16(7500);  b.u16(3000);
        b.u16(34000); b.u16(16000);
        b.u16(15635); b.u16(16450);
        b.u32(10000000U);
        b.u32(50U);
        b.close_box(mdcv);
    }
    b.close_box(box);
    return b.v;
}

std::vector<uint8_t> make_av01_entry(uint16_t w, uint16_t h, bool with_hdr) {
    Buf b;
    size_t box = b.start_box(BOX_AV01);
    b.zeros(6);
    b.u16(1);
    b.zeros(16);
    b.u16(w);
    b.u16(h);
    b.u32(0x00480000U);
    b.u32(0x00480000U);
    b.u32(0);
    b.u16(1);
    b.zeros(32);
    b.u16(0x0018);
    b.u16(0xffff);
    size_t av1c = b.start_box(BOX_AV1C);
    b.u8(0x81); // marker=1, version=1
    b.u8(0x08); // seq_profile=0, seq_level_idx_0=8
    b.u8(0x0c); // tier=0, high_bitdepth=0, twelve_bit=0, monochrome=0, chroma_subsampling_x=1, y=1
    b.u8(0x00);
    b.close_box(av1c);
    if (with_hdr) {
        size_t colr = b.start_box(BOX_COLR);
        b.u32(0x6e636c78U);
        b.u16(1); b.u16(1); b.u16(1); b.u8(0x80);
        b.close_box(colr);
    }
    b.close_box(box);
    return b.v;
}

std::vector<uint8_t> make_mp4a_entry(uint32_t sample_rate, uint16_t channels) {
    Buf b;
    size_t box = b.start_box(BOX_MP4A);
    b.zeros(6);
    b.u16(1); // data_reference_index
    b.zeros(8); // version=0, revision=0, vendor=0
    b.u16(channels);
    b.u16(16); // sample_size
    b.u16(0);
    b.u16(0);
    b.u32(sample_rate << 16);
    size_t esds = b.full_box(BOX_ESDS, 0);
    // ES_Descriptor (tag 0x03) -> DecoderConfigDescriptor (tag 0x04, obj=0x40) -> DecoderSpecificInfo (tag 0x05)
    uint8_t asc0 = (sample_rate == 44100) ? 0x12 : 0x11;
    uint8_t asc1 = (sample_rate == 44100) ? 0x10 : 0x90;
    if (channels == 1) asc1 = (sample_rate == 44100) ? 0x08 : 0x88;
    // DecoderSpecificInfo: tag=5, len=2, asc0, asc1 (4 bytes)
    // DecoderConfigDescriptor: tag=4, len=13+4=17, obj=0x40, streamType=0x15, bufSize(3), maxBr(4), avgBr(4), DSI(4) (19 bytes)
    // SLConfigDescriptor: tag=6, len=1, 0x02 (3 bytes)
    // ES_Descriptor: tag=3, len=3+19+3=25, es_id=1(2), flags=0(1), DCD(19), SL(3)
    static const uint8_t kEsPrefix[] = {
        0x03, 25, 0x00, 0x01, 0x00,
        0x04, 17, 0x40, 0x15, 0x00, 0x00, 0x00,
        0x00, 0x02, 0x00, 0x00, 0x00, 0x01, 0xf4, 0x00,
        0x05, 2
    };
    b.bytes(kEsPrefix, sizeof(kEsPrefix));
    b.u8(asc0);
    b.u8(asc1);
    b.u8(0x06); b.u8(0x01); b.u8(0x02);
    b.close_box(esds);
    b.close_box(box);
    return b.v;
}

std::vector<uint8_t> make_opus_entry(uint16_t channels) {
    Buf b;
    size_t box = b.start_box(BOX_OPUS);
    b.zeros(6);
    b.u16(1);
    b.zeros(8);
    b.u16(channels);
    b.u16(16);
    b.u16(0);
    b.u16(0);
    b.u32(48000U << 16);
    size_t dops = b.start_box(BOX_DOPS);
    b.u8(0); // Version = 0
    b.u8(uint8_t(channels)); // OutputChannelCount
    b.u16(312); // PreSkip
    b.u32(48000); // InputSampleRate
    b.u16(0); // OutputGain
    b.u8(0); // ChannelMappingFamily
    b.close_box(dops);
    b.close_box(box);
    return b.v;
}

struct VodSampleSpec {
    uint64_t offset;
    uint32_t size;
    uint64_t dts;
    uint32_t duration;
    int64_t cto;
    bool sync;
};

struct VodTrackSpec {
    uint32_t id;
    bool is_video;
    uint32_t codec;
    uint32_t timescale;
    uint16_t width;
    uint16_t height;
    uint16_t channels;
    uint32_t sample_rate;
    uint32_t rotation;
    uint64_t media_duration;
    bool use_co64;
    bool fixed_stsz;
    bool signed_ctts;
    bool has_ctts;
    bool has_stss;
    bool has_edits;
    std::vector<uint8_t> sample_entry;
    std::vector<VodSampleSpec> samples;
    std::vector<std::pair<uint32_t, uint32_t>> stts;
    std::vector<std::pair<uint32_t, uint32_t>> ctts;
    std::vector<uint32_t> stss;
    std::vector<uint32_t> chunk_counts; // samples in each chunk
    std::vector<uint64_t> chunk_offsets;
};

struct VodFileSpec {
    uint32_t movie_timescale;
    uint64_t movie_duration;
    bool mdat_first;
    bool two_mdats;
    std::vector<VodTrackSpec> tracks;
    std::vector<uint8_t> mdat1_payload;
    std::vector<uint8_t> mdat2_payload;
};

std::vector<uint8_t> build_moov(const VodFileSpec& spec, const std::vector<std::vector<uint64_t>>& chunk_offsets) {
    Buf b;
    size_t moov = b.start_box(BOX_MOOV);
    size_t mvhd = b.full_box(BOX_MVHD, 0x01000000U); // version 1
    b.zeros(16);
    b.u32(spec.movie_timescale);
    b.u64(spec.movie_duration);
    b.u32(0x00010000U);
    b.u16(0x0100);
    b.zeros(10);
    put_unity_matrix(b, 0);
    b.zeros(24);
    b.u32(uint32_t(spec.tracks.size() + 1));
    b.close_box(mvhd);

    for (size_t ti = 0; ti < spec.tracks.size(); ++ti) {
        const auto& tr = spec.tracks[ti];
        const auto& coffs = chunk_offsets[ti];
        size_t trak = b.start_box(BOX_TRAK);
        size_t tkhd = b.full_box(BOX_TKHD, 0x01000007U);
        b.zeros(16);
        b.u32(tr.id);
        b.u32(0);
        b.u64(spec.movie_duration);
        b.zeros(12);
        b.u16(tr.is_video ? 0 : 0x0100);
        b.u16(0);
        put_unity_matrix(b, tr.is_video ? tr.rotation : 0);
        b.u32(tr.is_video ? (uint32_t(tr.width) << 16) : 0);
        b.u32(tr.is_video ? (uint32_t(tr.height) << 16) : 0);
        b.close_box(tkhd);

        if (tr.has_edits) {
            size_t edts = b.start_box(BOX_EDTS);
            size_t elst = b.full_box(BOX_ELST, 0x01000000U);
            b.u32(1);
            b.u64(spec.movie_duration);
            b.u64(0);
            b.u16(1);
            b.u16(0);
            b.close_box(elst);
            b.close_box(edts);
        }

        size_t mdia = b.start_box(BOX_MDIA);
        size_t mdhd = b.full_box(BOX_MDHD, 0x01000000U);
        b.zeros(16);
        b.u32(tr.timescale);
        b.u64(tr.media_duration);
        b.u16(0x55c4);
        b.u16(0);
        b.close_box(mdhd);

        size_t hdlr = b.full_box(BOX_HDLR, 0);
        b.u32(0);
        b.u32(tr.is_video ? HANDLER_VIDE : HANDLER_SOUN);
        b.zeros(13);
        b.close_box(hdlr);

        size_t minf = b.start_box(BOX_MINF);
        if (tr.is_video) {
            size_t vmhd = b.full_box(BOX_VMHD, 1);
            b.u64(0);
            b.close_box(vmhd);
        } else {
            size_t smhd = b.full_box(BOX_SMHD, 0);
            b.u32(0);
            b.close_box(smhd);
        }
        size_t dinf = b.start_box(BOX_DINF);
        size_t dref = b.full_box(BOX_DREF, 0);
        b.u32(1);
        size_t url = b.full_box(BOX_URL, 1);
        b.close_box(url);
        b.close_box(dref);
        b.close_box(dinf);

        size_t stbl = b.start_box(BOX_STBL);
        size_t stsd = b.full_box(BOX_STSD, 0);
        b.u32(1);
        b.bytes(tr.sample_entry);
        b.close_box(stsd);

        size_t stts = b.full_box(BOX_STTS, 0);
        b.u32(uint32_t(tr.stts.size()));
        for (const auto& p : tr.stts) { b.u32(p.first); b.u32(p.second); }
        b.close_box(stts);

        if (tr.has_ctts) {
            size_t ctts = b.full_box(BOX_CTTS, tr.signed_ctts ? 0x01000000U : 0U);
            b.u32(uint32_t(tr.ctts.size()));
            for (const auto& p : tr.ctts) { b.u32(p.first); b.u32(p.second); }
            b.close_box(ctts);
        }

        if (tr.has_stss) {
            size_t stss = b.full_box(BOX_STSS, 0);
            b.u32(uint32_t(tr.stss.size()));
            for (uint32_t k : tr.stss) b.u32(k);
            b.close_box(stss);
        }

        size_t stsc = b.full_box(BOX_STSC, 0);
        size_t stsc_cnt_at = b.v.size();
        b.u32(0);
        uint32_t stsc_entries = 0;
        uint32_t prev_spc = 0;
        for (size_t ci = 0; ci < tr.chunk_counts.size(); ++ci) {
            if (tr.chunk_counts[ci] != prev_spc) {
                b.u32(uint32_t(ci + 1));
                b.u32(tr.chunk_counts[ci]);
                b.u32(1);
                prev_spc = tr.chunk_counts[ci];
                ++stsc_entries;
            }
        }
        b.set_u32(stsc_cnt_at, stsc_entries);
        b.close_box(stsc);

        size_t stsz = b.full_box(BOX_STSZ, 0);
        if (tr.fixed_stsz) {
            b.u32(tr.samples[0].size);
            b.u32(uint32_t(tr.samples.size()));
        } else {
            b.u32(0);
            b.u32(uint32_t(tr.samples.size()));
            for (const auto& s : tr.samples) b.u32(s.size);
        }
        b.close_box(stsz);

        if (tr.use_co64) {
            size_t co64 = b.full_box(BOX_CO64, 0);
            b.u32(uint32_t(coffs.size()));
            for (uint64_t off : coffs) b.u64(off);
            b.close_box(co64);
        } else {
            size_t stco = b.full_box(BOX_STCO, 0);
            b.u32(uint32_t(coffs.size()));
            for (uint64_t off : coffs) b.u32(uint32_t(off));
            b.close_box(stco);
        }

        b.close_box(stbl);
        b.close_box(minf);
        b.close_box(mdia);
        b.close_box(trak);
    }

    b.close_box(moov);
    return b.v;
}

std::string format_vod_verdict(
    const char* prefix,
    uint64_t clip_id,
    bool extra_moov_first,
    uint64_t file_size,
    uint32_t movie_scale,
    uint64_t movie_dur,
    uint64_t ntracks,
    uint64_t total_samples,
    const std::string& digest
) {
    char buf[512];
    if (extra_moov_first) {
        std::snprintf(buf, sizeof(buf),
            "%s %llu moov_first=1 size=%llu timescale=%u dur=%llu tracks=%llu samples=%llu sha256=%s\n",
            prefix, (unsigned long long)clip_id, (unsigned long long)file_size,
            movie_scale, (unsigned long long)movie_dur,
            (unsigned long long)ntracks, (unsigned long long)total_samples, digest.c_str());
    } else {
        std::snprintf(buf, sizeof(buf),
            "%s %llu vod size=%llu timescale=%u dur=%llu tracks=%llu samples=%llu sha256=%s\n",
            prefix, (unsigned long long)clip_id, (unsigned long long)file_size,
            movie_scale, (unsigned long long)movie_dur,
            (unsigned long long)ntracks, (unsigned long long)total_samples, digest.c_str());
    }
    return buf;
}

void hash_vod_track_header(
    Sha256& sha,
    uint32_t id,
    uint64_t kind_tag,
    uint32_t codec,
    uint32_t timescale,
    uint64_t media_dur,
    uint32_t sample_count,
    uint64_t decode_dur,
    uint64_t dim_a,
    uint64_t dim_b
) {
    sha.add_u64_le(id);
    sha.add_u64_le(kind_tag);
    sha.add_u64_le(codec);
    sha.add_u64_le(timescale);
    sha.add_u64_le(media_dur);
    sha.add_u64_le(sample_count);
    sha.add_u64_le(decode_dur);
    sha.add_u64_le(dim_a);
    sha.add_u64_le(dim_b);
}

void hash_vod_sample(
    Sha256& sha,
    uint32_t track_id,
    uint64_t offset,
    uint32_t size,
    uint64_t dts,
    uint32_t duration,
    int64_t cto,
    bool sync,
    const uint8_t* payload
) {
    sha.add_u64_le(track_id);
    sha.add_u64_le(offset);
    sha.add_u64_le(size);
    sha.add_u64_le(dts);
    sha.add_u64_le(duration);
    sha.add_u64_le(static_cast<uint64_t>(cto));
    sha.add_byte(sync ? 1 : 0);
    sha.add(payload, size);
}

inline uint32_t crc_vod_sample(
    uint32_t crc,
    uint32_t track_id,
    uint64_t offset,
    uint32_t size,
    uint64_t dts,
    uint32_t duration,
    int64_t cto,
    bool sync
) {
    uint8_t b[49];
    put_u64_le(b + 0, track_id);
    put_u64_le(b + 8, offset);
    put_u64_le(b + 16, size);
    put_u64_le(b + 24, dts);
    put_u64_le(b + 32, duration);
    put_u64_le(b + 40, static_cast<uint64_t>(cto));
    b[48] = sync ? 1 : 0;
    return CRC32.update(crc, b, 49);
}

struct GeneratedVod {
    std::vector<uint8_t> bytes;
    std::string verdict;
    std::string faststart_verdict;
};

GeneratedVod generate_vod_clip(uint64_t clip_id, bool mdat_first, SplitMix64& rng) {
    VodFileSpec spec;
    static const uint32_t kMovieScales[] = {1000, 90000, 48000, 600};
    static const uint32_t kVideoScales[] = {90000, 30000, 24000, 60000};
    static const uint16_t kWidths[] = {1280, 1920, 640, 3840};
    static const uint16_t kHeights[] = {720, 1080, 360, 2160};
    static const uint32_t kRotations[] = {0, 90, 180, 270};

    spec.movie_timescale = kMovieScales[clip_id % 4];
    spec.mdat_first = mdat_first;
    spec.two_mdats = (clip_id % 5 == 4);

    // Track 1: Video (H.264 avc1 or AV1 av01)
    VodTrackSpec vtr{};
    vtr.id = 1;
    vtr.is_video = true;
    bool use_av1 = (clip_id % 2 == 1);
    vtr.codec = use_av1 ? BOX_AV01 : BOX_AVC1;
    vtr.timescale = kVideoScales[(clip_id / 2) % 4];
    vtr.width = kWidths[clip_id % 4];
    vtr.height = kHeights[clip_id % 4];
    vtr.rotation = kRotations[(clip_id / 4) % 4];
    vtr.use_co64 = (clip_id % 4 == 3);
    vtr.fixed_stsz = false;
    vtr.has_ctts = true;
    vtr.signed_ctts = (clip_id % 3 != 0);
    vtr.has_stss = true;
    vtr.has_edits = (clip_id % 2 == 0);
    bool with_hdr = (clip_id % 3 == 1);
    vtr.sample_entry = use_av1 ? make_av01_entry(vtr.width, vtr.height, with_hdr)
                               : make_avc1_entry(vtr.width, vtr.height, with_hdr);

    uint32_t v_count = uint32_t(10240 + (rng.next() % 1536));
    uint32_t base_dur = vtr.timescale / 30;
    uint32_t key_period = uint32_t(30 + (rng.next() % 61));
    vtr.samples.reserve(v_count);
    uint64_t v_dts = 0;
    uint32_t stts_run_len = 0, stts_run_val = 0;
    uint32_t ctts_run_len = 0, ctts_run_val = 0;
    for (uint32_t i = 0; i < v_count; ++i) {
        uint32_t dur = base_dur;
        if ((i % 17) == 0) dur = base_dur + (uint32_t(rng.next() % 3) * (base_dur / 10));
        bool sync = (i % key_period == 0);
        if (sync) vtr.stss.push_back(i + 1);
        int64_t cto = 0;
        if (vtr.signed_ctts) {
            static const int64_t kSignedCto[4] = {0, 2, -1, 1};
            cto = kSignedCto[i % 4] * int64_t(base_dur);
        } else {
            static const int64_t kUnsignedCto[4] = {0, 2, 1, 3};
            cto = kUnsignedCto[i % 4] * int64_t(base_dur);
        }
        uint32_t sz = sync ? uint32_t(80 + (rng.next() % 64)) : uint32_t(38 + (rng.next() % 44));
        vtr.samples.push_back(VodSampleSpec{0, sz, v_dts, dur, cto, sync});
        v_dts += dur;

        if (stts_run_len > 0 && stts_run_val != dur) {
            vtr.stts.push_back({stts_run_len, stts_run_val});
            stts_run_len = 0;
        }
        stts_run_val = dur;
        ++stts_run_len;

        uint32_t cto_raw = static_cast<uint32_t>(static_cast<int32_t>(cto));
        if (ctts_run_len > 0 && ctts_run_val != cto_raw) {
            vtr.ctts.push_back({ctts_run_len, ctts_run_val});
            ctts_run_len = 0;
        }
        ctts_run_val = cto_raw;
        ++ctts_run_len;
    }
    if (stts_run_len > 0) vtr.stts.push_back({stts_run_len, stts_run_val});
    if (ctts_run_len > 0) vtr.ctts.push_back({ctts_run_len, ctts_run_val});
    vtr.media_duration = v_dts;

    // Partition video samples into chunks of 4..16 samples
    {
        uint32_t rem = v_count;
        while (rem > 0) {
            uint32_t take = uint32_t(4 + (rng.next() % 13));
            if (take > rem) take = rem;
            vtr.chunk_counts.push_back(take);
            rem -= take;
        }
    }

    // Track 2: Audio (AAC mp4a or Opus)
    VodTrackSpec atr{};
    atr.id = 2;
    atr.is_video = false;
    bool use_opus = ((clip_id / 2) % 2 == 1);
    atr.codec = use_opus ? BOX_OPUS : BOX_MP4A;
    atr.channels = (clip_id % 5 == 0) ? 1 : 2;
    atr.sample_rate = use_opus ? 48000 : ((clip_id % 3 == 0) ? 44100 : 48000);
    atr.timescale = atr.sample_rate;
    atr.use_co64 = (clip_id % 4 == 2);
    atr.fixed_stsz = (clip_id % 3 == 0);
    atr.has_ctts = false;
    atr.signed_ctts = false;
    atr.has_stss = false;
    atr.has_edits = false;
    atr.sample_entry = use_opus ? make_opus_entry(atr.channels)
                                : make_mp4a_entry(atr.sample_rate, atr.channels);

    uint32_t a_count = uint32_t(10240 + (rng.next() % 1536));
    uint32_t a_dur = use_opus ? 960 : 1024;
    atr.samples.reserve(a_count);
    uint64_t a_dts = 0;
    stts_run_len = 0; stts_run_val = 0;
    for (uint32_t i = 0; i < a_count; ++i) {
        uint32_t dur = (i % 97 == 0 && !use_opus) ? 1024 : a_dur;
        uint32_t sz = atr.fixed_stsz ? 56 : uint32_t(42 + (rng.next() % 36));
        atr.samples.push_back(VodSampleSpec{0, sz, a_dts, dur, 0, true});
        a_dts += dur;
        if (stts_run_len > 0 && stts_run_val != dur) {
            atr.stts.push_back({stts_run_len, stts_run_val});
            stts_run_len = 0;
        }
        stts_run_val = dur;
        ++stts_run_len;
    }
    if (stts_run_len > 0) atr.stts.push_back({stts_run_len, stts_run_val});
    atr.media_duration = a_dts;
    {
        uint32_t rem = a_count;
        while (rem > 0) {
            uint32_t take = uint32_t(8 + (rng.next() % 17));
            if (take > rem) take = rem;
            atr.chunk_counts.push_back(take);
            rem -= take;
        }
    }

    uint64_t v_movie = (vtr.media_duration * spec.movie_timescale) / vtr.timescale;
    uint64_t a_movie = (atr.media_duration * spec.movie_timescale) / atr.timescale;
    spec.movie_duration = std::max(v_movie, a_movie);
    spec.tracks.push_back(std::move(vtr));
    spec.tracks.push_back(std::move(atr));

    // Interleave track chunks into mdat1 (and optionally mdat2)
    struct ChunkLoc {
        bool in_mdat2;
        uint64_t rel_offset;
    };
    std::vector<std::vector<ChunkLoc>> chunk_locs(2);
    size_t v_ci = 0, a_ci = 0;
    size_t v_si = 0, a_si = 0;
    size_t total_chunks = spec.tracks[0].chunk_counts.size() + spec.tracks[1].chunk_counts.size();
    size_t placed = 0;
    auto append_chunk = [&](size_t ti, size_t& ci, size_t& si) {
        bool use_m2 = spec.two_mdats && (placed >= total_chunks / 2);
        auto& dst = use_m2 ? spec.mdat2_payload : spec.mdat1_payload;
        uint64_t rel = dst.size();
        uint32_t cnt = spec.tracks[ti].chunk_counts[ci];
        for (uint32_t k = 0; k < cnt; ++k) {
            uint32_t sz = spec.tracks[ti].samples[si + k].size;
            size_t base = dst.size();
            dst.resize(base + sz);
            uint64_t word = rng.next();
            for (uint32_t j = 0; j < sz; ++j) {
                if ((j & 7U) == 0 && j > 0) word = rng.next();
                dst[base + j] = uint8_t((word >> ((j & 7U) * 8)) & 0xffU);
            }
        }
        chunk_locs[ti].push_back({use_m2, rel});
        si += cnt;
        ++ci;
        ++placed;
    };
    while (v_ci < spec.tracks[0].chunk_counts.size() || a_ci < spec.tracks[1].chunk_counts.size()) {
        if (v_ci < spec.tracks[0].chunk_counts.size()) append_chunk(0, v_ci, v_si);
        if (a_ci < spec.tracks[1].chunk_counts.size()) append_chunk(1, a_ci, a_si);
    }

    // Build ftyp (24 bytes)
    Buf ftyp;
    size_t fb = ftyp.start_box(BOX_FTYP);
    ftyp.u32(0x69736f36U); // iso6
    ftyp.u32(0);
    ftyp.u32(0x69736f36U);
    ftyp.u32(0x6d703431U);
    ftyp.u32(0x69736f6dU);
    ftyp.close_box(fb);
    uint64_t ftyp_size = ftyp.v.size();

    // Dummy moov to measure exact moov byte size (stco/co64 sizes don't depend on offset values)
    std::vector<std::vector<uint64_t>> dummy_offs(2);
    for (size_t ti = 0; ti < 2; ++ti) dummy_offs[ti].assign(chunk_locs[ti].size(), 0);
    std::vector<uint8_t> moov_dummy = build_moov(spec, dummy_offs);
    uint64_t moov_size = moov_dummy.size();

    auto compute_offsets = [&](bool moov_before_mdat) {
        uint64_t m1_body = moov_before_mdat ? (ftyp_size + moov_size + 8) : (ftyp_size + 8);
        uint64_t m2_body = m1_body + spec.mdat1_payload.size() + 8;
        std::vector<std::vector<uint64_t>> offs(2);
        for (size_t ti = 0; ti < 2; ++ti) {
            offs[ti].resize(chunk_locs[ti].size());
            for (size_t ci = 0; ci < chunk_locs[ti].size(); ++ci) {
                offs[ti][ci] = (chunk_locs[ti][ci].in_mdat2 ? m2_body : m1_body) + chunk_locs[ti][ci].rel_offset;
            }
        }
        return offs;
    };

    auto real_offs = compute_offsets(!mdat_first);
    std::vector<uint8_t> moov = build_moov(spec, real_offs);

    Buf out;
    out.v.reserve(ftyp_size + moov.size() + 16 + spec.mdat1_payload.size() + spec.mdat2_payload.size());
    out.bytes(ftyp.v);
    if (!mdat_first) out.bytes(moov);
    {
        size_t m1 = out.start_box(BOX_MDAT);
        out.bytes(spec.mdat1_payload);
        out.close_box(m1);
    }
    if (spec.two_mdats) {
        size_t m2 = out.start_box(BOX_MDAT);
        out.bytes(spec.mdat2_payload);
        out.close_box(m2);
    }
    if (mdat_first) out.bytes(moov);

    auto make_verdict = [&](const char* prefix, bool is_fs, const std::vector<std::vector<uint64_t>>& offs, const std::vector<uint8_t>& file_buf) {
        Sha256 sha;
        uint64_t total_samples = 0;
        for (size_t ti = 0; ti < 2; ++ti) {
            const auto& tr = spec.tracks[ti];
            hash_vod_track_header(
                sha, tr.id, tr.is_video ? 1 : 2, tr.codec, tr.timescale,
                tr.media_duration, uint32_t(tr.samples.size()), tr.media_duration,
                tr.is_video ? tr.width : tr.channels,
                tr.is_video ? tr.height : tr.sample_rate
            );
            size_t si = 0;
            for (size_t ci = 0; ci < tr.chunk_counts.size(); ++ci) {
                uint64_t pos = offs[ti][ci];
                for (uint32_t k = 0; k < tr.chunk_counts[ci]; ++k) {
                    const auto& s = tr.samples[si++];
                    hash_vod_sample(sha, tr.id, pos, s.size, s.dts, s.duration, s.cto, s.sync, file_buf.data() + pos);
                    pos += s.size;
                    ++total_samples;
                }
            }
        }
        return format_vod_verdict(prefix, clip_id, is_fs, file_buf.size(), spec.movie_timescale, spec.movie_duration, 2, total_samples, sha.hex());
    };

    GeneratedVod res;
    res.verdict = make_verdict("clip", false, real_offs, out.v);
    if (mdat_first) {
        auto fs_offs = compute_offsets(true);
        std::vector<uint8_t> fs_moov = build_moov(spec, fs_offs);
        Buf fs_file;
        fs_file.v.reserve(out.v.size());
        fs_file.bytes(ftyp.v);
        fs_file.bytes(fs_moov);
        size_t m1 = fs_file.start_box(BOX_MDAT);
        fs_file.bytes(spec.mdat1_payload);
        fs_file.close_box(m1);
        if (spec.two_mdats) {
            size_t m2 = fs_file.start_box(BOX_MDAT);
            fs_file.bytes(spec.mdat2_payload);
            fs_file.close_box(m2);
        }
        res.faststart_verdict = make_verdict("faststart", true, fs_offs, fs_file.v);
    }
    res.bytes = std::move(out.v);
    return res;
}

// --- fMP4 Generator ---
struct Fmp4SampleSpec {
    uint32_t duration;
    uint32_t size;
    uint32_t flags;
    int32_t cto;
    uint64_t payload_offset; // in raw pool or clip buffer
};

struct Fmp4FragSpec {
    uint32_t sequence;
    uint64_t decode_time;
    uint32_t tfhd_flags;
    uint32_t def_dur;
    uint32_t def_size;
    uint32_t def_flags;
    uint32_t trun_vf; // version<<24 | flags
    uint32_t first_flags;
    bool tfdt_v1;
    std::vector<Fmp4SampleSpec> samples;
};

std::vector<uint8_t> build_fmp4_init(uint32_t track_id, uint32_t timescale, bool is_video, uint16_t w, uint16_t h, const std::vector<uint8_t>& sample_entry, uint32_t trex_dur, uint32_t trex_size, uint32_t trex_flags) {
    Buf b;
    size_t ftyp = b.start_box(BOX_FTYP);
    b.u32(0x69736f36U); b.u32(0); b.u32(0x69736f36U); b.u32(0x636d6663U); b.u32(0x6d703431U);
    b.close_box(ftyp);

    size_t moov = b.start_box(BOX_MOOV);
    size_t mvhd = b.full_box(BOX_MVHD, 0);
    b.zeros(8); b.u32(timescale); b.u32(0); b.u32(0x00010000U); b.u16(0x0100); b.zeros(10);
    put_unity_matrix(b, 0); b.zeros(24); b.u32(track_id + 1);
    b.close_box(mvhd);

    size_t trak = b.start_box(BOX_TRAK);
    size_t tkhd = b.full_box(BOX_TKHD, 7);
    b.zeros(8); b.u32(track_id); b.zeros(20);
    b.u16(is_video ? 0 : 0x0100); b.u16(0);
    put_unity_matrix(b, 0);
    b.u32(is_video ? (uint32_t(w) << 16) : 0);
    b.u32(is_video ? (uint32_t(h) << 16) : 0);
    b.close_box(tkhd);

    size_t mdia = b.start_box(BOX_MDIA);
    size_t mdhd = b.full_box(BOX_MDHD, 0);
    b.zeros(8); b.u32(timescale); b.u32(0); b.u16(0x55c4); b.u16(0);
    b.close_box(mdhd);
    size_t hdlr = b.full_box(BOX_HDLR, 0);
    b.u32(0); b.u32(is_video ? HANDLER_VIDE : HANDLER_SOUN); b.zeros(13);
    b.close_box(hdlr);
    size_t minf = b.start_box(BOX_MINF);
    if (is_video) { size_t vmhd = b.full_box(BOX_VMHD, 1); b.u64(0); b.close_box(vmhd); }
    else { size_t smhd = b.full_box(BOX_SMHD, 0); b.u32(0); b.close_box(smhd); }
    size_t dinf = b.start_box(BOX_DINF);
    size_t dref = b.full_box(BOX_DREF, 0);
    b.u32(1); size_t url = b.full_box(BOX_URL, 1); b.close_box(url);
    b.close_box(dref); b.close_box(dinf);
    size_t stbl = b.start_box(BOX_STBL);
    size_t stsd = b.full_box(BOX_STSD, 0);
    b.u32(1); b.bytes(sample_entry);
    b.close_box(stsd);
    for (uint32_t t : {BOX_STTS, BOX_STSC, BOX_STCO}) {
        size_t bx = b.full_box(t, 0); b.u32(0); b.close_box(bx);
    }
    size_t stsz = b.full_box(BOX_STSZ, 0); b.u64(0); b.close_box(stsz);
    b.close_box(stbl); b.close_box(minf); b.close_box(mdia); b.close_box(trak);

    size_t mvex = b.start_box(BOX_MVEX);
    size_t trex = b.full_box(BOX_TREX, 0);
    b.u32(track_id); b.u32(1); b.u32(trex_dur); b.u32(trex_size); b.u32(trex_flags);
    b.close_box(trex); b.close_box(mvex);
    b.close_box(moov);
    return b.v;
}

std::vector<uint8_t> build_sidx(uint32_t ref_id, uint32_t timescale, uint64_t earliest_pts, uint64_t first_offset, bool force_v1,
                                const std::vector<std::pair<uint32_t, uint32_t>>& sz_dur,
                                const std::vector<uint8_t>& sap_types) {
    bool v1 = force_v1 || earliest_pts > 0xffffffffULL || first_offset > 0xffffffffULL;
    Buf b;
    size_t sidx = b.full_box(BOX_SIDX, v1 ? 0x01000000U : 0U);
    b.u32(ref_id);
    b.u32(timescale);
    if (v1) { b.u64(earliest_pts); b.u64(first_offset); }
    else { b.u32(uint32_t(earliest_pts)); b.u32(uint32_t(first_offset)); }
    b.u16(0);
    b.u16(uint16_t(sz_dur.size()));
    for (size_t i = 0; i < sz_dur.size(); ++i) {
        b.u32(sz_dur[i].first & 0x7fffffffU);
        b.u32(sz_dur[i].second);
        uint32_t sap = (1U << 31) | (uint32_t(sap_types[i] & 7U) << 28);
        b.u32(sap);
    }
    b.close_box(sidx);
    return b.v;
}

struct GeneratedFmp4 {
    std::vector<uint8_t> bytes;
    std::string verdict;
};

void hash_fmp4_init(Sha256& sha, uint32_t track_id, uint32_t timescale, bool is_video, uint16_t w, uint16_t h, const uint8_t* se, size_t se_len) {
    sha.add_u64_le(track_id);
    sha.add_u64_le(timescale);
    sha.add_byte(is_video ? 1 : 0);
    sha.add_u64_le(w);
    sha.add_u64_le(h);
    sha.add_u64_le(se_len);
    sha.add(se, se_len);
}

void hash_sidx_header(Sha256& sha, uint32_t ref_id, uint32_t timescale, uint64_t earliest, uint64_t first_off) {
    sha.add_u64_le(ref_id);
    sha.add_u64_le(timescale);
    sha.add_u64_le(earliest);
    sha.add_u64_le(first_off);
}

void hash_sidx_ref(Sha256& sha, bool index, uint32_t size, uint32_t dur, bool sw_sap, uint8_t sap_type, uint32_t sap_delta, uint64_t start, uint64_t end, uint64_t pts, bool include_offsets) {
    sha.add_byte(index ? 1 : 0);
    if (include_offsets) sha.add_u64_le(size);
    sha.add_u64_le(dur);
    sha.add_byte(sw_sap ? 1 : 0);
    sha.add_byte(sap_type);
    sha.add_u64_le(sap_delta);
    if (include_offsets) {
        sha.add_u64_le(start);
        sha.add_u64_le(end);
    }
    sha.add_u64_le(pts);
}

void hash_fmp4_sample(Sha256& sha, uint32_t track_id, uint64_t dts, uint32_t dur, uint32_t flags, int64_t cto, const uint8_t* payload, uint32_t size) {
    sha.add_u64_le(track_id);
    sha.add_u64_le(dts);
    sha.add_u64_le(dur);
    sha.add_u64_le(flags);
    sha.add_u64_le(static_cast<uint64_t>(cto));
    sha.add_u64_le(size);
    sha.add(payload, size);
}

inline uint32_t crc_fmp4_sample(uint32_t crc, uint32_t track_id, uint64_t dts, uint32_t dur, uint32_t flags, int64_t cto, const uint8_t* payload, uint32_t size) {
    uint8_t b[50];
    put_u64_le(b + 0, track_id);
    put_u64_le(b + 8, dts);
    put_u64_le(b + 16, dur);
    put_u64_le(b + 24, flags);
    put_u64_le(b + 32, static_cast<uint64_t>(cto));
    put_u64_le(b + 40, size);
    size_t n = 48;
    if (size > 0) {
        b[48] = payload[0];
        b[49] = payload[size - 1];
        n = 50;
    }
    return CRC32.update(crc, b, n);
}

inline uint32_t crc_sidx_ref(uint32_t crc, uint32_t size, uint32_t dur, uint8_t sap_type, uint64_t start, uint64_t pts) {
    uint8_t b[33];
    put_u64_le(b + 0, size);
    put_u64_le(b + 8, dur);
    put_u64_le(b + 16, start);
    put_u64_le(b + 24, pts);
    b[32] = sap_type;
    return CRC32.update(crc, b, 33);
}

GeneratedFmp4 generate_fmp4_clip(uint64_t clip_id, SplitMix64& rng) {
    uint64_t idx = clip_id - FMP4_START;
    bool is_video = (idx % 2 == 0);
    uint32_t track_id = uint32_t(1 + (idx % 3));
    uint16_t w = is_video ? ((idx % 4 == 0) ? 1920 : 1280) : 0;
    uint16_t h = is_video ? ((idx % 4 == 0) ? 1080 : 720) : 0;
    uint32_t timescale = is_video ? 90000 : 48000;
    std::vector<uint8_t> sample_entry;
    if (is_video) {
        sample_entry = (idx % 4 == 0) ? make_avc1_entry(w, h, false) : make_av01_entry(w, h, false);
    } else {
        sample_entry = (idx % 4 == 1) ? make_mp4a_entry(48000, 2) : make_opus_entry(2);
    }

    uint32_t variant = uint32_t(idx % 4);
    uint32_t trex_dur = is_video ? 3000 : 960;
    uint32_t trex_size = is_video ? 0 : 768;
    uint32_t trex_flags = is_video ? 0x01010000U : 0U;

    std::vector<uint8_t> init_bytes = build_fmp4_init(track_id, timescale, is_video, w, h, sample_entry, trex_dur, trex_size, trex_flags);

    uint32_t nfrags = uint32_t(16 + (rng.next() % 9)); // 16..24 fragments
    uint64_t base_pts = (idx % 3 == 0) ? 0x100000000ULL : uint64_t(idx * 90000ULL);
    uint64_t dts = base_pts;
    bool force_sidx_v1 = (idx % 2 == 1) || (base_pts > 0xffffffffULL);

    std::vector<std::vector<uint8_t>> frag_blobs;
    std::vector<std::pair<uint32_t, uint32_t>> sidx_sz_dur;
    std::vector<uint8_t> sap_types;
    std::vector<Fmp4FragSpec> frag_specs;
    std::vector<std::vector<uint8_t>> frag_payloads;

    uint64_t total_samples = 0;
    for (uint32_t fi = 0; fi < nfrags; ++fi) {
        uint32_t nsamp = uint32_t(48 + (rng.next() % 49)); // 48..96 samples/frag
        Fmp4FragSpec f{};
        f.sequence = fi + 1;
        f.decode_time = dts;
        f.tfdt_v1 = (dts > 0xffffffffULL) || (fi % 2 == 1);
        f.tfhd_flags = 0x020000U; // default-base-is-moof

        if (variant == 0) {
            // Full per-sample duration | size | flags | signed cto (v1)
            f.trun_vf = 0x01000f01U;
        } else if (variant == 1) {
            // first_sample_flags + duration | size | unsigned cto (v0) + tfhd default_flags
            f.tfhd_flags |= 0x20U;
            f.def_flags = is_video ? 0x01010000U : 0U;
            f.trun_vf = 0x00000b05U;
            f.first_flags = is_video ? 0x02000000U : 0U;
        } else if (variant == 2) {
            // tfhd default_duration + per-sample size | flags
            f.tfhd_flags |= 0x08U;
            f.def_dur = is_video ? 3000 : 1024;
            f.trun_vf = 0x00000601U;
        } else {
            // Constant audio/video defaults in tfhd (default_duration + default_size + default_flags)
            f.tfhd_flags |= 0x38U;
            f.def_dur = is_video ? 3000 : 960;
            f.def_size = is_video ? 1168 : 1104;
            f.def_flags = is_video ? 0x01010000U : 0U;
            f.trun_vf = is_video ? 0x00000005U : 0x00000001U;
            f.first_flags = is_video ? 0x02000000U : 0U;
        }

        std::vector<uint8_t> payload;
        uint32_t frag_dur = 0;
        for (uint32_t si = 0; si < nsamp; ++si) {
            Fmp4SampleSpec s{};
            if (f.trun_vf & 0x100U) {
                s.duration = is_video ? (3000 + uint32_t((si % 5 == 0) ? 3 : 0)) : 960;
            } else {
                s.duration = (f.tfhd_flags & 0x08U) ? f.def_dur : trex_dur;
            }
            if (f.trun_vf & 0x200U) {
                s.size = uint32_t(840 + (rng.next() % 700));
            } else {
                s.size = (f.tfhd_flags & 0x10U) ? f.def_size : trex_size;
            }
            if (f.trun_vf & 0x400U) {
                s.flags = (si == 0 && is_video) ? 0x02000000U : (is_video ? 0x01010000U : 0U);
            } else if ((f.trun_vf & 0x004U) && si == 0) {
                s.flags = f.first_flags;
            } else {
                s.flags = (f.tfhd_flags & 0x20U) ? f.def_flags : trex_flags;
            }
            if (f.trun_vf & 0x800U) {
                if ((f.trun_vf >> 24) == 1) {
                    static const int32_t kC[4] = {0, 6000, -3000, 3000};
                    s.cto = is_video ? kC[si % 4] : 0;
                } else {
                    static const int32_t kU[4] = {0, 6000, 3000, 9000};
                    s.cto = is_video ? kU[si % 4] : 0;
                }
            } else {
                s.cto = 0;
            }
            s.payload_offset = payload.size();
            size_t base = payload.size();
            payload.resize(base + s.size);
            uint64_t word = rng.next();
            for (uint32_t j = 0; j < s.size; ++j) {
                if ((j & 7U) == 0 && j > 0) word = rng.next();
                payload[base + j] = uint8_t((word >> ((j & 7U) * 8)) & 0xffU);
            }
            frag_dur += s.duration;
            f.samples.push_back(s);
            ++total_samples;
        }
        dts += frag_dur;

        // Serialize moof + mdat
        Buf fb;
        size_t moof = fb.start_box(BOX_MOOF);
        size_t mfhd = fb.full_box(BOX_MFHD, 0);
        fb.u32(f.sequence);
        fb.close_box(mfhd);

        size_t traf = fb.start_box(BOX_TRAF);
        size_t tfhd = fb.full_box(BOX_TFHD, f.tfhd_flags);
        fb.u32(track_id);
        if (f.tfhd_flags & 0x08U) fb.u32(f.def_dur);
        if (f.tfhd_flags & 0x10U) fb.u32(f.def_size);
        if (f.tfhd_flags & 0x20U) fb.u32(f.def_flags);
        fb.close_box(tfhd);

        size_t tfdt = fb.full_box(BOX_TFDT, f.tfdt_v1 ? 0x01000000U : 0U);
        if (f.tfdt_v1) fb.u64(f.decode_time); else fb.u32(uint32_t(f.decode_time));
        fb.close_box(tfdt);

        size_t trun = fb.full_box(BOX_TRUN, f.trun_vf);
        fb.u32(uint32_t(f.samples.size()));
        size_t data_off_at = fb.v.size();
        fb.u32(0); // data_offset patched below
        if (f.trun_vf & 0x004U) fb.u32(f.first_flags);
        for (const auto& s : f.samples) {
            if (f.trun_vf & 0x100U) fb.u32(s.duration);
            if (f.trun_vf & 0x200U) fb.u32(s.size);
            if (f.trun_vf & 0x400U) fb.u32(s.flags);
            if (f.trun_vf & 0x800U) fb.u32(static_cast<uint32_t>(s.cto));
        }
        fb.close_box(trun);
        fb.close_box(traf);
        fb.close_box(moof);
        fb.set_u32(data_off_at, uint32_t(fb.v.size() + 8));

        size_t mdat = fb.start_box(BOX_MDAT);
        fb.bytes(payload);
        fb.close_box(mdat);

        sidx_sz_dur.push_back({uint32_t(fb.v.size()), frag_dur});
        sap_types.push_back(is_video ? 1 : 2);
        frag_blobs.push_back(std::move(fb.v));
        frag_payloads.push_back(std::move(payload));
        frag_specs.push_back(std::move(f));
    }

    std::vector<uint8_t> sidx_bytes = build_sidx(track_id, timescale, base_pts, 0, force_sidx_v1, sidx_sz_dur, sap_types);

    Buf full;
    full.bytes(init_bytes);
    uint64_t sidx_end = init_bytes.size() + sidx_bytes.size();
    full.bytes(sidx_bytes);
    for (const auto& b : frag_blobs) full.bytes(b);

    Sha256 sha;
    hash_fmp4_init(sha, track_id, timescale, is_video, w, h, sample_entry.data(), sample_entry.size());
    hash_sidx_header(sha, track_id, timescale, base_pts, 0);
    uint64_t cur = sidx_end;
    uint64_t pts = base_pts;
    for (size_t i = 0; i < sidx_sz_dur.size(); ++i) {
        hash_sidx_ref(sha, false, sidx_sz_dur[i].first, sidx_sz_dur[i].second, true, sap_types[i], 0, cur, cur + sidx_sz_dur[i].first, pts, true);
        cur += sidx_sz_dur[i].first;
        pts += sidx_sz_dur[i].second;
    }
    for (size_t fi = 0; fi < frag_specs.size(); ++fi) {
        uint64_t sdts = frag_specs[fi].decode_time;
        for (const auto& s : frag_specs[fi].samples) {
            int64_t cto = ((frag_specs[fi].trun_vf >> 24) == 1)
                ? int64_t(s.cto)
                : int64_t(uint64_t(static_cast<uint32_t>(s.cto)));
            hash_fmp4_sample(sha, track_id, sdts, s.duration, s.flags, cto, frag_payloads[fi].data() + s.payload_offset, s.size);
            sdts += s.duration;
        }
    }

    char line[512];
    std::snprintf(line, sizeof(line),
        "clip %llu fmp4 size=%llu track=%u timescale=%u sidx_refs=%llu frags=%llu samples=%llu sha256=%s\n",
        (unsigned long long)clip_id, (unsigned long long)full.v.size(), track_id, timescale,
        (unsigned long long)sidx_sz_dur.size(), (unsigned long long)frag_specs.size(),
        (unsigned long long)total_samples, sha.hex().c_str());

    return {std::move(full.v), std::string(line)};
}

// --- Malformed Generators (64 VOD + 64 fMP4/SIDX = 128) ---
std::vector<uint8_t> make_small_valid_vod() {
    VodFileSpec spec;
    spec.movie_timescale = 1000;
    spec.movie_duration = 1000;
    spec.mdat_first = false;
    spec.two_mdats = false;
    VodTrackSpec vtr{};
    vtr.id = 1;
    vtr.is_video = true;
    vtr.codec = BOX_AVC1;
    vtr.timescale = 90000;
    vtr.width = 640;
    vtr.height = 360;
    vtr.rotation = 0;
    vtr.use_co64 = false;
    vtr.fixed_stsz = false;
    vtr.has_ctts = true;
    vtr.signed_ctts = false;
    vtr.has_stss = true;
    vtr.has_edits = false;
    vtr.sample_entry = make_avc1_entry(640, 360, false);
    for (uint32_t i = 0; i < 8; ++i) {
        vtr.samples.push_back(VodSampleSpec{0, 32, uint64_t(i) * 3000, 3000, 0, i % 4 == 0});
        if (i % 4 == 0) vtr.stss.push_back(i + 1);
    }
    vtr.stts.push_back({8, 3000});
    vtr.ctts.push_back({8, 0});
    vtr.chunk_counts = {4, 4};
    vtr.media_duration = 24000;
    spec.tracks.push_back(std::move(vtr));
    spec.mdat1_payload.assign(256, 0x5a);

    Buf ftyp;
    size_t fb = ftyp.start_box(BOX_FTYP);
    ftyp.u32(0x69736f36U); ftyp.u32(0); ftyp.u32(0x69736f36U); ftyp.u32(0x6d703431U);
    ftyp.close_box(fb);
    std::vector<std::vector<uint64_t>> dummy = {{0, 0}};
    uint64_t moov_sz = build_moov(spec, dummy).size();
    uint64_t m1_body = ftyp.v.size() + moov_sz + 8;
    std::vector<std::vector<uint64_t>> real = {{m1_body, m1_body + 128}};
    auto moov = build_moov(spec, real);
    Buf out;
    out.bytes(ftyp.v);
    out.bytes(moov);
    size_t m1 = out.start_box(BOX_MDAT);
    out.bytes(spec.mdat1_payload);
    out.close_box(m1);
    return out.v;
}

std::vector<uint8_t> make_small_valid_fmp4() {
    auto se = make_avc1_entry(640, 360, false);
    auto init = build_fmp4_init(1, 90000, true, 640, 360, se, 3000, 0, 0x01010000U);
    Buf fb;
    size_t moof = fb.start_box(BOX_MOOF);
    size_t mfhd = fb.full_box(BOX_MFHD, 0); fb.u32(1); fb.close_box(mfhd);
    size_t traf = fb.start_box(BOX_TRAF);
    size_t tfhd = fb.full_box(BOX_TFHD, 0x020000U); fb.u32(1); fb.close_box(tfhd);
    size_t tfdt = fb.full_box(BOX_TFDT, 0x01000000U); fb.u64(0); fb.close_box(tfdt);
    size_t trun = fb.full_box(BOX_TRUN, 0x00000701U);
    fb.u32(4);
    size_t doff = fb.v.size(); fb.u32(0);
    for (int i = 0; i < 4; ++i) { fb.u32(3000); fb.u32(32); fb.u32(i == 0 ? 0x02000000U : 0x01010000U); }
    fb.close_box(trun); fb.close_box(traf); fb.close_box(moof);
    fb.set_u32(doff, uint32_t(fb.v.size() + 8));
    size_t mdat = fb.start_box(BOX_MDAT);
    fb.zeros(128);
    fb.close_box(mdat);

    auto sidx = build_sidx(1, 90000, 0, 0, false, {{uint32_t(fb.v.size()), 12000}}, {1});
    Buf out;
    out.bytes(init);
    out.bytes(sidx);
    out.bytes(fb.v);
    return out.v;
}

size_t find_fourcc(const std::vector<uint8_t>& b, uint32_t cc, size_t start = 0) {
    uint8_t pat[4] = {uint8_t(cc >> 24), uint8_t(cc >> 16), uint8_t(cc >> 8), uint8_t(cc)};
    for (size_t i = start; i + 4 <= b.size(); ++i) {
        if (std::memcmp(b.data() + i, pat, 4) == 0) return i;
    }
    return std::string::npos;
}

void set_be32(std::vector<uint8_t>& b, size_t at, uint32_t v) {
    b[at] = uint8_t(v >> 24); b[at + 1] = uint8_t(v >> 16);
    b[at + 2] = uint8_t(v >> 8); b[at + 3] = uint8_t(v);
}

std::vector<uint8_t> generate_bad_vod(uint64_t idx, SplitMix64& rng) {
    auto v = make_small_valid_vod();
    if (idx < 16) {
        // Zero / overflow 64-bit largesize boxes and tiny box sizes
        switch (idx % 8) {
            case 0: { // largesize == 0
                Buf b; b.u32(1); b.u32(BOX_FREE); b.u64(0); b.bytes(v); return b.v;
            }
            case 1: { // largesize == 15 (< 16 header)
                Buf b; b.u32(1); b.u32(BOX_FREE); b.u64(15); b.bytes(v); return b.v;
            }
            case 2: { // largesize == UINT64_MAX overflow
                Buf b; b.u32(1); b.u32(BOX_FREE); b.u64(0xffffffffffffffffULL); b.bytes(v); return b.v;
            }
            case 3: { // largesize > file_size
                Buf b; b.u32(1); b.u32(BOX_MOOV); b.u64(v.size() + 4096 + idx); b.bytes(v); return b.v;
            }
            case 4: { // short_size == 1 truncated (<16 bytes)
                Buf b; b.u32(1); b.u32(BOX_FTYP); b.u32(0); return b.v;
            }
            case 5: { // short_size in 2..7
                Buf b; b.u32(uint32_t(2 + (idx % 6))); b.u32(BOX_FTYP); b.bytes(v); return b.v;
            }
            case 6: { // uuid box size < 24
                Buf b; b.u32(20); b.u32(BOX_UUID); b.zeros(12); b.bytes(v); return b.v;
            }
            default: { // sample entry size == 0 inside stsd
                size_t p = find_fourcc(v, BOX_AVC1);
                if (p != std::string::npos && p >= 4) set_be32(v, p - 4, 0);
                return v;
            }
        }
    } else if (idx < 40) {
        // Overlapping / out-of-bounds mdat offsets & bad sample tables
        switch ((idx - 16) % 8) {
            case 0: { // stco chunk offset points into ftyp (offset 4)
                size_t p = find_fourcc(v, BOX_STCO);
                set_be32(v, p + 12, 4);
                return v;
            }
            case 1: { // stco chunk offset points past EOF
                size_t p = find_fourcc(v, BOX_STCO);
                set_be32(v, p + 12, uint32_t(v.size() + 100));
                return v;
            }
            case 2: { // stsz sample size overflows past mdat end
                size_t p = find_fourcc(v, BOX_STSZ);
                set_be32(v, p + 16, 4096);
                return v;
            }
            case 3: { // stts total samples != stsz count
                size_t p = find_fourcc(v, BOX_STTS);
                set_be32(v, p + 12, 7);
                return v;
            }
            case 4: { // ctts total samples != stsz count
                size_t p = find_fourcc(v, BOX_CTTS);
                set_be32(v, p + 12, 9);
                return v;
            }
            case 5: { // stsc samples_per_chunk == 0
                size_t p = find_fourcc(v, BOX_STSC);
                set_be32(v, p + 16, 0);
                return v;
            }
            case 6: { // stss non-monotonic / duplicate sync index
                size_t p = find_fourcc(v, BOX_STSS);
                set_be32(v, p + 12, 5);
                set_be32(v, p + 16, 5);
                return v;
            }
            default: { // stco offset lands inside mdat header (before mdat body)
                size_t m = find_fourcc(v, BOX_MDAT);
                size_t p = find_fourcc(v, BOX_STCO);
                set_be32(v, p + 12, uint32_t(m - 2));
                return v;
            }
        }
    } else {
        // Cyclic / excessive container nesting & structural errors
        switch ((idx - 40) % 8) {
            case 0: { // Excessive top-level boxes (> 2048 limit)
                Buf b;
                for (int i = 0; i < 2100; ++i) { b.u32(8); b.u32(BOX_FREE); }
                b.bytes(v);
                return b.v;
            }
            case 1: { // Deeply nested udta boxes with truncated inner box extending past parent
                Buf b;
                size_t inner = 64;
                uint32_t depth = uint32_t(24 + (idx % 16));
                for (uint32_t d = 0; d < depth; ++d) {
                    b.u32(uint32_t(inner + (depth - d) * 8));
                    b.u32(BOX_UDTA);
                }
                b.u32(99999); b.u32(BOX_MOOV); // truncated inner box
                b.zeros(16);
                return b.v;
            }
            case 2: { // Duplicate moov
                size_t mp = find_fourcc(v, BOX_MOOV) - 4;
                uint32_t msz = rd32(v.data() + mp);
                v.insert(v.end(), v.begin() + mp, v.begin() + mp + msz);
                return v;
            }
            case 3: { // Missing moov (renamed to free)
                size_t mp = find_fourcc(v, BOX_MOOV);
                set_be32(v, mp, BOX_FREE);
                return v;
            }
            case 4: { // mvhd timescale == 0
                size_t p = find_fourcc(v, BOX_MVHD);
                set_be32(v, p + 24, 0);
                return v;
            }
            case 5: { // tkhd track_id == 0
                size_t p = find_fourcc(v, BOX_TKHD);
                set_be32(v, p + 24, 0);
                return v;
            }
            case 6: { // moof present in VOD file
                Buf b; b.bytes(v); b.u32(8); b.u32(BOX_MOOF);
                return b.v;
            }
            default: { // Truncated mid-file (cut inside moov)
                size_t cut = v.size() / 3 + (rng.next() % 17);
                v.resize(std::min(v.size() - 1, cut));
                return v;
            }
        }
    }
}

std::vector<uint8_t> generate_bad_fmp4(uint64_t idx, SplitMix64& rng) {
    auto v = make_small_valid_fmp4();
    if (idx < 16) {
        // Zero / overflow 64-bit largesize boxes in fMP4
        switch (idx % 8) {
            case 0: { Buf b; b.u32(1); b.u32(BOX_FTYP); b.u64(0); b.bytes(v); return b.v; }
            case 1: { Buf b; b.u32(1); b.u32(BOX_FTYP); b.u64(12); b.bytes(v); return b.v; }
            case 2: { Buf b; b.u32(1); b.u32(BOX_FTYP); b.u64(0xfffffffffffffffeULL); b.bytes(v); return b.v; }
            case 3: {
                size_t p = find_fourcc(v, BOX_MOOF) - 4;
                Buf b; b.bytes(v.data(), p);
                b.u32(1); b.u32(BOX_MOOF); b.u64(v.size() + 8192);
                b.bytes(v.data() + p + 8, v.size() - p - 8);
                return b.v;
            }
            case 4: { Buf b; b.u32(3); b.u32(BOX_FTYP); b.bytes(v); return b.v; }
            case 5: { Buf b; b.u32(1); b.u32(BOX_MOOF); b.u32(0); return b.v; }
            case 6: {
                // Non-ftyp first box
                set_be32(v, 4, BOX_FREE);
                return v;
            }
            default: {
                // Truncated init moov
                size_t p = find_fourcc(v, BOX_SIDX) - 4;
                v.resize(p - 12);
                return v;
            }
        }
    } else if (idx < 40) {
        // Truncated trun sample counts & bad tfhd/tfdt/trun
        switch ((idx - 16) % 8) {
            case 0: { // trun sample_count inflated to 500
                size_t p = find_fourcc(v, BOX_TRUN);
                set_be32(v, p + 8, 500);
                return v;
            }
            case 1: { // trun negative data_offset
                size_t p = find_fourcc(v, BOX_TRUN);
                set_be32(v, p + 12, 0xfffffff0U);
                return v;
            }
            case 2: { // trun conflicting 0x404 flags
                size_t p = find_fourcc(v, BOX_TRUN);
                set_be32(v, p + 4, 0x00000705U);
                return v;
            }
            case 3: { // missing tfdt (rename tfdt -> free)
                size_t p = find_fourcc(v, BOX_TFDT);
                set_be32(v, p, BOX_FREE);
                return v;
            }
            case 4: { // tfhd track_id == 0
                size_t p = find_fourcc(v, BOX_TFHD);
                set_be32(v, p + 8, 0);
                return v;
            }
            case 5: { // tfdt + sample duration u64 overflow
                size_t p = find_fourcc(v, BOX_TFDT);
                set_be32(v, p + 8, 0xffffffffU);
                set_be32(v, p + 12, 0xfffffff0U);
                return v;
            }
            case 6: { // moof not followed by mdat (rename mdat -> free)
                size_t p = find_fourcc(v, BOX_MDAT);
                set_be32(v, p, BOX_FREE);
                return v;
            }
            default: { // truncated mdat payload
                v.resize(v.size() - 20 - (rng.next() % 40));
                return v;
            }
        }
    } else if (idx < 48) {
        // Overlapping / out-of-bounds mdat offsets in fMP4
        switch ((idx - 40) % 4) {
            case 0: { // trun data_offset points inside moof (before mdat body)
                size_t p = find_fourcc(v, BOX_TRUN);
                set_be32(v, p + 12, 16);
                return v;
            }
            case 1: { // trun data_offset points past mdat end
                size_t p = find_fourcc(v, BOX_TRUN);
                set_be32(v, p + 12, 65536);
                return v;
            }
            case 2: { // trun sample size exceeds mdat end
                size_t p = find_fourcc(v, BOX_TRUN);
                set_be32(v, p + 20, 4096); // sample 0 size
                return v;
            }
            default: { // trun omits sample_size while default_size == 0
                size_t p = find_fourcc(v, BOX_TRUN);
                set_be32(v, p + 4, 0x00000501U); // clear 0x200
                return v;
            }
        }
    } else {
        // Invalid sidx reference counts & bounds
        switch ((idx - 48) % 8) {
            case 0: { // sidx reference_count inflated beyond box size
                size_t p = find_fourcc(v, BOX_SIDX);
                v[p + 26] = 0; v[p + 27] = 20; // ref_count = 20
                return v;
            }
            case 1: { // sidx reference_count == 0 with trailing 12 bytes
                size_t p = find_fourcc(v, BOX_SIDX);
                v[p + 26] = 0; v[p + 27] = 0;
                return v;
            }
            case 2: { // sidx timescale == 0
                size_t p = find_fourcc(v, BOX_SIDX);
                set_be32(v, p + 12, 0);
                return v;
            }
            case 3: { // sidx reserved != 0
                size_t p = find_fourcc(v, BOX_SIDX);
                v[p + 24] = 0; v[p + 25] = 1;
                return v;
            }
            case 4: { // sidx version == 2 (invalid)
                size_t p = find_fourcc(v, BOX_SIDX);
                v[p + 4] = 2;
                return v;
            }
            case 5: { // sidx first_offset past EOF
                size_t p = find_fourcc(v, BOX_SIDX);
                set_be32(v, p + 20, 999999U);
                return v;
            }
            case 6: { // sidx referenced_size == 0
                size_t p = find_fourcc(v, BOX_SIDX);
                set_be32(v, p + 28, 0);
                return v;
            }
            default: { // sidx referenced_size exceeds file_size
                size_t p = find_fourcc(v, BOX_SIDX);
                set_be32(v, p + 28, 999999U);
                return v;
            }
        }
    }
}

// --- Mux Queue binary format ---
// Magic "MP4M" (4), nclips (u32), raw_size (u64), raw_bytes[raw_size]
// Per clip:
//   track_id (u32), timescale (u32), is_video (u8), width (u16), height (u16),
//   sap_type (u8), base_pts (u64), sample_entry_len (u32), sample_entry[...],
//   nfrags (u32)
//   Per frag:
//     sequence (u32), decode_time (u64), nsamp (u32)
//     Per sample: duration (u32), size (u32), flags (u32), cto (i32), payload_off (u64)

struct MuxSample {
    uint32_t duration;
    uint32_t size;
    uint32_t flags;
    int32_t cto;
    uint64_t payload_off;
};

struct MuxFrag {
    uint32_t sequence;
    uint64_t decode_time;
    std::vector<MuxSample> samples;
};

struct MuxClip {
    uint32_t track_id;
    uint32_t timescale;
    bool is_video;
    uint16_t width;
    uint16_t height;
    uint8_t sap_type;
    uint64_t base_pts;
    std::vector<uint8_t> sample_entry;
    std::vector<MuxFrag> frags;
};

struct MuxCorpus {
    std::vector<uint8_t> raw;
    std::vector<MuxClip> clips;
    uint64_t total_payload_bytes = 0;
};

MuxCorpus load_mux_corpus(const std::string& path) {
    auto b = read_file(path);
    size_t p = 0;
    auto need = [&](size_t n) {
        if (p + n > b.size()) { std::fprintf(stderr, "truncated mux_queue.bin\n"); std::exit(1); }
    };
    auto r8 = [&]() { need(1); return b[p++]; };
    auto r16 = [&]() { need(2); uint16_t x = rd16(b.data() + p); p += 2; return x; };
    auto r32 = [&]() { need(4); uint32_t x = rd32(b.data() + p); p += 4; return x; };
    auto r64 = [&]() { need(8); uint64_t x = rd64(b.data() + p); p += 8; return x; };

    if (r32() != 0x4d50344dU) { std::fprintf(stderr, "bad mux_queue.bin magic\n"); std::exit(1); }
    uint32_t nclips = r32();
    uint64_t raw_size = r64();
    need(raw_size);
    MuxCorpus c;
    c.raw.assign(b.data() + p, b.data() + p + raw_size);
    p += raw_size;
    c.clips.resize(nclips);
    for (uint32_t ci = 0; ci < nclips; ++ci) {
        auto& mc = c.clips[ci];
        mc.track_id = r32();
        mc.timescale = r32();
        mc.is_video = (r8() != 0);
        mc.width = r16();
        mc.height = r16();
        mc.sap_type = r8();
        mc.base_pts = r64();
        uint32_t se_len = r32();
        need(se_len);
        mc.sample_entry.assign(b.data() + p, b.data() + p + se_len);
        p += se_len;
        uint32_t nfrags = r32();
        mc.frags.resize(nfrags);
        for (uint32_t fi = 0; fi < nfrags; ++fi) {
            auto& mf = mc.frags[fi];
            mf.sequence = r32();
            mf.decode_time = r64();
            uint32_t nsamp = r32();
            mf.samples.resize(nsamp);
            for (uint32_t si = 0; si < nsamp; ++si) {
                auto& ms = mf.samples[si];
                ms.duration = r32();
                ms.size = r32();
                ms.flags = r32();
                ms.cto = static_cast<int32_t>(r32());
                ms.payload_off = r64();
                c.total_payload_bytes += ms.size;
            }
        }
    }
    return c;
}

void cmd_generate(const std::string& dir) {
    SplitMix64 rng(CORPUS_SEED);
    std::string gen_verdicts;
    std::string fs_verdicts;
    uint64_t total_valid_bytes = 0;

    for (uint64_t i = 0; i < VOD_TOTAL; ++i) {
        bool mdat_first = (i >= VOD_STANDARD);
        auto g = generate_vod_clip(i, mdat_first, rng);
        total_valid_bytes += g.bytes.size();
        write_file(dir + "/clip" + std::to_string(i) + ".mp4", g.bytes.data(), g.bytes.size());
        gen_verdicts += g.verdict;
        if (mdat_first) fs_verdicts += g.faststart_verdict;
    }

    for (uint64_t i = FMP4_START; i < VALID_TOTAL; ++i) {
        auto g = generate_fmp4_clip(i, rng);
        total_valid_bytes += g.bytes.size();
        write_file(dir + "/clip" + std::to_string(i) + ".mp4", g.bytes.data(), g.bytes.size());
        gen_verdicts += g.verdict;
    }

    for (uint64_t i = 0; i < BAD_VOD_COUNT; ++i) {
        auto b = generate_bad_vod(i, rng);
        write_file(dir + "/bad" + std::to_string(i) + ".mp4", b.data(), b.size());
        gen_verdicts += "bad " + std::to_string(i) + " REJECT\n";
    }
    for (uint64_t i = 0; i < BAD_FMP4_COUNT; ++i) {
        auto b = generate_bad_fmp4(i, rng);
        write_file(dir + "/bad" + std::to_string(BAD_VOD_COUNT + i) + ".mp4", b.data(), b.size());
        gen_verdicts += "bad " + std::to_string(BAD_VOD_COUNT + i) + " REJECT\n";
    }

    // Generate mux_queue.bin (24 single-track fMP4 streams, ~28 MiB payload)
    std::vector<uint8_t> raw;
    std::vector<MuxClip> clips;
    std::string mux_verdicts;
    uint64_t total_mux_payload = 0;

    for (uint32_t ci = 0; ci < MUX_CLIPS; ++ci) {
        MuxClip mc{};
        mc.track_id = 1 + (ci % 4);
        mc.is_video = (ci % 2 == 0);
        mc.timescale = mc.is_video ? 90000 : 48000;
        mc.width = mc.is_video ? ((ci % 4 == 0) ? 1920 : 1280) : 0;
        mc.height = mc.is_video ? ((ci % 4 == 0) ? 1080 : 720) : 0;
        mc.sap_type = mc.is_video ? 1 : 2;
        mc.base_pts = uint64_t(ci) * 90000ULL;
        if (mc.is_video) {
            mc.sample_entry = (ci % 4 == 0) ? make_avc1_entry(mc.width, mc.height, false)
                                            : make_av01_entry(mc.width, mc.height, false);
        } else {
            mc.sample_entry = (ci % 4 == 1) ? make_mp4a_entry(48000, 2)
                                            : make_opus_entry(2);
        }

        uint32_t nfrags = 16;
        uint64_t dts = mc.base_pts;
        Sha256 sha;
        hash_fmp4_init(sha, mc.track_id, mc.timescale, mc.is_video, mc.width, mc.height,
                       mc.sample_entry.data(), mc.sample_entry.size());
        hash_sidx_header(sha, mc.track_id, mc.timescale, mc.base_pts, 0);

        uint64_t total_samples = 0;
        std::vector<uint32_t> frag_durs;
        for (uint32_t fi = 0; fi < nfrags; ++fi) {
            MuxFrag mf{};
            mf.sequence = fi + 1;
            mf.decode_time = dts;
            uint32_t nsamp = 64;
            uint32_t fdur = 0;
            for (uint32_t si = 0; si < nsamp; ++si) {
                MuxSample ms{};
                ms.duration = mc.is_video ? 3000 : 960;
                ms.size = uint32_t(800 + (rng.next() % 700));
                // Match AP4_SegmentBuilder::WriteMediaSegment exact flags semantics
                ms.flags = mc.is_video ? (si == 0 ? 0x02000000U : 0x01010000U) : 0U;
                static const int32_t kMuxCto[4] = {0, 3000, 6000, 3000};
                ms.cto = mc.is_video ? kMuxCto[si % 4] : 0;
                ms.payload_off = raw.size();
                size_t base = raw.size();
                raw.resize(base + ms.size);
                uint64_t word = rng.next();
                for (uint32_t j = 0; j < ms.size; ++j) {
                    if ((j & 7U) == 0 && j > 0) word = rng.next();
                    raw[base + j] = uint8_t((word >> ((j & 7U) * 8)) & 0xffU);
                }
                fdur += ms.duration;
                total_mux_payload += ms.size;
                ++total_samples;
                mf.samples.push_back(ms);
            }
            frag_durs.push_back(fdur);
            dts += fdur;
            mc.frags.push_back(std::move(mf));
        }

        uint64_t pts = mc.base_pts;
        for (uint32_t fi = 0; fi < nfrags; ++fi) {
            hash_sidx_ref(sha, false, 0, frag_durs[fi], true, mc.sap_type, 0, 0, 0, pts, false);
            pts += frag_durs[fi];
        }
        for (const auto& mf : mc.frags) {
            uint64_t sdts = mf.decode_time;
            for (const auto& ms : mf.samples) {
                hash_fmp4_sample(sha, mc.track_id, sdts, ms.duration, ms.flags, ms.cto,
                                 raw.data() + ms.payload_off, ms.size);
                sdts += ms.duration;
            }
        }
        char line[512];
        std::snprintf(line, sizeof(line),
            "mux %u track=%u timescale=%u sidx_refs=%u frags=%u samples=%llu sha256=%s\n",
            ci, mc.track_id, mc.timescale, nfrags, nfrags,
            (unsigned long long)total_samples, sha.hex().c_str());
        mux_verdicts += line;
        clips.push_back(std::move(mc));
    }

    Buf mq;
    mq.u32(0x4d50344dU);
    mq.u32(uint32_t(clips.size()));
    mq.u64(raw.size());
    mq.bytes(raw);
    for (const auto& mc : clips) {
        mq.u32(mc.track_id);
        mq.u32(mc.timescale);
        mq.u8(mc.is_video ? 1 : 0);
        mq.u16(mc.width);
        mq.u16(mc.height);
        mq.u8(mc.sap_type);
        mq.u64(mc.base_pts);
        mq.u32(uint32_t(mc.sample_entry.size()));
        mq.bytes(mc.sample_entry);
        mq.u32(uint32_t(mc.frags.size()));
        for (const auto& mf : mc.frags) {
            mq.u32(mf.sequence);
            mq.u64(mf.decode_time);
            mq.u32(uint32_t(mf.samples.size()));
            for (const auto& ms : mf.samples) {
                mq.u32(ms.duration);
                mq.u32(ms.size);
                mq.u32(ms.flags);
                mq.u32(static_cast<uint32_t>(ms.cto));
                mq.u64(ms.payload_off);
            }
        }
    }
    write_file(dir + "/mux_queue.bin", mq.v.data(), mq.v.size());
    write_text(dir + "/generator.verdicts", gen_verdicts);
    write_text(dir + "/faststart_expected.verdicts", fs_verdicts);
    write_text(dir + "/mux_expected.verdicts", mux_verdicts);

    std::printf("generated 64 valid clips (%llu bytes), 128 bad clips, 24 mux streams (%llu payload bytes)\n",
        (unsigned long long)total_valid_bytes, (unsigned long long)total_mux_payload);
}

// =========================================================================
// Bento4 v1.6.0-641 Peer Driver
// =========================================================================

// Strict box framing scanner used during verify/reject validation so Bento4's
// permissive constructors never silently swallow truncated boxes.
struct TopBoxSpan {
    uint32_t kind;
    uint64_t start;
    uint64_t body;
    uint64_t end;
};

bool scan_boxes_strict(const uint8_t* data, uint64_t start, uint64_t end, uint64_t max_boxes, uint32_t depth, std::vector<TopBoxSpan>& out) {
    if (depth > MAX_CONTAINER_DEPTH) return false;
    uint64_t at = start;
    uint64_t count = 0;
    while (at < end) {
        if (++count > max_boxes) return false;
        if (end - at < 8) return false;
        uint32_t s32 = rd32(data + at);
        uint32_t kind = rd32(data + at + 4);
        uint64_t hdr = 8;
        uint64_t sz = s32;
        if (s32 == 1) {
            if (end - at < 16) return false;
            hdr = 16;
            sz = rd64(data + at + 8);
        } else if (s32 == 0) {
            sz = end - at;
        }
        if (kind == BOX_UUID) hdr += 16;
        if (sz < hdr || sz > end - at) return false;
        out.push_back({kind, at, at + hdr, at + sz});
        at += sz;
    }
    return true;
}

bool validate_nested_containers(const uint8_t* data, uint64_t start, uint64_t end, uint32_t depth) {
    if (depth > MAX_CONTAINER_DEPTH) return false;
    std::vector<TopBoxSpan> kids;
    if (!scan_boxes_strict(data, start, end, TOP_BOX_LIMIT, depth, kids)) return false;
    for (const auto& k : kids) {
        if (k.kind == BOX_MOOV || k.kind == BOX_TRAK || k.kind == BOX_MDIA ||
            k.kind == BOX_MINF || k.kind == BOX_STBL || k.kind == BOX_DINF ||
            k.kind == BOX_EDTS || k.kind == BOX_MVEX || k.kind == BOX_UDTA ||
            k.kind == BOX_MOOF || k.kind == BOX_TRAF) {
            if (!validate_nested_containers(data, k.body, k.end, depth + 1)) return false;
        }
    }
    return true;
}

struct MediaSpan {
    uint64_t start;
    uint64_t end;
};

bool in_media_spans(const std::vector<MediaSpan>& spans, uint64_t offset, uint64_t size) {
    for (const auto& s : spans) {
        if (offset >= s.start && offset <= s.end && size <= s.end - offset) return true;
    }
    return false;
}

struct MemStreamGuard {
    AP4_MemoryByteStream* s;
    explicit MemStreamGuard(AP4_MemoryByteStream* p) : s(p) {}
    ~MemStreamGuard() { if (s) s->Release(); }
    AP4_MemoryByteStream& operator*() const { return *s; }
    AP4_MemoryByteStream* operator->() const { return s; }
};

bool validate_stbl_tables(const uint8_t* data, uint64_t moov_body, uint64_t moov_end, std::vector<uint64_t>& decode_durs_out) {
    std::vector<TopBoxSpan> moov_kids;
    if (!scan_boxes_strict(data, moov_body, moov_end, TOP_BOX_LIMIT, 1, moov_kids)) return false;
    for (const auto& mk : moov_kids) {
        if (mk.kind != BOX_TRAK) continue;
        std::vector<TopBoxSpan> trak_kids, mdia_kids, minf_kids, stbl_kids;
        if (!scan_boxes_strict(data, mk.body, mk.end, TOP_BOX_LIMIT, 2, trak_kids)) return false;
        const TopBoxSpan* mdia = nullptr;
        for (const auto& x : trak_kids) if (x.kind == BOX_MDIA) mdia = &x;
        if (!mdia || !scan_boxes_strict(data, mdia->body, mdia->end, TOP_BOX_LIMIT, 3, mdia_kids)) return false;
        const TopBoxSpan* minf = nullptr;
        for (const auto& x : mdia_kids) if (x.kind == BOX_MINF) minf = &x;
        if (!minf || !scan_boxes_strict(data, minf->body, minf->end, TOP_BOX_LIMIT, 4, minf_kids)) return false;
        const TopBoxSpan* stbl = nullptr;
        for (const auto& x : minf_kids) if (x.kind == BOX_STBL) stbl = &x;
        if (!stbl || !scan_boxes_strict(data, stbl->body, stbl->end, TOP_BOX_LIMIT, 5, stbl_kids)) return false;

        const TopBoxSpan *stsd = nullptr, *stts = nullptr, *ctts = nullptr, *stsc = nullptr, *stsz = nullptr, *stss = nullptr, *stco = nullptr, *co64 = nullptr;
        for (const auto& x : stbl_kids) {
            if (x.kind == BOX_STSD) stsd = &x;
            else if (x.kind == BOX_STTS) stts = &x;
            else if (x.kind == BOX_CTTS) ctts = &x;
            else if (x.kind == BOX_STSC) stsc = &x;
            else if (x.kind == BOX_STSZ) stsz = &x;
            else if (x.kind == BOX_STSS) stss = &x;
            else if (x.kind == BOX_STCO) stco = &x;
            else if (x.kind == BOX_CO64) co64 = &x;
        }
        if (!stsd || !stts || !stsc || !stsz || (!stco && !co64)) return false;
        if (stsd->end - stsd->body < 16 || rd32(data + stsd->body + 4) != 1) return false;
        if (rd32(data + stsd->body + 8) == 0) return false;
        if (stsz->end - stsz->body < 12) return false;
        uint32_t fixed_sz = rd32(data + stsz->body + 4);
        uint32_t sample_count = rd32(data + stsz->body + 8);
        if (fixed_sz == 0 && stsz->end - stsz->body - 12 != uint64_t(sample_count) * 4) return false;
        if (fixed_sz != 0 && stsz->end - stsz->body != 12) return false;

        if (stts->end - stts->body < 8) return false;
        uint32_t stts_n = rd32(data + stts->body + 4);
        if (stts->end - stts->body - 8 != uint64_t(stts_n) * 8) return false;
        uint64_t stts_tot = 0, decode_dur = 0;
        for (uint32_t i = 0; i < stts_n; ++i) {
            uint32_t c = rd32(data + stts->body + 8 + uint64_t(i) * 8);
            uint32_t d = rd32(data + stts->body + 12 + uint64_t(i) * 8);
            if (c == 0) return false;
            stts_tot += c;
            decode_dur += uint64_t(c) * uint64_t(d);
        }
        if (stts_tot != sample_count) return false;
        decode_durs_out.push_back(decode_dur);

        if (ctts) {
            if (ctts->end - ctts->body < 8) return false;
            uint32_t ctts_n = rd32(data + ctts->body + 4);
            if (ctts->end - ctts->body - 8 != uint64_t(ctts_n) * 8) return false;
            uint64_t ctts_tot = 0;
            for (uint32_t i = 0; i < ctts_n; ++i) {
                uint32_t c = rd32(data + ctts->body + 8 + uint64_t(i) * 8);
                if (c == 0) return false;
                ctts_tot += c;
            }
            if (ctts_tot != sample_count) return false;
        }
        if (stss) {
            if (stss->end - stss->body < 8) return false;
            uint32_t stss_n = rd32(data + stss->body + 4);
            if (stss->end - stss->body - 8 != uint64_t(stss_n) * 4) return false;
            uint32_t prev = 0;
            for (uint32_t i = 0; i < stss_n; ++i) {
                uint32_t k = rd32(data + stss->body + 8 + uint64_t(i) * 4);
                if (k <= prev || k > sample_count) return false;
                prev = k;
            }
        }
        const TopBoxSpan* chunks_box = stco ? stco : co64;
        uint64_t cstride = stco ? 4 : 8;
        if (chunks_box->end - chunks_box->body < 8) return false;
        uint32_t chunk_count = rd32(data + chunks_box->body + 4);
        if (chunks_box->end - chunks_box->body - 8 != uint64_t(chunk_count) * cstride) return false;

        if (stsc->end - stsc->body < 8) return false;
        uint32_t stsc_n = rd32(data + stsc->body + 4);
        if (stsc->end - stsc->body - 8 != uint64_t(stsc_n) * 12) return false;
        uint64_t mapped = 0;
        uint32_t expect_first = 1;
        for (uint32_t i = 0; i < stsc_n; ++i) {
            uint64_t at = stsc->body + 8 + uint64_t(i) * 12;
            uint32_t fc = rd32(data + at);
            uint32_t spc = rd32(data + at + 4);
            uint32_t sdi = rd32(data + at + 8);
            if (fc != expect_first || spc == 0 || sdi != 1) return false;
            uint32_t end_chunk = (i + 1 == stsc_n) ? (chunk_count + 1) : rd32(data + at + 12);
            if (end_chunk <= expect_first || end_chunk > chunk_count + 1) return false;
            mapped += uint64_t(end_chunk - expect_first) * uint64_t(spc);
            expect_first = end_chunk;
        }
        if (mapped != sample_count) return false;
    }
    return true;
}

// Verify VOD clip using Bento4 AP4_File + AP4_Movie + AP4_Track + AP4_AtomSampleTable
bool bento4_verify_vod(const std::vector<uint8_t>& buf, uint64_t clip_id, const char* prefix, bool require_moov_first, std::string& verdict_out) {
    std::vector<TopBoxSpan> top;
    if (!scan_boxes_strict(buf.data(), 0, buf.size(), TOP_BOX_LIMIT, 0, top)) return false;
    int moov_count = 0;
    uint64_t moov_start = 0, moov_body = 0, moov_end = 0, first_mdat = UINT64_MAX;
    std::vector<MediaSpan> mdats;
    for (const auto& b : top) {
        if (b.kind == BOX_MOOV) {
            if (++moov_count > 1) return false;
            moov_start = b.start;
            moov_body = b.body;
            moov_end = b.end;
            if (!validate_nested_containers(buf.data(), b.body, b.end, 1)) return false;
        } else if (b.kind == BOX_MDAT) {
            if (first_mdat == UINT64_MAX) first_mdat = b.start;
            mdats.push_back({b.body, b.end});
        } else if (b.kind == BOX_MOOF) {
            return false;
        }
    }
    if (moov_count != 1 || mdats.empty()) return false;
    if (require_moov_first && moov_start >= first_mdat) return false;
    std::vector<uint64_t> decode_durs;
    if (!validate_stbl_tables(buf.data(), moov_body, moov_end, decode_durs)) return false;

    MemStreamGuard stream(new AP4_MemoryByteStream(buf.data(), AP4_Size(buf.size())));
    AP4_File file(*stream, /*moov_only=*/true);
    AP4_Movie* movie = file.GetMovie();
    if (!movie) return false;
    AP4_MvhdAtom* mvhd = movie->GetMvhdAtom();
    if (!mvhd || mvhd->GetTimeScale() == 0) return false;
    if (require_moov_first && !file.IsMoovBeforeMdat()) return false;

    auto& tracks = movie->GetTracks();
    if (tracks.ItemCount() == 0 || tracks.ItemCount() != decode_durs.size()) return false;

    Sha256 sha;
    uint64_t total_samples = 0;
    size_t ti = 0;
    for (AP4_List<AP4_Track>::Item* item = tracks.FirstItem(); item; item = item->GetNext(), ++ti) {
        AP4_Track* track = item->GetData();
        if (!track || track->GetId() == 0 || track->GetMediaTimeScale() == 0) return false;
        AP4_TrakAtom* trak = track->UseTrakAtom();
        if (!trak) return false;
        AP4_ContainerAtom* stbl = AP4_DYNAMIC_CAST(AP4_ContainerAtom, trak->FindChild("mdia/minf/stbl"));
        if (!stbl) return false;
        AP4_CttsAtom* ctts = AP4_DYNAMIC_CAST(AP4_CttsAtom, stbl->GetChild(AP4_ATOM_TYPE_CTTS));
        bool signed_ctts = (ctts != nullptr && ctts->GetVersion() == 1);

        AP4_SampleTable* st = track->GetSampleTable();
        if (!st) return false;
        uint32_t sample_count = st->GetSampleCount();

        AP4_SampleDescription* sd = track->GetSampleDescription(0);
        if (!sd) return false;
        uint32_t codec = sd->GetFormat();
        uint64_t kind_tag = (track->GetType() == AP4_Track::TYPE_VIDEO) ? 1 : 2;
        uint64_t dim_a = 0, dim_b = 0;
        if (kind_tag == 1) {
            if (auto* vsd = AP4_DYNAMIC_CAST(AP4_VideoSampleDescription, sd)) {
                dim_a = vsd->GetWidth();
                dim_b = vsd->GetHeight();
            } else {
                dim_a = track->GetWidth() >> 16;
                dim_b = track->GetHeight() >> 16;
            }
        } else {
            if (auto* asd = AP4_DYNAMIC_CAST(AP4_AudioSampleDescription, sd)) {
                dim_a = asd->GetChannelCount();
                dim_b = asd->GetSampleRate();
            }
        }

        hash_vod_track_header(
            sha, track->GetId(), kind_tag, codec, track->GetMediaTimeScale(),
            track->GetMediaDuration(), sample_count, decode_durs[ti], dim_a, dim_b
        );

        AP4_Sample sample;
        for (AP4_Ordinal si = 0; si < sample_count; ++si) {
            if (AP4_FAILED(st->GetSample(si, sample))) return false;
            uint64_t off = sample.GetOffset();
            uint32_t sz = sample.GetSize();
            if (!in_media_spans(mdats, off, sz)) return false;
            int64_t cto = signed_ctts ? int64_t(static_cast<int32_t>(sample.GetCtsDelta()))
                                      : int64_t(uint64_t(sample.GetCtsDelta()));
            hash_vod_sample(sha, track->GetId(), off, sz, sample.GetDts(), sample.GetDuration(),
                            cto, sample.IsSync(), buf.data() + off);
            ++total_samples;
        }
    }

    verdict_out = format_vod_verdict(
        prefix, clip_id, require_moov_first, buf.size(),
        mvhd->GetTimeScale(), mvhd->GetDuration(),
        tracks.ItemCount(), total_samples, sha.hex()
    );
    return true;
}

// Verify fMP4 clip using Bento4 AP4_File + AP4_SidxAtom + AP4_MovieFragment + AP4_TrunAtom
bool bento4_verify_fmp4(const std::vector<uint8_t>& buf, const char* prefix, uint64_t clip_id, bool is_mux_verdict, std::string& verdict_out) {
    std::vector<TopBoxSpan> top;
    if (!scan_boxes_strict(buf.data(), 0, buf.size(), TOP_BOX_LIMIT, 0, top)) return false;
    if (top.size() < 4 || top[0].kind != BOX_FTYP) return false;

    // Locate moov
    size_t moov_idx = 1;
    while (moov_idx < top.size() && top[moov_idx].kind != BOX_MOOV) {
        if (top[moov_idx].kind == BOX_MOOF || top[moov_idx].kind == BOX_MDAT) return false;
        ++moov_idx;
    }
    if (moov_idx >= top.size()) return false;
    if (!validate_nested_containers(buf.data(), top[moov_idx].body, top[moov_idx].end, 1)) return false;

    MemStreamGuard stream(new AP4_MemoryByteStream(buf.data(), AP4_Size(buf.size())));
    AP4_File file(*stream, /*moov_only=*/true);
    AP4_Movie* movie = file.GetMovie();
    if (!movie || movie->GetTracks().ItemCount() != 1) return false;
    AP4_Track* track = movie->GetTracks().FirstItem()->GetData();
    if (!track || track->GetId() == 0 || track->GetMediaTimeScale() == 0) return false;

    AP4_ContainerAtom* mvex = AP4_DYNAMIC_CAST(AP4_ContainerAtom, movie->GetMoovAtom()->GetChild(AP4_ATOM_TYPE_MVEX));
    if (!mvex) return false;
    AP4_TrexAtom* trex = nullptr;
    for (auto* it = mvex->GetChildren().FirstItem(); it; it = it->GetNext()) {
        if (auto* t = AP4_DYNAMIC_CAST(AP4_TrexAtom, it->GetData())) {
            if (t->GetTrackId() == track->GetId()) { trex = t; break; }
        }
    }
    if (!trex || trex->GetDefaultSampleDescriptionIndex() != 1) return false;

    // Extract raw sample entry bytes from moov stsd
    AP4_TrakAtom* trak = track->UseTrakAtom();
    AP4_ContainerAtom* stsd = trak ? AP4_DYNAMIC_CAST(AP4_ContainerAtom, trak->FindChild("mdia/minf/stbl/stsd")) : nullptr;
    if (!stsd || stsd->GetChildren().ItemCount() != 1) return false;
    MemStreamGuard se_out(new AP4_MemoryByteStream());
    stsd->GetChildren().FirstItem()->GetData()->Write(*se_out);
    bool is_video = (track->GetType() == AP4_Track::TYPE_VIDEO);
    uint16_t w = is_video ? uint16_t(track->GetWidth() >> 16) : 0;
    uint16_t h = is_video ? uint16_t(track->GetHeight() >> 16) : 0;

    Sha256 sha;
    hash_fmp4_init(sha, track->GetId(), track->GetMediaTimeScale(), is_video, w, h, se_out->GetData(), se_out->GetDataSize());

    // Next box must be sidx
    size_t bi = moov_idx + 1;
    if (bi >= top.size() || top[bi].kind != BOX_SIDX) return false;
    const auto& sidx_span = top[bi];
    // Raw sidx strict checks (Bento4 constructor silently returns on mismatch)
    if (sidx_span.end - sidx_span.body < 24) return false;
    uint32_t sidx_vf = rd32(buf.data() + sidx_span.body);
    if (sidx_vf != 0 && sidx_vf != 0x01000000U) return false;
    uint64_t count_at = (sidx_vf == 0) ? (sidx_span.body + 22) : (sidx_span.body + 30);
    if (sidx_span.end < count_at + 2) return false;
    uint16_t sidx_reserved = rd16(buf.data() + count_at - 2);
    uint16_t sidx_count = rd16(buf.data() + count_at);
    if (sidx_reserved != 0 || sidx_span.end - (count_at + 2) != uint64_t(sidx_count) * 12) return false;

    stream->Seek(sidx_span.start);
    AP4_Atom* sidx_raw = nullptr;
    if (AP4_FAILED(AP4_DefaultAtomFactory::Instance_.CreateAtomFromStream(*stream, sidx_raw)) || !sidx_raw) return false;
    AP4_SidxAtom* sidx = AP4_DYNAMIC_CAST(AP4_SidxAtom, sidx_raw);
    if (!sidx || sidx->GetTimeScale() == 0 || sidx->GetReferences().ItemCount() != sidx_count) {
        delete sidx_raw;
        return false;
    }
    if (sidx->GetFirstOffset() > buf.size() - sidx_span.end) {
        delete sidx_raw;
        return false;
    }

    hash_sidx_header(sha, sidx->GetReferenceId(), sidx->GetTimeScale(),
                     sidx->GetEarliestPresentationTime(), sidx->GetFirstOffset());
    uint64_t cur = sidx_span.end + sidx->GetFirstOffset();
    uint64_t pts = sidx->GetEarliestPresentationTime();
    std::vector<std::pair<uint64_t, uint64_t>> expected_frag_ranges;
    for (AP4_Cardinal i = 0; i < sidx->GetReferences().ItemCount(); ++i) {
        const auto& r = sidx->GetReferences()[i];
        if (r.m_ReferencedSize == 0 || r.m_ReferencedSize > buf.size() - cur) {
            delete sidx_raw;
            return false;
        }
        if (pts > UINT64_MAX - r.m_SubsegmentDuration) {
            delete sidx_raw;
            return false;
        }
        expected_frag_ranges.push_back({cur, cur + r.m_ReferencedSize});
        hash_sidx_ref(sha, r.m_ReferenceType != 0, r.m_ReferencedSize, r.m_SubsegmentDuration,
                      r.m_StartsWithSap, r.m_SapType, r.m_SapDeltaTime,
                      cur, cur + r.m_ReferencedSize, pts, !is_mux_verdict);
        cur += r.m_ReferencedSize;
        pts += r.m_SubsegmentDuration;
    }
    delete sidx_raw;
    ++bi;

    // Parse every moof + mdat pair
    uint64_t nfrags = 0, total_samples = 0;
    while (bi < top.size()) {
        if (bi + 1 >= top.size() || top[bi].kind != BOX_MOOF || top[bi + 1].kind != BOX_MDAT) return false;
        const auto& moof_span = top[bi];
        const auto& mdat_span = top[bi + 1];
        if (!validate_nested_containers(buf.data(), moof_span.body, moof_span.end, 1)) return false;
        if (is_mux_verdict) {
            if (nfrags >= expected_frag_ranges.size() ||
                expected_frag_ranges[nfrags].first != moof_span.start ||
                expected_frag_ranges[nfrags].second != mdat_span.end) {
                return false;
            }
        }

        // Strict raw check of traf children (tfhd first, single tfdt before trun, strict trun size)
        std::vector<TopBoxSpan> moof_kids;
        if (!scan_boxes_strict(buf.data(), moof_span.body, moof_span.end, TOP_BOX_LIMIT, 1, moof_kids)) return false;
        int traf_cnt = 0;
        for (const auto& mk : moof_kids) {
            if (mk.kind == BOX_TRAF) {
                if (++traf_cnt > 1) return false;
                std::vector<TopBoxSpan> traf_kids;
                if (!scan_boxes_strict(buf.data(), mk.body, mk.end, TOP_BOX_LIMIT, 2, traf_kids)) return false;
                if (traf_kids.empty() || traf_kids[0].kind != BOX_TFHD) return false;
                bool has_tfdt = false, has_trun = false;
                for (size_t tk = 1; tk < traf_kids.size(); ++tk) {
                    if (traf_kids[tk].kind == BOX_TFDT) {
                        if (has_tfdt || has_trun) return false;
                        has_tfdt = true;
                    } else if (traf_kids[tk].kind == BOX_TRUN) {
                        if (!has_tfdt) return false;
                        has_trun = true;
                        const auto& tr = traf_kids[tk];
                        if (tr.end - tr.body < 8) return false;
                        uint32_t vf = rd32(buf.data() + tr.body);
                        uint32_t sc = rd32(buf.data() + tr.body + 4);
                        if ((vf & ~0x01000f05U) != 0 || (vf & 0x404U) == 0x404U) return false;
                        uint64_t opt = 8 + ((vf & 1U) ? 4 : 0) + ((vf & 4U) ? 4 : 0);
                        uint64_t words = ((vf >> 8) & 1U) + ((vf >> 9) & 1U) + ((vf >> 10) & 1U) + ((vf >> 11) & 1U);
                        if (tr.end - tr.body < opt || tr.end - tr.body - opt != uint64_t(sc) * words * 4) return false;
                    }
                }
                if (!has_tfdt || !has_trun) return false;
            }
        }
        if (traf_cnt != 1) return false;

        stream->Seek(moof_span.start);
        AP4_Atom* moof_atom = nullptr;
        if (AP4_FAILED(AP4_DefaultAtomFactory::Instance_.CreateAtomFromStream(*stream, moof_atom)) || !moof_atom) return false;
        AP4_ContainerAtom* moof_container = AP4_DYNAMIC_CAST(AP4_ContainerAtom, moof_atom);
        if (!moof_container) { delete moof_atom; return false; }

        AP4_MovieFragment fragment(moof_container); // owns moof_container
        AP4_ContainerAtom* traf = nullptr;
        AP4_Array<AP4_UI32> tids;
        fragment.GetTrackIds(tids);
        if (tids.ItemCount() != 1 || tids[0] == 0) return false;
        if (AP4_FAILED(fragment.GetTrafAtom(tids[0], traf)) || !traf) return false;

        AP4_TfhdAtom* tfhd = AP4_DYNAMIC_CAST(AP4_TfhdAtom, traf->GetChild(AP4_ATOM_TYPE_TFHD));
        AP4_TfdtAtom* tfdt = AP4_DYNAMIC_CAST(AP4_TfdtAtom, traf->GetChild(AP4_ATOM_TYPE_TFDT));
        if (!tfhd || !tfdt) return false;
        uint32_t tfhd_flags = tfhd->GetFlags();
        uint32_t def_dur = (tfhd_flags & AP4_TFHD_FLAG_DEFAULT_SAMPLE_DURATION_PRESENT) ? tfhd->GetDefaultSampleDuration() : trex->GetDefaultSampleDuration();
        uint32_t def_size = (tfhd_flags & AP4_TFHD_FLAG_DEFAULT_SAMPLE_SIZE_PRESENT) ? tfhd->GetDefaultSampleSize() : trex->GetDefaultSampleSize();
        uint32_t def_flags = (tfhd_flags & AP4_TFHD_FLAG_DEFAULT_SAMPLE_FLAGS_PRESENT) ? tfhd->GetDefaultSampleFlags() : trex->GetDefaultSampleFlags();

        uint64_t dts = tfdt->GetBaseMediaDecodeTime();
        uint64_t offset = moof_span.start;

        for (auto* it = traf->GetChildren().FirstItem(); it; it = it->GetNext()) {
            if (it->GetData()->GetType() != AP4_ATOM_TYPE_TRUN) continue;
            AP4_TrunAtom* trun = AP4_DYNAMIC_CAST(AP4_TrunAtom, it->GetData());
            if (!trun) return false;
            uint32_t trun_flags = trun->GetFlags();
            if (trun_flags & AP4_TRUN_FLAG_DATA_OFFSET_PRESENT) {
                int32_t disp = trun->GetDataOffset();
                if (disp < 0) return false;
                offset = moof_span.start + uint64_t(uint32_t(disp));
            }
            if (offset < mdat_span.body || offset > mdat_span.end) return false;
            const auto& entries = trun->GetEntries();
            if ((trun_flags & AP4_TRUN_FLAG_SAMPLE_SIZE_PRESENT) == 0 && def_size == 0) return false;
            uint32_t first_flags = (trun_flags & AP4_TRUN_FLAG_FIRST_SAMPLE_FLAGS_PRESENT) ? trun->GetFirstSampleFlags() : def_flags;
            bool signed_cto = (trun->GetVersion() == 1);
            for (AP4_Cardinal si = 0; si < entries.ItemCount(); ++si) {
                const auto& e = entries[si];
                uint32_t dur = (trun_flags & AP4_TRUN_FLAG_SAMPLE_DURATION_PRESENT) ? e.sample_duration : def_dur;
                uint32_t sz = (trun_flags & AP4_TRUN_FLAG_SAMPLE_SIZE_PRESENT) ? e.sample_size : def_size;
                uint32_t fl = (trun_flags & AP4_TRUN_FLAG_SAMPLE_FLAGS_PRESENT) ? e.sample_flags : (si == 0 ? first_flags : def_flags);
                int64_t cto = 0;
                if (trun_flags & AP4_TRUN_FLAG_SAMPLE_COMPOSITION_TIME_OFFSET_PRESENT) {
                    cto = signed_cto ? int64_t(static_cast<int32_t>(e.sample_composition_time_offset))
                                     : int64_t(uint64_t(e.sample_composition_time_offset));
                }
                if (dts > UINT64_MAX - dur) return false;
                if (sz > mdat_span.end - offset) return false;
                hash_fmp4_sample(sha, tids[0], dts, dur, fl, cto, buf.data() + offset, sz);
                offset += sz;
                dts += dur;
                ++total_samples;
            }
        }
        ++nfrags;
        bi += 2;
    }

    char line[512];
    if (is_mux_verdict) {
        std::snprintf(line, sizeof(line),
            "%s %llu track=%u timescale=%u sidx_refs=%llu frags=%llu samples=%llu sha256=%s\n",
            prefix, (unsigned long long)clip_id, track->GetId(), track->GetMediaTimeScale(),
            (unsigned long long)expected_frag_ranges.size(), (unsigned long long)nfrags,
            (unsigned long long)total_samples, sha.hex().c_str());
    } else {
        std::snprintf(line, sizeof(line),
            "%s %llu fmp4 size=%llu track=%u timescale=%u sidx_refs=%llu frags=%llu samples=%llu sha256=%s\n",
            prefix, (unsigned long long)clip_id, (unsigned long long)buf.size(),
            track->GetId(), track->GetMediaTimeScale(),
            (unsigned long long)expected_frag_ranges.size(), (unsigned long long)nfrags,
            (unsigned long long)total_samples, sha.hex().c_str());
    }
    verdict_out = line;
    return true;
}

// Concrete AP4_SegmentBuilder subclass for Bento4 mux parity
class RawEntrySegmentBuilder : public AP4_SegmentBuilder {
public:
    RawEntrySegmentBuilder(AP4_Track::Type track_type,
                           AP4_UI32 track_id,
                           AP4_UI32 timescale,
                           AP4_UI16 width,
                           AP4_UI16 height,
                           AP4_UI64 media_time_origin,
                           const std::vector<uint8_t>& sample_entry)
        : AP4_SegmentBuilder(track_type, track_id, media_time_origin),
          width_(width), height_(height), sample_entry_(sample_entry) {
        m_Timescale = timescale;
    }

    AP4_Result WriteInitSegment(AP4_ByteStream& stream) override {
        AP4_Movie* movie = new AP4_Movie(m_Timescale);
        AP4_ContainerAtom* mvex = new AP4_ContainerAtom(AP4_ATOM_TYPE_MVEX);
        AP4_MehdAtom* mehd = new AP4_MehdAtom(0);
        mvex->AddChild(mehd);

        // Wrap raw sample entry box as AP4_UnknownAtom inside AP4_UnknownSampleDescription
        AP4_UI32 se_type = rd32(sample_entry_.data() + 4);
        AP4_UnknownAtom* se_atom = new AP4_UnknownAtom(
            se_type,
            sample_entry_.data() + 8,
            AP4_Size(sample_entry_.size() - 8)
        );
        AP4_UnknownSampleDescription* desc = new AP4_UnknownSampleDescription(se_atom);
        delete se_atom;

        AP4_SyntheticSampleTable* st = new AP4_SyntheticSampleTable();
        st->AddSampleDescription(desc, true);

        AP4_Track* track = new AP4_Track(
            m_TrackType,
            st,
            m_TrackId,
            m_Timescale,
            0,
            m_Timescale,
            0,
            "und",
            AP4_UI32(width_) << 16,
            AP4_UI32(height_) << 16
        );
        movie->AddTrack(track);

        AP4_TrexAtom* trex = new AP4_TrexAtom(m_TrackId, 1, 0, 0, 0);
        mvex->AddChild(trex);
        movie->GetMoovAtom()->AddChild(mvex);

        AP4_UI32 brands[3] = {AP4_FILE_BRAND_ISOM, AP4_FILE_BRAND_MP41, AP4_ATOM_TYPE('c','m','f','c')};
        AP4_FtypAtom ftyp(AP4_ATOM_TYPE('i','s','o','6'), 0, brands, 3);
        AP4_Result res = ftyp.Write(stream);
        if (AP4_SUCCEEDED(res)) {
            res = movie->GetMoovAtom()->Write(stream);
        }
        delete movie;
        return res;
    }

private:
    AP4_UI16 width_;
    AP4_UI16 height_;
    const std::vector<uint8_t>& sample_entry_;
};

// Reusable growable in-memory byte stream for Bento4 mux output
void bento4_mux_one_clip(const MuxCorpus& corpus, const MuxClip& mc, AP4_DataBuffer& out_buf, AP4_MemoryByteStream& raw_stream) {
    out_buf.SetDataSize(0);
    MemStreamGuard out(new AP4_MemoryByteStream(out_buf));
    RawEntrySegmentBuilder builder(
        mc.is_video ? AP4_Track::TYPE_VIDEO : AP4_Track::TYPE_AUDIO,
        mc.track_id, mc.timescale, mc.width, mc.height, mc.base_pts, mc.sample_entry
    );
    if (AP4_FAILED(builder.WriteInitSegment(*out))) {
        std::fprintf(stderr, "WriteInitSegment failed\n");
        std::exit(1);
    }

    // Reserve exact sidx size after init
    bool sidx_v1 = (mc.base_pts > 0xffffffffULL);
    AP4_Size sidx_size = (sidx_v1 ? 40 : 32) + AP4_Size(mc.frags.size() * 12);
    AP4_Position sidx_pos = 0;
    out->Tell(sidx_pos);
    static const uint8_t kZeroPad[512] = {};
    AP4_Size rem = sidx_size;
    while (rem > 0) {
        AP4_Size chunk = std::min(rem, AP4_Size(sizeof(kZeroPad)));
        out->Write(kZeroPad, chunk);
        rem -= chunk;
    }

    AP4_SidxAtom sidx(mc.track_id, mc.timescale, mc.base_pts, 0);
    sidx.SetReferenceCount(unsigned(mc.frags.size()));

    for (size_t fi = 0; fi < mc.frags.size(); ++fi) {
        const auto& mf = mc.frags[fi];
        AP4_Position frag_start = 0;
        out->Tell(frag_start);
        uint32_t fdur = 0;
        for (const auto& ms : mf.samples) {
            AP4_Sample s(raw_stream, ms.payload_off, ms.size, ms.duration, 0,
                         0, uint32_t(ms.cto), (ms.flags & 0x00010000U) == 0);
            builder.AddSample(s);
            fdur += ms.duration;
        }
        if (AP4_FAILED(builder.WriteMediaSegment(*out, mf.sequence))) {
            std::fprintf(stderr, "WriteMediaSegment failed\n");
            std::exit(1);
        }
        AP4_Position frag_end = 0;
        out->Tell(frag_end);
        AP4_SidxAtom::Reference ref;
        ref.m_ReferenceType = 0;
        ref.m_ReferencedSize = AP4_UI32(frag_end - frag_start);
        ref.m_SubsegmentDuration = fdur;
        ref.m_StartsWithSap = true;
        ref.m_SapType = mc.sap_type;
        ref.m_SapDeltaTime = 0;
        sidx.SetReference(unsigned(fi), ref);
    }

    AP4_Position final_end = 0;
    out->Tell(final_end);
    out->Seek(sidx_pos);
    if (AP4_FAILED(sidx.Write(*out))) {
        std::fprintf(stderr, "sidx.Write failed\n");
        std::exit(1);
    }
    out->Seek(final_end);
}

void cmd_verify(const std::string& dir) {
    std::string verdicts;
    for (uint64_t i = 0; i < VOD_TOTAL; ++i) {
        auto buf = read_file(dir + "/clip" + std::to_string(i) + ".mp4");
        std::string v;
        if (!bento4_verify_vod(buf, i, "clip", false, v)) {
            std::fprintf(stderr, "Bento4 failed VOD clip %llu\n", (unsigned long long)i);
            std::exit(1);
        }
        verdicts += v;
    }
    for (uint64_t i = FMP4_START; i < VALID_TOTAL; ++i) {
        auto buf = read_file(dir + "/clip" + std::to_string(i) + ".mp4");
        std::string v;
        if (!bento4_verify_fmp4(buf, "clip", i, false, v)) {
            std::fprintf(stderr, "Bento4 failed fMP4 clip %llu\n", (unsigned long long)i);
            std::exit(1);
        }
        verdicts += v;
    }
    for (uint64_t i = 0; i < BAD_VOD_COUNT; ++i) {
        auto buf = read_file(dir + "/bad" + std::to_string(i) + ".mp4");
        std::string v;
        if (bento4_verify_vod(buf, i, "bad", false, v)) {
            std::fprintf(stderr, "Bento4 ACCEPTED bad VOD %llu\n", (unsigned long long)i);
            std::exit(1);
        }
        verdicts += "bad " + std::to_string(i) + " REJECT\n";
    }
    for (uint64_t i = 0; i < BAD_FMP4_COUNT; ++i) {
        uint64_t id = BAD_VOD_COUNT + i;
        auto buf = read_file(dir + "/bad" + std::to_string(id) + ".mp4");
        std::string v;
        if (bento4_verify_fmp4(buf, "bad", id, false, v)) {
            std::fprintf(stderr, "Bento4 ACCEPTED bad fMP4 %llu\n", (unsigned long long)id);
            std::exit(1);
        }
        verdicts += "bad " + std::to_string(id) + " REJECT\n";
    }
    write_text(dir + "/peer.verdicts", verdicts);

    // Self-mux all 24 streams and verify with Bento4
    auto corpus = load_mux_corpus(dir + "/mux_queue.bin");
    MemStreamGuard raw_stream(new AP4_MemoryByteStream(corpus.raw.data(), AP4_Size(corpus.raw.size())));
    std::string self_mux;
    for (size_t i = 0; i < corpus.clips.size(); ++i) {
        AP4_DataBuffer out_buf;
        out_buf.Reserve(2 * 1024 * 1024);
        bento4_mux_one_clip(corpus, corpus.clips[i], out_buf, *raw_stream);
        std::vector<uint8_t> bytes(out_buf.GetData(), out_buf.GetData() + out_buf.GetDataSize());
        write_file(dir + "/peer_mux_" + std::to_string(i) + ".mp4", bytes.data(), bytes.size());
        std::string v;
        if (!bento4_verify_fmp4(bytes, "mux", i, true, v)) {
            std::fprintf(stderr, "Bento4 self-mux verify failed on %zu\n", i);
            std::exit(1);
        }
        self_mux += v;
    }
    write_text(dir + "/peer_self_mux.verdicts", self_mux);
}

void cmd_cross(const std::string& dir) {
    // 1. Cross-verify Hirsel's faststart-relocated clips (20..39)
    std::string fs_cross;
    for (uint64_t i = VOD_STANDARD; i < VOD_TOTAL; ++i) {
        auto buf = read_file(dir + "/faststart_" + std::to_string(i) + ".mp4");
        std::string v;
        if (!bento4_verify_vod(buf, i, "faststart", true, v)) {
            std::fprintf(stderr, "Bento4 faststart cross failed on clip %llu\n", (unsigned long long)i);
            std::exit(1);
        }
        fs_cross += v;
    }
    write_text(dir + "/peer_faststart_cross.verdicts", fs_cross);

    // 2. Cross-verify Hirsel's muxed fMP4 clips (0..23)
    std::string mux_cross;
    for (uint64_t i = 0; i < MUX_CLIPS; ++i) {
        auto buf = read_file(dir + "/hirsel_mux_" + std::to_string(i) + ".mp4");
        std::string v;
        if (!bento4_verify_fmp4(buf, "mux", i, true, v)) {
            std::fprintf(stderr, "Bento4 mux cross failed on clip %llu\n", (unsigned long long)i);
            std::exit(1);
        }
        mux_cross += v;
    }
    write_text(dir + "/peer_cross.verdicts", mux_cross);
}

// --- Timed Row 1: vod (video_probe + vod_samples across 40 VOD clips) ---
void cmd_vod(const std::string& dir, const std::string& ctl_dir) {
    std::vector<std::vector<uint8_t>> clips;
    clips.reserve(VOD_TOTAL);
    for (uint64_t i = 0; i < VOD_TOTAL; ++i) {
        clips.push_back(read_file(dir + "/clip" + std::to_string(i) + ".mp4"));
    }

    uint64_t total_samples = 0;
    uint32_t crc = 0;
    perf_ctl(ctl_dir, "enable\n");
    uint64_t begin = mono_ns();
    for (uint64_t ci = 0; ci < VOD_TOTAL; ++ci) {
        const auto& buf = clips[ci];
        MemStreamGuard stream(new AP4_MemoryByteStream(buf.data(), AP4_Size(buf.size())));
        AP4_File file(*stream, /*moov_only=*/true);
        AP4_Movie* movie = file.GetMovie();
        AP4_MvhdAtom* mvhd = movie->GetMvhdAtom();
        crc = crc_u64(crc, mvhd->GetTimeScale());
        crc = crc_u64(crc, mvhd->GetDuration());
        auto& tracks = movie->GetTracks();
        crc = crc_u64(crc, tracks.ItemCount());
        for (auto* item = tracks.FirstItem(); item; item = item->GetNext()) {
            AP4_Track* track = item->GetData();
            AP4_TrakAtom* trak = track->UseTrakAtom();
            AP4_ContainerAtom* stbl = AP4_DYNAMIC_CAST(AP4_ContainerAtom, trak->FindChild("mdia/minf/stbl"));
            AP4_CttsAtom* ctts = AP4_DYNAMIC_CAST(AP4_CttsAtom, stbl->GetChild(AP4_ATOM_TYPE_CTTS));
            bool signed_ctts = (ctts != nullptr && ctts->GetVersion() == 1);
            AP4_SampleTable* st = track->GetSampleTable();
            AP4_Cardinal count = st->GetSampleCount();
            crc = crc_u64(crc, track->GetId());
            crc = crc_u64(crc, track->GetMediaTimeScale());
            crc = crc_u64(crc, count);
            AP4_Sample sample;
            for (AP4_Ordinal si = 0; si < count; ++si) {
                st->GetSample(si, sample);
                int64_t cto = signed_ctts ? int64_t(static_cast<int32_t>(sample.GetCtsDelta()))
                                          : int64_t(uint64_t(sample.GetCtsDelta()));
                crc = crc_vod_sample(crc, track->GetId(), sample.GetOffset(), sample.GetSize(),
                                     sample.GetDts(), sample.GetDuration(), cto, sample.IsSync());
                ++total_samples;
            }
        }
    }
    uint64_t ns = mono_ns() - begin;
    perf_ctl(ctl_dir, "disable\n");

    std::printf("{\"op\":\"vod\",\"units\":%llu,\"crc\":%u,\"kernel_ns\":%llu}\n",
        (unsigned long long)total_samples, crc, (unsigned long long)ns);
}

// --- Timed Row 2: fmp4 (read_init + read_sidx + read_fragment across 24 fMP4 clips) ---
void cmd_fmp4(const std::string& dir, const std::string& ctl_dir) {
    std::vector<std::vector<uint8_t>> clips;
    clips.reserve(FMP4_COUNT);
    uint64_t total_bytes = 0;
    for (uint64_t i = 0; i < FMP4_COUNT; ++i) {
        auto b = read_file(dir + "/clip" + std::to_string(FMP4_START + i) + ".mp4");
        total_bytes += b.size();
        clips.push_back(std::move(b));
    }

    uint32_t crc = 0;
    const uint64_t passes = 12;
    perf_ctl(ctl_dir, "enable\n");
    uint64_t begin = mono_ns();
    for (uint64_t pass = 0; pass < passes; ++pass) {
        uint32_t pass_crc = 0;
        for (uint64_t ci = 0; ci < FMP4_COUNT; ++ci) {
            const auto& buf = clips[ci];
            MemStreamGuard stream(new AP4_MemoryByteStream(buf.data(), AP4_Size(buf.size())));
            AP4_File file(*stream, /*moov_only=*/true);
            AP4_Movie* movie = file.GetMovie();
            AP4_Track* track = movie->GetTracks().FirstItem()->GetData();
            AP4_ContainerAtom* mvex = AP4_DYNAMIC_CAST(AP4_ContainerAtom, movie->GetMoovAtom()->GetChild(AP4_ATOM_TYPE_MVEX));
            AP4_TrexAtom* trex = nullptr;
            for (auto* it = mvex->GetChildren().FirstItem(); it; it = it->GetNext()) {
                if (auto* t = AP4_DYNAMIC_CAST(AP4_TrexAtom, it->GetData())) {
                    if (t->GetTrackId() == track->GetId()) { trex = t; break; }
                }
            }
            pass_crc = crc_u64(pass_crc, track->GetId());
            pass_crc = crc_u64(pass_crc, track->GetMediaTimeScale());

            AP4_Position pos = 0;
            stream->Tell(pos);
            AP4_Atom* atom = nullptr;
            // Read sidx
            if (AP4_SUCCEEDED(AP4_DefaultAtomFactory::Instance_.CreateAtomFromStream(*stream, atom)) && atom) {
                AP4_SidxAtom* sidx = AP4_DYNAMIC_CAST(AP4_SidxAtom, atom);
                AP4_Position sidx_end = 0;
                stream->Tell(sidx_end);
                uint64_t cur = sidx_end + sidx->GetFirstOffset();
                uint64_t pts = sidx->GetEarliestPresentationTime();
                for (AP4_Cardinal i = 0; i < sidx->GetReferences().ItemCount(); ++i) {
                    const auto& r = sidx->GetReferences()[i];
                    pass_crc = crc_sidx_ref(pass_crc, r.m_ReferencedSize, r.m_SubsegmentDuration, r.m_SapType, cur, pts);
                    cur += r.m_ReferencedSize;
                    pts += r.m_SubsegmentDuration;
                }
                delete atom;
            }

            // Read moof + mdat pairs
            while (AP4_SUCCEEDED(stream->Tell(pos)) && pos < buf.size()) {
                AP4_Position moof_at = pos;
                atom = nullptr;
                if (AP4_FAILED(AP4_DefaultAtomFactory::Instance_.CreateAtomFromStream(*stream, atom)) || !atom) break;
                if (atom->GetType() != AP4_ATOM_TYPE_MOOF) { delete atom; continue; }
                AP4_Position mdat_at = 0;
                stream->Tell(mdat_at);
                // Read mdat header directly to advance stream past mdat payload
                uint32_t mdat_s32 = rd32(buf.data() + mdat_at);
                uint64_t mdat_sz = (mdat_s32 == 1) ? rd64(buf.data() + mdat_at + 8) : uint64_t(mdat_s32);
                uint64_t mdat_next = mdat_at + mdat_sz;
                stream->Seek(mdat_next);

                AP4_MovieFragment fragment(AP4_DYNAMIC_CAST(AP4_ContainerAtom, atom));
                AP4_ContainerAtom* traf = nullptr;
                fragment.GetTrafAtom(track->GetId(), traf);
                AP4_TfhdAtom* tfhd = AP4_DYNAMIC_CAST(AP4_TfhdAtom, traf->GetChild(AP4_ATOM_TYPE_TFHD));
                AP4_TfdtAtom* tfdt = AP4_DYNAMIC_CAST(AP4_TfdtAtom, traf->GetChild(AP4_ATOM_TYPE_TFDT));
                uint32_t tfhd_flags = tfhd->GetFlags();
                uint32_t def_dur = (tfhd_flags & AP4_TFHD_FLAG_DEFAULT_SAMPLE_DURATION_PRESENT) ? tfhd->GetDefaultSampleDuration() : trex->GetDefaultSampleDuration();
                uint32_t def_size = (tfhd_flags & AP4_TFHD_FLAG_DEFAULT_SAMPLE_SIZE_PRESENT) ? tfhd->GetDefaultSampleSize() : trex->GetDefaultSampleSize();
                uint32_t def_flags = (tfhd_flags & AP4_TFHD_FLAG_DEFAULT_SAMPLE_FLAGS_PRESENT) ? tfhd->GetDefaultSampleFlags() : trex->GetDefaultSampleFlags();

                uint64_t dts = tfdt->GetBaseMediaDecodeTime();
                uint64_t offset = moof_at;
                for (auto* it = traf->GetChildren().FirstItem(); it; it = it->GetNext()) {
                    if (it->GetData()->GetType() != AP4_ATOM_TYPE_TRUN) continue;
                    AP4_TrunAtom* trun = AP4_DYNAMIC_CAST(AP4_TrunAtom, it->GetData());
                    uint32_t tf = trun->GetFlags();
                    if (tf & AP4_TRUN_FLAG_DATA_OFFSET_PRESENT) {
                        offset = moof_at + uint64_t(uint32_t(trun->GetDataOffset()));
                    }
                    uint32_t first_flags = (tf & AP4_TRUN_FLAG_FIRST_SAMPLE_FLAGS_PRESENT) ? trun->GetFirstSampleFlags() : def_flags;
                    bool signed_cto = (trun->GetVersion() == 1);
                    const auto& entries = trun->GetEntries();
                    for (AP4_Cardinal si = 0; si < entries.ItemCount(); ++si) {
                        const auto& e = entries[si];
                        uint32_t dur = (tf & AP4_TRUN_FLAG_SAMPLE_DURATION_PRESENT) ? e.sample_duration : def_dur;
                        uint32_t sz = (tf & AP4_TRUN_FLAG_SAMPLE_SIZE_PRESENT) ? e.sample_size : def_size;
                        uint32_t fl = (tf & AP4_TRUN_FLAG_SAMPLE_FLAGS_PRESENT) ? e.sample_flags : (si == 0 ? first_flags : def_flags);
                        int64_t cto = 0;
                        if (tf & AP4_TRUN_FLAG_SAMPLE_COMPOSITION_TIME_OFFSET_PRESENT) {
                            cto = signed_cto ? int64_t(static_cast<int32_t>(e.sample_composition_time_offset))
                                             : int64_t(uint64_t(e.sample_composition_time_offset));
                        }
                        pass_crc = crc_fmp4_sample(pass_crc, track->GetId(), dts, dur, fl, cto, buf.data() + offset, sz);
                        offset += sz;
                        dts += dur;
                    }
                }
            }
        }
        crc = pass_crc;
    }
    uint64_t ns = mono_ns() - begin;
    perf_ctl(ctl_dir, "disable\n");

    std::printf("{\"op\":\"fmp4\",\"units\":%llu,\"crc\":%u,\"kernel_ns\":%llu}\n",
        (unsigned long long)(total_bytes * passes), crc, (unsigned long long)ns);
}

// --- Timed Row 3: mux (write_init + write_sidx + write_fragment across 24 streams) ---
void cmd_mux(const std::string& dir, const std::string& ctl_dir) {
    auto corpus = load_mux_corpus(dir + "/mux_queue.bin");
    MemStreamGuard raw_stream(new AP4_MemoryByteStream(corpus.raw.data(), AP4_Size(corpus.raw.size())));
    std::vector<AP4_DataBuffer> outputs(corpus.clips.size());
    for (size_t i = 0; i < corpus.clips.size(); ++i) {
        outputs[i].Reserve(2 * 1024 * 1024);
    }

    const uint64_t passes = 4;
    perf_ctl(ctl_dir, "enable\n");
    uint64_t begin = mono_ns();
    for (uint64_t pass = 0; pass < passes; ++pass) {
        for (size_t i = 0; i < corpus.clips.size(); ++i) {
            bento4_mux_one_clip(corpus, corpus.clips[i], outputs[i], *raw_stream);
        }
    }
    uint64_t ns = mono_ns() - begin;
    perf_ctl(ctl_dir, "disable\n");

    // Outside timed window: demux outputs to compute canonical parity CRC
    uint32_t crc = 0;
    for (size_t i = 0; i < corpus.clips.size(); ++i) {
        std::vector<uint8_t> bytes(outputs[i].GetData(), outputs[i].GetData() + outputs[i].GetDataSize());
        std::string v;
        if (!bento4_verify_fmp4(bytes, "mux", i, true, v)) {
            std::fprintf(stderr, "mux output verify failed on %zu\n", i);
            std::exit(1);
        }
        crc = CRC32.update(crc, reinterpret_cast<const uint8_t*>(v.data()), v.size());
    }

    std::printf("{\"op\":\"mux\",\"units\":%llu,\"crc\":%u,\"kernel_ns\":%llu}\n",
        (unsigned long long)(corpus.total_payload_bytes * passes), crc, (unsigned long long)ns);
}

} // namespace

int main(int argc, char** argv) {
    if (argc < 3) {
        std::fprintf(stderr, "usage: peer <dir> <generate|verify|cross|vod|fmp4|mux> [ctl_dir]\n");
        return 1;
    }
    std::string dir = argv[1];
    std::string op = argv[2];
    std::string ctl_dir = (argc >= 4) ? argv[3] : "";

    if (op == "generate") { cmd_generate(dir); return 0; }
    if (op == "verify")   { cmd_verify(dir); return 0; }
    if (op == "cross")    { cmd_cross(dir); return 0; }
    if (op == "vod")      { cmd_vod(dir, ctl_dir); return 0; }
    if (op == "fmp4")     { cmd_fmp4(dir, ctl_dir); return 0; }
    if (op == "mux")      { cmd_mux(dir, ctl_dir); return 0; }
    std::fprintf(stderr, "unknown op: %s\n", op.c_str());
    return 1;
}
