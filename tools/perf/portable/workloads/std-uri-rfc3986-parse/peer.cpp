#include <uriparser/Uri.h>
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <sstream>
#include <string>
#include <string_view>
#include <vector>

using namespace std;
using Clock = chrono::steady_clock;
static constexpr uint64_t COUNT = 16384, MIX = 1000003;
static uint64_t mixv(uint64_t a, uint64_t b) { return (a ^ b) * MIX; }
static vector<string> lines(const string& path) { ifstream f(path); vector<string> v; string s; while (getline(f,s)) v.push_back(s); return v; }
static string span(const UriTextRangeA& r, const char* base) { if (!r.first || !r.afterLast) return "-"; return to_string(r.first-base)+":"+to_string(r.afterLast-base); }
static string component(const string& text, const UriUriA& u) {
  string out="OK|"+span(u.scheme,text.data())+"|"+span(u.userInfo,text.data())+"|";
  if (!u.hostText.first) out += "-";
  else if (u.hostData.ip6) out += "V6:"+span(u.hostText,text.data());
  else out += "N:"+span(u.hostText,text.data());
  out += "|"+span(u.portText,text.data())+"|";
  if(!u.pathHead) {
    long a = 0, z = (long)text.size();
    if (u.hostText.first && u.hostText.afterLast) a = u.portText.first ? u.portText.afterLast-text.data() : u.hostText.afterLast-text.data();
    else if (u.scheme.first && u.scheme.afterLast) a = u.scheme.afterLast-text.data()+1;
    if (u.query.first && u.query.afterLast) z = u.query.first-text.data()-1;
    else if (u.fragment.first && u.fragment.afterLast) z = u.fragment.first-text.data()-1;
    out += to_string(a)+":"+to_string(z);
  } else {
    auto* p=u.pathHead; long a=p->text.first-text.data(), z=p->text.afterLast-text.data();
    if (a>0 && text[size_t(a-1)]=='/') --a;
    for(;p;p=p->next) { long q=p->text.afterLast-text.data(); if (q>=0 && q<=(long)text.size() && q>z) z=q; }
    if (z < (long)text.size() && text[size_t(z)]=='/') ++z;
    out += to_string(a)+":"+to_string(z);
  }
  out += "|"+span(u.query,text.data())+"|"+span(u.fragment,text.data())+"\n";
  return out;
}
static bool parse(const string& s, UriUriA& u) { const char* err=nullptr; int rc=uriParseSingleUriA(&u,s.c_str(),&err); return rc==URI_SUCCESS; }
static string parse_line(const string& s) { UriUriA u{}; if(!parse(s,u)) return "ERR\n"; string x=component(s,u); uriFreeUriMembersA(&u); return x; }
static int hex(char c) { if(c>='0'&&c<='9') return c-'0'; if(c>='A'&&c<='F') return c-'A'+10; if(c>='a'&&c<='f') return c-'a'+10; return -1; }
static string decode(const string& s) { string o; for(size_t i=0;i<s.size();){ if(s[i]=='%'&&i+2<s.size()){int a=hex(s[i+1]),b=hex(s[i+2]); if(a>=0&&b>=0){o.push_back(char(a*16+b));i+=3;continue;}} o.push_back(s[i++]); } return o; }
static bool allowed(unsigned char c) { return isalnum(c)||c=='-'||c=='.'||c=='_'||c=='~'||c=='!'||c=='$'||c=='&'||c=='\''||c=='('||c==')'||c=='*'||c=='+'||c==','||c==';'||c=='='||c==':'||c=='@'||c=='/'; }
static string encode(const string& s) { static const char* h="0123456789ABCDEF"; string o; for(unsigned char c:s){ if(allowed(c)) o.push_back(char(c)); else {o.push_back('%');o.push_back(h[c>>4]);o.push_back(h[c&15]);}} return o; }
static void parse_range(const string& s, const UriUriA& u, size_t& a,size_t& z) {
  if(!u.pathHead){
    a = (u.hostText.first && u.hostText.afterLast) ? size_t(u.hostText.afterLast-s.data()) : ((u.scheme.first && u.scheme.afterLast) ? size_t(u.scheme.afterLast-s.data()+1) : 0);
    z = (u.query.first && u.query.afterLast) ? size_t(u.query.first-s.data()-1) : ((u.fragment.first && u.fragment.afterLast) ? size_t(u.fragment.first-s.data()-1) : s.size());
    return;
  }
  a=u.pathHead->text.first-s.data(); if(a>0 && s[a-1]=='/') --a;
  z=u.pathHead->text.afterLast-s.data(); for(auto*p=u.pathHead;p;p=p->next) { long q=p->text.afterLast-s.data(); if(q>=0 && q<= (long)s.size() && q>(long)z) z=q; }
  if (z < s.size() && s[z]=='/') ++z;
}
static string json(const string& op,uint64_t passes,uint64_t units,uint64_t guard,uint64_t ns){ ostringstream x; x<<"{\"op\":\""<<op<<"\",\"passes\":"<<passes<<",\"units\":"<<units<<",\"digest\":\"std-uri-rfc3986-parse-"<<op<<"-v1\",\"kernel_ns\":"<<ns<<"}\n"; return x.str(); }
static void oracle(const vector<string>& us,const vector<string>& bs,const vector<string>& rs){
  ofstream p("parse.peer"); for(auto&s:us)p<<parse_line(s); p.close();
  ofstream q("resolve.peer"); for(size_t i=0;i<bs.size();++i){UriUriA b{},r{},d{}; if(!parse(bs[i],b)||!parse(rs[i],r)){q<<"ERR\n";continue;} if(uriAddBaseUriA(&d,&r,&b)!=URI_SUCCESS){q<<"ERR\n";} else {int n=0;uriToStringCharsRequiredA(&d,&n); string x(n+1,'\0');int wrote=0;uriToStringA(x.data(),&d,n+1,&wrote);if(!x.empty()&&x.back()=='\0') x.pop_back(); q<<x<<"\n";} uriFreeUriMembersA(&b);uriFreeUriMembersA(&r);uriFreeUriMembersA(&d); } q.close();
  ofstream de("decode.peer"), en("encode.peer"); for(auto&s:us){UriUriA u{};if(!parse(s,u)){continue;} size_t a,z;parse_range(s,u,a,z); string raw=s.substr(a,z-a); string d=decode(raw); for(unsigned char c:d)de<<hex<<setw(2)<<setfill('0')<<int(c);de<<"\n";en<<encode(raw)<<"\n";uriFreeUriMembersA(&u);} de.close();en.close();
  ofstream qu("query.peer"); for(auto&s:us){UriUriA u{};if(!parse(s,u)||!u.query.first){continue;} string raw(u.query.first,u.query.afterLast);size_t at=0;while(at<raw.size()){while(at<raw.size()&&raw[at]=='&')at++;if(at>=raw.size())break;size_t e=raw.find('&',at);if(e==string::npos)e=raw.size();size_t eq=raw.find('=',at);if(eq==string::npos||eq>e)eq=e;size_t vs=eq<e?eq+1:e;qu<<at<<":"<<eq<<":"<<vs<<":"<<e<<":"<<(e<raw.size()?e+1:e)<<"\n";at=e<raw.size()?e+1:e;}qu<<"\n";uriFreeUriMembersA(&u);} qu.close();
}
int main(int argc,char**argv){ if(argc<2)return 2; string op=argv[1]; auto us=lines("uris.txt"),bs=lines("bases.txt"),rs=lines("refs.txt"); if(op=="oracle"){oracle(us,bs,rs);return 0;} if(op=="generate")return 0; if(argc<3)return 2; uint64_t passes=strtoull(argv[2],nullptr,10), guard=0; auto start=Clock::now(); for(uint64_t k=0;k<passes;k++){ if(op=="parse"){for(auto&s:us){string line=parse_line(s);for(unsigned char c:line)guard=mixv(guard,c);}} else if(op=="resolve"){for(size_t i=0;i<bs.size();i++){UriUriA b{},r{},d{};if(parse(bs[i],b)&&parse(rs[i],r)&&uriAddBaseUriA(&d,&r,&b)==0){int n=0;uriToStringCharsRequiredA(&d,&n);string x(n+1,'\0');int w=0;uriToStringA(x.data(),&d,n+1,&w);for(unsigned char c:x)guard=mixv(guard,c);guard=mixv(guard,x.size());}uriFreeUriMembersA(&b);uriFreeUriMembersA(&r);uriFreeUriMembersA(&d);}} else if(op=="decode"){for(auto&s:us){UriUriA u{};if(parse(s,u)){size_t a,z;parse_range(s,u,a,z);string x=decode(s.substr(a,z-a));for(unsigned char c:x)guard=mixv(guard,c);guard=mixv(guard,x.size());}uriFreeUriMembersA(&u);}} else if(op=="encode"){for(auto&s:us){UriUriA u{};if(parse(s,u)){size_t a,z;parse_range(s,u,a,z);string x=encode(s.substr(a,z-a));for(unsigned char c:x)guard=mixv(guard,c);guard=mixv(guard,x.size());}uriFreeUriMembersA(&u);}} else if(op=="query"){for(auto&s:us){UriUriA u{};if(parse(s,u)&&u.query.first&&u.query.afterLast){string x(u.query.first,u.query.afterLast);size_t at=0;while(at<x.size()){while(at<x.size()&&x[at]=='&')at++;if(at>=x.size())break;size_t e=x.find('&',at);if(e==string::npos)e=x.size();size_t eq=x.find('=',at);if(eq==string::npos||eq>e)eq=e;size_t vs=eq<e?eq+1:e;guard=mixv(guard,at|(eq<<8)|(vs<<16)|(e<<24)<<(e<x.size()?e+1:e));at=e<x.size()?e+1:e;}guard=mixv(guard,at);}uriFreeUriMembersA(&u);}} }
  auto ns=chrono::duration_cast<chrono::nanoseconds>(Clock::now()-start).count(); uint64_t units=(op=="query"?us.size():us.size())*passes; cout<<json(op,passes,units,guard,ns); }
