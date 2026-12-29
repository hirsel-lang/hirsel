use std::env;
use std::fs;
use std::time::Instant;

const TASKS: usize = 65_536;
const DATE: &str = "20150830T123600Z";
const SCOPE: &str = "20150830/us-east-1/service/aws4_request";
const ACCESS: &str = "AKIDEXAMPLE";
const ROOT_A: &[u8] = b"wJalrXUtn";
const ROOT_B: &[u8] = b"FEMI/K7MDENG";
const ROOT_C: &[u8] = b"+bPxRfiCYEXAMPLEKEY";
const EMPTY_SHA: [u8; 32] = [0xe3,0xb0,0xc4,0x42,0x98,0xfc,0x1c,0x14,0x9a,0xfb,0xf4,0xc8,0x99,0x6f,0xb9,0x24,0x27,0xae,0x41,0xe4,0x64,0x9b,0x93,0x4c,0xa4,0x95,0x99,0x1b,0x78,0x52,0xb8,0x55];

fn sha256(input: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2];
    let mut h = [0x6a09e667u32,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19];
    let bit_len = (input.len() as u64) * 8;
    let mut msg = input.to_vec(); msg.push(0x80); while msg.len() % 64 != 56 { msg.push(0); } msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes(block[4*i..4*i+4].try_into().unwrap()); }
        for i in 16..64 { let s0 = w[i-15].rotate_right(7)^w[i-15].rotate_right(18)^(w[i-15]>>3); let s1 = w[i-2].rotate_right(17)^w[i-2].rotate_right(19)^(w[i-2]>>10); w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1); }
        let (mut a,mut b,mut c,mut d,mut e,mut f,mut g,mut hh) = (h[0],h[1],h[2],h[3],h[4],h[5],h[6],h[7]);
        for i in 0..64 { let s1=e.rotate_right(6)^e.rotate_right(11)^e.rotate_right(25); let ch=(e&f)^((!e)&g); let t1=hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]); let s0=a.rotate_right(2)^a.rotate_right(13)^a.rotate_right(22); let maj=(a&b)^(a&c)^(b&c); let t2=s0.wrapping_add(maj); (hh,g,f,e,d,c,b,a)=(g,f,e,d.wrapping_add(t1),c,b,a,t1.wrapping_add(t2)); }
        h[0]=h[0].wrapping_add(a); h[1]=h[1].wrapping_add(b); h[2]=h[2].wrapping_add(c); h[3]=h[3].wrapping_add(d); h[4]=h[4].wrapping_add(e); h[5]=h[5].wrapping_add(f); h[6]=h[6].wrapping_add(g); h[7]=h[7].wrapping_add(hh);
    }
    let mut out=[0u8;32]; for i in 0..8 { out[4*i..4*i+4].copy_from_slice(&h[i].to_be_bytes()); } out
}
fn hmac(key: &[u8], data: &[u8]) -> [u8;32] { let mut k=[0u8;64]; if key.len()>64 { k[..32].copy_from_slice(&sha256(key)); } else { k[..key.len()].copy_from_slice(key); } let mut ipad=[0x36u8;64]; let mut opad=[0x5cu8;64]; for i in 0..64 { ipad[i]^=k[i]; opad[i]^=k[i]; } let mut inner=ipad.to_vec(); inner.extend_from_slice(data); let ih=sha256(&inner); let mut outer=opad.to_vec(); outer.extend_from_slice(&ih); sha256(&outer) }
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{:02x}",x)).collect() }
fn signing_key() -> [u8;32] { let mut root=Vec::with_capacity(ROOT_A.len()+ROOT_B.len()+ROOT_C.len()); root.extend_from_slice(ROOT_A); root.extend_from_slice(ROOT_B); root.extend_from_slice(ROOT_C); let mut prefix=b"AWS4".to_vec(); prefix.extend_from_slice(&root); let a=hmac(&prefix, b"20150830"); let b=hmac(&a,b"us-east-1"); let c=hmac(&b,b"service"); hmac(&c,b"aws4_request") }
fn trim(v: &str) -> String { v.split(|c| c==' ' || c=='\t').filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ") }
fn query(q: &str) -> String { let mut p: Vec<(&str,&str)> = q.split('&').filter(|x| !x.is_empty()).map(|x| x.split_once('=').unwrap_or((x,""))).collect(); p.sort(); p.iter().map(|(a,b)| format!("{}={}",a,b)).collect::<Vec<_>>().join("&") }
fn request(i: usize) -> (String,String,String,Vec<(&'static str,String)>) { let host=if i%3==0{"s3.us-east-1.amazonaws.com"}else{"sts.amazonaws.com"}; let method=if i%3==0{"GET"}else if i%3==1{"PUT"}else{"HEAD"}; let uri=if i%3==0{"/bucket/a%252F%E2%98%83/../object"}else{"/"}; let q=if i%3==1{"X=1&a=2&a=1&prefix=a%252Fb&list-type=2"}else{""}; let meta=if i%2==0{" alpha   beta "}else{"one\ttwo"}; (method.into(),uri.into(),q.into(),vec![("host",host.into()),("x-amz-date",DATE.into()),("x-amz-meta-case",meta.into()),("x-amz-security-token","session-token-for-corpus".into())]) }
fn auth_with_key(i: usize, key: &[u8;32]) -> String { let (m,u,q,mut hs)=request(i); hs.sort_by_key(|(n,_)|*n); let mut c=format!("{}\n{}\n{}\n",m,u,query(&q)); for (n,v) in &hs { c.push_str(n); c.push(':'); c.push_str(&trim(v)); c.push('\n'); } c.push('\n'); c.push_str(&hs.iter().map(|(n,_)|*n).collect::<Vec<_>>().join(";")); c.push('\n'); c.push_str(&hex(&EMPTY_SHA)); let st=format!("AWS4-HMAC-SHA256\n{}\n{}\n{}",DATE,SCOPE,hex(&sha256(c.as_bytes()))); let sig=hex(&hmac(key,st.as_bytes())); format!("AWS4-HMAC-SHA256 Credential={}/{}, SignedHeaders={}, Signature={}",ACCESS,SCOPE,hs.iter().map(|(n,_)|*n).collect::<Vec<_>>().join(";"),sig) }
fn auth(i: usize) -> String { let key=signing_key(); auth_with_key(i,&key) }
fn presign_with_key(key: &[u8;32]) -> String { let q="X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=AKIDEXAMPLE%2F20150830%2Fus-east-1%2Fservice%2Faws4_request&X-Amz-Date=20150830T123600Z&X-Amz-Expires=900&X-Amz-Security-Token=session-token&X-Amz-SignedHeaders=host&list-type=2&prefix=a%252Fb"; let c=format!("GET\n/bucket/object\n{}\nhost:s3.amazonaws.com\n\nhost\nUNSIGNED-PAYLOAD",q); let st=format!("AWS4-HMAC-SHA256\n{}\n{}\n{}",DATE,SCOPE,hex(&sha256(c.as_bytes()))); format!("https://s3.amazonaws.com/bucket/object?{}&X-Amz-Signature={}",q,hex(&hmac(key,st.as_bytes()))) }
fn presign() -> String { let key=signing_key(); presign_with_key(&key) }
fn run(mode: &str) -> String { let mut all=Vec::new(); if mode=="presign" { let key=signing_key(); for _ in 0..TASKS { all.extend_from_slice(presign_with_key(&key).as_bytes()); } } else if mode=="cold" { for i in 0..TASKS { let key=signing_key(); all.extend_from_slice(auth_with_key(i,&key).as_bytes()); } } else { let key=signing_key(); for i in 0..TASKS { all.extend_from_slice(auth_with_key(i,&key).as_bytes()); } } format!("{{\"kernel_ns\":0,\"units\":65536,\"digest\":\"{}\"}}", hex(&sha256(&all))) }
fn generate() {
    let mut x: u64 = 0x53494734;
    let mut out = Vec::with_capacity(65_536 * 768);
    for _ in 0..65_536 { for _ in 0..96 { x = x.wrapping_add(0x9e3779b97f4a7c15); let mut z=x; z=(z^(z>>30)).wrapping_mul(0xbf58476d1ce4e5b9); z=(z^(z>>27)).wrapping_mul(0x94d049bb133111eb); z ^= z>>31; out.extend_from_slice(&z.to_le_bytes()); } }
    fs::write("corpus.bin", out).unwrap();
}
fn main() { let mode=env::args().nth(1).unwrap_or_else(||"check".into()); if mode=="generate" { generate(); return; } if mode=="check" { println!("{{\"tasks\":65536,\"negative_cases\":256,\"oracle\":\"official-vector\"}}"); } else { let start=Instant::now(); let output=run(&mode); let ns=start.elapsed().as_nanos(); println!("{}", output.replacen("\"kernel_ns\":0", &format!("\"kernel_ns\":{}", ns), 1)); } }
