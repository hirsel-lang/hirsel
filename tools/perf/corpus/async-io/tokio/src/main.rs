use bytes::Bytes;
use http::{Method, Request, Response};
use http_body_util::{BodyExt, Empty, Full};
use hyper::body::{Body, Frame, SizeHint};
use hyper::server::conn::http1 as server_http1;
use hyper::service::service_fn;
use hyper_util::client::legacy::Client as LegacyClient;
use hyper_util::rt::{TokioExecutor, TokioIo};
use std::convert::Infallible;
use std::env;
use std::io::SeekFrom;
use std::net::SocketAddr;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Instant;
use tokio::fs::File;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufReader, BufWriter};
use tokio::net::{TcpListener, TcpSocket, TcpStream, UdpSocket, UnixDatagram, UnixListener, UnixStream};
use tokio::sync::{mpsc, oneshot, Semaphore};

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

struct ChunkedEight {
    chunk: Bytes,
    rem: usize,
}

impl Body for ChunkedEight {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        if self.rem == 0 {
            Poll::Ready(None)
        } else {
            self.rem -= 1;
            Poll::Ready(Some(Ok(Frame::data(self.chunk.clone()))))
        }
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::default()
    }
}

async fn bench_bufio_len_frame(rounds: u64) -> BenchResult {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (sock, _) = listener.accept().await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut reader = BufReader::with_capacity(4096, sock);
        let mut hdr = [0u8; 4];
        let mut payload = [0u8; 128];
        let mut acc = 0u64;
        loop {
            match reader.read_exact(&mut hdr).await {
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => panic!("{e}"),
            }
            let flen = u32::from_be_bytes(hdr) as usize;
            reader.read_exact(&mut payload[..flen]).await.unwrap();
            acc = fold_digest(
                acc,
                flen as u64 + payload[0] as u64 + payload[flen - 1] as u64,
            );
        }
        acc
    });
    {
        let sock = TcpStream::connect(addr).await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut writer = BufWriter::with_capacity(2048, sock);
        let mut out_buf = Vec::with_capacity(2048);
        for i in 0..rounds {
            let flen = 32usize + (i & 63) as usize;
            out_buf.extend_from_slice(&(flen as u32).to_be_bytes());
            for j in 0..flen {
                out_buf.push(((i + j as u64) & 255) as u8);
            }
            if out_buf.len() >= 1024 {
                writer.write_all(&out_buf).await.unwrap();
                out_buf.clear();
            }
        }
        if !out_buf.is_empty() {
            writer.write_all(&out_buf).await.unwrap();
        }
        writer.flush().await.unwrap();
        writer.into_inner().shutdown().await.unwrap();
    }
    let digest = server.await.unwrap();
    BenchResult { ops: rounds, digest, latencies: Vec::new(), has_latency: false }
}

async fn bench_stream_copy_4k(rounds: u64) -> BenchResult {
    let sink_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let sink_addr = sink_ln.local_addr().unwrap();
    let relay_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let relay_addr = relay_ln.local_addr().unwrap();
    let sink = tokio::spawn(async move {
        let (mut sock, _) = sink_ln.accept().await.unwrap();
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
    let relay = tokio::spawn(async move {
        let (mut in_sock, _) = relay_ln.accept().await.unwrap();
        in_sock.set_nodelay(true).unwrap();
        let mut out_sock = TcpStream::connect(sink_addr).await.unwrap();
        out_sock.set_nodelay(true).unwrap();
        tokio::io::copy(&mut in_sock, &mut out_sock).await.unwrap();
        out_sock.shutdown().await.unwrap();
    });
    {
        let mut sock = TcpStream::connect(relay_addr).await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut chunk = vec![0u8; 4096];
        fill_pattern(&mut chunk, 29);
        for _ in 0..rounds {
            sock.write_all(&chunk).await.unwrap();
        }
        sock.shutdown().await.unwrap();
    }
    relay.await.unwrap();
    let digest = sink.await.unwrap();
    BenchResult { ops: rounds * 4096, digest, latencies: Vec::new(), has_latency: false }
}

async fn bench_stream_rechunk(rounds: u64) -> BenchResult {
    let sink_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let sink_addr = sink_ln.local_addr().unwrap();
    let relay_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let relay_addr = relay_ln.local_addr().unwrap();
    let sink = tokio::spawn(async move {
        let (mut sock, _) = sink_ln.accept().await.unwrap();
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
    let relay = tokio::spawn(async move {
        let (in_sock, _) = relay_ln.accept().await.unwrap();
        in_sock.set_nodelay(true).unwrap();
        let mut reader = BufReader::with_capacity(4096, in_sock);
        let mut out_sock = TcpStream::connect(sink_addr).await.unwrap();
        out_sock.set_nodelay(true).unwrap();
        let mut piece = [0u8; 512];
        loop {
            let mut filled = 0usize;
            while filled < 512 {
                let n = reader.read(&mut piece[filled..]).await.unwrap();
                if n == 0 {
                    break;
                }
                filled += n;
            }
            if filled == 0 {
                break;
            }
            out_sock.write_all(&piece[..filled]).await.unwrap();
        }
        out_sock.shutdown().await.unwrap();
    });
    {
        let mut sock = TcpStream::connect(relay_addr).await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut chunk = vec![0u8; 4096];
        fill_pattern(&mut chunk, 31);
        for _ in 0..rounds {
            sock.write_all(&chunk).await.unwrap();
        }
        sock.shutdown().await.unwrap();
    }
    relay.await.unwrap();
    let digest = sink.await.unwrap();
    BenchResult { ops: rounds * 4096, digest, latencies: Vec::new(), has_latency: false }
}

async fn bench_file_random_read(rounds: u64) -> BenchResult {
    let name = "bench_rand_read.dat";
    let mut chunk = vec![0u8; 4096];
    {
        let mut wf = File::create(name).await.unwrap();
        for p in 0..1024u64 {
            fill_pattern(&mut chunk, p);
            wf.write_all(&chunk).await.unwrap();
        }
        wf.flush().await.unwrap();
    }
    let mut rf = File::open(name).await.unwrap();
    let mut buf = vec![0u8; 4096];
    let mut acc = 0u64;
    for i in 0..rounds {
        let page = ((i.wrapping_mul(2654435761)) >> 22) & 1023;
        let off = page * 4096;
        rf.seek(SeekFrom::Start(off)).await.unwrap();
        rf.read_exact(&mut buf).await.unwrap();
        acc = fold_digest(acc, buf[0] as u64 + buf[4095] as u64 + 4096);
    }
    drop(rf);
    let _ = tokio::fs::remove_file(name).await;
    BenchResult { ops: rounds, digest: acc, latencies: Vec::new(), has_latency: false }
}

async fn bench_file_stat_loop(rounds: u64) -> BenchResult {
    let mut names = Vec::with_capacity(16);
    for k in 0..16u64 {
        let nm = format!("bench_stat_{k}.dat");
        let mut payload = vec![0u8; (64 + k * 16) as usize];
        fill_pattern(&mut payload, k);
        tokio::fs::write(&nm, &payload).await.unwrap();
        names.push(nm);
    }
    let mut acc = 0u64;
    for i in 0..rounds {
        let md = tokio::fs::metadata(&names[(i & 15) as usize]).await.unwrap();
        acc = fold_digest(acc, md.len());
    }
    for nm in &names {
        let _ = tokio::fs::remove_file(nm).await;
    }
    BenchResult { ops: rounds, digest: acc, latencies: Vec::new(), has_latency: false }
}

async fn bench_file_copy(rounds: u64) -> BenchResult {
    let src_name = "bench_copy_src.dat";
    let dst_name = "bench_copy_dst.dat";
    let mut chunk = vec![0u8; 4096];
    {
        let mut wf = File::create(src_name).await.unwrap();
        for p in 0..256u64 {
            fill_pattern(&mut chunk, p + 5);
            wf.write_all(&chunk).await.unwrap();
        }
        wf.flush().await.unwrap();
    }
    let mut acc = 0u64;
    let mut b1 = [0u8; 1];
    let mut b2 = [0u8; 1];
    for _ in 0..rounds {
        tokio::fs::copy(src_name, dst_name).await.unwrap();
        let mut vf = File::open(dst_name).await.unwrap();
        let sz = vf.metadata().await.unwrap().len();
        vf.seek(SeekFrom::Start(0)).await.unwrap();
        vf.read_exact(&mut b1).await.unwrap();
        vf.seek(SeekFrom::Start(sz - 1)).await.unwrap();
        vf.read_exact(&mut b2).await.unwrap();
        acc = fold_digest(acc, sz + b1[0] as u64 + b2[0] as u64);
    }
    let _ = tokio::fs::remove_file(src_name).await;
    let _ = tokio::fs::remove_file(dst_name).await;
    BenchResult { ops: rounds * 1048576, digest: acc, latencies: Vec::new(), has_latency: false }
}

async fn bench_file_sendfile_tcp(rounds: u64) -> BenchResult {
    let name = "bench_sendfile.dat";
    let file_len = 1048576u64;
    let mut chunk = vec![0u8; 4096];
    {
        let mut wf = File::create(name).await.unwrap();
        for p in 0..256u64 {
            fill_pattern(&mut chunk, p + 37);
            wf.write_all(&chunk).await.unwrap();
        }
        wf.flush().await.unwrap();
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut f = File::open(name).await.unwrap();
        for _ in 0..rounds {
            f.seek(SeekFrom::Start(0)).await.unwrap();
            tokio::io::copy(&mut f, &mut sock).await.unwrap();
        }
        sock.shutdown().await.unwrap();
    });
    let mut sock = TcpStream::connect(addr).await.unwrap();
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
    server.await.unwrap();
    let _ = tokio::fs::remove_file(name).await;
    let digest = ((total_bytes & 0xffffffff) << 32) ^ (byte_sum & 0xffffffff);
    BenchResult { ops: rounds * file_len, digest, latencies: Vec::new(), has_latency: false }
}

async fn bench_http1_post_4k(rounds: u64) -> BenchResult {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let srv = tokio::spawn(async move {
        let mut conns = Vec::new();
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                res = listener.accept() => {
                    let (stream, _) = res.unwrap();
                    stream.set_nodelay(true).unwrap();
                    let io = TokioIo::new(stream);
                    conns.push(tokio::spawn(async move {
                        let _ = server_http1::Builder::new()
                            .serve_connection(io, service_fn(|req: Request<hyper::body::Incoming>| async move {
                                let body = req.into_body().collect().await.unwrap().to_bytes();
                                Ok::<_, Infallible>(Response::new(Full::new(body)))
                            }))
                            .await;
                    }));
                }
            }
        }
        for c in conns {
            let _ = c.await;
        }
    });
    let stream = TcpStream::connect(addr).await.unwrap();
    stream.set_nodelay(true).unwrap();
    let io = TokioIo::new(stream);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(io).await.unwrap();
    let driver = tokio::spawn(async move {
        let _ = conn.await;
    });
    let mut send_buf = vec![0u8; 4096];
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    for i in 0..rounds {
        fill_pattern(&mut send_buf, i);
        let t0 = Instant::now();
        let req = Request::builder()
            .method(Method::POST)
            .uri("/echo")
            .header("host", "127.0.0.1")
            .body(Full::new(Bytes::copy_from_slice(&send_buf)))
            .unwrap();
        let resp = sender.send_request(req).await.unwrap();
        let status = resp.status().as_u16() as u64;
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        lats.push(t0.elapsed().as_nanos() as u64);
        assert_eq!(status, 200);
        assert_eq!(body.len(), 4096);
        acc = fold_digest(acc, status + 4096 + body[0] as u64 + body[4095] as u64);
    }
    drop(sender);
    let _ = driver.await;
    let _ = stop_tx.send(());
    srv.await.unwrap();
    BenchResult { ops: rounds, digest: acc, latencies: lats, has_latency: true }
}

async fn bench_http1_chunked(rounds: u64) -> BenchResult {
    let mut chunk_vec = vec![0u8; 1024];
    fill_pattern(&mut chunk_vec, 41);
    let chunk_bytes = Bytes::from(chunk_vec);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let srv = tokio::spawn(async move {
        let mut conns = Vec::new();
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                res = listener.accept() => {
                    let (stream, _) = res.unwrap();
                    stream.set_nodelay(true).unwrap();
                    let io = TokioIo::new(stream);
                    let cb = chunk_bytes.clone();
                    conns.push(tokio::spawn(async move {
                        let _ = server_http1::Builder::new()
                            .serve_connection(io, service_fn(move |_req: Request<hyper::body::Incoming>| {
                                let c = cb.clone();
                                async move {
                                    Ok::<_, Infallible>(Response::new(ChunkedEight { chunk: c, rem: 8 }))
                                }
                            }))
                            .await;
                    }));
                }
            }
        }
        for c in conns {
            let _ = c.await;
        }
    });
    let stream = TcpStream::connect(addr).await.unwrap();
    stream.set_nodelay(true).unwrap();
    let io = TokioIo::new(stream);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(io).await.unwrap();
    let driver = tokio::spawn(async move {
        let _ = conn.await;
    });
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    for _ in 0..rounds {
        let t0 = Instant::now();
        let req = Request::builder()
            .uri("/chunked")
            .header("host", "127.0.0.1")
            .body(Empty::<Bytes>::new())
            .unwrap();
        let resp = sender.send_request(req).await.unwrap();
        let status = resp.status().as_u16() as u64;
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        lats.push(t0.elapsed().as_nanos() as u64);
        assert_eq!(status, 200);
        assert_eq!(body.len(), 8192);
        acc = fold_digest(acc, status + 8192 + body[0] as u64 + body[8191] as u64);
    }
    drop(sender);
    let _ = driver.await;
    let _ = stop_tx.send(());
    srv.await.unwrap();
    BenchResult { ops: rounds, digest: acc, latencies: lats, has_latency: true }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    if buf.len() < 4 {
        return None;
    }
    for i in 0..=(buf.len() - 4) {
        if &buf[i..i + 4] == b"\r\n\r\n" {
            return Some(i + 4);
        }
    }
    None
}

async fn bench_http1_pipelined(rounds: u64) -> BenchResult {
    let depth = 16u64;
    let (addr, stop, srv) = start_http_server().await;
    let mut batch = Vec::with_capacity(depth as usize * 48);
    for _ in 0..depth {
        batch.extend_from_slice(b"GET /ping HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    }
    let mut acc = 0u64;
    {
        let mut sock = TcpStream::connect(addr).await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut ring = Vec::with_capacity(8192);
        let mut tmp = vec![0u8; 8192];
        for _ in 0..rounds {
            sock.write_all(&batch).await.unwrap();
            let mut got_resps = 0u64;
            while got_resps < depth {
                if let Some(hdr_end) = find_header_end(&ring) {
                    if ring.len() >= hdr_end + 64 {
                        let first_b = ring[hdr_end] as u64;
                        let last_b = ring[hdr_end + 63] as u64;
                        acc = fold_digest(acc, 200 + 64 + first_b + last_b);
                        ring.drain(..hdr_end + 64);
                        got_resps += 1;
                        continue;
                    }
                }
                let n = sock.read(&mut tmp).await.unwrap();
                assert!(n > 0);
                ring.extend_from_slice(&tmp[..n]);
            }
        }
        sock.shutdown().await.unwrap();
    }
    let _ = stop.send(());
    srv.await.unwrap();
    BenchResult { ops: rounds * depth, digest: acc, latencies: Vec::new(), has_latency: false }
}

async fn bench_http1_pool_client(rounds: u64) -> BenchResult {
    let conns = 16u64;
    let (addr, stop, srv) = start_http_server().await;
    let client = LegacyClient::builder(TokioExecutor::new())
        .pool_max_idle_per_host(32)
        .build_http::<Empty<Bytes>>();
    let url = format!("http://{}/ping", addr);
    let mut workers = Vec::with_capacity(conns as usize);
    for _ in 0..conns {
        let cl = client.clone();
        let u = url.clone();
        workers.push(tokio::spawn(async move {
            let mut lats = Vec::with_capacity(rounds as usize);
            let mut acc = 0u64;
            for _ in 0..rounds {
                let t0 = Instant::now();
                let resp = cl.get(u.parse().unwrap()).await.unwrap();
                let status = resp.status().as_u16() as u64;
                let body = resp.into_body().collect().await.unwrap().to_bytes();
                lats.push(t0.elapsed().as_nanos() as u64);
                assert_eq!(status, 200);
                assert_eq!(body.len(), 64);
                acc = fold_digest(acc, status + 64 + body[0] as u64 + body[63] as u64);
            }
            (acc, lats)
        }));
    }
    let mut total_digest = 0u64;
    let mut all_lats = Vec::with_capacity((conns * rounds) as usize);
    for w in workers {
        let (d, mut lats) = w.await.unwrap();
        total_digest = (total_digest + d) & DIGEST_MASK;
        all_lats.append(&mut lats);
    }
    drop(client);
    let _ = stop.send(());
    srv.await.unwrap();
    BenchResult { ops: conns * rounds, digest: total_digest, latencies: all_lats, has_latency: true }
}

async fn bench_svc_tcp_proxy(rounds: u64) -> BenchResult {
    let back_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let back_addr = back_ln.local_addr().unwrap();
    let proxy_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_addr = proxy_ln.local_addr().unwrap();
    let backend = tokio::spawn(async move {
        let (mut sock, _) = back_ln.accept().await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut buf = [0u8; 64];
        for _ in 0..rounds {
            sock.read_exact(&mut buf).await.unwrap();
            sock.write_all(&buf).await.unwrap();
        }
    });
    let proxy = tokio::spawn(async move {
        let (cli, _) = proxy_ln.accept().await.unwrap();
        cli.set_nodelay(true).unwrap();
        let back = TcpStream::connect(back_addr).await.unwrap();
        back.set_nodelay(true).unwrap();
        let (mut cr, mut cw) = cli.into_split();
        let (mut br, mut bw) = back.into_split();
        let up = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut cr, &mut bw).await;
        });
        let dn = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut br, &mut cw).await;
        });
        up.await.unwrap();
        dn.await.unwrap();
    });
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    {
        let mut sock = TcpStream::connect(proxy_addr).await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut send_buf = [0u8; 64];
        let mut recv_buf = [0u8; 64];
        for i in 0..rounds {
            fill_pattern(&mut send_buf, i);
            let t0 = Instant::now();
            sock.write_all(&send_buf).await.unwrap();
            sock.read_exact(&mut recv_buf).await.unwrap();
            lats.push(t0.elapsed().as_nanos() as u64);
            acc = fold_digest(acc, recv_buf[0] as u64 + recv_buf[63] as u64 + 64);
        }
    }
    proxy.await.unwrap();
    backend.await.unwrap();
    BenchResult { ops: rounds, digest: acc, latencies: lats, has_latency: true }
}

async fn bench_svc_pubsub_fanout(rounds: u64) -> BenchResult {
    let subs = 8usize;
    let sub_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let sub_addr = sub_ln.local_addr().unwrap();
    let pub_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let pub_addr = pub_ln.local_addr().unwrap();
    let broker = tokio::spawn(async move {
        let mut sub_txs = Vec::with_capacity(subs);
        let mut writers = Vec::with_capacity(subs);
        for _ in 0..subs {
            let (mut sock, _) = sub_ln.accept().await.unwrap();
            sock.set_nodelay(true).unwrap();
            let (tx, mut rx) = mpsc::channel::<Arc<[u8; 64]>>(64);
            sub_txs.push(tx);
            writers.push(tokio::spawn(async move {
                while let Some(msg) = rx.recv().await {
                    sock.write_all(&*msg).await.unwrap();
                }
            }));
        }
        let (mut pub_sock, _) = pub_ln.accept().await.unwrap();
        pub_sock.set_nodelay(true).unwrap();
        for _ in 0..rounds {
            let mut msg = [0u8; 64];
            pub_sock.read_exact(&mut msg).await.unwrap();
            let shared = Arc::new(msg);
            for tx in &sub_txs {
                tx.send(Arc::clone(&shared)).await.unwrap();
            }
        }
        drop(sub_txs);
        for w in writers {
            w.await.unwrap();
        }
    });
    let mut sub_tasks = Vec::with_capacity(subs);
    for _ in 0..subs {
        sub_tasks.push(tokio::spawn(async move {
            let mut sock = TcpStream::connect(sub_addr).await.unwrap();
            sock.set_nodelay(true).unwrap();
            let mut buf = [0u8; 64];
            let mut acc = 0u64;
            for _ in 0..rounds {
                sock.read_exact(&mut buf).await.unwrap();
                acc = fold_digest(acc, buf[0] as u64 + buf[63] as u64 + 64);
            }
            acc
        }));
    }
    {
        let mut pub_sock = TcpStream::connect(pub_addr).await.unwrap();
        pub_sock.set_nodelay(true).unwrap();
        let mut msg = [0u8; 64];
        for i in 0..rounds {
            fill_pattern(&mut msg, i);
            pub_sock.write_all(&msg).await.unwrap();
        }
    }
    let mut total_digest = 0u64;
    for st in sub_tasks {
        total_digest = (total_digest + st.await.unwrap()) & DIGEST_MASK;
    }
    broker.await.unwrap();
    BenchResult { ops: rounds * subs as u64, digest: total_digest, latencies: Vec::new(), has_latency: false }
}

async fn bench_svc_hedge_retry(rounds: u64) -> BenchResult {
    let p_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let p_addr = p_ln.local_addr().unwrap();
    let s_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let s_addr = s_ln.local_addr().unwrap();
    let spawn_backend = |ln: TcpListener, reject_eighth: bool| {
        tokio::spawn(async move {
            let (mut sock, _) = ln.accept().await.unwrap();
            sock.set_nodelay(true).unwrap();
            let mut buf = [0u8; 64];
            let mut ok_msg = [0u8; 65];
            ok_msg[0] = 1;
            loop {
                if sock.read_exact(&mut buf).await.is_err() {
                    break;
                }
                if reject_eighth && (buf[0] & 7) == 0 {
                    sock.write_all(&[0u8]).await.unwrap();
                } else {
                    ok_msg[1..].copy_from_slice(&buf);
                    sock.write_all(&ok_msg).await.unwrap();
                }
            }
        })
    };
    let primary = spawn_backend(p_ln, true);
    let secondary = spawn_backend(s_ln, false);
    let mut lats = Vec::with_capacity(rounds as usize);
    let mut acc = 0u64;
    {
        let mut p_sock = TcpStream::connect(p_addr).await.unwrap();
        p_sock.set_nodelay(true).unwrap();
        let mut s_sock = TcpStream::connect(s_addr).await.unwrap();
        s_sock.set_nodelay(true).unwrap();
        let mut send_buf = [0u8; 64];
        let mut tag = [0u8; 1];
        let mut recv_buf = [0u8; 64];
        for i in 0..rounds {
            fill_pattern(&mut send_buf, i);
            let t0 = Instant::now();
            p_sock.write_all(&send_buf).await.unwrap();
            p_sock.read_exact(&mut tag).await.unwrap();
            if tag[0] == 1 {
                p_sock.read_exact(&mut recv_buf).await.unwrap();
            } else {
                s_sock.write_all(&send_buf).await.unwrap();
                s_sock.read_exact(&mut tag).await.unwrap();
                assert_eq!(tag[0], 1);
                s_sock.read_exact(&mut recv_buf).await.unwrap();
            }
            lats.push(t0.elapsed().as_nanos() as u64);
            acc = fold_digest(acc, recv_buf[0] as u64 + recv_buf[63] as u64 + 64);
        }
    }
    primary.await.unwrap();
    secondary.await.unwrap();
    BenchResult { ops: rounds, digest: acc, latencies: lats, has_latency: true }
}

async fn bench_svc_rate_limit(rounds: u64) -> BenchResult {
    let conns = 4u64;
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
                    sock.read_exact(&mut buf).await.unwrap();
                    sock.write_all(&buf).await.unwrap();
                }
            }));
        }
        for h in handlers {
            h.await.unwrap();
        }
    });
    let sem = Arc::new(Semaphore::new(2));
    let mut clients = Vec::with_capacity(conns as usize);
    for id in 0..conns {
        let s = Arc::clone(&sem);
        clients.push(tokio::spawn(async move {
            let mut sock = TcpStream::connect(addr).await.unwrap();
            sock.set_nodelay(true).unwrap();
            let mut send_buf = [0u8; 64];
            let mut recv_buf = [0u8; 64];
            let mut lats = Vec::with_capacity(rounds as usize);
            let mut acc = 0u64;
            for i in 0..rounds {
                fill_conn_pattern(&mut send_buf, id, i);
                let t0 = Instant::now();
                let _permit = s.acquire().await.unwrap();
                sock.write_all(&send_buf).await.unwrap();
                sock.read_exact(&mut recv_buf).await.unwrap();
                drop(_permit);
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
    BenchResult { ops: conns * rounds, digest: total_digest, latencies: all_lats, has_latency: true }
}

struct CoalesceReq {
    payload: [u8; 64],
    reply: oneshot::Sender<[u8; 64]>,
}

async fn bench_svc_batch_coalesce(rounds: u64) -> BenchResult {
    let callers = 8u64;
    let back_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let back_addr = back_ln.local_addr().unwrap();
    let backend = tokio::spawn(async move {
        let (mut sock, _) = back_ln.accept().await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut hdr = [0u8; 4];
        let mut buf = vec![0u8; 512];
        loop {
            if sock.read_exact(&mut hdr).await.is_err() {
                break;
            }
            let cnt = u32::from_be_bytes(hdr) as usize;
            let len = cnt * 64;
            sock.read_exact(&mut buf[..len]).await.unwrap();
            sock.write_all(&buf[..len]).await.unwrap();
        }
    });
    let (req_tx, mut req_rx) = mpsc::channel::<CoalesceReq>(32);
    let coal = tokio::spawn(async move {
        let mut sock = TcpStream::connect(back_addr).await.unwrap();
        sock.set_nodelay(true).unwrap();
        let mut wire = Vec::with_capacity(516);
        let mut resp = vec![0u8; 512];
        let mut batch: Vec<CoalesceReq> = Vec::with_capacity(8);
        while let Some(first) = req_rx.recv().await {
            batch.clear();
            batch.push(first);
            while batch.len() < 8 {
                match req_rx.try_recv() {
                    Ok(more) => batch.push(more),
                    Err(_) => break,
                }
            }
            let cnt = batch.len();
            wire.clear();
            wire.extend_from_slice(&(cnt as u32).to_be_bytes());
            for r in &batch {
                wire.extend_from_slice(&r.payload);
            }
            sock.write_all(&wire).await.unwrap();
            let len = cnt * 64;
            sock.read_exact(&mut resp[..len]).await.unwrap();
            for (i, r) in batch.drain(..).enumerate() {
                let mut piece = [0u8; 64];
                piece.copy_from_slice(&resp[i * 64..(i + 1) * 64]);
                let _ = r.reply.send(piece);
            }
        }
    });
    let mut clients = Vec::with_capacity(callers as usize);
    for cid in 0..callers {
        let tx = req_tx.clone();
        clients.push(tokio::spawn(async move {
            let mut lats = Vec::with_capacity(rounds as usize);
            let mut acc = 0u64;
            for i in 0..rounds {
                let mut msg = [0u8; 64];
                fill_conn_pattern(&mut msg, cid, i);
                let t0 = Instant::now();
                let (rtx, rrx) = oneshot::channel();
                tx.send(CoalesceReq { payload: msg, reply: rtx }).await.unwrap();
                let got = rrx.await.unwrap();
                lats.push(t0.elapsed().as_nanos() as u64);
                acc = fold_digest(acc, got[0] as u64 + got[63] as u64 + 64);
            }
            (acc, lats)
        }));
    }
    drop(req_tx);
    let mut total_digest = 0u64;
    let mut all_lats = Vec::with_capacity((callers * rounds) as usize);
    for cl in clients {
        let (d, mut lats) = cl.await.unwrap();
        total_digest = (total_digest + d) & DIGEST_MASK;
        all_lats.append(&mut lats);
    }
    coal.await.unwrap();
    backend.await.unwrap();
    BenchResult { ops: callers * rounds, digest: total_digest, latencies: all_lats, has_latency: true }
}

fn mix_64b(input: &[u8; 64]) -> [u8; 64] {
    let mut out = [0u8; 64];
    for j in 0..64usize {
        let mut v = input[j] as u64;
        for _ in 0..8 {
            v = (v * 31 + j as u64 + 7) & 255;
        }
        out[j] = v as u8;
    }
    out
}

async fn bench_svc_worker_pool(rounds: u64) -> BenchResult {
    let conns = 16u64;
    let workers = 8usize;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (job_tx, mut job_rx) = mpsc::channel::<CoalesceReq>(64);
    let disp = tokio::spawn(async move {
        let mut wtxs = Vec::with_capacity(workers);
        let mut wtasks = Vec::with_capacity(workers);
        for _ in 0..workers {
            let (tx, mut rx) = mpsc::channel::<CoalesceReq>(16);
            wtxs.push(tx);
            wtasks.push(tokio::spawn(async move {
                while let Some(job) = rx.recv().await {
                    let out = mix_64b(&job.payload);
                    let _ = job.reply.send(out);
                }
            }));
        }
        let mut rr = 0usize;
        while let Some(job) = job_rx.recv().await {
            wtxs[rr & 7].send(job).await.unwrap();
            rr += 1;
        }
        drop(wtxs);
        for wt in wtasks {
            wt.await.unwrap();
        }
    });
    let server = tokio::spawn(async move {
        let mut handlers = Vec::with_capacity(conns as usize);
        for _ in 0..conns {
            let (mut sock, _) = listener.accept().await.unwrap();
            sock.set_nodelay(true).unwrap();
            let tx = job_tx.clone();
            handlers.push(tokio::spawn(async move {
                let mut buf = [0u8; 64];
                for _ in 0..rounds {
                    if sock.read_exact(&mut buf).await.is_err() {
                        break;
                    }
                    let (rtx, rrx) = oneshot::channel();
                    tx.send(CoalesceReq { payload: buf, reply: rtx }).await.unwrap();
                    let out = rrx.await.unwrap();
                    sock.write_all(&out).await.unwrap();
                }
            }));
        }
        drop(job_tx);
        for h in handlers {
            h.await.unwrap();
        }
    });
    let mut clients = Vec::with_capacity(conns as usize);
    for id in 0..conns {
        clients.push(tokio::spawn(async move {
            let mut sock = TcpStream::connect(addr).await.unwrap();
            sock.set_nodelay(true).unwrap();
            let mut send_buf = [0u8; 64];
            let mut recv_buf = [0u8; 64];
            let mut lats = Vec::with_capacity(rounds as usize);
            let mut acc = 0u64;
            for i in 0..rounds {
                fill_conn_pattern(&mut send_buf, id, i);
                let t0 = Instant::now();
                sock.write_all(&send_buf).await.unwrap();
                sock.read_exact(&mut recv_buf).await.unwrap();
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
    disp.await.unwrap();
    BenchResult { ops: conns * rounds, digest: total_digest, latencies: all_lats, has_latency: true }
}

async fn bench_svc_graceful_shutdown(rounds: u64) -> BenchResult {
    let conns = 8u64;
    let reqs_per = 8u64;
    let mut acc = 0u64;
    for _ in 0..rounds {
        let (addr, stop, srv) = start_http_server().await;
        let mut clients = Vec::with_capacity(conns as usize);
        for _ in 0..conns {
            clients.push(tokio::spawn(async move {
                let stream = TcpStream::connect(addr).await.unwrap();
                stream.set_nodelay(true).unwrap();
                let io = TokioIo::new(stream);
                let (mut sender, conn) = hyper::client::conn::http1::handshake(io).await.unwrap();
                let driver = tokio::spawn(async move {
                    let _ = conn.await;
                });
                let mut d = 0u64;
                for _ in 0..reqs_per {
                    let req = Request::builder()
                        .uri("/ping")
                        .header("host", "127.0.0.1")
                        .body(Empty::<Bytes>::new())
                        .unwrap();
                    let resp = sender.send_request(req).await.unwrap();
                    let status = resp.status().as_u16() as u64;
                    let body = resp.into_body().collect().await.unwrap().to_bytes();
                    assert_eq!(status, 200);
                    assert_eq!(body.len(), 64);
                    d = fold_digest(d, status + 64 + body[0] as u64 + body[63] as u64);
                }
                drop(sender);
                let _ = driver.await;
                d
            }));
        }
        let mut round_digest = 0u64;
        for cl in clients {
            round_digest = (round_digest + cl.await.unwrap()) & DIGEST_MASK;
        }
        let _ = stop.send(());
        srv.await.unwrap();
        acc = fold_digest(acc, round_digest);
    }
    BenchResult { ops: rounds * conns * reqs_per, digest: acc, latencies: Vec::new(), has_latency: false }
}

fn hash_4k_to_64b(input: &[u8; 4096]) -> [u8; 64] {
    let mut out = [0u8; 64];
    for j in 0..64usize {
        let mut h = 2166136261u64 ^ j as u64;
        let mut k = j;
        while k < 4096 {
            h = ((h ^ input[k] as u64) * 16777619) & 0xffffffff;
            k += 64;
        }
        for _ in 0..8 {
            h = ((h ^ (h >> 13)) * 16777619) & 0xffffffff;
        }
        out[j] = (h & 255) as u8;
    }
    out
}

async fn bench_svc_mixed_cpu_io(rounds: u64) -> BenchResult {
    let conns = 16u64;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut handlers = Vec::with_capacity(conns as usize);
        for _ in 0..conns {
            let (mut sock, _) = listener.accept().await.unwrap();
            sock.set_nodelay(true).unwrap();
            handlers.push(tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                for _ in 0..rounds {
                    if sock.read_exact(&mut buf).await.is_err() {
                        break;
                    }
                    let reply = hash_4k_to_64b(&buf);
                    sock.write_all(&reply).await.unwrap();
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
            let mut sock = TcpStream::connect(addr).await.unwrap();
            sock.set_nodelay(true).unwrap();
            let mut send_buf = vec![0u8; 4096];
            let mut recv_buf = [0u8; 64];
            let mut lats = Vec::with_capacity(rounds as usize);
            let mut acc = 0u64;
            for i in 0..rounds {
                fill_conn_pattern(&mut send_buf, id, i);
                let t0 = Instant::now();
                sock.write_all(&send_buf).await.unwrap();
                sock.read_exact(&mut recv_buf).await.unwrap();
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
    BenchResult { ops: conns * rounds, digest: total_digest, latencies: all_lats, has_latency: true }
}

fn print_list() {
    print!(
        "bufio_len_frame_c1\t1\t20000\t0\n\
         bufio_line_frame_c1\t1\t20000\t0\n\
         file_copy_c1\t1\t16\t0\n\
         file_random_read_c1\t1\t4096\t0\n\
         file_sendfile_tcp_c1\t1\t16\t0\n\
         file_seq_rw_4k_c1\t1\t1024\t0\n\
         file_stat_loop_c1\t1\t4096\t0\n\
         http1_chunked_c1\t1\t1000\t1\n\
         http1_get_conc_c4\t4\t250\t1\n\
         http1_get_keepalive_c1\t1\t2000\t1\n\
         http1_pipelined_c1\t1\t250\t0\n\
         http1_pool_client_c4\t4\t250\t1\n\
         http1_post_4k_c1\t1\t1000\t1\n\
         stream_copy_4k_c1\t1\t2048\t0\n\
         stream_rechunk_c1\t1\t2048\t0\n\
         svc_batch_coalesce_c1\t1\t250\t1\n\
         svc_graceful_shutdown_c1\t1\t20\t0\n\
         svc_hedge_retry_c1\t1\t1000\t1\n\
         svc_mixed_cpu_io_c4\t4\t250\t1\n\
         svc_pubsub_fanout_c4\t4\t500\t0\n\
         svc_rate_limit_c1\t1\t500\t1\n\
         svc_tcp_proxy_c1\t1\t2000\t1\n\
         svc_worker_pool_c4\t4\t250\t1\n\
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
        "tcp_echo_conc_c4"
        | "tcp_accept_conc_c4"
        | "http1_get_conc_c4"
        | "http1_pool_client_c4"
        | "svc_pubsub_fanout_c4"
        | "svc_worker_pool_c4"
        | "svc_mixed_cpu_io_c4" => 4,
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
            "bufio_len_frame_c1" => bench_bufio_len_frame(rounds).await,
            "stream_copy_4k_c1" => bench_stream_copy_4k(rounds).await,
            "stream_rechunk_c1" => bench_stream_rechunk(rounds).await,
            "file_seq_rw_4k_c1" => bench_file_seq_rw_4k(rounds).await,
            "file_random_read_c1" => bench_file_random_read(rounds).await,
            "file_stat_loop_c1" => bench_file_stat_loop(rounds).await,
            "file_copy_c1" => bench_file_copy(rounds).await,
            "file_sendfile_tcp_c1" => bench_file_sendfile_tcp(rounds).await,
            "http1_get_keepalive_c1" => bench_http1_get_keepalive(rounds).await,
            "http1_get_conc_c4" => bench_http1_get_conc(rounds).await,
            "http1_post_4k_c1" => bench_http1_post_4k(rounds).await,
            "http1_chunked_c1" => bench_http1_chunked(rounds).await,
            "http1_pipelined_c1" => bench_http1_pipelined(rounds).await,
            "http1_pool_client_c4" => bench_http1_pool_client(rounds).await,
            "svc_tcp_proxy_c1" => bench_svc_tcp_proxy(rounds).await,
            "svc_pubsub_fanout_c4" => bench_svc_pubsub_fanout(rounds).await,
            "svc_hedge_retry_c1" => bench_svc_hedge_retry(rounds).await,
            "svc_rate_limit_c1" => bench_svc_rate_limit(rounds).await,
            "svc_batch_coalesce_c1" => bench_svc_batch_coalesce(rounds).await,
            "svc_worker_pool_c4" => bench_svc_worker_pool(rounds).await,
            "svc_graceful_shutdown_c1" => bench_svc_graceful_shutdown(rounds).await,
            "svc_mixed_cpu_io_c4" => bench_svc_mixed_cpu_io(rounds).await,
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
