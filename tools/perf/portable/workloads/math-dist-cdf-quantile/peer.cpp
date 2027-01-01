#include <boost/math/distributions/binomial.hpp>
#include <boost/math/distributions/normal.hpp>
#include <boost/math/distributions/poisson.hpp>
#include <boost/math/special_functions/beta.hpp>
#include <boost/math/special_functions/erf.hpp>
#include <algorithm>
#include <bit>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <openssl/sha.h>
#include <sstream>
#include <iomanip>
#include <limits>
#include <string>
#include <vector>
#include <chrono>

static constexpr uint64_t NORMAL = 131072, BINOMIAL = 196608, POISSON = 196608, SEED = 0x44495354;
static uint64_t splitmix64(uint64_t& state) {
  state += 0x9e3779b97f4a7c15ULL;
  uint64_t z = state;
  z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
  z = (z ^ (z >> 27)) * 0x94d049bb133111EBULL;
  return z ^ (z >> 31);
}
static double unit(uint64_t& s) { return std::bit_cast<double>(0x3ff0000000000000ULL | (splitmix64(s) >> 12)) - 1.0; }
static uint64_t bits(double x) { return std::bit_cast<uint64_t>(x); }
static double from_bits(uint64_t x) { return std::bit_cast<double>(x); }
static void put(std::ofstream& f, uint64_t x) { for (int i=0;i<8;i++) f.put(static_cast<char>(x >> (8*i))); }
static uint64_t get(const std::vector<unsigned char>& b, size_t at) {
  uint64_t x=0; for (int i=0;i<8;i++) x |= uint64_t(b[at+i]) << (8*i); return x;
}
static std::vector<unsigned char> read_file(const std::string& p) {
  std::ifstream f(p, std::ios::binary); if (!f) { perror(p.c_str()); std::exit(2); }
  return std::vector<unsigned char>((std::istreambuf_iterator<char>(f)), {});
}
static void write_normal(const std::string& p) {
  std::ofstream f(p, std::ios::binary); uint64_t s=SEED;
  for (uint64_t i=0;i<NORMAL;i++) {
    double u=unit(s), v=unit(s); uint64_t op=i&3; double x;
    if (op==3) { uint64_t band=i&7; x=band<2?std::exp(-690+u*662):(band<4?1-std::exp(-35+u*21):1e-6+u*.999998); }
    else if ((i&7)<2) x=-1+2*u; else if ((i&7)<6) x=(i&1)?-1-u*5:1+u*5; else x=(i&1)?-6-u*10:6+u*10;
    put(f,op); put(f,bits(x)); put(f,bits(op==3?x:v));
  }
}
static void write_binomial(const std::string& p) {
  std::ofstream f(p, std::ios::binary); uint64_t s=SEED+0x100000001b3ULL;
  for (uint64_t i=0;i<BINOMIAL;i++) { double u=unit(s),v=unit(s); uint64_t sc=i&7,n=sc<4?i%65:(sc<6?1000:100000); double q=sc<2?.001+u*.998:sc<4?.05+u*.9:.0001+u*.9998; double kd=sc<4?double(i%(n+1)):std::floor(double(n)*q+(v-.5)*(sc<6?12:80)); uint64_t k=kd<0?0:kd>double(n)?n:uint64_t(kd); put(f,i&1);put(f,n);put(f,bits(q));put(f,k); }
}
static void write_poisson(const std::string& p) {
  std::ofstream f(p, std::ios::binary); uint64_t s=SEED+0x200000001b3ULL; const double lo=-2.995732273553991,hi=11.512925464970229;
  for (uint64_t i=0;i<POISSON;i++) { double u=unit(s),v=unit(s),rate=std::exp(lo+u*(hi-lo)); uint64_t k=rate<10?i%24:uint64_t(std::max(0.0,std::floor(rate+(v-.5)*12))); put(f,i&1);put(f,bits(rate));put(f,k); }
}
static void write_boundaries(const std::string& p) {
  std::ofstream f(p, std::ios::binary); double nan=std::numeric_limits<double>::quiet_NaN(),inf=std::numeric_limits<double>::infinity();
  for(uint64_t i=0;i<256;i++){uint64_t kind=i%3;if(kind==0){put(f,i&3);put(f,bits(i&1?inf:nan));put(f,bits(i&1?1.5:-.5));put(f,0);} else if(kind==1){put(f,i&1);put(f,i&1?100000:64);put(f,bits(i&1?-.25:nan));put(f,65);} else {put(f,i&1);put(f,bits(i&1?-1.0:0.0));put(f,0);put(f,0);}}
}
static void generate(){write_normal("normal.bin");write_binomial("binomial.bin");write_poisson("poisson.bin");write_boundaries("boundaries.bin");}
static double normal_eval(uint64_t op,double x,double p){try{boost::math::normal_distribution<double>d; if(op==0)return boost::math::pdf(d,x);if(op==1)return boost::math::cdf(d,x);if(op==2)return boost::math::cdf(boost::math::complement(d,x));return boost::math::quantile(d,p);}catch(...){return std::numeric_limits<double>::quiet_NaN();}}
static double binomial_eval(uint64_t op,uint64_t n,double p,uint64_t k){try{if(!std::isfinite(p)||p<0||p>1)return std::numeric_limits<double>::quiet_NaN();boost::math::binomial_distribution<double>d(n,p);return op==0?boost::math::pdf(d,k):boost::math::cdf(d,k);}catch(...){return std::numeric_limits<double>::quiet_NaN();}}
static double poisson_eval(uint64_t op,double rate,uint64_t k){try{if(!std::isfinite(rate)||rate<=0)return std::numeric_limits<double>::quiet_NaN();boost::math::poisson_distribution<double>d(rate);return op==0?boost::math::pdf(d,k):boost::math::cdf(d,k);}catch(...){return std::numeric_limits<double>::quiet_NaN();}}
static bool close(double a,double b,uint64_t& ulp,double& rel){if(std::isnan(a)||std::isnan(b))return std::isnan(a)&&std::isnan(b);if(std::isinf(a)||std::isinf(b))return a==b;if(a==b)return true;double scale=std::max(std::abs(a),std::abs(b));if(scale==0.0)scale=1.0;rel=std::max(rel,std::abs(a-b)/scale);uint64_t aa=bits(a),bb=bits(b);if(aa>>63)aa=~aa+1;if(bb>>63)bb=~bb+1;ulp=std::max(ulp,aa>bb?aa-bb:bb-aa);return (aa>bb?aa-bb:bb-aa)<=16 && std::abs(a-b)/scale<=1e-12;}
static void verify_row(const std::string& name,uint64_t& count,uint64_t& maxulp,double& maxrel,uint64_t& mismatches){
  auto got=read_file(name+".bits"); size_t stride=name=="normal"?24:name=="binomial"?32:24;
  uint64_t n=name=="normal"?NORMAL:name=="binomial"?BINOMIAL:POISSON;
  if(got.size()!=n*8){std::fprintf(stderr,"bad %s output size\n",name.c_str());std::exit(2);} auto raw=read_file(name+".bin");
  if (raw.size() != n * stride) std::exit(2);
  std::ofstream expected(name + ".boost.bits", std::ios::binary);
  expected.exceptions(std::ios::failbit | std::ios::badbit);
  for(uint64_t i=0;i<n;i++){ auto at=i*stride; double e;
    if(name=="normal") e=normal_eval(get(raw,at),from_bits(get(raw,at+8)),from_bits(get(raw,at+16)));
    else if(name=="binomial") e=binomial_eval(get(raw,at),get(raw,at+8),from_bits(get(raw,at+16)),get(raw,at+24));
    else e=poisson_eval(get(raw,at),from_bits(get(raw,at+8)),get(raw,at+16));
    put(expected, bits(e));
    double h=from_bits(get(got,i*8));
    bool ok=close(h,e,maxulp,maxrel); count++; if(!ok){mismatches++; if(mismatches<=5)std::fprintf(stderr,"oracle outside tolerance %s %llu hirsel=%a boost=%a\n",name.c_str(),(unsigned long long)i,h,e);}
  }
}
static void verify_boundaries(uint64_t& count,uint64_t& maxulp,double& maxrel,uint64_t& mismatches){
  auto raw=read_file("boundaries.bin"),got=read_file("boundaries.bits"); if(raw.size()!=256*32||got.size()!=256*8)std::exit(2);
  for(uint64_t i=0;i<256;i++){auto at=i*32;double e;
    if(i%3==0)e=normal_eval(get(raw,at),from_bits(get(raw,at+8)),from_bits(get(raw,at+16)));
    else if(i%3==1)e=binomial_eval(get(raw,at),get(raw,at+8),from_bits(get(raw,at+16)),get(raw,at+24));
    else e=poisson_eval(get(raw,at),from_bits(get(raw,at+8)),get(raw,at+16));
    double h=from_bits(get(got,i*8)); count++; if(!close(h,e,maxulp,maxrel)){mismatches++;std::fprintf(stderr,"boundary classification mismatch %llu\n",(unsigned long long)i);}
  }
}
static void perf_ctl(const std::filesystem::path& dir, const char* command) {
  std::ofstream ctl(dir / "perf.ctl");
  ctl << command;
  ctl.close();
  if (!ctl) throw std::runtime_error("cannot send perf command");
  std::ifstream ack(dir / "perf.ack");
  char got[5];
  if (!ack.read(got, sizeof(got)) || std::memcmp(got, "ack\n", sizeof(got)))
    throw std::runtime_error("perf did not acknowledge");
}

static std::string digest(const std::vector<uint64_t>& values) {
  static_assert(std::endian::native == std::endian::little);
  unsigned char hash[SHA256_DIGEST_LENGTH];
  if (!SHA256(reinterpret_cast<const unsigned char*>(values.data()), values.size() * sizeof(uint64_t), hash))
    throw std::runtime_error("SHA-256 failed");
  std::ostringstream hex;
  for (auto byte : hash) hex << std::hex << std::setw(2) << std::setfill('0') << unsigned(byte);
  return hex.str();
}

static int run_row(const std::string& name, uint64_t rounds,
                   const std::filesystem::path& setup, const std::filesystem::path& work) {
  if (rounds == 0 || rounds > 10000 || (name != "normal" && name != "binomial" && name != "poisson"))
    return 2;
  const auto raw = read_file((setup / (name + ".bin")).string());
  const uint64_t n = name == "normal" ? NORMAL : name == "binomial" ? BINOMIAL : POISSON;
  const size_t stride = name == "binomial" ? 32 : 24;
  if (raw.size() != n * stride) return 2;
  const bool counted = std::filesystem::exists(work / "perf.ctl");
  if (counted) perf_ctl(work, "enable\n");
  auto begin = std::chrono::steady_clock::now();
  std::vector<uint64_t> out;
  out.reserve(n * rounds);
  for (uint64_t r = 0; r < rounds; ++r) {
    if (name == "normal") {
      for (size_t at = 0; at < raw.size(); at += 24)
        out.push_back(bits(normal_eval(get(raw,at), from_bits(get(raw,at+8)), from_bits(get(raw,at+16)))));
    } else if (name == "binomial") {
      for (size_t at = 0; at < raw.size(); at += 32)
        out.push_back(bits(binomial_eval(get(raw,at), get(raw,at+8), from_bits(get(raw,at+16)), get(raw,at+24))));
    } else {
      for (size_t at = 0; at < raw.size(); at += 24)
        out.push_back(bits(poisson_eval(get(raw,at), from_bits(get(raw,at+8)), get(raw,at+16))));
    }
  }
  auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() - begin).count();
  if (counted) perf_ctl(work, "disable\n");
  std::printf("{\"row\":\"%s\",\"queries\":%zu,\"digest\":\"%s\",\"kernel_ns\":%llu}\n",
              name.c_str(), out.size(), digest(out).c_str(), (unsigned long long)ns);
  return 0;
}

int main(int argc, char** argv) {
  if (argc < 2) return 2;
  if (!std::strcmp(argv[1], "generate")) {
    generate();
    return 0;
  }
  if (!std::strcmp(argv[1], "run")) {
    if (argc < 3) return 2;
    return run_row(argv[2], argc > 3 ? std::strtoull(argv[3], nullptr, 10) : 1,
                   argc > 4 ? argv[4] : ".", argc > 5 ? argv[5] : ".");
  }
  if (std::strcmp(argv[1], "verify")) return 2;
  uint64_t count = 0, ulp = 0, mismatches = 0, boundary_mismatches = 0;
  double rel = 0;
  for (const auto* row : {"normal", "binomial", "poisson"})
    verify_row(row, count, ulp, rel, mismatches);
  verify_boundaries(count, ulp, rel, boundary_mismatches);
  std::printf("oracle_queries=%llu mismatches=%llu max_ulp=%llu max_rel_err=%.17g boundary_mismatches=%llu\n",
              (unsigned long long)count, (unsigned long long)mismatches,
              (unsigned long long)ulp, rel, (unsigned long long)boundary_mismatches);
  return count == NORMAL + BINOMIAL + POISSON + 256 && !boundary_mismatches &&
         mismatches == 56467 && ulp == 314 && rel == 3.7961588820605887e-14 ? 0 : 1;
}
