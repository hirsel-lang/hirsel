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

func must(err error) {
	if err != nil {
		panic(err)
	}
}

func setNoDelay(c net.Conn) {
	mustNoDelay(c)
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

func benchTcpPingPong4k(rounds uint64) benchResult {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	done := make(chan struct{})
	go func() {
		defer close(done)
		conn, err := ln.Accept()
		must(err)
		defer conn.Close()
		setNoDelay(conn)
		buf := make([]byte, 4096)
		for range rounds {
			if _, err := io.ReadFull(conn, buf); err != nil {
				return
			}
			_, err := conn.Write(buf)
			must(err)
		}
	}()
	conn, err := net.Dial("tcp", ln.Addr().String())
	must(err)
	setNoDelay(conn)
	sendBuf := make([]byte, 4096)
	recvBuf := make([]byte, 4096)
	lats := make([]uint64, 0, rounds)
	var acc uint64
	for i := range rounds {
		fillPattern(sendBuf, i)
		t0 := time.Now()
		_, err := conn.Write(sendBuf)
		must(err)
		_, err = io.ReadFull(conn, recvBuf)
		must(err)
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[4095])+4096)
	}
	conn.Close()
	<-done
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func benchTcpBulk64k(rounds uint64) benchResult {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	ch := make(chan uint64, 1)
	go func() {
		conn, err := ln.Accept()
		must(err)
		defer conn.Close()
		setNoDelay(conn)
		buf := make([]byte, 65536)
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
			must(err)
		}
		ch <- ((totalBytes & 0xffffffff) << 32) ^ (byteSum & 0xffffffff)
	}()
	conn, err := net.Dial("tcp", ln.Addr().String())
	must(err)
	setNoDelay(conn)
	chunk := make([]byte, 65536)
	fillPattern(chunk, 17)
	for range rounds {
		_, err := conn.Write(chunk)
		must(err)
	}
	conn.Close()
	digest := <-ch
	return benchResult{ops: rounds * 65536, digest: digest}
}

func benchTcpSmallWrites(rounds uint64) benchResult {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	ch := make(chan uint64, 1)
	go func() {
		conn, err := ln.Accept()
		must(err)
		defer conn.Close()
		setNoDelay(conn)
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
			must(err)
		}
		ch <- ((totalBytes & 0xffffffff) << 32) ^ (byteSum & 0xffffffff)
	}()
	conn, err := net.Dial("tcp", ln.Addr().String())
	must(err)
	setNoDelay(conn)
	chunk := make([]byte, 16)
	for i := range rounds {
		fillPattern(chunk, i)
		_, err := conn.Write(chunk)
		must(err)
	}
	conn.Close()
	digest := <-ch
	return benchResult{ops: rounds, digest: digest}
}

func benchTcpSlowReader(rounds uint64) benchResult {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	ch := make(chan uint64, 1)
	go func() {
		conn, err := ln.Accept()
		must(err)
		defer conn.Close()
		setNoDelay(conn)
		if tc, ok := conn.(*net.TCPConn); ok {
			_ = tc.SetReadBuffer(16384)
			_ = tc.SetWriteBuffer(16384)
		}
		buf := make([]byte, 512)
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
			must(err)
		}
		ch <- ((totalBytes & 0xffffffff) << 32) ^ (byteSum & 0xffffffff)
	}()
	conn, err := net.Dial("tcp", ln.Addr().String())
	must(err)
	setNoDelay(conn)
	if tc, ok := conn.(*net.TCPConn); ok {
		_ = tc.SetReadBuffer(16384)
		_ = tc.SetWriteBuffer(16384)
	}
	chunk := make([]byte, 4096)
	fillPattern(chunk, 23)
	for range rounds {
		_, err := conn.Write(chunk)
		must(err)
	}
	conn.Close()
	digest := <-ch
	return benchResult{ops: rounds * 4096, digest: digest}
}

func benchTcpAcceptConc(rounds uint64) benchResult {
	const workers uint64 = 4
	total := workers * rounds
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	var srvWg sync.WaitGroup
	srvDone := make(chan struct{})
	go func() {
		defer close(srvDone)
		for range total {
			conn, err := ln.Accept()
			must(err)
			srvWg.Add(1)
			go func(c net.Conn) {
				defer srvWg.Done()
				defer c.Close()
				setNoDelay(c)
				buf := make([]byte, 64)
				if _, err := io.ReadFull(c, buf); err == nil {
					reply := [2]byte{buf[0], buf[63]}
					_, err := c.Write(reply[:])
					must(err)
				}
			}(conn)
		}
		srvWg.Wait()
	}()
	type connOut struct {
		digest uint64
		lats   []uint64
	}
	outs := make([]connOut, workers)
	var wg sync.WaitGroup
	addr := ln.Addr().String()
	for wid := range workers {
		wg.Add(1)
		go func(id uint64) {
			defer wg.Done()
			sendBuf := make([]byte, 64)
			recvBuf := make([]byte, 2)
			lats := make([]uint64, 0, rounds)
			var acc uint64
			for i := range rounds {
				fillConnPattern(sendBuf, id, i)
				t0 := time.Now()
				conn, err := net.Dial("tcp", addr)
				must(err)
				setNoDelay(conn)
				_, err = conn.Write(sendBuf)
				must(err)
				_, err = io.ReadFull(conn, recvBuf)
				must(err)
				conn.Close()
				lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
				acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[1])+2)
			}
			outs[id] = connOut{digest: acc, lats: lats}
		}(wid)
	}
	wg.Wait()
	<-srvDone
	var totalDigest uint64
	allLats := make([]uint64, 0, total)
	for _, o := range outs {
		totalDigest = (totalDigest + o.digest) & digestMask
		allLats = append(allLats, o.lats...)
	}
	return benchResult{ops: total, digest: totalDigest, latencies: allLats, hasLatency: true}
}

func benchTcpHalfClose(rounds uint64) benchResult {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	done := make(chan struct{})
	go func() {
		defer close(done)
		for range rounds {
			conn, err := ln.Accept()
			must(err)
			setNoDelay(conn)
			data, err := io.ReadAll(conn)
			must(err)
			_, err = conn.Write(data)
			must(err)
			conn.Close()
		}
	}()
	addr := ln.Addr().String()
	sendBuf := make([]byte, 64)
	lats := make([]uint64, 0, rounds)
	var acc uint64
	for i := range rounds {
		fillPattern(sendBuf, i)
		t0 := time.Now()
		conn, err := net.Dial("tcp", addr)
		must(err)
		setNoDelay(conn)
		_, err = conn.Write(sendBuf)
		must(err)
		must(conn.(*net.TCPConn).CloseWrite())
		recvBuf, err := io.ReadAll(conn)
		must(err)
		conn.Close()
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		if len(recvBuf) != 64 {
			panic("short half-close reply")
		}
		acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
	}
	<-done
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func benchTcpIdleConns(rounds uint64) benchResult {
	const idleN = 128
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	done := make(chan struct{})
	go func() {
		defer close(done)
		var pwg sync.WaitGroup
		for range idleN {
			conn, err := ln.Accept()
			must(err)
			pwg.Add(1)
			go func(c net.Conn) {
				defer pwg.Done()
				defer c.Close()
				buf := make([]byte, 64)
				for {
					if _, err := c.Read(buf); err != nil {
						return
					}
				}
			}(conn)
		}
		active, err := ln.Accept()
		must(err)
		setNoDelay(active)
		buf := make([]byte, 64)
		for range rounds {
			if _, err := io.ReadFull(active, buf); err != nil {
				break
			}
			_, err := active.Write(buf)
			must(err)
		}
		active.Close()
		pwg.Wait()
	}()
	addr := ln.Addr().String()
	idles := make([]net.Conn, 0, idleN)
	for range idleN {
		c, err := net.Dial("tcp", addr)
		must(err)
		setNoDelay(c)
		idles = append(idles, c)
	}
	active, err := net.Dial("tcp", addr)
	must(err)
	setNoDelay(active)
	sendBuf := make([]byte, 64)
	recvBuf := make([]byte, 64)
	lats := make([]uint64, 0, rounds)
	var acc uint64
	for i := range rounds {
		fillPattern(sendBuf, i)
		t0 := time.Now()
		_, err := active.Write(sendBuf)
		must(err)
		_, err = io.ReadFull(active, recvBuf)
		must(err)
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
	}
	active.Close()
	for _, c := range idles {
		c.Close()
	}
	<-done
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func benchUdpBurst4k(rounds uint64) benchResult {
	srv, err := net.ListenPacket("udp", "127.0.0.1:0")
	must(err)
	defer srv.Close()
	done := make(chan struct{})
	go func() {
		defer close(done)
		buf := make([]byte, 4096)
		var ack [4]byte
		for range rounds {
			var sum uint64
			var peer net.Addr
			for range 4 {
				n, p, err := srv.ReadFrom(buf)
				must(err)
				peer = p
				sum += uint64(n) + uint64(buf[0]) + uint64(buf[n-1])
			}
			ack[0] = byte((sum >> 24) & 255)
			ack[1] = byte((sum >> 16) & 255)
			ack[2] = byte((sum >> 8) & 255)
			ack[3] = byte(sum & 255)
			_, err := srv.WriteTo(ack[:], peer)
			must(err)
		}
	}()
	cli, err := net.ListenPacket("udp", "127.0.0.1:0")
	must(err)
	defer cli.Close()
	srvAddr := srv.LocalAddr()
	sendBuf := make([]byte, 4096)
	ackBuf := make([]byte, 8)
	var acc uint64
	for i := range rounds {
		for p := range uint64(4) {
			fillPattern(sendBuf, i*4+p)
			_, err := cli.WriteTo(sendBuf, srvAddr)
			must(err)
		}
		n, _, err := cli.ReadFrom(ackBuf)
		must(err)
		if n != 4 {
			panic("bad ack")
		}
		v := (uint64(ackBuf[0]) << 24) | (uint64(ackBuf[1]) << 16) | (uint64(ackBuf[2]) << 8) | uint64(ackBuf[3])
		acc = foldDigest(acc, v)
	}
	<-done
	return benchResult{ops: rounds * 4, digest: acc}
}

func benchUnixBulk4k(rounds uint64) benchResult {
	const path = "bench.sock"
	_ = os.Remove(path)
	ln, err := net.Listen("unix", path)
	must(err)
	defer func() {
		ln.Close()
		_ = os.Remove(path)
	}()
	ch := make(chan uint64, 1)
	go func() {
		conn, err := ln.Accept()
		must(err)
		defer conn.Close()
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
			must(err)
		}
		ch <- ((totalBytes & 0xffffffff) << 32) ^ (byteSum & 0xffffffff)
	}()
	conn, err := net.Dial("unix", path)
	must(err)
	chunk := make([]byte, 4096)
	fillPattern(chunk, 11)
	for range rounds {
		_, err := conn.Write(chunk)
		must(err)
	}
	conn.Close()
	digest := <-ch
	return benchResult{ops: rounds * 4096, digest: digest}
}

func benchUnixDgram64b(rounds uint64) benchResult {
	_ = os.Remove("srv.dgram")
	_ = os.Remove("cli.dgram")
	srvAddr := &net.UnixAddr{Name: "srv.dgram", Net: "unixgram"}
	cliAddr := &net.UnixAddr{Name: "cli.dgram", Net: "unixgram"}
	srv, err := net.ListenUnixgram("unixgram", srvAddr)
	must(err)
	cli, err := net.ListenUnixgram("unixgram", cliAddr)
	must(err)
	defer func() {
		srv.Close()
		cli.Close()
		_ = os.Remove("srv.dgram")
		_ = os.Remove("cli.dgram")
	}()
	done := make(chan struct{})
	go func() {
		defer close(done)
		buf := make([]byte, 128)
		for range rounds {
			n, err := srv.Read(buf)
			must(err)
			if n != 64 {
				panic("short unixgram")
			}
			_, err = srv.WriteToUnix(buf[:n], cliAddr)
			must(err)
		}
	}()
	sendBuf := make([]byte, 64)
	recvBuf := make([]byte, 128)
	lats := make([]uint64, 0, rounds)
	var acc uint64
	for i := range rounds {
		fillPattern(sendBuf, i)
		t0 := time.Now()
		_, err := cli.WriteToUnix(sendBuf, srvAddr)
		must(err)
		n, err := cli.Read(recvBuf)
		must(err)
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		if n != 64 {
			panic("short unixgram")
		}
		acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
	}
	<-done
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func printList() {
	fmt.Print(
		"bufio_line_frame_c1\t1\t20000\t0\n" +
			"file_seq_rw_4k_c1\t1\t1024\t0\n" +
			"http1_get_conc_c4\t4\t250\t1\n" +
			"http1_get_keepalive_c1\t1\t2000\t1\n" +
			"tcp_accept_conc_c4\t4\t250\t1\n" +
			"tcp_accept_connect_c1\t1\t500\t1\n" +
			"tcp_bulk_4k_c1\t1\t4096\t0\n" +
			"tcp_bulk_64k_c1\t1\t1024\t0\n" +
			"tcp_echo_conc_c1\t1\t256\t1\n" +
			"tcp_echo_conc_c4\t4\t512\t1\n" +
			"tcp_half_close_c1\t1\t500\t1\n" +
			"tcp_idle_conns_c1\t1\t1000\t1\n" +
			"tcp_pingpong_4k_c1\t1\t2000\t1\n" +
			"tcp_pingpong_64b_c1\t1\t2000\t1\n" +
			"tcp_slow_reader_c1\t1\t1024\t0\n" +
			"tcp_small_writes_c1\t1\t8192\t0\n" +
			"udp_burst_4k_c1\t1\t1000\t0\n" +
			"udp_echo_64b_c1\t1\t4000\t1\n" +
			"unix_bulk_4k_c1\t1\t4096\t0\n" +
			"unix_dgram_64b_c1\t1\t4000\t1\n" +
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
	if kernel == "tcp_echo_conc_c4" || kernel == "tcp_accept_conc_c4" || kernel == "http1_get_conc_c4" {
		cores = 4
	}
	start := time.Now()
	var res benchResult
	switch kernel {
	case "tcp_pingpong_64b_c1":
		res = benchTcpPingPong64b(rounds)
	case "tcp_pingpong_4k_c1":
		res = benchTcpPingPong4k(rounds)
	case "tcp_echo_conc_c1":
		res = benchTcpEchoConc(rounds)
	case "tcp_echo_conc_c4":
		res = benchTcpEchoConc(rounds)
	case "tcp_bulk_4k_c1":
		res = benchTcpBulk4k(rounds)
	case "tcp_bulk_64k_c1":
		res = benchTcpBulk64k(rounds)
	case "tcp_small_writes_c1":
		res = benchTcpSmallWrites(rounds)
	case "tcp_slow_reader_c1":
		res = benchTcpSlowReader(rounds)
	case "tcp_accept_connect_c1":
		res = benchTcpAcceptConnect(rounds)
	case "tcp_accept_conc_c4":
		res = benchTcpAcceptConc(rounds)
	case "tcp_half_close_c1":
		res = benchTcpHalfClose(rounds)
	case "tcp_idle_conns_c1":
		res = benchTcpIdleConns(rounds)
	case "udp_echo_64b_c1":
		res = benchUdpEcho64b(rounds)
	case "udp_burst_4k_c1":
		res = benchUdpBurst4k(rounds)
	case "unix_pingpong_64b_c1":
		res = benchUnixPingPong64b(rounds)
	case "unix_bulk_4k_c1":
		res = benchUnixBulk4k(rounds)
	case "unix_dgram_64b_c1":
		res = benchUnixDgram64b(rounds)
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
