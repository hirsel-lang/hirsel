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

func quantiles(samples []uint64) (uint64, uint64, uint64) {
	n := len(samples)
	if n == 0 {
		return 0, 0, 0
	}
	slices.Sort(samples)
	return samples[(n-1)*50/100], samples[(n-1)*99/100], samples[(n-1)*999/1000]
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

func runChanSpscPingpongWordC1(rounds uint64) benchResult {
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

func runConnMpscWordC4(rounds uint64) benchResult {
	const producers = uint64(4)
	per := rounds * 16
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

var cases = []benchCase{
	{"chan_spsc_ready_word_c1", 2000, 1, 0, runChanSpscReadyWordC1},
	{"chan_spsc_pingpong_word_c1", 20000, 1, 1, runChanSpscPingpongWordC1},
	{"chan_spsc_stream_word_c1", 4000, 1, 0, runChanSpscStreamWordC1},
	{"chan_mpsc_contended_word_c1", 2000, 1, 0, runChanMpscContendedWordC1},
	{"chan_oneshot_reqreply_c1", 20000, 1, 1, runChanOneshotReqreplyC1},
	{"chan_create_drop_c1", 50000, 1, 0, runChanCreateDropC1},
	{"chan_recv_timeout_ready_c1", 50000, 1, 0, runChanRecvTimeoutReadyC1},
	{"timer_cancel_before_fire_c1", 100, 1, 0, runTimerCancelBeforeFireC1},
	{"cancel_tree_cascade_c1", 150, 1, 0, runCancelTreeCascadeC1},
	{"conn_mpsc_word_c4", 2000, 4, 0, runConnMpscWordC4},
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
