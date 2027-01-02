use bytes::Bytes;
use http::{Request, Response};
use http_body_util::{BodyExt, Empty, Full};
use hyper::server::conn::http1 as server_http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use std::convert::Infallible;
use std::env;
use std::net::SocketAddr;
use std::path::Path;
use std::time::Instant;
use tokio::fs::File;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, BufWriter};
use tokio::net::{TcpListener, TcpSocket, TcpStream, UdpSocket, UnixDatagram, UnixListener, UnixStream};
use tokio::sync::oneshot;

const DIGEST_MASK: u64 = 0xffffffffffff;
const HTTP_BODY: &[u8] = b"hirsel-async-io-http1-keepalive-response-payload-0123456789abcde";

struct BenchResult {
    ops: u64,
    digest: u64,
    latencies: Vec<u64>,
    has_latency: bool,
}

fn fold_digest(acc: u64, val: u64) -> u64 {
    (acc * 131 + val) & DIGEST_MASK
}

fn fill_pattern(buf: &mut [u8], seq: u64) {
    for (j, b) in buf.iter_mut().enumerate() {
        *b = ((seq + j as u64) & 255) as u8;
    }
}

fn fill_conn_pattern(buf: &mut [u8], conn_id: u64, seq: u64) {
    let len = buf.len();
    for (j, b) in buf.iter_mut().enumerate() {
        let v = if j == 0 {
            (conn_id + seq) & 255
        } else if j + 1 == len {
            (conn_id * 7 + seq) & 255
        } else {
            (conn_id + seq + j as u64) & 255
        };
        *b = v as u8;
    }
}

fn percentile_ns(sorted: &[u64], num: u64, den: u64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((sorted.len() as u64 - 1) * num / den) as usize;
    sorted[idx]
}

async fn bench_tcp_pingpong_64b(rounds: u64) -> BenchResult {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut buf = [0u8; 64];
        for _ in 0..rounds {
            if sock.read_exact(&mut buf).await.is_err() {
                break;
            }
            sock.write_all(&buf).await.unwrap();
        }
    });
    let mut cli = TcpStream::connect(addr).await.unwrap();
    cli.set_nodelay(true).unwrap();
    let mut send_buf = [0u8; 64];
    let mut recv_buf = [0u8; 64];
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    for i in 0..rounds {
        fill_pattern(&mut send_buf, i);
        let t0 = Instant::now();
        cli.write_all(&send_buf).await.unwrap();
        cli.read_exact(&mut recv_buf).await.unwrap();
        lats.push(t0.elapsed().as_nanos() as u64);
        acc = fold_digest(acc, recv_buf[0] as u64 + recv_buf[63] as u64 + 64);
    }
    drop(cli);
    server.await.unwrap();
    BenchResult {
        ops: rounds,
        digest: acc,
        latencies: lats,
        has_latency: true,
    }
}

async fn bench_tcp_echo_conc(rounds: u64) -> BenchResult {
    let conns = 32u64;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut handlers = Vec::with_capacity(conns as usize);
        for _ in 0..conns {
            let (mut sock, _) = listener.accept().await.unwrap();
            sock.set_nodelay(true).unwrap();
            handlers.push(tokio::spawn(async move {
                let mut buf = [0u8; 64];
                for _ in 0..rounds {
                    if sock.read_exact(&mut buf).await.is_err() {
                        break;
                    }
                    sock.write_all(&buf).await.unwrap();
                }
            }));
        }
        for h in handlers {
            h.await.unwrap();
        }
    });
    let mut clients = Vec::with_capacity(conns as usize);
    for id in 0..conns {
        clients.push(tokio::spawn(async move {
            let mut cli = TcpStream::connect(addr).await.unwrap();
            cli.set_nodelay(true).unwrap();
            let mut send_buf = [0u8; 64];
            let mut recv_buf = [0u8; 64];
            let mut lats = Vec::with_capacity(rounds as usize);
            let mut acc = 0u64;
            for i in 0..rounds {
                fill_conn_pattern(&mut send_buf, id, i);
                let t0 = Instant::now();
                cli.write_all(&send_buf).await.unwrap();
                cli.read_exact(&mut recv_buf).await.unwrap();
                lats.push(t0.elapsed().as_nanos() as u64);
                acc = fold_digest(acc, recv_buf[0] as u64 + recv_buf[63] as u64 + 64);
            }
            (acc, lats)
        }));
    }
    let mut total_digest = 0u64;
    let mut all_lats = Vec::with_capacity((conns * rounds) as usize);
    for cl in clients {
        let (d, mut lats) = cl.await.unwrap();
        total_digest = (total_digest + d) & DIGEST_MASK;
        all_lats.append(&mut lats);
    }
    server.await.unwrap();
    BenchResult {
        ops: conns * rounds,
        digest: total_digest,
        latencies: all_lats,
        has_latency: true,
    }
}

async fn bench_tcp_bulk_4k(rounds: u64) -> BenchResult {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut buf = [0u8; 4096];
        let mut total_bytes = 0u64;
        let mut byte_sum = 0u64;
        loop {
            let n = sock.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            total_bytes += n as u64;
            for &b in &buf[..n] {
                byte_sum += b as u64;
            }
        }
        ((total_bytes & 0xffffffff) << 32) ^ (byte_sum & 0xffffffff)
    });
    let mut cli = TcpStream::connect(addr).await.unwrap();
    cli.set_nodelay(true).unwrap();
    let mut chunk = [0u8; 4096];
    for (j, b) in chunk.iter_mut().enumerate() {
        *b = ((j * 13 + 7) & 255) as u8;
    }
    for _ in 0..rounds {
        cli.write_all(&chunk).await.unwrap();
    }
    cli.shutdown().await.unwrap();
    drop(cli);
    let digest = server.await.unwrap();
    BenchResult {
        ops: rounds * 4096,
        digest,
        latencies: Vec::new(),
        has_latency: false,
    }
}

async fn bench_tcp_accept_connect(rounds: u64) -> BenchResult {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut req = [0u8; 64];
        for _ in 0..rounds {
            let (mut sock, _) = listener.accept().await.unwrap();
            sock.set_nodelay(true).unwrap();
            sock.read_exact(&mut req).await.unwrap();
            let rep = [req[0], req[63]];
            sock.write_all(&rep).await.unwrap();
        }
    });
    let mut req = [0u8; 64];
    let mut rep = [0u8; 2];
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    for i in 0..rounds {
        fill_pattern(&mut req, i);
        let t0 = Instant::now();
        let mut cli = TcpStream::connect(addr).await.unwrap();
        cli.set_nodelay(true).unwrap();
        cli.write_all(&req).await.unwrap();
        cli.read_exact(&mut rep).await.unwrap();
        drop(cli);
        lats.push(t0.elapsed().as_nanos() as u64);
        acc = fold_digest(acc, rep[0] as u64 + (rep[1] as u64) * 256);
    }
    server.await.unwrap();
    BenchResult {
        ops: rounds,
        digest: acc,
        latencies: lats,
        has_latency: true,
    }
}

async fn bench_udp_echo_64b(rounds: u64) -> BenchResult {
    let srv = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let srv_addr = srv.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut buf = [0u8; 1536];
        for _ in 0..rounds {
            let (n, peer) = srv.recv_from(&mut buf).await.unwrap();
            srv.send_to(&buf[..n], peer).await.unwrap();
        }
    });
    let cli = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut send_buf = [0u8; 64];
    let mut recv_buf = [0u8; 1536];
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    for i in 0..rounds {
        fill_pattern(&mut send_buf, i);
        let t0 = Instant::now();
        cli.send_to(&send_buf, srv_addr).await.unwrap();
        let (n, _) = cli.recv_from(&mut recv_buf).await.unwrap();
        assert_eq!(n, 64);
        lats.push(t0.elapsed().as_nanos() as u64);
        acc = fold_digest(acc, recv_buf[0] as u64 + recv_buf[63] as u64 + 64);
    }
    server.await.unwrap();
    BenchResult {
        ops: rounds,
        digest: acc,
        latencies: lats,
        has_latency: true,
    }
}

async fn bench_unix_pingpong_64b(rounds: u64) -> BenchResult {
    let path = Path::new("bench.sock");
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path).unwrap();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 64];
        for _ in 0..rounds {
            if sock.read_exact(&mut buf).await.is_err() {
                break;
            }
            sock.write_all(&buf).await.unwrap();
        }
    });
    let mut cli = UnixStream::connect(path).await.unwrap();
    let mut send_buf = [0u8; 64];
    let mut recv_buf = [0u8; 64];
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    for i in 0..rounds {
        fill_pattern(&mut send_buf, i);
        let t0 = Instant::now();
        cli.write_all(&send_buf).await.unwrap();
        cli.read_exact(&mut recv_buf).await.unwrap();
        lats.push(t0.elapsed().as_nanos() as u64);
        acc = fold_digest(acc, recv_buf[0] as u64 + recv_buf[63] as u64 + 64);
    }
    drop(cli);
    server.await.unwrap();
    let _ = std::fs::remove_file(path);
    BenchResult {
        ops: rounds,
        digest: acc,
        latencies: lats,
        has_latency: true,
    }
}

fn append_line(out: &mut Vec<u8>, idx: u64) {
    let mut num = [0u8; 6];
    let mut v = idx;
    for k in (0..6).rev() {
        num[k] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    out.extend_from_slice(b"line-");
    out.extend_from_slice(&num);
    out.extend_from_slice(b":payload-");
    for j in 0..15u64 {
        out.push(b'a' + ((idx + j) % 26) as u8);
    }
    out.push(b'\n');
}

async fn bench_bufio_line_frame(rounds: u64) -> BenchResult {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (sock, _) = listener.accept().await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut reader = BufReader::with_capacity(4096, sock);
        let mut line = Vec::with_capacity(64);
        let mut acc = 0u64;
        loop {
            line.clear();
            let n = reader.read_until(b'\n', &mut line).await.unwrap();
            if n == 0 {
                break;
            }
            let pos = n - 1;
            let (first_b, last_b) = if pos > 0 {
                (line[0] as u64, line[pos - 1] as u64)
            } else {
                (0, 0)
            };
            acc = fold_digest(acc, n as u64 + first_b + last_b);
        }
        acc
    });
    let cli = TcpStream::connect(addr).await.unwrap();
    cli.set_nodelay(true).unwrap();
    let mut writer = BufWriter::with_capacity(1024, cli);
    let mut line = Vec::with_capacity(64);
    for i in 0..rounds {
        line.clear();
        append_line(&mut line, i);
        writer.write_all(&line).await.unwrap();
    }
    writer.flush().await.unwrap();
    let mut inner = writer.into_inner();
    inner.shutdown().await.unwrap();
    drop(inner);
    let digest = server.await.unwrap();
    BenchResult {
        ops: rounds,
        digest,
        latencies: Vec::new(),
        has_latency: false,
    }
}

async fn bench_file_seq_rw_4k(rounds: u64) -> BenchResult {
    let name = "bench_seq_rw.dat";
    let mut chunk = [0u8; 4096];
    for (j, b) in chunk.iter_mut().enumerate() {
        *b = ((j * 17 + 3) & 255) as u8;
    }
    let mut wf = File::create(name).await.unwrap();
    for _ in 0..rounds {
        wf.write_all(&chunk).await.unwrap();
    }
    wf.flush().await.unwrap();
    drop(wf);

    let mut rf = File::open(name).await.unwrap();
    let mut buf = [0u8; 4096];
    let mut total_bytes = 0u64;
    let mut byte_sum = 0u64;
    loop {
        let n = rf.read(&mut buf).await.unwrap();
        if n == 0 {
            break;
        }
        total_bytes += n as u64;
        for &b in &buf[..n] {
            byte_sum += b as u64;
        }
    }
    drop(rf);
    let _ = tokio::fs::remove_file(name).await;
    let digest = ((total_bytes & 0xffffffff) << 32) ^ (byte_sum & 0xffffffff);
    BenchResult {
        ops: rounds * 4096,
        digest,
        latencies: Vec::new(),
        has_latency: false,
    }
}

async fn start_http_server() -> (SocketAddr, oneshot::Sender<()>, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, mut rx) = oneshot::channel::<()>();
    let handle = tokio::spawn(async move {
        let mut conns = Vec::new();
        loop {
            tokio::select! {
                _ = &mut rx => break,
                res = listener.accept() => {
                    let (stream, _) = res.unwrap();
                    stream.set_nodelay(true).unwrap();
                    let io = TokioIo::new(stream);
                    conns.push(tokio::spawn(async move {
                        let svc = service_fn(|_req: Request<hyper::body::Incoming>| async {
                            Ok::<_, Infallible>(Response::new(Full::new(Bytes::from_static(HTTP_BODY))))
                        });
                        let _ = server_http1::Builder::new().serve_connection(io, svc).await;
                    }));
                }
            }
        }
        for c in conns {
            let _ = c.await;
        }
    });
    (addr, tx, handle)
}

async fn http_client_worker(addr: SocketAddr, rounds: u64) -> (u64, Vec<u64>) {
    let stream = TcpStream::connect(addr).await.unwrap();
    stream.set_nodelay(true).unwrap();
    let io = TokioIo::new(stream);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(io).await.unwrap();
    let conn_task = tokio::spawn(async move {
        let _ = conn.await;
    });
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    for _ in 0..rounds {
        let t0 = Instant::now();
        let req = Request::builder()
            .method("GET")
            .uri("/ping")
            .header("host", "127.0.0.1")
            .body(Empty::<Bytes>::new())
            .unwrap();
        let resp = sender.send_request(req).await.unwrap();
        let status = resp.status().as_u16() as u64;
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        lats.push(t0.elapsed().as_nanos() as u64);
        assert!(status == 200 && body.len() == 64);
        acc = fold_digest(acc, status + body.len() as u64 + body[0] as u64 + body[63] as u64);
    }
    drop(sender);
    conn_task.await.unwrap();
    (acc, lats)
}

async fn bench_http1_get_keepalive(rounds: u64) -> BenchResult {
    let (addr, stop, srv) = start_http_server().await;
    let (digest, lats) = http_client_worker(addr, rounds).await;
    let _ = stop.send(());
    srv.await.unwrap();
    BenchResult {
        ops: rounds,
        digest,
        latencies: lats,
        has_latency: true,
    }
}

async fn bench_http1_get_conc(rounds: u64) -> BenchResult {
    let conns = 16u64;
    let (addr, stop, srv) = start_http_server().await;
    let mut clients = Vec::with_capacity(conns as usize);
    for _ in 0..conns {
        clients.push(tokio::spawn(http_client_worker(addr, rounds)));
    }
    let mut total_digest = 0u64;
    let mut all_lats = Vec::with_capacity((conns * rounds) as usize);
    for cl in clients {
        let (d, mut lats) = cl.await.unwrap();
        total_digest = (total_digest + d) & DIGEST_MASK;
        all_lats.append(&mut lats);
    }
    let _ = stop.send(());
    srv.await.unwrap();
    BenchResult {
        ops: conns * rounds,
        digest: total_digest,
        latencies: all_lats,
        has_latency: true,
    }
}

async fn bench_tcp_pingpong_4k(rounds: u64) -> BenchResult {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut buf = vec![0u8; 4096];
        for _ in 0..rounds {
            if sock.read_exact(&mut buf).await.is_err() {
                break;
            }
            sock.write_all(&buf).await.unwrap();
        }
    });
    let mut sock = TcpStream::connect(addr).await.unwrap();
    sock.set_nodelay(true).unwrap();
    let mut send_buf = vec![0u8; 4096];
    let mut recv_buf = vec![0u8; 4096];
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    for i in 0..rounds {
        fill_pattern(&mut send_buf, i);
        let t0 = Instant::now();
        sock.write_all(&send_buf).await.unwrap();
        sock.read_exact(&mut recv_buf).await.unwrap();
        lats.push(t0.elapsed().as_nanos() as u64);
        acc = fold_digest(acc, recv_buf[0] as u64 + recv_buf[4095] as u64 + 4096);
    }
    drop(sock);
    server.await.unwrap();
    BenchResult { ops: rounds, digest: acc, latencies: lats, has_latency: true }
}

async fn bench_tcp_bulk_64k(rounds: u64) -> BenchResult {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut buf = vec![0u8; 65536];
        let mut total_bytes = 0u64;
        let mut byte_sum = 0u64;
        loop {
            let n = sock.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            total_bytes += n as u64;
            for &b in &buf[..n] {
                byte_sum += b as u64;
            }
        }
        ((total_bytes & 0xffffffff) << 32) ^ (byte_sum & 0xffffffff)
    });
    {
        let mut sock = TcpStream::connect(addr).await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut chunk = vec![0u8; 65536];
        fill_pattern(&mut chunk, 17);
        for _ in 0..rounds {
            sock.write_all(&chunk).await.unwrap();
        }
        sock.shutdown().await.unwrap();
    }
    let digest = server.await.unwrap();
    BenchResult { ops: rounds * 65536, digest, latencies: Vec::new(), has_latency: false }
}

async fn bench_tcp_small_writes(rounds: u64) -> BenchResult {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut buf = vec![0u8; 4096];
        let mut total_bytes = 0u64;
        let mut byte_sum = 0u64;
        loop {
            let n = sock.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            total_bytes += n as u64;
            for &b in &buf[..n] {
                byte_sum += b as u64;
            }
        }
        ((total_bytes & 0xffffffff) << 32) ^ (byte_sum & 0xffffffff)
    });
    {
        let mut sock = TcpStream::connect(addr).await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut chunk = [0u8; 16];
        for i in 0..rounds {
            fill_pattern(&mut chunk, i);
            sock.write_all(&chunk).await.unwrap();
        }
        sock.shutdown().await.unwrap();
    }
    let digest = server.await.unwrap();
    BenchResult { ops: rounds, digest, latencies: Vec::new(), has_latency: false }
}

async fn bench_tcp_slow_reader(rounds: u64) -> BenchResult {
    let srv_sock = TcpSocket::new_v4().unwrap();
    srv_sock.set_recv_buffer_size(16384).unwrap();
    srv_sock.set_send_buffer_size(16384).unwrap();
    srv_sock.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let listener = srv_sock.listen(64).unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut buf = [0u8; 512];
        let mut total_bytes = 0u64;
        let mut byte_sum = 0u64;
        loop {
            let n = sock.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            total_bytes += n as u64;
            for &b in &buf[..n] {
                byte_sum += b as u64;
            }
        }
        ((total_bytes & 0xffffffff) << 32) ^ (byte_sum & 0xffffffff)
    });
    {
        let cli_sock = TcpSocket::new_v4().unwrap();
        cli_sock.set_recv_buffer_size(16384).unwrap();
        cli_sock.set_send_buffer_size(16384).unwrap();
        let mut sock = cli_sock.connect(addr).await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut chunk = vec![0u8; 4096];
        fill_pattern(&mut chunk, 23);
        for _ in 0..rounds {
            sock.write_all(&chunk).await.unwrap();
        }
        sock.shutdown().await.unwrap();
    }
    let digest = server.await.unwrap();
    BenchResult { ops: rounds * 4096, digest, latencies: Vec::new(), has_latency: false }
}

async fn bench_tcp_accept_conc(rounds: u64) -> BenchResult {
    let workers = 4u64;
    let total = workers * rounds;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut handlers = Vec::with_capacity(total as usize);
        for _ in 0..total {
            let (mut sock, _) = listener.accept().await.unwrap();
            handlers.push(tokio::spawn(async move {
                sock.set_nodelay(true).unwrap();
                let mut buf = [0u8; 64];
                if sock.read_exact(&mut buf).await.is_ok() {
                    let reply = [buf[0], buf[63]];
                    sock.write_all(&reply).await.unwrap();
                }
            }));
        }
        for h in handlers {
            h.await.unwrap();
        }
    });
    let mut clients = Vec::with_capacity(workers as usize);
    for wid in 0..workers {
        clients.push(tokio::spawn(async move {
            let mut send_buf = [0u8; 64];
            let mut recv_buf = [0u8; 2];
            let mut lats = Vec::with_capacity(rounds as usize);
            let mut acc = 0u64;
            for i in 0..rounds {
                fill_conn_pattern(&mut send_buf, wid, i);
                let t0 = Instant::now();
                let mut sock = TcpStream::connect(addr).await.unwrap();
                sock.set_nodelay(true).unwrap();
                sock.write_all(&send_buf).await.unwrap();
                sock.read_exact(&mut recv_buf).await.unwrap();
                lats.push(t0.elapsed().as_nanos() as u64);
                acc = fold_digest(acc, recv_buf[0] as u64 + recv_buf[1] as u64 + 2);
            }
            (acc, lats)
        }));
    }
    let mut total_digest = 0u64;
    let mut all_lats = Vec::with_capacity(total as usize);
    for cl in clients {
        let (d, mut lats) = cl.await.unwrap();
        total_digest = (total_digest + d) & DIGEST_MASK;
        all_lats.append(&mut lats);
    }
    server.await.unwrap();
    BenchResult { ops: total, digest: total_digest, latencies: all_lats, has_latency: true }
}

async fn bench_tcp_half_close(rounds: u64) -> BenchResult {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut buf = Vec::with_capacity(128);
        for _ in 0..rounds {
            let (mut sock, _) = listener.accept().await.unwrap();
            sock.set_nodelay(true).unwrap();
            buf.clear();
            sock.read_to_end(&mut buf).await.unwrap();
            sock.write_all(&buf).await.unwrap();
            sock.shutdown().await.unwrap();
        }
    });
    let mut send_buf = [0u8; 64];
    let mut recv_buf = Vec::with_capacity(128);
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    for i in 0..rounds {
        fill_pattern(&mut send_buf, i);
        let t0 = Instant::now();
        let mut sock = TcpStream::connect(addr).await.unwrap();
        sock.set_nodelay(true).unwrap();
        sock.write_all(&send_buf).await.unwrap();
        sock.shutdown().await.unwrap();
        recv_buf.clear();
        sock.read_to_end(&mut recv_buf).await.unwrap();
        lats.push(t0.elapsed().as_nanos() as u64);
        assert_eq!(recv_buf.len(), 64);
        acc = fold_digest(acc, recv_buf[0] as u64 + recv_buf[63] as u64 + 64);
    }
    server.await.unwrap();
    BenchResult { ops: rounds, digest: acc, latencies: lats, has_latency: true }
}

async fn bench_tcp_idle_conns(rounds: u64) -> BenchResult {
    let idle_n = 128usize;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut parked = Vec::with_capacity(idle_n);
        for _ in 0..idle_n {
            let (mut sock, _) = listener.accept().await.unwrap();
            parked.push(tokio::spawn(async move {
                let mut buf = [0u8; 64];
                loop {
                    match sock.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                }
            }));
        }
        let (mut active, _) = listener.accept().await.unwrap();
        active.set_nodelay(true).unwrap();
        let mut buf = [0u8; 64];
        for _ in 0..rounds {
            if active.read_exact(&mut buf).await.is_err() {
                break;
            }
            active.write_all(&buf).await.unwrap();
        }
        drop(active);
        for h in parked {
            h.await.unwrap();
        }
    });
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    {
        let mut idles = Vec::with_capacity(idle_n);
        for _ in 0..idle_n {
            let s = TcpStream::connect(addr).await.unwrap();
            s.set_nodelay(true).unwrap();
            idles.push(s);
        }
        let mut active = TcpStream::connect(addr).await.unwrap();
        active.set_nodelay(true).unwrap();
        let mut send_buf = [0u8; 64];
        let mut recv_buf = [0u8; 64];
        for i in 0..rounds {
            fill_pattern(&mut send_buf, i);
            let t0 = Instant::now();
            active.write_all(&send_buf).await.unwrap();
            active.read_exact(&mut recv_buf).await.unwrap();
            lats.push(t0.elapsed().as_nanos() as u64);
            acc = fold_digest(acc, recv_buf[0] as u64 + recv_buf[63] as u64 + 64);
        }
        drop(active);
        drop(idles);
    }
    server.await.unwrap();
    BenchResult { ops: rounds, digest: acc, latencies: lats, has_latency: true }
}

async fn bench_udp_burst_4k(rounds: u64) -> BenchResult {
    let srv_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let srv_addr = srv_sock.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut buf = vec![0u8; 4096];
        for _ in 0..rounds {
            let mut sum = 0u64;
            let mut peer = srv_addr;
            for _ in 0..4 {
                let (n, p) = srv_sock.recv_from(&mut buf).await.unwrap();
                peer = p;
                sum += n as u64 + buf[0] as u64 + buf[n - 1] as u64;
            }
            let ack = [
                ((sum >> 24) & 255) as u8,
                ((sum >> 16) & 255) as u8,
                ((sum >> 8) & 255) as u8,
                (sum & 255) as u8,
            ];
            srv_sock.send_to(&ack, peer).await.unwrap();
        }
    });
    let cli_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut send_buf = vec![0u8; 4096];
    let mut ack_buf = [0u8; 8];
    let mut acc = 0u64;
    for i in 0..rounds {
        for p in 0..4u64 {
            fill_pattern(&mut send_buf, i * 4 + p);
            cli_sock.send_to(&send_buf, srv_addr).await.unwrap();
        }
        let (n, _) = cli_sock.recv_from(&mut ack_buf).await.unwrap();
        assert_eq!(n, 4);
        let v = ((ack_buf[0] as u64) << 24)
            | ((ack_buf[1] as u64) << 16)
            | ((ack_buf[2] as u64) << 8)
            | (ack_buf[3] as u64);
        acc = fold_digest(acc, v);
    }
    server.await.unwrap();
    BenchResult { ops: rounds * 4, digest: acc, latencies: Vec::new(), has_latency: false }
}

async fn bench_unix_bulk_4k(rounds: u64) -> BenchResult {
    let path = Path::new("bench.sock");
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path).unwrap();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = vec![0u8; 4096];
        let mut total_bytes = 0u64;
        let mut byte_sum = 0u64;
        loop {
            let n = sock.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            total_bytes += n as u64;
            for &b in &buf[..n] {
                byte_sum += b as u64;
            }
        }
        ((total_bytes & 0xffffffff) << 32) ^ (byte_sum & 0xffffffff)
    });
    {
        let mut sock = UnixStream::connect(path).await.unwrap();
        let mut chunk = vec![0u8; 4096];
        fill_pattern(&mut chunk, 11);
        for _ in 0..rounds {
            sock.write_all(&chunk).await.unwrap();
        }
        sock.shutdown().await.unwrap();
    }
    let digest = server.await.unwrap();
    let _ = std::fs::remove_file(path);
    BenchResult { ops: rounds * 4096, digest, latencies: Vec::new(), has_latency: false }
}

async fn bench_unix_dgram_64b(rounds: u64) -> BenchResult {
    let _ = std::fs::remove_file("srv.dgram");
    let _ = std::fs::remove_file("cli.dgram");
    let srv_sock = UnixDatagram::bind("srv.dgram").unwrap();
    let cli_sock = UnixDatagram::bind("cli.dgram").unwrap();
    let server = tokio::spawn(async move {
        let mut buf = [0u8; 128];
        for _ in 0..rounds {
            let n = srv_sock.recv(&mut buf).await.unwrap();
            assert_eq!(n, 64);
            srv_sock.send_to(&buf[..n], "cli.dgram").await.unwrap();
        }
    });
    let mut send_buf = [0u8; 64];
    let mut recv_buf = [0u8; 128];
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    for i in 0..rounds {
        fill_pattern(&mut send_buf, i);
        let t0 = Instant::now();
        cli_sock.send_to(&send_buf, "srv.dgram").await.unwrap();
        let n = cli_sock.recv(&mut recv_buf).await.unwrap();
        lats.push(t0.elapsed().as_nanos() as u64);
        assert_eq!(n, 64);
        acc = fold_digest(acc, recv_buf[0] as u64 + recv_buf[63] as u64 + 64);
    }
    server.await.unwrap();
    let _ = std::fs::remove_file("srv.dgram");
    let _ = std::fs::remove_file("cli.dgram");
    BenchResult { ops: rounds, digest: acc, latencies: lats, has_latency: true }
}

fn print_list() {
    print!(
        "bufio_line_frame_c1\t1\t20000\t0\n\
         file_seq_rw_4k_c1\t1\t1024\t0\n\
         http1_get_conc_c4\t4\t250\t1\n\
         http1_get_keepalive_c1\t1\t2000\t1\n\
         tcp_accept_conc_c4\t4\t250\t1\n\
         tcp_accept_connect_c1\t1\t500\t1\n\
         tcp_bulk_4k_c1\t1\t4096\t0\n\
         tcp_bulk_64k_c1\t1\t1024\t0\n\
         tcp_echo_conc_c1\t1\t256\t1\n\
         tcp_echo_conc_c4\t4\t512\t1\n\
         tcp_half_close_c1\t1\t500\t1\n\
         tcp_idle_conns_c1\t1\t1000\t1\n\
         tcp_pingpong_4k_c1\t1\t2000\t1\n\
         tcp_pingpong_64b_c1\t1\t2000\t1\n\
         tcp_slow_reader_c1\t1\t1024\t0\n\
         tcp_small_writes_c1\t1\t8192\t0\n\
         udp_burst_4k_c1\t1\t1000\t0\n\
         udp_echo_64b_c1\t1\t4000\t1\n\
         unix_bulk_4k_c1\t1\t4096\t0\n\
         unix_dgram_64b_c1\t1\t4000\t1\n\
         unix_pingpong_64b_c1\t1\t4000\t1\n"
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        std::process::exit(2);
    }
    if args[1] == "list" {
        print_list();
        return;
    }
    if args[1] != "run" || args.len() < 4 {
        std::process::exit(2);
    }
    let rounds: u64 = args[2].parse().unwrap();
    let kernel = args[3].as_str();
    let cores: usize = match kernel {
        "tcp_echo_conc_c4" | "tcp_accept_conc_c4" | "http1_get_conc_c4" => 4,
        _ => 1,
    };
    let rt = if cores == 1 {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    } else {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(cores)
            .enable_all()
            .build()
            .unwrap()
    };
    let start = Instant::now();
    let mut res = rt.block_on(async move {
        match kernel {
            "tcp_pingpong_64b_c1" => bench_tcp_pingpong_64b(rounds).await,
            "tcp_pingpong_4k_c1" => bench_tcp_pingpong_4k(rounds).await,
            "tcp_echo_conc_c1" => bench_tcp_echo_conc(rounds).await,
            "tcp_echo_conc_c4" => bench_tcp_echo_conc(rounds).await,
            "tcp_bulk_4k_c1" => bench_tcp_bulk_4k(rounds).await,
            "tcp_bulk_64k_c1" => bench_tcp_bulk_64k(rounds).await,
            "tcp_small_writes_c1" => bench_tcp_small_writes(rounds).await,
            "tcp_slow_reader_c1" => bench_tcp_slow_reader(rounds).await,
            "tcp_accept_connect_c1" => bench_tcp_accept_connect(rounds).await,
            "tcp_accept_conc_c4" => bench_tcp_accept_conc(rounds).await,
            "tcp_half_close_c1" => bench_tcp_half_close(rounds).await,
            "tcp_idle_conns_c1" => bench_tcp_idle_conns(rounds).await,
            "udp_echo_64b_c1" => bench_udp_echo_64b(rounds).await,
            "udp_burst_4k_c1" => bench_udp_burst_4k(rounds).await,
            "unix_pingpong_64b_c1" => bench_unix_pingpong_64b(rounds).await,
            "unix_bulk_4k_c1" => bench_unix_bulk_4k(rounds).await,
            "unix_dgram_64b_c1" => bench_unix_dgram_64b(rounds).await,
            "bufio_line_frame_c1" => bench_bufio_line_frame(rounds).await,
            "file_seq_rw_4k_c1" => bench_file_seq_rw_4k(rounds).await,
            "http1_get_keepalive_c1" => bench_http1_get_keepalive(rounds).await,
            "http1_get_conc_c4" => bench_http1_get_conc(rounds).await,
            _ => std::process::exit(2),
        }
    });
    let elapsed = start.elapsed().as_nanos() as u64;
    if res.has_latency {
        res.latencies.sort_unstable();
        let p50 = percentile_ns(&res.latencies, 50, 100);
        let p99 = percentile_ns(&res.latencies, 99, 100);
        let p999 = percentile_ns(&res.latencies, 999, 1000);
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            kernel, cores, elapsed, res.ops, res.digest, p50, p99, p999
        );
    } else {
        println!(
            "{}\t{}\t{}\t{}\t{}\t-\t-\t-",
            kernel, cores, elapsed, res.ops, res.digest
        );
    }
}
