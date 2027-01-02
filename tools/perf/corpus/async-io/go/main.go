package main

import (
	"bufio"
	"bytes"
	"context"
	"encoding/binary"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"slices"
	"strconv"
	"sync"
	"syscall"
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
	bufCtrl := func(network, address string, c syscall.RawConn) error {
		var sockErr error
		if err := c.Control(func(fd uintptr) {
			if err := syscall.SetsockoptInt(int(fd), syscall.SOL_SOCKET, syscall.SO_RCVBUF, 16384); err != nil {
				sockErr = err
				return
			}
			sockErr = syscall.SetsockoptInt(int(fd), syscall.SOL_SOCKET, syscall.SO_SNDBUF, 16384)
		}); err != nil {
			return err
		}
		return sockErr
	}
	lc := net.ListenConfig{Control: bufCtrl}
	ln, err := lc.Listen(context.Background(), "tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	ch := make(chan uint64, 1)
	go func() {
		conn, err := ln.Accept()
		must(err)
		defer conn.Close()
		setNoDelay(conn)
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
	dialer := net.Dialer{Control: bufCtrl}
	conn, err := dialer.Dial("tcp", ln.Addr().String())
	must(err)
	setNoDelay(conn)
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

func benchBufioLenFrame(rounds uint64) benchResult {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	ch := make(chan uint64, 1)
	go func() {
		conn, err := ln.Accept()
		must(err)
		defer conn.Close()
		setNoDelay(conn)
		r := bufio.NewReaderSize(conn, 4096)
		var hdr [4]byte
		var payload [128]byte
		var acc uint64
		for {
			_, err := io.ReadFull(r, hdr[:])
			if err == io.EOF {
				break
			}
			must(err)
			flen := binary.BigEndian.Uint32(hdr[:])
			_, err = io.ReadFull(r, payload[:flen])
			must(err)
			acc = foldDigest(acc, uint64(flen)+uint64(payload[0])+uint64(payload[flen-1]))
		}
		ch <- acc
	}()
	conn, err := net.Dial("tcp", ln.Addr().String())
	must(err)
	setNoDelay(conn)
	w := bufio.NewWriterSize(conn, 2048)
	outBuf := make([]byte, 0, 2048)
	for i := range rounds {
		flen := uint32(32 + (i & 63))
		outBuf = binary.BigEndian.AppendUint32(outBuf, flen)
		for j := range uint64(flen) {
			outBuf = append(outBuf, byte((i+j)&255))
		}
		if len(outBuf) >= 1024 {
			_, err := w.Write(outBuf)
			must(err)
			outBuf = outBuf[:0]
		}
	}
	if len(outBuf) > 0 {
		_, err := w.Write(outBuf)
		must(err)
	}
	must(w.Flush())
	conn.Close()
	digest := <-ch
	return benchResult{ops: rounds, digest: digest}
}

func benchStreamCopy4k(rounds uint64) benchResult {
	sinkLn, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer sinkLn.Close()
	relayLn, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer relayLn.Close()
	ch := make(chan uint64, 1)
	go func() {
		conn, err := sinkLn.Accept()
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
	relayDone := make(chan struct{})
	go func() {
		defer close(relayDone)
		inConn, err := relayLn.Accept()
		must(err)
		defer inConn.Close()
		setNoDelay(inConn)
		outConn, err := net.Dial("tcp", sinkLn.Addr().String())
		must(err)
		defer outConn.Close()
		setNoDelay(outConn)
		buf := make([]byte, 4096)
		_, err = io.CopyBuffer(outConn, inConn, buf)
		must(err)
	}()
	conn, err := net.Dial("tcp", relayLn.Addr().String())
	must(err)
	setNoDelay(conn)
	chunk := make([]byte, 4096)
	fillPattern(chunk, 29)
	for range rounds {
		_, err := conn.Write(chunk)
		must(err)
	}
	conn.Close()
	<-relayDone
	digest := <-ch
	return benchResult{ops: rounds * 4096, digest: digest}
}

func benchStreamRechunk(rounds uint64) benchResult {
	sinkLn, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer sinkLn.Close()
	relayLn, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer relayLn.Close()
	ch := make(chan uint64, 1)
	go func() {
		conn, err := sinkLn.Accept()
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
	relayDone := make(chan struct{})
	go func() {
		defer close(relayDone)
		inConn, err := relayLn.Accept()
		must(err)
		defer inConn.Close()
		setNoDelay(inConn)
		outConn, err := net.Dial("tcp", sinkLn.Addr().String())
		must(err)
		defer outConn.Close()
		setNoDelay(outConn)
		r := bufio.NewReaderSize(inConn, 4096)
		var piece [512]byte
		for {
			n, err := io.ReadFull(r, piece[:])
			if n > 0 {
				_, werr := outConn.Write(piece[:n])
				must(werr)
			}
			if err == io.EOF || err == io.ErrUnexpectedEOF {
				break
			}
			must(err)
		}
	}()
	conn, err := net.Dial("tcp", relayLn.Addr().String())
	must(err)
	setNoDelay(conn)
	chunk := make([]byte, 4096)
	fillPattern(chunk, 31)
	for range rounds {
		_, err := conn.Write(chunk)
		must(err)
	}
	conn.Close()
	<-relayDone
	digest := <-ch
	return benchResult{ops: rounds * 4096, digest: digest}
}

func benchFileRandomRead(rounds uint64) benchResult {
	const name = "bench_rand_read.dat"
	wf, err := os.Create(name)
	must(err)
	chunk := make([]byte, 4096)
	for p := range uint64(1024) {
		fillPattern(chunk, p)
		_, err := wf.Write(chunk)
		must(err)
	}
	must(wf.Close())
	rf, err := os.Open(name)
	must(err)
	buf := make([]byte, 4096)
	var acc uint64
	for i := range rounds {
		page := ((i * 2654435761) >> 22) & 1023
		off := int64(page * 4096)
		n, err := rf.ReadAt(buf, off)
		must(err)
		if n != 4096 {
			panic("short pread")
		}
		acc = foldDigest(acc, uint64(buf[0])+uint64(buf[4095])+4096)
	}
	must(rf.Close())
	_ = os.Remove(name)
	return benchResult{ops: rounds, digest: acc}
}

func benchFileStatLoop(rounds uint64) benchResult {
	names := make([]string, 16)
	for k := range uint64(16) {
		nm := fmt.Sprintf("bench_stat_%d.dat", k)
		payload := make([]byte, 64+k*16)
		fillPattern(payload, k)
		must(os.WriteFile(nm, payload, 0o644))
		names[k] = nm
	}
	var acc uint64
	for i := range rounds {
		st, err := os.Stat(names[i&15])
		must(err)
		acc = foldDigest(acc, uint64(st.Size()))
	}
	for _, nm := range names {
		_ = os.Remove(nm)
	}
	return benchResult{ops: rounds, digest: acc}
}

func benchFileCopy(rounds uint64) benchResult {
	const srcName = "bench_copy_src.dat"
	const dstName = "bench_copy_dst.dat"
	wf, err := os.Create(srcName)
	must(err)
	chunk := make([]byte, 4096)
	for p := range uint64(256) {
		fillPattern(chunk, p+5)
		_, err := wf.Write(chunk)
		must(err)
	}
	must(wf.Close())
	var acc uint64
	var b1, b2 [1]byte
	for range rounds {
		sf, err := os.Open(srcName)
		must(err)
		df, err := os.Create(dstName)
		must(err)
		_, err = io.Copy(df, sf)
		must(err)
		must(sf.Close())
		must(df.Close())
		vf, err := os.Open(dstName)
		must(err)
		st, err := vf.Stat()
		must(err)
		sz := st.Size()
		_, err = vf.ReadAt(b1[:], 0)
		must(err)
		_, err = vf.ReadAt(b2[:], sz-1)
		must(err)
		must(vf.Close())
		acc = foldDigest(acc, uint64(sz)+uint64(b1[0])+uint64(b2[0]))
	}
	_ = os.Remove(srcName)
	_ = os.Remove(dstName)
	return benchResult{ops: rounds * 1048576, digest: acc}
}

func benchFileSendfileTcp(rounds uint64) benchResult {
	const name = "bench_sendfile.dat"
	const fileLen uint64 = 1048576
	wf, err := os.Create(name)
	must(err)
	chunk := make([]byte, 4096)
	for p := range uint64(256) {
		fillPattern(chunk, p+37)
		_, err := wf.Write(chunk)
		must(err)
	}
	must(wf.Close())
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	srvDone := make(chan struct{})
	go func() {
		defer close(srvDone)
		conn, err := ln.Accept()
		must(err)
		defer conn.Close()
		setNoDelay(conn)
		f, err := os.Open(name)
		must(err)
		defer f.Close()
		for range rounds {
			_, err := f.Seek(0, io.SeekStart)
			must(err)
			_, err = io.Copy(conn, f)
			must(err)
		}
	}()
	conn, err := net.Dial("tcp", ln.Addr().String())
	must(err)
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
	conn.Close()
	<-srvDone
	_ = os.Remove(name)
	digest := ((totalBytes & 0xffffffff) << 32) ^ (byteSum & 0xffffffff)
	return benchResult{ops: rounds * fileLen, digest: digest}
}

func startExtHttpServer() (string, func()) {
	chunkData := make([]byte, 1024)
	fillPattern(chunkData, 41)
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	mux := http.NewServeMux()
	mux.HandleFunc("/ping", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Length", "64")
		w.WriteHeader(200)
		_, _ = w.Write(httpBody)
	})
	mux.HandleFunc("/echo", func(w http.ResponseWriter, r *http.Request) {
		data, err := io.ReadAll(r.Body)
		if err != nil {
			w.WriteHeader(400)
			return
		}
		w.Header().Set("Content-Length", strconv.Itoa(len(data)))
		w.WriteHeader(200)
		_, _ = w.Write(data)
	})
	mux.HandleFunc("/chunked", func(w http.ResponseWriter, r *http.Request) {
		flusher := w.(http.Flusher)
		w.WriteHeader(200)
		for range 8 {
			_, _ = w.Write(chunkData)
			flusher.Flush()
		}
	})
	srv := &http.Server{Handler: mux}
	done := make(chan struct{})
	go func() {
		defer close(done)
		_ = srv.Serve(ln)
	}()
	base := "http://" + ln.Addr().String()
	stop := func() {
		_ = srv.Shutdown(context.Background())
		<-done
	}
	return base, stop
}

func benchHttp1Post4k(rounds uint64) benchResult {
	base, stop := startExtHttpServer()
	tr := &http.Transport{MaxIdleConns: 4, MaxIdleConnsPerHost: 4, DisableCompression: true}
	client := &http.Client{Transport: tr}
	sendBuf := make([]byte, 4096)
	lats := make([]uint64, 0, rounds)
	var acc uint64
	url := base + "/echo"
	for i := range rounds {
		fillPattern(sendBuf, i)
		t0 := time.Now()
		resp, err := client.Post(url, "application/octet-stream", bytes.NewReader(sendBuf))
		must(err)
		body, err := io.ReadAll(resp.Body)
		must(err)
		resp.Body.Close()
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		if resp.StatusCode != 200 || len(body) != 4096 {
			panic("bad post response")
		}
		acc = foldDigest(acc, uint64(resp.StatusCode)+4096+uint64(body[0])+uint64(body[4095]))
	}
	tr.CloseIdleConnections()
	stop()
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func benchHttp1Chunked(rounds uint64) benchResult {
	base, stop := startExtHttpServer()
	tr := &http.Transport{MaxIdleConns: 4, MaxIdleConnsPerHost: 4, DisableCompression: true}
	client := &http.Client{Transport: tr}
	lats := make([]uint64, 0, rounds)
	var acc uint64
	url := base + "/chunked"
	for range rounds {
		t0 := time.Now()
		resp, err := client.Get(url)
		must(err)
		body, err := io.ReadAll(resp.Body)
		must(err)
		resp.Body.Close()
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		if resp.StatusCode != 200 || len(body) != 8192 {
			panic("bad chunked response")
		}
		acc = foldDigest(acc, uint64(resp.StatusCode)+8192+uint64(body[0])+uint64(body[8191]))
	}
	tr.CloseIdleConnections()
	stop()
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func benchHttp1Pipelined(rounds uint64) benchResult {
	const depth uint64 = 16
	url, stop := startHttpServer()
	addr := url[len("http://") : len(url)-len("/ping")]
	batch := make([]byte, 0, depth*48)
	for range depth {
		batch = append(batch, "GET /ping HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"...)
	}
	conn, err := net.Dial("tcp", addr)
	must(err)
	setNoDelay(conn)
	ring := make([]byte, 0, 8192)
	tmp := make([]byte, 8192)
	var acc uint64
	for range rounds {
		_, err := conn.Write(batch)
		must(err)
		var gotResps uint64
		for gotResps < depth {
			idx := bytes.Index(ring, []byte("\r\n\r\n"))
			if idx >= 0 && len(ring) >= idx+4+64 {
				hdrEnd := idx + 4
				firstB := uint64(ring[hdrEnd])
				lastB := uint64(ring[hdrEnd+63])
				acc = foldDigest(acc, 200+64+firstB+lastB)
				ring = append(ring[:0], ring[hdrEnd+64:]...)
				gotResps++
				continue
			}
			n, err := conn.Read(tmp)
			must(err)
			if n == 0 {
				panic("unexpected eof")
			}
			ring = append(ring, tmp[:n]...)
		}
	}
	conn.Close()
	stop()
	return benchResult{ops: rounds * depth, digest: acc}
}

func benchHttp1PoolClient(rounds uint64) benchResult {
	return benchHttp1GetConc(rounds)
}

func benchSvcTcpProxy(rounds uint64) benchResult {
	backLn, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer backLn.Close()
	proxyLn, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer proxyLn.Close()
	backDone := make(chan struct{})
	go func() {
		defer close(backDone)
		conn, err := backLn.Accept()
		must(err)
		defer conn.Close()
		setNoDelay(conn)
		var buf [64]byte
		for range rounds {
			_, err := io.ReadFull(conn, buf[:])
			must(err)
			_, err = conn.Write(buf[:])
			must(err)
		}
	}()
	proxyDone := make(chan struct{})
	go func() {
		defer close(proxyDone)
		cli, err := proxyLn.Accept()
		must(err)
		defer cli.Close()
		setNoDelay(cli)
		back, err := net.Dial("tcp", backLn.Addr().String())
		must(err)
		defer back.Close()
		setNoDelay(back)
		var wg sync.WaitGroup
		wg.Add(2)
		go func() {
			defer wg.Done()
			_, _ = io.Copy(back, cli)
		}()
		go func() {
			defer wg.Done()
			_, _ = io.Copy(cli, back)
		}()
		wg.Wait()
	}()
	conn, err := net.Dial("tcp", proxyLn.Addr().String())
	must(err)
	setNoDelay(conn)
	var sendBuf, recvBuf [64]byte
	lats := make([]uint64, 0, rounds)
	var acc uint64
	for i := range rounds {
		fillPattern(sendBuf[:], i)
		t0 := time.Now()
		_, err := conn.Write(sendBuf[:])
		must(err)
		_, err = io.ReadFull(conn, recvBuf[:])
		must(err)
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
	}
	conn.Close()
	<-proxyDone
	<-backDone
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func benchSvcPubsubFanout(rounds uint64) benchResult {
	const subs = 8
	subLn, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer subLn.Close()
	pubLn, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer pubLn.Close()
	brokerDone := make(chan struct{})
	go func() {
		defer close(brokerDone)
		subChs := make([]chan []byte, 0, subs)
		var wg sync.WaitGroup
		for range subs {
			conn, err := subLn.Accept()
			must(err)
			setNoDelay(conn)
			ch := make(chan []byte, 64)
			subChs = append(subChs, ch)
			wg.Add(1)
			go func(c net.Conn, rx <-chan []byte) {
				defer wg.Done()
				defer c.Close()
				for msg := range rx {
					_, err := c.Write(msg)
					must(err)
				}
			}(conn, ch)
		}
		pubConn, err := pubLn.Accept()
		must(err)
		defer pubConn.Close()
		setNoDelay(pubConn)
		for range rounds {
			msg := make([]byte, 64)
			_, err := io.ReadFull(pubConn, msg)
			must(err)
			for _, ch := range subChs {
				ch <- msg
			}
		}
		for _, ch := range subChs {
			close(ch)
		}
		wg.Wait()
	}()
	subResults := make(chan uint64, subs)
	for range subs {
		go func() {
			conn, err := net.Dial("tcp", subLn.Addr().String())
			must(err)
			defer conn.Close()
			setNoDelay(conn)
			var buf [64]byte
			var acc uint64
			for range rounds {
				_, err := io.ReadFull(conn, buf[:])
				must(err)
				acc = foldDigest(acc, uint64(buf[0])+uint64(buf[63])+64)
			}
			subResults <- acc
		}()
	}
	pubConn, err := net.Dial("tcp", pubLn.Addr().String())
	must(err)
	setNoDelay(pubConn)
	var msg [64]byte
	for i := range rounds {
		fillPattern(msg[:], i)
		_, err := pubConn.Write(msg[:])
		must(err)
	}
	pubConn.Close()
	var totalDigest uint64
	for range subs {
		totalDigest = (totalDigest + <-subResults) & digestMask
	}
	<-brokerDone
	return benchResult{ops: rounds * subs, digest: totalDigest}
}

func benchSvcHedgeRetry(rounds uint64) benchResult {
	pLn, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer pLn.Close()
	sLn, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer sLn.Close()
	startBackend := func(ln net.Listener, rejectEighth bool) <-chan struct{} {
		done := make(chan struct{})
		go func() {
			defer close(done)
			conn, err := ln.Accept()
			must(err)
			defer conn.Close()
			setNoDelay(conn)
			var buf [64]byte
			var okMsg [65]byte
			okMsg[0] = 1
			var nack [1]byte
			for {
				_, err := io.ReadFull(conn, buf[:])
				if err != nil {
					break
				}
				if rejectEighth && (buf[0]&7) == 0 {
					_, err = conn.Write(nack[:])
					must(err)
				} else {
					copy(okMsg[1:], buf[:])
					_, err = conn.Write(okMsg[:])
					must(err)
				}
			}
		}()
		return done
	}
	pDone := startBackend(pLn, true)
	sDone := startBackend(sLn, false)
	pConn, err := net.Dial("tcp", pLn.Addr().String())
	must(err)
	setNoDelay(pConn)
	sConn, err := net.Dial("tcp", sLn.Addr().String())
	must(err)
	setNoDelay(sConn)
	var sendBuf, recvBuf [64]byte
	var tag [1]byte
	lats := make([]uint64, 0, rounds)
	var acc uint64
	for i := range rounds {
		fillPattern(sendBuf[:], i)
		t0 := time.Now()
		_, err := pConn.Write(sendBuf[:])
		must(err)
		_, err = io.ReadFull(pConn, tag[:])
		must(err)
		if tag[0] == 1 {
			_, err = io.ReadFull(pConn, recvBuf[:])
			must(err)
		} else {
			_, err = sConn.Write(sendBuf[:])
			must(err)
			_, err = io.ReadFull(sConn, tag[:])
			must(err)
			if tag[0] != 1 {
				panic("bad hedge tag")
			}
			_, err = io.ReadFull(sConn, recvBuf[:])
			must(err)
		}
		lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
		acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
	}
	pConn.Close()
	sConn.Close()
	<-pDone
	<-sDone
	return benchResult{ops: rounds, digest: acc, latencies: lats, hasLatency: true}
}

func benchSvcRateLimit(rounds uint64) benchResult {
	const conns uint64 = 4
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	srvDone := make(chan struct{})
	go func() {
		defer close(srvDone)
		var wg sync.WaitGroup
		for range conns {
			conn, err := ln.Accept()
			must(err)
			setNoDelay(conn)
			wg.Add(1)
			go func(c net.Conn) {
				defer wg.Done()
				defer c.Close()
				var buf [64]byte
				for range rounds {
					_, err := io.ReadFull(c, buf[:])
					must(err)
					_, err = c.Write(buf[:])
					must(err)
				}
			}(conn)
		}
		wg.Wait()
	}()
	sem := make(chan struct{}, 2)
	type cliRes struct {
		digest uint64
		lats   []uint64
	}
	outCh := make(chan cliRes, conns)
	for id := range conns {
		go func(cid uint64) {
			conn, err := net.Dial("tcp", ln.Addr().String())
			must(err)
			defer conn.Close()
			setNoDelay(conn)
			var sendBuf, recvBuf [64]byte
			lats := make([]uint64, 0, rounds)
			var acc uint64
			for i := range rounds {
				fillConnPattern(sendBuf[:], cid, i)
				t0 := time.Now()
				sem <- struct{}{}
				_, err := conn.Write(sendBuf[:])
				must(err)
				_, err = io.ReadFull(conn, recvBuf[:])
				must(err)
				<-sem
				lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
				acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
			}
			outCh <- cliRes{digest: acc, lats: lats}
		}(id)
	}
	var totalDigest uint64
	allLats := make([]uint64, 0, conns*rounds)
	for range conns {
		r := <-outCh
		totalDigest = (totalDigest + r.digest) & digestMask
		allLats = append(allLats, r.lats...)
	}
	<-srvDone
	return benchResult{ops: conns * rounds, digest: totalDigest, latencies: allLats, hasLatency: true}
}

type coalesceReq struct {
	payload [64]byte
	reply   chan [64]byte
}

func benchSvcBatchCoalesce(rounds uint64) benchResult {
	const callers uint64 = 8
	backLn, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer backLn.Close()
	backDone := make(chan struct{})
	go func() {
		defer close(backDone)
		conn, err := backLn.Accept()
		must(err)
		defer conn.Close()
		setNoDelay(conn)
		var hdr [4]byte
		buf := make([]byte, 512)
		for {
			_, err := io.ReadFull(conn, hdr[:])
			if err != nil {
				break
			}
			cnt := int(binary.BigEndian.Uint32(hdr[:]))
			n := cnt * 64
			_, err = io.ReadFull(conn, buf[:n])
			must(err)
			_, err = conn.Write(buf[:n])
			must(err)
		}
	}()
	reqCh := make(chan coalesceReq, 32)
	coalDone := make(chan struct{})
	go func() {
		defer close(coalDone)
		conn, err := net.Dial("tcp", backLn.Addr().String())
		must(err)
		defer conn.Close()
		setNoDelay(conn)
		wire := make([]byte, 0, 516)
		resp := make([]byte, 512)
		batch := make([]coalesceReq, 0, 8)
		for first := range reqCh {
			batch = batch[:0]
			batch = append(batch, first)
		drain:
			for len(batch) < 8 {
				select {
				case more, ok := <-reqCh:
					if !ok {
						break drain
					}
					batch = append(batch, more)
				default:
					break drain
				}
			}
			cnt := len(batch)
			wire = wire[:0]
			wire = binary.BigEndian.AppendUint32(wire, uint32(cnt))
			for i := range cnt {
				wire = append(wire, batch[i].payload[:]...)
			}
			_, err := conn.Write(wire)
			must(err)
			n := cnt * 64
			_, err = io.ReadFull(conn, resp[:n])
			must(err)
			for i := range cnt {
				var piece [64]byte
				copy(piece[:], resp[i*64:(i+1)*64])
				batch[i].reply <- piece
			}
		}
	}()
	type cliRes struct {
		digest uint64
		lats   []uint64
	}
	outCh := make(chan cliRes, callers)
	var wg sync.WaitGroup
	for cid := range callers {
		wg.Add(1)
		go func(id uint64) {
			defer wg.Done()
			lats := make([]uint64, 0, rounds)
			var acc uint64
			for i := range rounds {
				var msg [64]byte
				fillConnPattern(msg[:], id, i)
				t0 := time.Now()
				rch := make(chan [64]byte, 1)
				reqCh <- coalesceReq{payload: msg, reply: rch}
				got := <-rch
				lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
				acc = foldDigest(acc, uint64(got[0])+uint64(got[63])+64)
			}
			outCh <- cliRes{digest: acc, lats: lats}
		}(cid)
	}
	wg.Wait()
	close(reqCh)
	var totalDigest uint64
	allLats := make([]uint64, 0, callers*rounds)
	for range callers {
		r := <-outCh
		totalDigest = (totalDigest + r.digest) & digestMask
		allLats = append(allLats, r.lats...)
	}
	<-coalDone
	<-backDone
	return benchResult{ops: callers * rounds, digest: totalDigest, latencies: allLats, hasLatency: true}
}

func mix64b(input [64]byte) [64]byte {
	var out [64]byte
	for j := range 64 {
		v := uint64(input[j])
		for range 8 {
			v = (v*31 + uint64(j) + 7) & 255
		}
		out[j] = byte(v)
	}
	return out
}

func benchSvcWorkerPool(rounds uint64) benchResult {
	const conns uint64 = 16
	const workers = 8
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	jobCh := make(chan coalesceReq, 64)
	dispDone := make(chan struct{})
	go func() {
		defer close(dispDone)
		wChs := make([]chan coalesceReq, workers)
		var wg sync.WaitGroup
		for w := range workers {
			ch := make(chan coalesceReq, 16)
			wChs[w] = ch
			wg.Add(1)
			go func(rx <-chan coalesceReq) {
				defer wg.Done()
				for job := range rx {
					job.reply <- mix64b(job.payload)
				}
			}(ch)
		}
		var rr uint64
		for job := range jobCh {
			wChs[rr&7] <- job
			rr++
		}
		for _, ch := range wChs {
			close(ch)
		}
		wg.Wait()
	}()
	srvDone := make(chan struct{})
	go func() {
		defer close(srvDone)
		var wg sync.WaitGroup
		for range conns {
			conn, err := ln.Accept()
			must(err)
			setNoDelay(conn)
			wg.Add(1)
			go func(c net.Conn) {
				defer wg.Done()
				defer c.Close()
				var buf [64]byte
				for range rounds {
					_, err := io.ReadFull(c, buf[:])
					if err != nil {
						break
					}
					rch := make(chan [64]byte, 1)
					jobCh <- coalesceReq{payload: buf, reply: rch}
					out := <-rch
					_, err = c.Write(out[:])
					must(err)
				}
			}(conn)
		}
		wg.Wait()
		close(jobCh)
	}()
	type cliRes struct {
		digest uint64
		lats   []uint64
	}
	outCh := make(chan cliRes, conns)
	for id := range conns {
		go func(cid uint64) {
			conn, err := net.Dial("tcp", ln.Addr().String())
			must(err)
			defer conn.Close()
			setNoDelay(conn)
			var sendBuf, recvBuf [64]byte
			lats := make([]uint64, 0, rounds)
			var acc uint64
			for i := range rounds {
				fillConnPattern(sendBuf[:], cid, i)
				t0 := time.Now()
				_, err := conn.Write(sendBuf[:])
				must(err)
				_, err = io.ReadFull(conn, recvBuf[:])
				must(err)
				lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
				acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
			}
			outCh <- cliRes{digest: acc, lats: lats}
		}(id)
	}
	var totalDigest uint64
	allLats := make([]uint64, 0, conns*rounds)
	for range conns {
		r := <-outCh
		totalDigest = (totalDigest + r.digest) & digestMask
		allLats = append(allLats, r.lats...)
	}
	<-srvDone
	<-dispDone
	return benchResult{ops: conns * rounds, digest: totalDigest, latencies: allLats, hasLatency: true}
}

func benchSvcGracefulShutdown(rounds uint64) benchResult {
	const conns uint64 = 8
	const reqsPer uint64 = 8
	var acc uint64
	for range rounds {
		url, stop := startHttpServer()
		tr := &http.Transport{MaxIdleConns: 16, MaxIdleConnsPerHost: 16, DisableCompression: true}
		client := &http.Client{Transport: tr}
		resCh := make(chan uint64, conns)
		for range conns {
			go func() {
				var d uint64
				for range reqsPer {
					resp, err := client.Get(url)
					must(err)
					body, err := io.ReadAll(resp.Body)
					must(err)
					resp.Body.Close()
					if resp.StatusCode != 200 || len(body) != 64 {
						panic("bad shutdown response")
					}
					d = foldDigest(d, uint64(resp.StatusCode)+64+uint64(body[0])+uint64(body[63]))
				}
				resCh <- d
			}()
		}
		var roundDigest uint64
		for range conns {
			roundDigest = (roundDigest + <-resCh) & digestMask
		}
		tr.CloseIdleConnections()
		stop()
		acc = foldDigest(acc, roundDigest)
	}
	return benchResult{ops: rounds * conns * reqsPer, digest: acc}
}

func hash4kTo64b(input []byte) [64]byte {
	var out [64]byte
	for j := range 64 {
		h := uint64(2166136261) ^ uint64(j)
		for k := j; k < 4096; k += 64 {
			h = ((h ^ uint64(input[k])) * 16777619) & 0xffffffff
		}
		for range 8 {
			h = ((h ^ (h >> 13)) * 16777619) & 0xffffffff
		}
		out[j] = byte(h & 255)
	}
	return out
}

func benchSvcMixedCpuIo(rounds uint64) benchResult {
	const conns uint64 = 16
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(err)
	defer ln.Close()
	srvDone := make(chan struct{})
	go func() {
		defer close(srvDone)
		var wg sync.WaitGroup
		for range conns {
			conn, err := ln.Accept()
			must(err)
			setNoDelay(conn)
			wg.Add(1)
			go func(c net.Conn) {
				defer wg.Done()
				defer c.Close()
				buf := make([]byte, 4096)
				for range rounds {
					_, err := io.ReadFull(c, buf)
					if err != nil {
						break
					}
					reply := hash4kTo64b(buf)
					_, err = c.Write(reply[:])
					must(err)
				}
			}(conn)
		}
		wg.Wait()
	}()
	type cliRes struct {
		digest uint64
		lats   []uint64
	}
	outCh := make(chan cliRes, conns)
	for id := range conns {
		go func(cid uint64) {
			conn, err := net.Dial("tcp", ln.Addr().String())
			must(err)
			defer conn.Close()
			setNoDelay(conn)
			sendBuf := make([]byte, 4096)
			var recvBuf [64]byte
			lats := make([]uint64, 0, rounds)
			var acc uint64
			for i := range rounds {
				fillConnPattern(sendBuf, cid, i)
				t0 := time.Now()
				_, err := conn.Write(sendBuf)
				must(err)
				_, err = io.ReadFull(conn, recvBuf[:])
				must(err)
				lats = append(lats, uint64(time.Since(t0).Nanoseconds()))
				acc = foldDigest(acc, uint64(recvBuf[0])+uint64(recvBuf[63])+64)
			}
			outCh <- cliRes{digest: acc, lats: lats}
		}(id)
	}
	var totalDigest uint64
	allLats := make([]uint64, 0, conns*rounds)
	for range conns {
		r := <-outCh
		totalDigest = (totalDigest + r.digest) & digestMask
		allLats = append(allLats, r.lats...)
	}
	<-srvDone
	return benchResult{ops: conns * rounds, digest: totalDigest, latencies: allLats, hasLatency: true}
}

func printList() {
	fmt.Print(
		"bufio_len_frame_c1\t1\t20000\t0\n" +
			"bufio_line_frame_c1\t1\t20000\t0\n" +
			"file_copy_c1\t1\t16\t0\n" +
			"file_random_read_c1\t1\t4096\t0\n" +
			"file_sendfile_tcp_c1\t1\t16\t0\n" +
			"file_seq_rw_4k_c1\t1\t1024\t0\n" +
			"file_stat_loop_c1\t1\t4096\t0\n" +
			"http1_chunked_c1\t1\t1000\t1\n" +
			"http1_get_conc_c4\t4\t250\t1\n" +
			"http1_get_keepalive_c1\t1\t2000\t1\n" +
			"http1_pipelined_c1\t1\t250\t0\n" +
			"http1_pool_client_c4\t4\t250\t1\n" +
			"http1_post_4k_c1\t1\t1000\t1\n" +
			"stream_copy_4k_c1\t1\t2048\t0\n" +
			"stream_rechunk_c1\t1\t2048\t0\n" +
			"svc_batch_coalesce_c1\t1\t250\t1\n" +
			"svc_graceful_shutdown_c1\t1\t20\t0\n" +
			"svc_hedge_retry_c1\t1\t1000\t1\n" +
			"svc_mixed_cpu_io_c4\t4\t250\t1\n" +
			"svc_pubsub_fanout_c4\t4\t500\t0\n" +
			"svc_rate_limit_c1\t1\t500\t1\n" +
			"svc_tcp_proxy_c1\t1\t2000\t1\n" +
			"svc_worker_pool_c4\t4\t250\t1\n" +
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
	switch kernel {
	case "tcp_echo_conc_c4", "tcp_accept_conc_c4", "http1_get_conc_c4", "http1_pool_client_c4",
		"svc_pubsub_fanout_c4", "svc_worker_pool_c4", "svc_mixed_cpu_io_c4":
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
	case "bufio_len_frame_c1":
		res = benchBufioLenFrame(rounds)
	case "stream_copy_4k_c1":
		res = benchStreamCopy4k(rounds)
	case "stream_rechunk_c1":
		res = benchStreamRechunk(rounds)
	case "file_seq_rw_4k_c1":
		res = benchFileSeqRw4k(rounds)
	case "file_random_read_c1":
		res = benchFileRandomRead(rounds)
	case "file_stat_loop_c1":
		res = benchFileStatLoop(rounds)
	case "file_copy_c1":
		res = benchFileCopy(rounds)
	case "file_sendfile_tcp_c1":
		res = benchFileSendfileTcp(rounds)
	case "http1_get_keepalive_c1":
		res = benchHttp1GetKeepalive(rounds)
	case "http1_get_conc_c4":
		res = benchHttp1GetConc(rounds)
	case "http1_post_4k_c1":
		res = benchHttp1Post4k(rounds)
	case "http1_chunked_c1":
		res = benchHttp1Chunked(rounds)
	case "http1_pipelined_c1":
		res = benchHttp1Pipelined(rounds)
	case "http1_pool_client_c4":
		res = benchHttp1PoolClient(rounds)
	case "svc_tcp_proxy_c1":
		res = benchSvcTcpProxy(rounds)
	case "svc_pubsub_fanout_c4":
		res = benchSvcPubsubFanout(rounds)
	case "svc_hedge_retry_c1":
		res = benchSvcHedgeRetry(rounds)
	case "svc_rate_limit_c1":
		res = benchSvcRateLimit(rounds)
	case "svc_batch_coalesce_c1":
		res = benchSvcBatchCoalesce(rounds)
	case "svc_worker_pool_c4":
		res = benchSvcWorkerPool(rounds)
	case "svc_graceful_shutdown_c1":
		res = benchSvcGracefulShutdown(rounds)
	case "svc_mixed_cpu_io_c4":
		res = benchSvcMixedCpuIo(rounds)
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
