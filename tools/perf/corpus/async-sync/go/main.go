package main

import (
	"context"
	"fmt"
	"os"
	"runtime"
	"slices"
	"strconv"
	"sync"
	"sync/atomic"
	"time"
)

type benchResult struct {
	elapsedNs uint64
	ops       uint64
	digest    uint64
	p50Ns     uint64
	p99Ns     uint64
	p999Ns    uint64
}

type benchCase struct {
	name       string
	rounds     uint64
	cores      int
	hasLatency uint64
	run        func(uint64) benchResult
}

func selectFour(rounds uint64, producers bool) benchResult {
	ch := [4]chan uint64{}
	for i := range ch {
		ch[i] = make(chan uint64, 8)
	}
	selected := func() uint64 {
		select {
		case v := <-ch[0]:
			return 1000003 + v
		case v := <-ch[1]:
			return 2*1000003 + v
		case v := <-ch[2]:
			return 3*1000003 + v
		case v := <-ch[3]:
			return 4*1000003 + v
		}
	}
	var digest uint64
	start := time.Now()
	if producers {
		var wg sync.WaitGroup
		for _, tx := range ch {
			wg.Add(1)
			go func() {
				defer wg.Done()
				for i := uint64(0); i < rounds; i++ {
					tx <- i + 1
				}
			}()
		}
		for i := uint64(0); i < rounds*4; i++ {
			digest += selected()
		}
		wg.Wait()
	} else {
		for i := uint64(0); i < rounds; i++ {
			for _, tx := range ch {
				tx <- i + 1
			}
			for range ch {
				digest += selected()
			}
		}
	}
	return benchResult{elapsedNs: uint64(time.Since(start).Nanoseconds()), ops: rounds * 4, digest: digest}
}

func runSelectReady4srcC1(rounds uint64) benchResult {
	return selectFour(rounds, false)
}

func runSelectProdcons4srcC1(rounds uint64) benchResult {
	return selectFour(rounds, true)
}

func quantiles(samples []uint64) (uint64, uint64, uint64) {
	n := len(samples)
	if n == 0 {
		return 0, 0, 0
	}
	slices.Sort(samples)
	return samples[(n-1)*50/100], samples[(n-1)*99/100], samples[(n-1)*999/1000]
}

func makeBuf(length int, seq uint64) []byte {
	b := make([]byte, length)
	b[0] = byte(seq)
	b[length-1] = byte(seq >> 8)
	return b
}

func checkBuf(b []byte, length int) uint64 {
	return uint64(b[0]) + (uint64(b[length-1]) << 8) + uint64(len(b))
}

func runChanSpscReadyWordC1(rounds uint64) benchResult {
	ch := make(chan uint64, 64)
	var acc uint64
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		base := r * 64
		for i := uint64(0); i < 64; i++ {
			ch <- base + i + 1
		}
		for i := uint64(0); i < 64; i++ {
			acc += <-ch
		}
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * 64, digest: acc}
}

func runChanSpscPingpongWord(rounds uint64) benchResult {
	a2b := make(chan uint64, 1)
	b2a := make(chan uint64, 1)
	lat := make([]uint64, rounds)
	var wg sync.WaitGroup
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := uint64(0); i < rounds; i++ {
			v := <-a2b
			b2a <- v + 1
		}
	}()
	var acc uint64
	t0 := time.Now()
	for i := uint64(0); i < rounds; i++ {
		s0 := time.Now()
		a2b <- i + 1
		v := <-b2a
		lat[i] = uint64(time.Since(s0).Nanoseconds())
		acc += v
	}
	wg.Wait()
	elapsed := uint64(time.Since(t0).Nanoseconds())
	p50, p99, p999 := quantiles(lat)
	return benchResult{elapsedNs: elapsed, ops: rounds, digest: acc, p50Ns: p50, p99Ns: p99, p999Ns: p999}
}

func runChanSpscStreamWordC1(rounds uint64) benchResult {
	total := rounds * 64
	ch := make(chan uint64, 64)
	var wg sync.WaitGroup
	var acc uint64
	t0 := time.Now()
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := uint64(0); i < total; i++ {
			ch <- i + 1
		}
	}()
	for i := uint64(0); i < total; i++ {
		acc += <-ch
	}
	wg.Wait()
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: total, digest: acc}
}

func runChanMpscContendedWordC1(rounds uint64) benchResult {
	const producers = uint64(8)
	per := rounds * 8
	total := producers * per
	ch := make(chan uint64, 8)
	var wg sync.WaitGroup
	var acc uint64
	t0 := time.Now()
	for p := uint64(0); p < producers; p++ {
		start := p * per
		wg.Add(1)
		go func() {
			defer wg.Done()
			for i := uint64(0); i < per; i++ {
				ch <- start + i + 1
			}
		}()
	}
	for i := uint64(0); i < total; i++ {
		acc += <-ch
	}
	wg.Wait()
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: total, digest: acc}
}

type reqMsg struct {
	val   uint64
	reply chan uint64
}

func runChanOneshotReqreplyC1(rounds uint64) benchResult {
	reqCh := make(chan reqMsg, 16)
	lat := make([]uint64, rounds)
	var wg sync.WaitGroup
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := uint64(0); i < rounds; i++ {
			req := <-reqCh
			req.reply <- req.val*3 + 1
		}
	}()
	var acc uint64
	t0 := time.Now()
	for i := uint64(0); i < rounds; i++ {
		s0 := time.Now()
		rep := make(chan uint64, 1)
		reqCh <- reqMsg{val: i + 1, reply: rep}
		v := <-rep
		lat[i] = uint64(time.Since(s0).Nanoseconds())
		acc += v
	}
	wg.Wait()
	elapsed := uint64(time.Since(t0).Nanoseconds())
	p50, p99, p999 := quantiles(lat)
	return benchResult{elapsedNs: elapsed, ops: rounds, digest: acc, p50Ns: p50, p99Ns: p99, p999Ns: p999}
}

func runChanCreateDropC1(rounds uint64) benchResult {
	var acc uint64
	t0 := time.Now()
	for i := uint64(0); i < rounds; i++ {
		ch := make(chan uint64, 16)
		ch <- i + 1
		acc += <-ch
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds, digest: acc}
}

func runChanRecvTimeoutReadyC1(rounds uint64) benchResult {
	ch := make(chan uint64, 16)
	var acc uint64
	t0 := time.Now()
	for i := uint64(0); i < rounds; i++ {
		ch <- i + 1
		var v uint64
		select {
		case v = <-ch:
		default:
			tm := time.NewTimer(60 * time.Second)
			select {
			case v = <-ch:
				tm.Stop()
			case <-tm.C:
				panic("unexpected timeout")
			}
		}
		acc += v
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds, digest: acc}
}

func runTimerCancelBeforeFireC1(rounds uint64) benchResult {
	const k = uint64(64)
	var acc uint64
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		ready := make(chan uint64, k)
		ctx, cancel := context.WithCancel(context.Background())
		var wg sync.WaitGroup
		var cancelled atomic.Uint64
		for i := uint64(0); i < k; i++ {
			id := i + 1
			wg.Add(1)
			go func() {
				defer wg.Done()
				ready <- id
				tm := time.NewTimer(60 * time.Second)
				select {
				case <-tm.C:
					panic("cancelled timer fired unexpectedly")
				case <-ctx.Done():
					tm.Stop()
					cancelled.Add(1)
				}
			}()
		}
		for i := uint64(0); i < k; i++ {
			acc += <-ready
		}
		cancel()
		wg.Wait()
		if cancelled.Load() != k {
			panic("expected all timers cancelled")
		}
		acc += k * 1000003
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * k, digest: acc}
}

func runCancelTreeCascadeC1(rounds uint64) benchResult {
	var acc uint64
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		ready := make(chan uint64, 16)
		rootCtx, rootCancel := context.WithCancel(context.Background())
		var rootWg sync.WaitGroup
		rootWg.Add(1)
		go func() {
			defer rootWg.Done()
			var midWg sync.WaitGroup
			for m := uint64(0); m < 4; m++ {
				mIdx := m
				midCtx, midCancel := context.WithCancel(rootCtx)
				midWg.Add(1)
				go func() {
					defer midWg.Done()
					defer midCancel()
					var leafWg sync.WaitGroup
					for l := uint64(0); l < 4; l++ {
						id := mIdx*4 + l + 1
						leafWg.Add(1)
						go func() {
							defer leafWg.Done()
							empty := make(chan uint64, 1)
							ready <- id
							select {
							case <-empty:
								panic("leaf woke without cancellation")
							case <-midCtx.Done():
							}
						}()
					}
					leafWg.Wait()
				}()
			}
			midWg.Wait()
		}()
		for i := uint64(0); i < 16; i++ {
			acc += <-ready
		}
		rootCancel()
		rootWg.Wait()
		acc += 21 * 1000003
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * 21, digest: acc}
}

func runConnMpscWordN(rounds uint64, producers uint64) benchResult {
	per := rounds * 64 / producers
	total := producers * per
	ch := make(chan uint64, 64)
	var wg sync.WaitGroup
	var acc uint64
	t0 := time.Now()
	for p := uint64(0); p < producers; p++ {
		start := p * per
		wg.Add(1)
		go func() {
			defer wg.Done()
			for i := uint64(0); i < per; i++ {
				ch <- start + i + 1
			}
		}()
	}
	for i := uint64(0); i < total; i++ {
		acc += <-ch
	}
	wg.Wait()
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: total, digest: acc}
}

func runChanSpscBatchWordC1(rounds uint64) benchResult {
	ch := make(chan uint64, 64)
	buf := make([]uint64, 64)
	var acc uint64
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		base := r * 64
		for i := uint64(0); i < 64; i++ {
			ch <- base + i + 1
		}
		for i := 0; i < 64; i++ {
			buf[i] = <-ch
		}
		for i := 0; i < 64; i++ {
			acc += buf[i]
		}
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * 64, digest: acc}
}

func runChanTryRelayWordC1(rounds uint64) benchResult {
	ch1 := make(chan uint64, 64)
	ch2 := make(chan uint64, 64)
	var acc uint64
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		base := r * 64
		for i := uint64(0); i < 64; i++ {
			ch1 <- base + i + 1
		}
		for i := 0; i < 64; i++ {
			ch2 <- <-ch1
		}
		for i := 0; i < 64; i++ {
			acc += <-ch2
		}
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * 64, digest: acc}
}

func runChanSpscBytesOwned(rounds uint64, perRound uint64, capSize int, length int) benchResult {
	total := rounds * perRound
	ch := make(chan []byte, capSize)
	var wg sync.WaitGroup
	var acc uint64
	t0 := time.Now()
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := uint64(0); i < total; i++ {
			ch <- makeBuf(length, i+1)
		}
	}()
	for i := uint64(0); i < total; i++ {
		b := <-ch
		acc += checkBuf(b, length)
	}
	wg.Wait()
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: total, digest: acc}
}

func runChanSpsc4kShared(rounds uint64) benchResult {
	total := rounds * 64
	payload := make([]byte, 4096)
	for i := 0; i < 4096; i++ {
		payload[i] = byte((i*13 + 7) % 251)
	}
	ch := make(chan []byte, 64)
	var wg sync.WaitGroup
	var acc uint64
	t0 := time.Now()
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := uint64(0); i < total; i++ {
			ch <- payload
		}
	}()
	for i := uint64(0); i < total; i++ {
		b := <-ch
		acc += uint64(b[i&4095]) + uint64(len(b))
	}
	wg.Wait()
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: total, digest: acc}
}

func runChanCloseDrainC1(rounds uint64) benchResult {
	var acc uint64
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		ch := make(chan uint64, 32)
		base := r * 32
		for i := uint64(0); i < 32; i++ {
			ch <- base + i + 1
		}
		close(ch)
		for v := range ch {
			acc += v
		}
		acc += 1000003
		if _, ok := <-ch; ok {
			panic("expected closed channel")
		}
		acc += 7
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * 32, digest: acc}
}

func runChanTryPollFullEmptyC1(rounds uint64) benchResult {
	ch := make(chan uint64, 1)
	var acc uint64
	t0 := time.Now()
	for i := uint64(0); i < rounds; i++ {
		select {
		case <-ch:
			panic("expected empty")
		default:
			acc += 1
		}
		select {
		case ch <- i + 1:
		default:
			panic("expected room")
		}
		select {
		case ch <- i + 2:
			panic("expected full")
		default:
			acc += i + 2
		}
		select {
		case v := <-ch:
			acc += v
		default:
			panic("expected item")
		}
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * 4, digest: acc}
}

func runChanPipelineDepth8C1(rounds uint64) benchResult {
	const stages = uint64(8)
	head := make(chan uint64, 16)
	cur := head
	var wg sync.WaitGroup
	for s := uint64(0); s < stages; s++ {
		in := cur
		out := make(chan uint64, 16)
		add := s + 1
		wg.Add(1)
		go func() {
			defer wg.Done()
			for i := uint64(0); i < rounds; i++ {
				v := <-in
				out <- v + add
			}
		}()
		cur = out
	}
	tail := cur
	var acc uint64
	t0 := time.Now()
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := uint64(0); i < rounds; i++ {
			head <- i + 1
		}
	}()
	for i := uint64(0); i < rounds; i++ {
		acc += <-tail
	}
	wg.Wait()
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * stages, digest: acc}
}

func runConnOneshotReqreplyC4(rounds uint64) benchResult {
	const clients = uint64(4)
	per := rounds / clients
	total := clients * per
	reqCh := make(chan reqMsg, 32)
	var serverWg sync.WaitGroup
	serverWg.Add(1)
	go func() {
		defer serverWg.Done()
		for i := uint64(0); i < total; i++ {
			req := <-reqCh
			req.reply <- req.val*3 + 1
		}
	}()
	type out struct {
		sum uint64
		lat []uint64
	}
	results := make([]out, clients)
	var clientWg sync.WaitGroup
	t0 := time.Now()
	for p := uint64(0); p < clients; p++ {
		pIdx := p
		start := p * per
		clientWg.Add(1)
		go func() {
			defer clientWg.Done()
			lat := make([]uint64, per)
			var sum uint64
			for i := uint64(0); i < per; i++ {
				s0 := time.Now()
				rep := make(chan uint64, 1)
				reqCh <- reqMsg{val: start + i + 1, reply: rep}
				v := <-rep
				lat[i] = uint64(time.Since(s0).Nanoseconds())
				sum += v
			}
			results[pIdx] = out{sum: sum, lat: lat}
		}()
	}
	clientWg.Wait()
	serverWg.Wait()
	allLat := make([]uint64, 0, total)
	var acc uint64
	for _, r := range results {
		acc += r.sum
		allLat = append(allLat, r.lat...)
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	p50, p99, p999 := quantiles(allLat)
	return benchResult{elapsedNs: elapsed, ops: total, digest: acc, p50Ns: p50, p99Ns: p99, p999Ns: p999}
}

func runLatestReadUncontendedC1(rounds uint64) benchResult {
	var p atomic.Pointer[uint64]
	v0 := uint64(42)
	p.Store(&v0)
	var acc uint64
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		for i := uint64(0); i < 64; i++ {
			v := *p.Load()
			acc += v + i
		}
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * 64, digest: acc}
}

func runLatestPublishReadC1(rounds uint64) benchResult {
	var p atomic.Pointer[uint64]
	v0 := uint64(0)
	p.Store(&v0)
	var acc uint64
	t0 := time.Now()
	for i := uint64(0); i < rounds; i++ {
		nv := i + 1
		p.Store(&nv)
		acc += *p.Load()
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds, digest: acc}
}

func runPostedReadContendedN(rounds uint64, readers uint64) benchResult {
	readsPer := rounds * 2
	var p atomic.Pointer[uint64]
	v0 := uint64(0)
	p.Store(&v0)
	var wg sync.WaitGroup
	var pLast uint64
	rSums := make([]uint64, readers)
	t0 := time.Now()
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := uint64(0); i < rounds; i++ {
			nv := i + 1
			p.Store(&nv)
		}
		pLast = rounds
	}()
	for ri := uint64(0); ri < readers; ri++ {
		idx := ri
		wg.Add(1)
		go func() {
			defer wg.Done()
			var prev, ok uint64
			for i := uint64(0); i < readsPer; i++ {
				v := *p.Load()
				if v < prev || v > rounds {
					panic("non-monotonic posted read")
				}
				prev = v
				ok++
			}
			rSums[idx] = ok
		}()
	}
	wg.Wait()
	var rSum uint64
	for _, s := range rSums {
		rSum += s
	}
	fv := *p.Load()
	if fv != rounds {
		panic("unexpected final posted value")
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	digest := pLast*1000003 + rSum + fv
	return benchResult{elapsedNs: elapsed, ops: rounds + readers*readsPer, digest: digest}
}

func runRaceFirstWinnerC1(rounds uint64) benchResult {
	const branches = uint64(8)
	var acc uint64
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		winner := r % branches
		ctx, cancel := context.WithCancel(context.Background())
		resCh := make(chan uint64, 1)
		var wg sync.WaitGroup
		var cancelled [branches]bool
		for i := uint64(0); i < branches; i++ {
			wg.Add(1)
			if i == winner {
				val := (winner + 1) * (r + 1)
				go func() {
					defer wg.Done()
					resCh <- val
				}()
			} else {
				go func() {
					defer wg.Done()
					tm := time.NewTimer(60 * time.Second)
					select {
					case <-ctx.Done():
						tm.Stop()
						cancelled[i] = true
					case <-tm.C:
						panic("race loser fired unexpectedly")
					}
				}()
			}
		}
		val := <-resCh
		acc += val
		cancel()
		wg.Wait()
		for i, stopped := range cancelled {
			if uint64(i) == winner {
				continue
			}
			if !stopped {
				panic("expected cancelled race loser")
			}
			acc += 1000003
		}
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * branches, digest: acc}
}

func runWaitgroupFanoutJoinC1(rounds uint64) benchResult {
	const width = uint64(32)
	var acc uint64
	res := make([]uint64, width)
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		var wg sync.WaitGroup
		base := r * width
		for i := uint64(0); i < width; i++ {
			idx := i
			v := base + i + 1
			wg.Add(1)
			go func() {
				defer wg.Done()
				res[idx] = v * 7
			}()
		}
		wg.Wait()
		for i := uint64(0); i < width; i++ {
			acc += res[i]
		}
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * width, digest: acc}
}

func runWaitgroupFanoutJoinC4(rounds uint64) benchResult {
	const width = uint64(8)
	var acc uint64
	res := make([]uint64, width)
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		var wg sync.WaitGroup
		base := r * width
		for i := uint64(0); i < width; i++ {
			idx := i
			seed := base + i + 1
			wg.Add(1)
			go func() {
				defer wg.Done()
				var sum uint64
				for k := uint64(0); k < 64; k++ {
					sum += seed + k
				}
				res[idx] = sum
			}()
		}
		wg.Wait()
		for i := uint64(0); i < width; i++ {
			acc += res[i]
		}
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * width, digest: acc}
}

type inboxMsg struct {
	src uint64
	val uint64
}

func runInboxMultiplex4SrcC1(rounds uint64) benchResult {
	const srcs = uint64(4)
	total := rounds * srcs
	ch := make(chan inboxMsg, 32)
	var wg sync.WaitGroup
	t0 := time.Now()
	for s := uint64(0); s < srcs; s++ {
		src := s + 1
		wg.Add(1)
		go func() {
			defer wg.Done()
			for i := uint64(0); i < rounds; i++ {
				ch <- inboxMsg{src: src, val: i + 1}
			}
		}()
	}
	var acc uint64
	for i := uint64(0); i < total; i++ {
		m := <-ch
		acc += m.src*1000003 + m.val
	}
	wg.Wait()
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: total, digest: acc}
}

func runChanRecvTimeoutWaitC1(rounds uint64) benchResult {
	a2b := make(chan uint64, 1)
	b2a := make(chan uint64, 1)
	lat := make([]uint64, 0, rounds)
	var wg sync.WaitGroup
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := uint64(0); i < rounds; i++ {
			v := <-a2b
			b2a <- v + 1
		}
	}()
	var acc uint64
	t0 := time.Now()
	for i := uint64(0); i < rounds; i++ {
		s0 := time.Now()
		a2b <- i + 1
		tm := time.NewTimer(60 * time.Second)
		var v uint64
		select {
		case v = <-b2a:
			tm.Stop()
		case <-tm.C:
			panic("unexpected timeout")
		}
		lat = append(lat, uint64(time.Since(s0).Nanoseconds()))
		acc += v
	}
	wg.Wait()
	elapsed := uint64(time.Since(t0).Nanoseconds())
	p50, p99, p999 := quantiles(lat)
	return benchResult{elapsedNs: elapsed, ops: rounds, digest: acc, p50Ns: p50, p99Ns: p99, p999Ns: p999}
}

func runTimerSleepShortC1(rounds uint64) benchResult {
	const width = uint64(32)
	lat := make([]uint64, 0, rounds*width)
	var acc uint64
	vals := make([]uint64, width)
	lates := make([]uint64, width)
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		deadline := time.Now().Add(200 * time.Microsecond)
		var wg sync.WaitGroup
		base := r * width
		for i := uint64(0); i < width; i++ {
			idx := i
			val := base + i + 1
			wg.Add(1)
			go func() {
				defer wg.Done()
				d := time.Until(deadline)
				if d > 0 {
					time.Sleep(d)
				}
				late := time.Since(deadline)
				if late < 0 {
					late = 0
				}
				vals[idx] = val
				lates[idx] = uint64(late.Nanoseconds())
			}()
		}
		wg.Wait()
		for i := uint64(0); i < width; i++ {
			acc += vals[i]
			lat = append(lat, lates[i])
		}
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	p50, p99, p999 := quantiles(lat)
	return benchResult{elapsedNs: elapsed, ops: rounds * width, digest: acc, p50Ns: p50, p99Ns: p99, p999Ns: p999}
}

func runTimerIntervalTickC1(rounds uint64) benchResult {
	const period = 100 * time.Microsecond
	lat := make([]uint64, 0, rounds)
	var acc uint64
	start := time.Now()
	tk := time.NewTicker(period)
	defer tk.Stop()
	for i := uint64(0); i < rounds; i++ {
		target := start.Add(time.Duration(i+1) * period)
		<-tk.C
		late := time.Since(target)
		if late < 0 {
			late = 0
		}
		lat = append(lat, uint64(late.Nanoseconds()))
		acc += i + 1
	}
	elapsed := uint64(time.Since(start).Nanoseconds())
	p50, p99, p999 := quantiles(lat)
	return benchResult{elapsedNs: elapsed, ops: rounds, digest: acc, p50Ns: p50, p99Ns: p99, p999Ns: p999}
}

func runTimerRecvTimeoutExpireC1(rounds uint64) benchResult {
	const width = uint64(16)
	lat := make([]uint64, 0, rounds*width)
	var acc uint64
	vals := make([]uint64, width)
	lates := make([]uint64, width)
	t0 := time.Now()
	for r := uint64(0); r < rounds; r++ {
		deadline := time.Now().Add(100 * time.Microsecond)
		var wg sync.WaitGroup
		base := r * width
		for i := uint64(0); i < width; i++ {
			idx := i
			val := base + i + 1
			wg.Add(1)
			go func() {
				defer wg.Done()
				ch := make(chan uint64, 1)
				d := time.Until(deadline)
				if d < 0 {
					d = 0
				}
				tm := time.NewTimer(d)
				select {
				case <-ch:
					panic("expected receive timeout")
				case <-tm.C:
				}
				late := time.Since(deadline)
				if late < 0 {
					late = 0
				}
				vals[idx] = val
				lates[idx] = uint64(late.Nanoseconds())
			}()
		}
		wg.Wait()
		for i := uint64(0); i < width; i++ {
			acc += vals[i]
			lat = append(lat, lates[i])
		}
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	p50, p99, p999 := quantiles(lat)
	return benchResult{elapsedNs: elapsed, ops: rounds * width, digest: acc, p50Ns: p50, p99Ns: p99, p999Ns: p999}
}

func runTimerManyArmedC4(rounds uint64) benchResult {
	const units = uint64(4)
	const k = uint64(64)
	sums := make([]uint64, units)
	var wg sync.WaitGroup
	t0 := time.Now()
	for u := uint64(0); u < units; u++ {
		idx := u
		wg.Add(1)
		go func() {
			defer wg.Done()
			var acc uint64
			for r := uint64(0); r < rounds; r++ {
				ready := make(chan uint64, k)
				ctx, cancel := context.WithCancel(context.Background())
				var innerWg sync.WaitGroup
				var cancelled atomic.Uint64
				for i := uint64(0); i < k; i++ {
					id := i + 1
					innerWg.Add(1)
					go func() {
						defer innerWg.Done()
						tm := time.NewTimer(60 * time.Second)
						ready <- id
						select {
						case <-tm.C:
							panic("cancelled timer fired unexpectedly")
						case <-ctx.Done():
							tm.Stop()
							cancelled.Add(1)
						}
					}()
				}
				for i := uint64(0); i < k; i++ {
					acc += <-ready
				}
				cancel()
				innerWg.Wait()
				if cancelled.Load() != k {
					panic("expected all timers cancelled")
				}
				acc += k * 1000003
			}
			sums[idx] = acc
		}()
	}
	wg.Wait()
	var acc uint64
	for _, s := range sums {
		acc += s
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: rounds * units * k, digest: acc}
}

func runTimerClockNowC1(rounds uint64) benchResult {
	total := rounds * 64
	prev := time.Now()
	t0 := prev
	var acc uint64
	for i := uint64(0); i < total; i++ {
		now := time.Now()
		if now.Before(prev) {
			panic("monotonic clock regressed")
		}
		prev = now
		acc++
	}
	elapsed := uint64(time.Since(t0).Nanoseconds())
	return benchResult{elapsedNs: elapsed, ops: total, digest: acc}
}

var cases = []benchCase{
	{"pool_semaphore_ready_c1", 500000, 1, 0, poolSemaphore},
	{"pool_mutex_ready_c1", 500000, 1, 0, poolMutex},
	{"pool_resource_ready_c1", 500000, 1, 0, poolResource},
	{"pool_work_queue_ready_c1", 500000, 1, 0, poolWorkQueue},
	{"pool_wait_group_ready_c1", 500000, 1, 0, poolWaitGroup},
	{"chan_spsc_ready_word_c1", 2000, 1, 0, runChanSpscReadyWordC1},
	{"chan_spsc_pingpong_word_c1", 20000, 1, 1, runChanSpscPingpongWord},
	{"chan_spsc_stream_word_c1", 4000, 1, 0, runChanSpscStreamWordC1},
	{"chan_mpsc_contended_word_c1", 2000, 1, 0, runChanMpscContendedWordC1},
	{"chan_oneshot_reqreply_c1", 20000, 1, 1, runChanOneshotReqreplyC1},
	{"select_ready_4src_c1", 50000, 1, 0, runSelectReady4srcC1},
	{"select_prodcons_4src_c1", 50000, 1, 0, runSelectProdcons4srcC1},
	{"chan_create_drop_c1", 50000, 1, 0, runChanCreateDropC1},
	{"chan_recv_timeout_ready_c1", 50000, 1, 0, runChanRecvTimeoutReadyC1},
	{"timer_cancel_before_fire_c1", 100, 1, 0, runTimerCancelBeforeFireC1},
	{"cancel_tree_cascade_c1", 150, 1, 0, runCancelTreeCascadeC1},
	{"conn_mpsc_word_c4", 2000, 4, 0, func(r uint64) benchResult { return runConnMpscWordN(r, 4) }},
	{"chan_spsc_batch_word_c1", 4000, 1, 0, runChanSpscBatchWordC1},
	{"chan_try_relay_word_c1", 2000, 1, 0, runChanTryRelayWordC1},
	{"chan_spsc_64b_owned_c1", 1000, 1, 0, func(r uint64) benchResult { return runChanSpscBytesOwned(r, 64, 32, 64) }},
	{"chan_spsc_4k_owned_c1", 400, 1, 0, func(r uint64) benchResult { return runChanSpscBytesOwned(r, 32, 16, 4096) }},
	{"chan_spsc_4k_arc_c1", 2000, 1, 0, runChanSpsc4kShared},
	{"chan_close_drain_c1", 4000, 1, 0, runChanCloseDrainC1},
	{"chan_try_poll_full_empty_c1", 100000, 1, 0, runChanTryPollFullEmptyC1},
	{"chan_pipeline_depth8_c1", 10000, 1, 0, runChanPipelineDepth8C1},
	{"conn_spsc_pingpong_word_c2", 10000, 2, 1, runChanSpscPingpongWord},
	{"conn_spsc_64b_owned_c2", 500, 2, 0, func(r uint64) benchResult { return runChanSpscBytesOwned(r, 64, 32, 64) }},
	{"conn_spsc_4k_owned_c2", 200, 2, 0, func(r uint64) benchResult { return runChanSpscBytesOwned(r, 32, 16, 4096) }},
	{"conn_spsc_4k_shared_c2", 2000, 2, 0, runChanSpsc4kShared},
	{"conn_mpsc_word_c2", 2000, 2, 0, func(r uint64) benchResult { return runConnMpscWordN(r, 4) }},
	{"conn_mpsc_word_c8", 2000, 8, 0, func(r uint64) benchResult { return runConnMpscWordN(r, 8) }},
	{"conn_oneshot_reqreply_c4", 8000, 4, 1, runConnOneshotReqreplyC4},
	{"latest_read_uncontended_c1", 5000, 1, 0, runLatestReadUncontendedC1},
	{"latest_publish_read_c1", 100000, 1, 0, runLatestPublishReadC1},
	{"posted_read_contended_c4", 20000, 4, 0, func(r uint64) benchResult { return runPostedReadContendedN(r, 3) }},
	{"posted_read_contended_c8", 10000, 8, 0, func(r uint64) benchResult { return runPostedReadContendedN(r, 7) }},
	{"race_first_winner_c1", 1500, 1, 0, runRaceFirstWinnerC1},
	{"waitgroup_fanout_join_c1", 500, 1, 0, runWaitgroupFanoutJoinC1},
	{"waitgroup_fanout_join_c4", 400, 4, 0, runWaitgroupFanoutJoinC4},
	{"inbox_multiplex_4src_c1", 20000, 1, 0, runInboxMultiplex4SrcC1},
	{"chan_recv_timeout_wait_c1", 15000, 1, 1, runChanRecvTimeoutWaitC1},
	{"timer_sleep_short_c1", 40, 1, 1, runTimerSleepShortC1},
	{"timer_interval_tick_c1", 150, 1, 1, runTimerIntervalTickC1},
	{"timer_recv_timeout_expire_c1", 80, 1, 1, runTimerRecvTimeoutExpireC1},
	{"timer_many_armed_c4", 50, 4, 0, runTimerManyArmedC4},
	{"timer_clock_now_c1", 10000, 1, 0, runTimerClockNowC1},
	{"cancel_tree_cascade_c4", 100, 4, 0, runCancelTreeCascadeC1},
}

func main() {
	if len(os.Args) < 2 {
		os.Exit(2)
	}
	if os.Args[1] == "list" {
		for _, c := range cases {
			fmt.Printf("%s\t%d\t%d\t%d\n", c.name, c.rounds, c.cores, c.hasLatency)
		}
		return
	}
	if len(os.Args) < 3 {
		os.Exit(2)
	}
	rounds, err := strconv.ParseUint(os.Args[1], 10, 64)
	if err != nil || rounds == 0 {
		os.Exit(2)
	}
	name := os.Args[2]
	for _, c := range cases {
		if c.name == name {
			cores := c.cores
			if len(os.Args) >= 4 {
				if parsed, err := strconv.Atoi(os.Args[3]); err == nil && parsed > 0 {
					cores = parsed
				}
			}
			runtime.GOMAXPROCS(cores)
			res := c.run(rounds)
			fmt.Printf("%s\t%d\t%d\t%016x\t%d\t%d\t%d\n",
				name, res.elapsedNs, res.ops, res.digest, res.p50Ns, res.p99Ns, res.p999Ns)
			return
		}
	}
	os.Exit(2)
}
