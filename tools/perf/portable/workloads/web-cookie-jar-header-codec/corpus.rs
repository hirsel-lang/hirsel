use std::{env, fs, io::Write, path::PathBuf};

fn write(root: &PathBuf, name: &str, lines: &[String]) {
    let mut f = fs::File::create(root.join(format!("{name}.txt"))).unwrap();
    for line in lines { writeln!(f, "{line}").unwrap(); }
}
fn main() {
    let root = PathBuf::from(env::args().nth(1).expect("corpus directory"));
    fs::create_dir_all(&root).unwrap();
    write(&root, "set-short", &["sid=alpha; Path=/account; HttpOnly".to_string()]);
    write(&root, "set-full", &["sid=alpha-0123456789; Expires=Wed, 07 Jun 2035 12:34:56 GMT; Max-Age=3600; Domain=site42.example.test; Path=/account; Secure; HttpOnly; SameSite=Lax; Partitioned".to_string()]);
    write(&root, "set-long-4k", &[format!("blob={}; Path=/", "x".repeat(4090))]);
    write(&root, "owned-parse", &["owned=alpha-0123456789; Domain=site42.example.test; Path=/account; HttpOnly".to_string()]);
    write(&root, "cookie-1", &["a=1".to_string()]);
    write(&root, "cookie-8", &["a=1; b=two; c=three; d=four; e=five; f=six; g=seven; h=eight".to_string()]);
    write(&root, "cookie-32", &[(0..32).map(|i| format!("c{i:02}=value{i:02}")).collect::<Vec<_>>().join("; ")].into_iter().collect::<Vec<_>>());
    write(&root, "write-set-noexpires", &["session=alpha-0123456789".to_string()]);
    write(&root, "write-set-expires", &["session=alpha-0123456789".to_string()]);
    write(&root, "write-cookie-8", &('a'..='h').map(|x| format!("{x}=value-0123456789")).collect::<Vec<_>>());
    let mut fifty = Vec::new();
    for i in 0..50 { fifty.push(format!("c{i:03}=v{i:03}; Domain=site42.example.test; Path=/app; Secure")); }
    write(&root, "jar-50", &fifty);
    let mut three_thousand = Vec::new();
    for i in 0..3000 {
        let d = i % 300;
        three_thousand.push(format!("c{i:04}=v{i:04}; Domain=site{d:02}.example.test; Path=/app; Secure"));
    }
    write(&root, "jar-3000", &three_thousand);
    write(&root, "jar-header-3000", &three_thousand);
    let replace = (0..100).map(|i| format!("replace=v{i:03}; Domain=site42.example.test; Path=/app; Secure")).collect::<Vec<_>>();
    write(&root, "jar-replace", &replace);
    let expiry = vec![
        "gone=old; Domain=site42.example.test; Path=/app; Secure".to_string(),
        "gone=old; Domain=site42.example.test; Path=/app; Max-Age=0".to_string(),
        "live=value; Domain=site42.example.test; Path=/app; Max-Age=3600".to_string(),
        "live=value2; Domain=site42.example.test; Path=/app; Max-Age=0".to_string(),
    ];
    write(&root, "jar-expiry", &expiry);
}
