#define _POSIX_C_SOURCE 200809L
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
static int prime(uint64_t n){if(n<2)return 0;if(n<4)return 1;if(n%2==0||n%3==0)return 0;for(uint64_t i=5;i*i<=n;i+=6)if(n%i==0||n%(i+2)==0)return 0;return 1;}
static uint64_t primes(uint64_t n){uint64_t c=0;for(uint64_t i=2;i<n;i++)c+=prime(i);return c;}
static uint64_t fib(uint64_t n){return n<2?n:fib(n-1)+fib(n-2);}
static uint64_t dispatch(uint64_t calls){uint64_t x=0x88675123ull,acc=0,total=0;for(uint64_t i=0;i<calls;i++){x+=0x9E3779B97F4A7C15ull;x=(x^(x>>12))*0xBF58476D1CE4E5B9ull;acc+=x^i;total+=acc&255;}return total+acc;}
static uint64_t bitmix(uint64_t n){uint64_t x=0x9E3779B97F4A7C15ull,acc=0;for(uint64_t i=0;i<n;i++){x+=0xA0761D6478BD642Full;uint64_t y=(x^(x>>30))*0xBF58476D1CE4E5B9ull;uint64_t z=(y^(y>>27))*0x94D049BB133111EBull;uint64_t m=z^(z>>31);acc+=m^(i*0x9E3779B97F4A7C15ull);}return acc;}
static uint64_t mandel(uint64_t s){uint64_t c=0;double sf=(double)s;for(uint64_t py=0;py<s;py++){double cy=(double)py/sf*3.0-1.5;for(uint64_t px=0;px<s;px++){double cx=(double)px/sf*3.0-2.0,zx=0,zy=0;uint64_t it=0;while(it<256&&zx*zx+zy*zy<=4.0){double nx=zx*zx-zy*zy+cx;zy=2*zx*zy+cy;zx=nx;it++;}c+=it;}}return c;}
int main(int argc,char **argv){if(argc<3)return 2;uint64_t n=strtoull(argv[2],0,10),c,ops=n;struct timespec a,b;clock_gettime(CLOCK_MONOTONIC,&a);if(!strcmp(argv[1],"primes"))c=primes(n);else if(!strcmp(argv[1],"fib"))c=fib(n);else if(!strcmp(argv[1],"dispatch"))c=dispatch(n);else if(!strcmp(argv[1],"bitmix"))c=bitmix(n);else if(!strcmp(argv[1],"mandelbrot")){c=mandel(n);ops=n*n;}else return 2;clock_gettime(CLOCK_MONOTONIC,&b);uint64_t ns=(uint64_t)(b.tv_sec-a.tv_sec)*1000000000ull+(uint64_t)b.tv_nsec-a.tv_nsec;printf("{\"mode\":\"%s\",\"checksum\":%" PRIu64 ",\"ops\":%" PRIu64 ",\"ns\":%" PRIu64 "}\n",argv[1],c,ops,ns);}
