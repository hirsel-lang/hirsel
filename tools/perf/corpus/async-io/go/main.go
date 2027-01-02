package main

import (
	"bufio"
	"context"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"slices"
	"strconv"
	"sync"
	"time"
)

const digestMask uint64 = 0xffffffffffff

var httpBody = []byte("hirsel-async-io-http1-keepalive-response-payload-0123456789abcde")

type benchResult struct {
	ops        uint64
	digest     uint64
	latencies  []uint64
	hasLatency bool
}

func foldDigest(acc, val uint64) uint64 {
	return (acc*131 + val) & digestMask
}

func fillPattern(buf []byte, seq uint64) {
	for j := range buf {
		buf[j] = byte((seq + uint64(j)) & 255)
	}
}

func fillConnPattern(buf []byte, connID, seq uint64) {
	n := len(buf)
	for j := range buf {
		var v uint64
		if j == 0 {
			v = (connID + seq) & 255
		} else if j+1 == n {
			v = (connID*7 + seq) & 255
		} else {
			v = (connID + seq + uint64(j)) & 255
		}
		buf[j] = byte(v)
	}
}

func percentileNs(sorted []uint64, num, den uint64) uint64 {
	if len(sorted) == 0 {
		return 0
	}
	idx := (uint64(len(sorted)-1) * num) / den
	return sorted[idx]
}

func mustNoDelay(c net.Conn) {
	if tc, ok := c.(*net.TCPConn); ok {
		_ = tc.SetNoDelay(true)
	}
}

func benchTcpPingPong64b(rounds uint64) benchResult {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		panic(err)
	}
	defer ln.Close()
	var wg sync.WaitGroup
	wg.Add(1)
	go func() {
		defer wg.Done()
		conn, err := ln.Accept()
		if err != nil {
			panic(err)
		}
		defer conn.Close()
		mustNoDelay(conn)
		buf := make([]byte, 64)
		for range rounds {
			if _, err := io.ReadFull(conn, buf); err != nil {
				break
			}
			if _, err := conn.Write(buf); err != nil {
				panic(err)
			}
		}
	}()
	cli, err := net.Dial("tcp", ln.Addr().String())
	if err != nil {
		panic(err)
	}
	mustNoDelay(cli)
	sendBuf := make([]byte, 64)
	recvBuf := make([]byte, 64)
	lats := make([]uint64, 0, rounds)
	var acc uint64
	for i := range rounds {
		fillPattern(sendBuf, i)
		t0 := time.Now()
		if _, err := cli.Write(sendBuf); err != nil {
			panic(err)
		}
		if _, err := io.ReadFull(cli, recvBuf); err != nil {
			panic(err)
		}
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
	}
	cli.Close()
	wg.Wait()
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func benchTcpEchoConc(rounds uint64) benchResult {
	const conns uint64 = 32
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		panic(err)
	}
	defer ln.Close()
	var srvWg sync.WaitGroup
	srvWg.Add(1)
	go func() {
		defer srvWg.Done()
		var hWg sync.WaitGroup
		for range conns {
			conn, err := ln.Accept()
			if err != nil {
				panic(err)
			}
			mustNoDelay(conn)
			hWg.Add(1)
			go func(c net.Conn) {
				defer hWg.Done()
				defer c.Close()
				buf := make([]byte, 64)
				for range rounds {
					if _, err := io.ReadFull(c, buf); err != nil {
						break
					}
					if _, err := c.Write(buf); err != nil {
						panic(err)
					}
				}
			}(conn)
		}
		hWg.Wait()
	}()
	type connOut struct {
		digest uint64
		lats   []uint64
	}
	outs := make([]connOut, conns)
	var cliWg sync.WaitGroup
	addr := ln.Addr().String()
	for id := range conns {
		cliWg.Add(1)
		go func(cid uint64) {
			defer cliWg.Done()
			cli, err := net.Dial("tcp", addr)
			if err != nil {
				panic(err)
			}
			defer cli.Close()
			mustNoDelay(cli)
			sendBuf := make([]byte, 64)
			recvBuf := make([]byte, 64)
			lats := make([]uint64, 0, rounds)
			var acc uint64
			for i := range rounds {
				fillConnPattern(sendBuf, cid, i)
				t0 := time.Now()
				if _, err := cli.Write(sendBuf); err != nil {
					panic(err)
				}
				if _, err := io.ReadFull(cli, recvBuf); err != nil {
					panic(err)
				}
				lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
				acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
			}
			outs[cid] = connOut{digest: acc, lats: lats}
		}(id)
	}
	cliWg.Wait()
	srvWg.Wait()
	var totalDigest uint64
	allLats := make([]uint64, 0, conns*rounds)
	for _, o := range outs {
		totalDigest = (totalDigest + o.digest) & digestMask
		allLats = append(allLats, o.lats...)
	}
	return benchResult{ops: conns * rounds, digest: totalDigest, latencies: allLats, hasLatency: true}
}

func benchTcpBulk4k(rounds uint64) benchResult {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		panic(err)
	}
	defer ln.Close()
	done := make(chan uint64, 1)
	go func() {
		conn, err := ln.Accept()
		if err != nil {
			panic(err)
		}
		defer conn.Close()
		mustNoDelay(conn)
		buf := make([]byte, 4096)
		var totalBytes, byteSum uint64
		for {
			n, err := conn.Read(buf)
			if n > 0 {
				totalBytes += uint64(n)
				for _, b := range buf[:n] {
					byteSum += uint64(b)
				}
			}
			if err == io.EOF {
				break
			}
			if err != nil {
				panic(err)
			}
		}
		done <- ((totalBytes & 0xffffffff) << 32) ^ (byteSum & 0xffffffff)
	}()
	cli, err := net.Dial("tcp", ln.Addr().String())
	if err != nil {
		panic(err)
	}
	mustNoDelay(cli)
	chunk := make([]byte, 4096)
	for j := range chunk {
		chunk[j] = byte((j*13 + 7) & 255)
	}
	for range rounds {
		if _, err := cli.Write(chunk); err != nil {
			panic(err)
		}
	}
	cli.Close()
	digest := <-done
	return benchResult{ops: rounds * 4096, digest: digest, hasLatency: false}
}

func benchTcpAcceptConnect(rounds uint64) benchResult {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		panic(err)
	}
	defer ln.Close()
	var wg sync.WaitGroup
	wg.Add(1)
	go func() {
		defer wg.Done()
		req := make([]byte, 64)
		rep := make([]byte, 2)
		for range rounds {
			conn, err := ln.Accept()
			if err != nil {
				panic(err)
			}
			mustNoDelay(conn)
			if _, err := io.ReadFull(conn, req); err != nil {
				panic(err)
			}
			rep[0] = req[0]
			rep[1] = req[63]
			if _, err := conn.Write(rep); err != nil {
				panic(err)
			}
			conn.Close()
		}
	}()
	addr := ln.Addr().String()
	req := make([]byte, 64)
	rep := make([]byte, 2)
	lats := make([]uint64, 0, rounds)
	var acc uint64
	for i := range rounds {
		fillPattern(req, i)
		t0 := time.Now()
		cli, err := net.Dial("tcp", addr)
		if err != nil {
			panic(err)
		}
		mustNoDelay(cli)
		if _, err := cli.Write(req); err != nil {
			panic(err)
		}
		if _, err := io.ReadFull(cli, rep); err != nil {
			panic(err)
		}
		cli.Close()
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		acc = foldDigest(acc, uint64(rep[0])+uint64(rep[1])*256)
	}
	wg.Wait()
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func benchUdpEcho64b(rounds uint64) benchResult {
	srv, err := net.ListenPacket("udp4", "127.0.0.1:0")
	if err != nil {
		panic(err)
	}
	defer srv.Close()
	var wg sync.WaitGroup
	wg.Add(1)
	go func() {
		defer wg.Done()
		buf := make([]byte, 1536)
		for range rounds {
			n, peer, err := srv.ReadFrom(buf)
			if err != nil {
				panic(err)
			}
			if _, err := srv.WriteTo(buf[:n], peer); err != nil {
				panic(err)
			}
		}
	}()
	cli, err := net.ListenPacket("udp4", "127.0.0.1:0")
	if err != nil {
		panic(err)
	}
	defer cli.Close()
	srvAddr := srv.LocalAddr()
	sendBuf := make([]byte, 64)
	recvBuf := make([]byte, 1536)
	lats := make([]uint64, 0, rounds)
	var acc uint64
	for i := range rounds {
		fillPattern(sendBuf, i)
		t0 := time.Now()
		if _, err := cli.WriteTo(sendBuf, srvAddr); err != nil {
			panic(err)
		}
		n, _, err := cli.ReadFrom(recvBuf)
		if err != nil || n != 64 {
			panic("udp recv failed")
		}
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
	}
	wg.Wait()
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func benchUnixPingPong64b(rounds uint64) benchResult {
	sockPath := "bench.sock"
	_ = os.Remove(sockPath)
	ln, err := net.Listen("unix", sockPath)
	if err != nil {
		panic(err)
	}
	defer func() {
		ln.Close()
		_ = os.Remove(sockPath)
	}()
	var wg sync.WaitGroup
	wg.Add(1)
	go func() {
		defer wg.Done()
		conn, err := ln.Accept()
		if err != nil {
			panic(err)
		}
		defer conn.Close()
		buf := make([]byte, 64)
		for range rounds {
			if _, err := io.ReadFull(conn, buf); err != nil {
				break
			}
			if _, err := conn.Write(buf); err != nil {
				panic(err)
			}
		}
	}()
	cli, err := net.Dial("unix", sockPath)
	if err != nil {
		panic(err)
	}
	sendBuf := make([]byte, 64)
	recvBuf := make([]byte, 64)
	lats := make([]uint64, 0, rounds)
	var acc uint64
	for i := range rounds {
		fillPattern(sendBuf, i)
		t0 := time.Now()
		if _, err := cli.Write(sendBuf); err != nil {
			panic(err)
		}
		if _, err := io.ReadFull(cli, recvBuf); err != nil {
			panic(err)
		}
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
	}
	cli.Close()
	wg.Wait()
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func appendLine(out []byte, idx uint64) []byte {
	var num [6]byte
	v := idx
	for k := 5; k >= 0; k-- {
		num[k] = byte('0' + (v % 10))
		v /= 10
	}
	out = append(out, "line-"...)
	out = append(out, num[:]...)
	out = append(out, ":payload-"...)
	for j := range uint64(15) {
		out = append(out, byte('a'+((idx+j)%26)))
	}
	out = append(out, '\n')
	return out
}

func benchBufioLineFrame(rounds uint64) benchResult {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		panic(err)
	}
	defer ln.Close()
	done := make(chan uint64, 1)
	go func() {
		conn, err := ln.Accept()
		if err != nil {
			panic(err)
		}
		defer conn.Close()
		mustNoDelay(conn)
		br := bufio.NewReaderSize(conn, 4096)
		var acc uint64
		for {
			line, err := br.ReadSlice('\n')
			if len(line) > 0 {
				pos := len(line) - 1
				var firstB, lastB uint64
				if pos > 0 {
					firstB = uint64(line[0])
					lastB = uint64(line[pos-1])
				}
				acc = foldDigest(acc, uint64(len(line))+firstB+lastB)
			}
			if err == io.EOF {
				break
			}
			if err != nil {
				panic(err)
			}
		}
		done <- acc
	}()
	cli, err := net.Dial("tcp", ln.Addr().String())
	if err != nil {
		panic(err)
	}
	mustNoDelay(cli)
	bw := bufio.NewWriterSize(cli, 1024)
	lineBuf := make([]byte, 0, 64)
	for i := range rounds {
		lineBuf = appendLine(lineBuf[:0], i)
		if _, err := bw.Write(lineBuf); err != nil {
			panic(err)
		}
	}
	if err := bw.Flush(); err != nil {
		panic(err)
	}
	cli.Close()
	digest := <-done
	return benchResult{ops: rounds, digest: digest, hasLatency: false}
}

func benchFileSeqRw4k(rounds uint64) benchResult {
	name := "bench_seq_rw.dat"
	chunk := make([]byte, 4096)
	for j := range chunk {
		chunk[j] = byte((j*17 + 3) & 255)
	}
	wf, err := os.Create(name)
	if err != nil {
		panic(err)
	}
	for range rounds {
		if _, err := wf.Write(chunk); err != nil {
			panic(err)
		}
	}
	if err := wf.Close(); err != nil {
		panic(err)
	}
	rf, err := os.Open(name)
	if err != nil {
		panic(err)
	}
	buf := make([]byte, 4096)
	var totalBytes, byteSum uint64
	for {
		n, err := rf.Read(buf)
		if n > 0 {
			totalBytes += uint64(n)
			for _, b := range buf[:n] {
				byteSum += uint64(b)
			}
		}
		if err == io.EOF {
			break
		}
		if err != nil {
			panic(err)
		}
	}
	_ = rf.Close()
	_ = os.Remove(name)
	digest := ((totalBytes & 0xffffffff) << 32) ^ (byteSum & 0xffffffff)
	return benchResult{ops: rounds * 4096, digest: digest, hasLatency: false}
}

func startHttpServer() (string, func()) {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		panic(err)
	}
	mux := http.NewServeMux()
	mux.HandleFunc("/ping", func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Length", "64")
		w.WriteHeader(http.StatusOK)
		_, _ = w.Write(httpBody)
	})
	srv := &http.Server{Handler: mux}
	done := make(chan struct{})
	go func() {
		_ = srv.Serve(ln)
		close(done)
	}()
	stop := func() {
		_ = srv.Shutdown(context.Background())
		<-done
	}
	return "http://" + ln.Addr().String() + "/ping", stop
}

func httpClientWorker(client *http.Client, url string, rounds uint64) (uint64, []uint64) {
	lats := make([]uint64, 0, rounds)
	bodyBuf := make([]byte, 256)
	var acc uint64
	for range rounds {
		t0 := time.Now()
		resp, err := client.Get(url)
		if err != nil {
			panic(err)
		}
		n, err := io.ReadFull(resp.Body, bodyBuf[:64])
		_, _ = io.Copy(io.Discard, resp.Body)
		_ = resp.Body.Close()
		if err != nil || resp.StatusCode != 200 || n != 64 {
			panic("bad http response")
		}
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		acc = foldDigest(acc, uint64(resp.StatusCode)+uint64(n)+uint64(bodyBuf[0])+uint64(bodyBuf[63]))
	}
	return acc, lats
}

func benchHttp1GetKeepalive(rounds uint64) benchResult {
	url, stop := startHttpServer()
	tr := &http.Transport{
		MaxIdleConns:        4,
		MaxIdleConnsPerHost: 4,
		DisableCompression:  true,
	}
	client := &http.Client{Transport: tr}
	digest, lats := httpClientWorker(client, url, rounds)
	tr.CloseIdleConnections()
	stop()
	return benchResult{ops: rounds, digest: digest, latencies: lats, hasLatency: true}
}

func benchHttp1GetConc(rounds uint64) benchResult {
	const conns uint64 = 16
	url, stop := startHttpServer()
	tr := &http.Transport{
		MaxIdleConns:        32,
		MaxIdleConnsPerHost: 32,
		DisableCompression:  true,
	}
	client := &http.Client{Transport: tr}
	type connOut struct {
		digest uint64
		lats   []uint64
	}
	outs := make([]connOut, conns)
	var wg sync.WaitGroup
	for id := range conns {
		wg.Add(1)
		go func(cid uint64) {
			defer wg.Done()
			d, lats := httpClientWorker(client, url, rounds)
			outs[cid] = connOut{digest: d, lats: lats}
		}(id)
	}
	wg.Wait()
	tr.CloseIdleConnections()
	stop()
	var totalDigest uint64
	allLats := make([]uint64, 0, conns*rounds)
	for _, o := range outs {
		totalDigest = (totalDigest + o.digest) & digestMask
		allLats = append(allLats, o.lats...)
	}
	return benchResult{ops: conns * rounds, digest: totalDigest, latencies: allLats, hasLatency: true}
}

func printList() {
	fmt.Print(
		"bufio_line_frame_c1\t1\t20000\t0\n" +
			"file_seq_rw_4k_c1\t1\t1024\t0\n" +
			"http1_get_conc_c4\t4\t250\t1\n" +
			"http1_get_keepalive_c1\t1\t2000\t1\n" +
			"tcp_accept_connect_c1\t1\t500\t1\n" +
			"tcp_bulk_4k_c1\t1\t4096\t0\n" +
			"tcp_echo_conc_c4\t4\t512\t1\n" +
			"tcp_pingpong_64b_c1\t1\t2000\t1\n" +
			"udp_echo_64b_c1\t1\t4000\t1\n" +
			"unix_pingpong_64b_c1\t1\t4000\t1\n",
	)
}

func main() {
	if len(os.Args) < 2 {
		os.Exit(2)
	}
	if os.Args[1] == "list" {
		printList()
		return
	}
	if os.Args[1] != "run" || len(os.Args) < 4 {
		os.Exit(2)
	}
	rounds, err := strconv.ParseUint(os.Args[2], 10, 64)
	if err != nil {
		os.Exit(2)
	}
	kernel := os.Args[3]
	var cores uint64 = 1
	if kernel == "tcp_echo_conc_c4" || kernel == "http1_get_conc_c4" {
		cores = 4
	}
	start := time.Now()
	var res benchResult
	switch kernel {
	case "tcp_pingpong_64b_c1":
		res = benchTcpPingPong64b(rounds)
	case "tcp_echo_conc_c4":
		res = benchTcpEchoConc(rounds)
	case "tcp_bulk_4k_c1":
		res = benchTcpBulk4k(rounds)
	case "tcp_accept_connect_c1":
		res = benchTcpAcceptConnect(rounds)
	case "udp_echo_64b_c1":
		res = benchUdpEcho64b(rounds)
	case "unix_pingpong_64b_c1":
		res = benchUnixPingPong64b(rounds)
	case "bufio_line_frame_c1":
		res = benchBufioLineFrame(rounds)
	case "file_seq_rw_4k_c1":
		res = benchFileSeqRw4k(rounds)
	case "http1_get_keepalive_c1":
		res = benchHttp1GetKeepalive(rounds)
	case "http1_get_conc_c4":
		res = benchHttp1GetConc(rounds)
	default:
		os.Exit(2)
	}
	elapsed := uint64(time.Since(start).Nanoseconds())
	if res.hasLatency {
		slices.Sort(res.latencies)
		p50 := percentileNs(res.latencies, 50, 100)
		p99 := percentileNs(res.latencies, 99, 100)
		p999 := percentileNs(res.latencies, 999, 1000)
		fmt.Printf("%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\n", kernel, cores, elapsed, res.ops, res.digest, p50, p99, p999)
	} else {
		fmt.Printf("%s\t%d\t%d\t%d\t%d\t-\t-\t-\n", kernel, cores, elapsed, res.ops, res.digest)
	}
}
