package main

import (
	"fmt"
	"os"
	"runtime"
	"slices"
	"strconv"
	"sync"
	"time"
)

const stopToken uint64 = ^uint64(0)

type benchOut struct {
	ops        uint64
	digest     uint64
	elapsedNs  uint64
	hasLatency bool
	p50Ns      uint64
	p99Ns      uint64
	p999Ns     uint64
}

func mix64(x uint64) uint64 {
	return (x*6364136223846793005 + 1442695040888963407) ^ (x >> 17)
}

func fnvWork(seed, iters uint64) uint64 {
	h := seed ^ 14695981039346656037
	for i := range iters {
		h = (h ^ (i + 1)) * 1099511628211
	}
	return h
}

func percentileStats(lat []uint64) (uint64, uint64, uint64) {
	if len(lat) == 0 {
		return 0, 0, 0
	}
	slices.Sort(lat)
	n := len(lat)
	return lat[(n*50)/100], lat[(n*99)/100], lat[(n*999)/1000]
}

func skynetNode(num, size uint64) uint64 {
	if size <= 1 {
		return num
	}
	sub := size / 10
	var res [10]uint64
	var wg sync.WaitGroup
	for i := range uint64(10) {
		idx := i
		wg.Go(func() {
			res[idx] = skynetNode(num+idx*sub, sub)
		})
	}
	wg.Wait()
	var sum uint64
	for _, v := range res {
		sum += v
	}
	return sum
}

func skynet100k1c(rounds uint64) benchOut {
	var digest uint64
	start := time.Now()
	for range rounds {
		got := skynetNode(0, 100000)
		if got != 4999950000 {
			panic("skynet_100k_1c mismatch")
		}
		digest += got
	}
	return benchOut{
		ops:       rounds * 111110,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func fibNode(n uint64) uint64 {
	if n < 2 {
		return n
	}
	var x uint64
	var wg sync.WaitGroup
	wg.Go(func() {
		x = fibNode(n - 1)
	})
	y := fibNode(n - 2)
	wg.Wait()
	return x + y
}

func fibForkJoin1c(rounds uint64) benchOut {
	var digest uint64
	start := time.Now()
	for range rounds {
		got := fibNode(21)
		if got != 10946 {
			panic("fib_fork_join_1c mismatch")
		}
		digest += got
	}
	return benchOut{
		ops:       rounds * 17710,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func spawnManyBatch4c(rounds uint64) benchOut {
	const count uint64 = 4096
	res := make([]uint64, count)
	var digest uint64
	start := time.Now()
	for r := range rounds {
		base := r * count
		var wg sync.WaitGroup
		for i := range count {
			idx := i
			wg.Go(func() {
				res[idx] = mix64(base + idx)
			})
		}
		wg.Wait()
		for _, v := range res {
			digest += v
		}
	}
	return benchOut{
		ops:       rounds * count,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func actorPingPong(rounds, iters uint64) benchOut {
	lat := make([]uint64, 0, rounds*iters)
	var digest uint64
	origin := time.Now()
	for r := range rounds {
		ping := make(chan uint64, 1)
		pong := make(chan uint64, 1)
		done := make(chan uint64, 1)
		go func() {
			var seen uint64
			for range iters {
				v := <-ping
				pong <- v + 1
				seen++
			}
			done <- seen
		}()
		base := r * iters
		for i := range iters {
			t0 := uint64(time.Since(origin).Nanoseconds())
			ping <- base + i
			reply := <-pong
			lat = append(lat, uint64(time.Since(origin).Nanoseconds())-t0)
			digest += reply
		}
		if <-done != iters {
			panic("actor_ping_pong count mismatch")
		}
	}
	elapsedNs := uint64(time.Since(origin).Nanoseconds())
	p50, p99, p999 := percentileStats(lat)
	return benchOut{
		ops:        rounds * iters,
		digest:     digest,
		elapsedNs:  elapsedNs,
		hasLatency: true,
		p50Ns:      p50,
		p99Ns:      p99,
		p999Ns:     p999,
	}
}

func actorThreadRing1c(rounds uint64) benchOut {
	const ringSize uint64 = 503
	const hops uint64 = 50307
	var digest uint64
	start := time.Now()
	for range rounds {
		chans := make([]chan uint64, ringSize)
		for i := range ringSize {
			chans[i] = make(chan uint64, 1)
		}
		res := make([]uint64, ringSize)
		var wg sync.WaitGroup
		for i := range ringSize {
			id := i
			in := chans[id]
			next := chans[(id+1)%ringSize]
			wg.Go(func() {
				for {
					v := <-in
					if v == stopToken {
						next <- stopToken
						res[id] = 0
						return
					}
					if v == 0 {
						next <- stopToken
						res[id] = id + 1
						return
					}
					next <- v - 1
				}
			})
		}
		chans[0] <- hops
		wg.Wait()
		var winner uint64
		for _, v := range res {
			winner += v
		}
		want := (hops % ringSize) + 1
		if winner != want {
			panic("actor_thread_ring_1c winner mismatch")
		}
		digest += (winner << 32) ^ hops
	}
	return benchOut{
		ops:       rounds * hops,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func actorCounting4c(rounds uint64) benchOut {
	const producers uint64 = 4
	const perProd uint64 = 25000
	const total uint64 = producers * perProd
	var digest uint64
	start := time.Now()
	for range rounds {
		ch := make(chan uint64, 64)
		done := make(chan uint64, 1)
		go func() {
			var sum uint64
			for range total {
				sum += <-ch
			}
			done <- sum
		}()
		var wg sync.WaitGroup
		for p := range producers {
			pid := p
			wg.Go(func() {
				base := pid * 100000
				for i := range perProd {
					ch <- base + i + 1
				}
			})
		}
		wg.Wait()
		digest += <-done
	}
	return benchOut{
		ops:       rounds * total,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func parMapBounded4c(rounds uint64) benchOut {
	const count = 4096
	const width = 32
	var digest uint64
	start := time.Now()
	for r := range rounds {
		base := r * count
		out := make([]uint64, count)
		sem := make(chan struct{}, width)
		var wg sync.WaitGroup
		for i := range count {
			idx := i
			sem <- struct{}{}
			wg.Go(func() {
				defer func() { <-sem }()
				out[idx] = fnvWork(base+uint64(idx), 64)
			})
		}
		wg.Wait()
		for _, v := range out {
			digest = digest*1315423911 + v
		}
	}
	return benchOut{
		ops:       rounds * count,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func pipelineLinear4c(rounds uint64) benchOut {
	const count uint64 = 20000
	var digest uint64
	start := time.Now()
	for r := range rounds {
		ch0 := make(chan [8]uint64, 16)
		ch1 := make(chan [8]uint64, 16)
		ch2 := make(chan [8]uint64, 16)
		done := make(chan uint64, 1)
		var wg sync.WaitGroup
		wg.Go(func() {
			for range count {
				pkt := <-ch0
				for j := range uint64(8) {
					pkt[j] = (pkt[j] + j + 1) ^ (pkt[j] >> 7)
				}
				ch1 <- pkt
			}
		})
		wg.Go(func() {
			for range count {
				pkt := <-ch1
				first := pkt[0]
				for j := range 7 {
					pkt[j] += pkt[j+1]
				}
				pkt[7] ^= first
				ch2 <- pkt
			}
		})
		go func() {
			var sum uint64
			for range count {
				pkt := <-ch2
				sum += pkt[0] ^ pkt[7]
			}
			done <- sum
		}()
		base := r * count
		for i := range count {
			v := base + i + 1
			ch0 <- [8]uint64{v, v * 3, v * 5, v * 7, v * 11, v * 13, v * 17, v * 19}
		}
		wg.Wait()
		digest += <-done
	}
	return benchOut{
		ops:       rounds * count,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func parkedTasks10k1c(rounds uint64) benchOut {
	const count uint64 = 10000
	var digest uint64
	start := time.Now()
	for range rounds {
		ready := make(chan uint64, count)
		gate := make(chan uint64, 1)
		gate <- 0
		joined := make([]uint64, count)
		var wg sync.WaitGroup
		for i := range count {
			idx := i
			id := i + 1
			wg.Go(func() {
				ready <- 1
				gate <- id
				joined[idx] = id
			})
		}
		for range count {
			<-ready
		}
		if <-gate != 0 {
			panic("parked_tasks_10k_1c dummy mismatch")
		}
		var sum uint64
		for range count {
			sum += <-gate
		}
		wg.Wait()
		var joinedSum uint64
		for _, v := range joined {
			joinedSum += v
		}
		if sum != 50005000 || joinedSum != 50005000 {
			panic("parked_tasks_10k_1c sum mismatch")
		}
		digest += sum
	}
	return benchOut{
		ops:       rounds * count,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

type kernelSpec struct {
	name   string
	cores  int
	rounds uint64
}

var kernels = []kernelSpec{
	{"skynet_100k_1c", 1, 2},
	{"fib_fork_join_1c", 1, 3},
	{"spawn_many_batch_4c", 4, 20},
	{"actor_ping_pong_1c", 1, 15},
	{"actor_ping_pong_2c", 2, 15},
	{"actor_thread_ring_1c", 1, 10},
	{"actor_counting_4c", 4, 25},
	{"par_map_bounded_4c", 4, 20},
	{"pipeline_linear_4c", 4, 25},
	{"parked_tasks_10k_1c", 1, 2},
}

func main() {
	args := os.Args[1:]
	if len(args) == 0 {
		os.Exit(2)
	}
	if args[0] == "list" {
		for _, k := range kernels {
			fmt.Printf("%s\t%d\t%d\n", k.name, k.cores, k.rounds)
		}
		return
	}
	if len(args) < 2 {
		os.Exit(2)
	}
	rounds, err := strconv.ParseUint(args[0], 10, 64)
	if err != nil || rounds == 0 {
		os.Exit(2)
	}
	name := args[1]
	cores := 0
	for _, k := range kernels {
		if k.name == name {
			cores = k.cores
			break
		}
	}
	if cores == 0 {
		os.Exit(2)
	}
	runtime.GOMAXPROCS(cores)
	var out benchOut
	switch name {
	case "skynet_100k_1c":
		out = skynet100k1c(rounds)
	case "fib_fork_join_1c":
		out = fibForkJoin1c(rounds)
	case "spawn_many_batch_4c":
		out = spawnManyBatch4c(rounds)
	case "actor_ping_pong_1c":
		out = actorPingPong(rounds, 20000)
	case "actor_ping_pong_2c":
		out = actorPingPong(rounds, 10000)
	case "actor_thread_ring_1c":
		out = actorThreadRing1c(rounds)
	case "actor_counting_4c":
		out = actorCounting4c(rounds)
	case "par_map_bounded_4c":
		out = parMapBounded4c(rounds)
	case "pipeline_linear_4c":
		out = pipelineLinear4c(rounds)
	case "parked_tasks_10k_1c":
		out = parkedTasks10k1c(rounds)
	default:
		os.Exit(2)
	}
	if out.hasLatency {
		fmt.Printf("%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\n", name, cores, out.elapsedNs, out.ops, out.digest, out.p50Ns, out.p99Ns, out.p999Ns)
	} else {
		fmt.Printf("%s\t%d\t%d\t%d\t%d\t-\t-\t-\n", name, cores, out.elapsedNs, out.ops, out.digest)
	}
}
