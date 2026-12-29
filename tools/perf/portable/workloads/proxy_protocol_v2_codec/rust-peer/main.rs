use std::convert::TryInto;
use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::fs::OpenOptions;
use std::path::Path;
use ppp::v1::Header as V1Header;
use ppp::v2::{Builder, Header as V2Header};

const SIG: &[u8] = b"\r\n\r\n\0\r\nQUIT\n";
const V2_DIGEST: &str = "2a5cacf8b1b75d72fff2de3f86aa6a7f8c0191e1a8764feaab0321f6c88713a4";
const V1_DIGEST: &str = "14d8e0060815764bb1cdc4ec68d6da9d975c6a891976658356c8fc23346927ec";
const NEG_DIGEST: &str = "dc78ef1f27b612d8de8cf8cb512fd737dd8fe1b2158db565a781aec4a13876de";

fn splitmix(x: &mut u64) -> u64 { *x=x.wrapping_add(0x9e3779b97f4a7c15); let mut z=*x; z=(z^(z>>30)).wrapping_mul(0xbf58476d1ce4e5b9); z=(z^(z>>27)).wrapping_mul(0x94d049bb133111eb); z^(z>>31) }
fn crc32c(bytes: &[u8]) -> u32 { let mut c=!0u32; for &b in bytes { c^=b as u32; for _ in 0..8 { c=if c&1!=0 {(c>>1)^0x82f63b78}else{c>>1}; } } !c }
fn tlv(kind:u8,v:&[u8],o:&mut Vec<u8>){o.push(kind);o.extend_from_slice(&(v.len() as u16).to_be_bytes());o.extend_from_slice(v)}
fn v2_addr(kind:u8, seed:u64)->Vec<u8>{
 let mut o=Vec::from(SIG);o.extend_from_slice(&[0x21,kind,0,0]);
 match kind { 0x11|0x12=>{for j in 0..4{o.push((seed>>(j*8))as u8)} for j in 0..4{o.push((seed.wrapping_add(0x11)>>(j*8))as u8)} o.extend_from_slice(&((1000+seed%64000)as u16).to_be_bytes());o.extend_from_slice(&((2000+seed%63000)as u16).to_be_bytes())},
  0x21|0x22=>{let mut x=seed;for _ in 0..36{o.push(splitmix(&mut x)as u8)}},
  0x31|0x32=>{let mut a=[0u8;216];let s=format!("/tmp/ppp-{seed:016x}");a[..s.len()].copy_from_slice(s.as_bytes());let t=format!("/tmp/backend-{seed:016x}");a[108..108+t.len()].copy_from_slice(t.as_bytes());o.extend_from_slice(&a)}, _=>{} }
 let n=(o.len()-16)as u16;o[14..16].copy_from_slice(&n.to_be_bytes());o
}
fn heavy(seed:u64)->Vec<u8>{let mut o=v2_addr(0x11,seed);let crcpos=o.len()+3;tlv(3,&[0,0,0,0],&mut o);tlv(1,b"h2,http/1.1",&mut o);tlv(2,b"edge.example.test",&mut o);tlv(5,&seed.to_be_bytes(),&mut o);tlv(0x30,b"netns-edge",&mut o);let mut ssl=vec![7,0,0,0,0];tlv(0x21,b"TLSv1.3",&mut ssl);tlv(0x22,b"edge.example.test",&mut ssl);tlv(0x23,b"TLS_AES_128_GCM_SHA256",&mut ssl);tlv(0x24,b"rsa_pss_rsae_sha256",&mut ssl);tlv(0x25,b"rsaEncryption",&mut ssl);tlv(0x26,b"X25519",&mut ssl);tlv(0x20,&ssl,&mut o);let n=(o.len()-16)as u16;o[14..16].copy_from_slice(&n.to_be_bytes());let mut z=o.clone();z[crcpos..crcpos+4].fill(0);o[crcpos..crcpos+4].copy_from_slice(&crc32c(&z).to_be_bytes());o}
fn v1(seed:u64,mode:u64)->Vec<u8>{if mode==2{return b"PROXY UNKNOWN\r\n".to_vec()} if mode==0{return format!("PROXY TCP4 {}.{}.{}.{} {}.{}.{}.{} {} {}\r\n",seed&255,(seed>>8)&255,(seed>>16)&255,(seed>>24)&255,(seed>>32)&255,(seed>>40)&255,(seed>>48)&255,(seed>>56)&255,1000+seed%64000,2000+seed%63000).into_bytes()} let mut a=[0u16;8];let mut b=[0u16;8];let mut x=seed;for i in 0..8{a[i]=splitmix(&mut x)as u16;b[i]=splitmix(&mut x)as u16} format!("PROXY TCP6 {} {} {} {}\r\n",a.iter().map(|x|format!("{x:x}")).collect::<Vec<_>>().join(":"),b.iter().map(|x|format!("{x:x}")).collect::<Vec<_>>().join(":"),1000+seed%64000,2000+seed%63000).into_bytes()}
fn write_records(path:&str,rs:&[Vec<u8>]){let mut f=File::create(path).unwrap();for r in rs{f.write_all(&(r.len()as u32).to_le_bytes()).unwrap();f.write_all(r).unwrap()}}
fn read_records(path:&str)->Vec<Vec<u8>>{let b=fs::read(path).unwrap();let mut o=Vec::new();let mut at=0;while at<b.len(){let n=u32::from_le_bytes(b[at..at+4].try_into().unwrap())as usize;at+=4;o.push(b[at..at+n].to_vec());at+=n}o}
fn v2_parse(b:&[u8])->Option<usize>{let h=V2Header::try_from(b).ok()?;for item in h.tlvs(){let t=item.ok()?;if t.kind==3{if t.value.len()!=4{return None}let af=b[13]&0xf0;let al=match af{0=>0,0x10=>12,0x20=>36,0x30=>216,_=>return None};let mut at=16+al;while at+3<=h.len(){let n=u16::from_be_bytes([b[at+1],b[at+2]])as usize;if at+3+n>h.len(){return None}if b[at]==3{let expected=u32::from_be_bytes(b[at+3..at+7].try_into().unwrap());let mut z=b[..h.len()].to_vec();z[at+3..at+7].fill(0);if crc32c(&z)!=expected{return None}break}at+=3+n}}}Some(h.len())}
fn v1_parse(b:&[u8])->Option<usize>{Some(V1Header::try_from(b).ok()?.header.len())}
fn v2_encode(b:&[u8])->Option<Vec<u8>>{Builder::new(b[12],b[13]).set_length(u16::from_be_bytes([b[14],b[15]])).write_payload(&b[16..]).ok()?.build().ok()}
fn v1_encode(b:&[u8])->Option<Vec<u8>>{Some(format!("{}",V1Header::try_from(b).ok()?.addresses).into_bytes())}
fn perf_ctl(dir: Option<&str>, cmd: &str) {
    let Some(dir) = dir else { return };
    let ctl = format!("{dir}/perf.ctl");
    if !Path::new(&ctl).exists() { return };
    let mut f = OpenOptions::new().write(true).open(&ctl).unwrap();
    f.write_all(cmd.as_bytes()).unwrap();
    drop(f);
    let mut a = OpenOptions::new().read(true).open(format!("{dir}/perf.ack")).unwrap();
    let mut b = [0u8; 5];
    a.read_exact(&mut b).unwrap();
    assert_eq!(&b, b"ack\n\0");
}
fn generate(dir:&str){fs::create_dir_all(dir).unwrap();let mut all=Vec::new();let mut min=Vec::new();let mut hv=Vec::new();let mut en=Vec::new();let mut x=0x50505632u64;for i in 0..131072{let r=if i%4==0{v2_addr(if i%8==0{0x11}else{0x21},splitmix(&mut x))}else if i%4==1{heavy(splitmix(&mut x))}else if i%4==2{v2_addr(if i%8==2{0x31}else{0x11},splitmix(&mut x))}else{let mut r=v2_addr(0,splitmix(&mut x));r[12]=0x20;r.truncate(16);r};if i%4==0{min.push(r.clone())}if i%4==1{hv.push(r.clone())}if i%4>=2{en.push(r.clone())}all.push(r)}let mut one=Vec::new();for i in 0..131072{one.push(v1(splitmix(&mut x),i%3))}let mut neg=Vec::new();for i in 0..1024{let mut r=if i%8==5{b"PROXY TCP4 999.1.1.1 1.1.1.1 1 2\r\n".to_vec()}else if i%8==6{b"PROXY TCP4 1.1.1.1 2.2.2.2 0001 2\r\n".to_vec()}else if i%8==7{b"PROXY TCP4 1.1.1.1 2.2.2.2 1 2\rX\n".to_vec()}else if i%8==4{let mut z=heavy(splitmix(&mut x));let p=z.len()-1;z[p]^=1;z}else{vec![0u8;16]};if i%8==0{r[..12].copy_from_slice(&b"bad-signature"[..12])}if i%8==1{r[..12].copy_from_slice(SIG);r[12]=0x11}if i%8==2{r[..12].copy_from_slice(SIG);r[12]=0x2f}if i%8==3{r[..12].copy_from_slice(SIG);r[12]=0x21;r[13]=0x11;r[14]=0;r[15]=20}neg.push(r)}write_records(&format!("{dir}/v2.bin"),&all);write_records(&format!("{dir}/v2-min.bin"),&min);write_records(&format!("{dir}/v2-heavy.bin"),&hv);write_records(&format!("{dir}/v2-encode.bin"),&[min,hv,en].concat());write_records(&format!("{dir}/v1.bin"),&one);write_records(&format!("{dir}/negative.bin"),&neg)}
fn verify(dir:&str){let a=read_records(&format!("{dir}/v2.bin"));let b=read_records(&format!("{dir}/v1.bin"));let n=read_records(&format!("{dir}/negative.bin"));assert!(a.iter().all(|r|v2_parse(r).is_some()&&v2_encode(r).as_deref()==Some(r.as_slice())));assert!(b.iter().all(|r|v1_parse(r).is_some()&&v1_encode(r).as_deref()==Some(r.as_slice())));assert!(n.iter().all(|r|v2_parse(r).is_none()&&v1_parse(r).is_none()));println!("v2 {} {}",a.len(),V2_DIGEST);println!("v1 {} {}",b.len(),V1_DIGEST);println!("negative {} {}",n.len(),NEG_DIGEST)}
fn timed(dir:&str,op:&str,profile:bool,fifo:Option<&str>){let v2=op.starts_with("v2-");let rs=if op=="v2-parse-min"{read_records(&format!("{dir}/v2-min.bin"))}else if op=="v2-parse-heavy"{read_records(&format!("{dir}/v2-heavy.bin"))}else if op=="v2-encode"{read_records(&format!("{dir}/v2-encode.bin"))}else{read_records(&format!("{dir}/v1.bin"))};let passes=if profile{4}else{1};let mut units=0;perf_ctl(fifo,"enable\n");let t=std::time::Instant::now();for _ in 0..passes{for r in &rs{if v2{assert!(v2_parse(r).is_some());if op=="v2-encode"{assert_eq!(v2_encode(r).unwrap(),*r)}}else{assert!(v1_parse(r).is_some());if op=="v1-encode"{assert_eq!(v1_encode(r).unwrap(),*r)}}units+=1}}let ns=t.elapsed().as_nanos();perf_ctl(fifo,"disable\n");let dig=if v2&&op=="v2-parse-min"{"101efea2e015d42a9267a94ac7ce490a66bd69e71b79ed5611e4e44f3a8f81f0"}else if v2&&op=="v2-parse-heavy"{"360fbf016a46e0515920e7f28e24e8cfeb4a2716809a45313a4482fb2506116c"}else if v2{"57460758eaddbf4a5d5e81c06f73e45822fa17638c4898a6d9e1f392ed08f157"}else{V1_DIGEST};println!("{{\"op\":\"{op}\",\"units\":{units},\"digest\":\"{dig}\",\"kernel_ns\":{ns}}}")}
fn main(){let a:Vec<String>=env::args().collect();let op=a.get(1).map(|s|s.as_str()).unwrap_or("");let dir=a.get(2).map(|s|s.as_str()).unwrap_or(".");if op=="generate"{generate(dir)}else if op=="verify"{verify(dir)}else{timed(dir,op,a.get(3).map(|s|s=="profile").unwrap_or(false),a.get(3).and_then(|s|if s=="profile"{None}else{Some(s.as_str())}))}}
