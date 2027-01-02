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

func fibForkJoin4c(rounds uint64) benchOut {
	var digest uint64
	start := time.Now()
	for range rounds {
		got := fibNode(16)
		if got != 987 {
			panic("fib_fork_join_4c mismatch")
		}
		digest += got
	}
	return benchOut{
		ops:       rounds * 1596,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func nqueensSeq(n, row, cols, d1, d2 uint64) uint64 {
	if row == n {
		return 1
	}
	mask := (uint64(1) << n) - 1
	avail := mask &^ (cols | d1 | d2)
	var count uint64
	for avail != 0 {
		bit := avail & (^avail + 1)
		avail ^= bit
		count += nqueensSeq(n, row+1, cols|bit, (d1|bit)<<1, (d2|bit)>>1)
	}
	return count
}

func nqueensPar(n, row, cols, d1, d2 uint64) uint64 {
	if row >= 2 {
		return nqueensSeq(n, row, cols, d1, d2)
	}
	mask := (uint64(1) << n) - 1
	avail := mask &^ (cols | d1 | d2)
	res := make([]uint64, 0, n)
	var bits []uint64
	for avail != 0 {
		bit := avail & (^avail + 1)
		avail ^= bit
		bits = append(bits, bit)
		res = append(res, 0)
	}
	var wg sync.WaitGroup
	for idx, bit := range bits {
		i := idx
		b := bit
		wg.Go(func() {
			res[i] = nqueensPar(n, row+1, cols|b, (d1|b)<<1, (d2|b)>>1)
		})
	}
	wg.Wait()
	var total uint64
	for _, v := range res {
		total += v
	}
	return total
}

func nqueensForkJoin4c(rounds uint64) benchOut {
	var digest uint64
	start := time.Now()
	for range rounds {
		got := nqueensPar(11, 0, 0, 0, 0)
		if got != 2680 {
			panic("nqueens_fork_join_4c mismatch")
		}
		digest += got
	}
	return benchOut{
		ops:       rounds * 2680,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func splitmix64(x uint64) uint64 {
	z := x + 11400714819323198485
	z = (z ^ (z >> 30)) * 13787848793156543929
	z = (z ^ (z >> 27)) * 10723151780598845931
	return z ^ (z >> 31)
}

func utsChildren(seed, depth, maxDepth uint64) uint64 {
	if depth >= maxDepth {
		return 0
	}
	if depth == 0 {
		return 4
	}
	r := splitmix64(seed) & 15
	if r < 6 {
		return 0
	} else if r < 11 {
		return 2
	} else if r < 14 {
		return 3
	}
	return 5
}

func utsSeq(seed, depth, maxDepth uint64) uint64 {
	k := utsChildren(seed, depth, maxDepth)
	var total uint64 = 1
	for i := range k {
		childSeed := splitmix64(seed ^ ((i + 1) * 11400714819323198485))
		total += utsSeq(childSeed, depth+1, maxDepth)
	}
	return total
}

func utsPar(seed, depth, maxDepth uint64) uint64 {
	if depth >= 5 {
		return utsSeq(seed, depth, maxDepth)
	}
	k := utsChildren(seed, depth, maxDepth)
	if k == 0 {
		return 1
	}
	res := make([]uint64, k)
	var wg sync.WaitGroup
	for i := range k {
		idx := i
		childSeed := splitmix64(seed ^ ((i + 1) * 11400714819323198485))
		wg.Go(func() {
			res[idx] = utsPar(childSeed, depth+1, maxDepth)
		})
	}
	wg.Wait()
	var total uint64 = 1
	for _, v := range res {
		total += v
	}
	return total
}

func utsUnevenTree4c(rounds uint64) benchOut {
	var digest uint64
	var nodes uint64
	start := time.Now()
	for r := range rounds {
		got := utsPar(42+r*7, 0, 14)
		nodes += got
		digest = digest*1315423911 + got
	}
	return benchOut{
		ops:       nodes,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

type waveMsg struct {
	fromUp bool
	val    uint64
}

func dagWavefront4c(rounds uint64) benchOut {
	const n = 16
	var digest uint64
	start := time.Now()
	for r := range rounds {
		chans := make([]chan waveMsg, n*n)
		for idx := range n * n {
			chans[idx] = make(chan waveMsg, 2)
		}
		var finalVal uint64
		var wg sync.WaitGroup
		for i := n - 1; i >= 0; i-- {
			for j := n - 1; j >= 0; j-- {
				ii := uint64(i)
				jj := uint64(j)
				inCh := chans[i*n+j]
				var downCh, rightCh chan waveMsg
				if i+1 < n {
					downCh = chans[(i+1)*n+j]
				}
				if j+1 < n {
					rightCh = chans[i*n+(j+1)]
				}
				isFinal := i == n-1 && j == n-1
				seed := r + 1
				wg.Go(func() {
					expected := 0
					if ii > 0 {
						expected++
					}
					if jj > 0 {
						expected++
					}
					upVal := seed
					leftVal := seed ^ 2654435761
					for range expected {
						m := <-inCh
						if m.fromUp {
							upVal = m.val
						} else {
							leftVal = m.val
						}
					}
					val := fnvWork((upVal^(leftVal*3))^(ii*31+jj+1), 128)
					if downCh != nil {
						downCh <- waveMsg{fromUp: true, val: val}
					}
					if rightCh != nil {
						rightCh <- waveMsg{fromUp: false, val: val}
					}
					if isFinal {
						finalVal = val
					}
				})
			}
		}
		wg.Wait()
		digest += finalVal
	}
	return benchOut{
		ops:       rounds * n * n,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func reduceNode(startI, endI, seed uint64) uint64 {
	length := endI - startI
	if length <= 8192 {
		var acc uint64
		for i := startI; i < endI; i++ {
			acc += mix64(seed + i)
		}
		return acc
	}
	mid := startI + length/2
	var left uint64
	var wg sync.WaitGroup
	wg.Go(func() {
		left = reduceNode(startI, mid, seed)
	})
	right := reduceNode(mid, endI, seed)
	wg.Wait()
	return left + right
}

func parReduceTree4c(rounds uint64) benchOut {
	const n uint64 = 1048576
	var digest uint64
	start := time.Now()
	for r := range rounds {
		digest += reduceNode(0, n, r*n)
	}
	return benchOut{
		ops:       rounds * n,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func mergeTwo(a, b []uint64) []uint64 {
	out := make([]uint64, 0, len(a)+len(b))
	i, j := 0, 0
	for i < len(a) && j < len(b) {
		if a[i] <= b[j] {
			out = append(out, a[i])
			i++
		} else {
			out = append(out, b[j])
			j++
		}
	}
	out = append(out, a[i:]...)
	out = append(out, b[j:]...)
	return out
}

func mergesortSeq(xs []uint64) []uint64 {
	n := len(xs)
	if n <= 1 {
		return xs
	}
	mid := n / 2
	left := make([]uint64, mid)
	copy(left, xs[:mid])
	right := make([]uint64, n-mid)
	copy(right, xs[mid:])
	return mergeTwo(mergesortSeq(left), mergesortSeq(right))
}

func mergesortPar(xs []uint64) []uint64 {
	n := len(xs)
	if n <= 4096 {
		return mergesortSeq(xs)
	}
	mid := n / 2
	left := make([]uint64, mid)
	copy(left, xs[:mid])
	right := make([]uint64, n-mid)
	copy(right, xs[mid:])
	var sl []uint64
	var wg sync.WaitGroup
	wg.Go(func() {
		sl = mergesortPar(left)
	})
	sr := mergesortPar(right)
	wg.Wait()
	return mergeTwo(sl, sr)
}

func parMergesort4c(rounds uint64) benchOut {
	const n = 65536
	var digest uint64
	start := time.Now()
	for r := range rounds {
		xs := make([]uint64, n)
		for i := range n {
			xs[i] = mix64(r*n + uint64(i))
		}
		sorted := mergesortPar(xs)
		var prev, h uint64
		for i, v := range sorted {
			if i > 0 && v < prev {
				panic("par_mergesort_4c unsorted")
			}
			prev = v
			h = h*1315423911 + v
		}
		digest += h
	}
	return benchOut{
		ops:       rounds * n,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func parScanPrefix4c(rounds uint64) benchOut {
	const n uint64 = 262144
	const chunks uint64 = 32
	const chunkSize uint64 = n / chunks
	var digest uint64
	start := time.Now()
	for r := range rounds {
		seed := r * n
		sums := make([]uint64, chunks)
		var wg1 sync.WaitGroup
		for ch := range chunks {
			c := ch
			lo := c * chunkSize
			hi := lo + chunkSize
			wg1.Go(func() {
				var s uint64
				for i := lo; i < hi; i++ {
					s += (mix64(seed+i) & 1023) + 1
				}
				sums[c] = s
			})
		}
		wg1.Wait()
		offsets := make([]uint64, chunks)
		var running uint64
		for ch := range chunks {
			offsets[ch] = running
			running += sums[ch]
		}
		out := make([]uint64, chunks)
		var wg2 sync.WaitGroup
		for ch := range chunks {
			c := ch
			lo := c * chunkSize
			hi := lo + chunkSize
			prefix := offsets[c]
			wg2.Go(func() {
				cur := prefix
				var h uint64
				for i := lo; i < hi; i++ {
					cur += (mix64(seed+i) & 1023) + 1
					h += cur ^ i
				}
				out[c] = h
			})
		}
		wg2.Wait()
		for _, v := range out {
			digest += v
		}
	}
	return benchOut{
		ops:       rounds * n,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func spawnPayload64b4c(rounds uint64) benchOut {
	const count uint64 = 2048
	res := make([][8]uint64, count)
	var digest uint64
	start := time.Now()
	for r := range rounds {
		base := r * count
		var wg sync.WaitGroup
		for i := range count {
			idx := i
			v := base + i + 1
			pkt := [8]uint64{v, v + 1, v + 2, v + 3, v + 4, v + 5, v + 6, v + 7}
			wg.Go(func() {
				for j := range uint64(8) {
					pkt[j] = mix64(pkt[j] ^ j)
				}
				res[idx] = pkt
			})
		}
		wg.Wait()
		for _, p := range res {
			digest += p[0] ^ p[7]
		}
	}
	return benchOut{
		ops:       rounds * count,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func spawnPayload4kOwned4c(rounds uint64) benchOut {
	const count uint64 = 1024
	tmpl := make([]byte, 4096)
	for i := range 4096 {
		tmpl[i] = byte((i*37 + 11) & 255)
	}
	res := make([][]byte, count)
	var digest uint64
	start := time.Now()
	for r := range rounds {
		base := r * count
		var wg sync.WaitGroup
		for i := range count {
			idx := i
			tag := base + i
			buf := make([]byte, 4096)
			copy(buf, tmpl)
			wg.Go(func() {
				for k := range uint64(8) {
					pos := k * 512
					buf[pos] = byte((uint64(buf[pos]) ^ (tag + k)) & 255)
				}
				res[idx] = buf
			})
		}
		wg.Wait()
		for _, b := range res {
			var acc uint64
			for k := range 8 {
				acc = acc*131 + uint64(b[k*512])
			}
			digest += acc
		}
	}
	return benchOut{
		ops:       rounds * count,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func spawnPayload4kShared4c(rounds uint64) benchOut {
	const count uint64 = 2048
	sh := make([]byte, 4096)
	for i := range 4096 {
		sh[i] = byte((i*37 + 11) & 255)
	}
	res := make([]uint64, count)
	var digest uint64
	start := time.Now()
	for r := range rounds {
		base := r * count
		var wg sync.WaitGroup
		for i := range count {
			idx := i
			tag := base + i
			wg.Go(func() {
				acc := tag
				for k := range 64 {
					acc = acc*131 + uint64(sh[k*64])
				}
				res[idx] = acc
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

func spawnRemoteBusy4c(rounds uint64) benchOut {
	const count uint64 = 2048
	res := make([]uint64, count)
	var digest uint64
	start := time.Now()
	for r := range rounds {
		var b1, b2 uint64
		var bg sync.WaitGroup
		bg.Go(func() { b1 = fnvWork(r+101, 200000) })
		bg.Go(func() { b2 = fnvWork(r+202, 200000) })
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
		bg.Wait()
		digest += b1
		digest += b2
	}
	return benchOut{
		ops:       rounds * count,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func joinReadyBatch1c(rounds uint64) benchOut {
	const count uint64 = 4096
	res := make([]uint64, count)
	var digest uint64
	start := time.Now()
	for r := range rounds {
		doneCh := make(chan uint64, count)
		base := r * count
		var wg sync.WaitGroup
		for i := range count {
			idx := i
			wg.Go(func() {
				v := mix64(base + idx)
				res[idx] = v
				doneCh <- 1
			})
		}
		for range count {
			<-doneCh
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

func tasksetUnordered4c(rounds uint64) benchOut {
	const count uint64 = 2048
	const width = 32
	var digest uint64
	start := time.Now()
	for r := range rounds {
		base := r * count
		resCh := make(chan uint64, width)
		var nextI, done uint64
		inFlight := 0
		for done < count {
			for nextI < count && inFlight < width {
				idx := nextI
				iters := ((idx & 15) + 1) * 32
				go func() {
					resCh <- fnvWork(base+idx, iters)
				}()
				nextI++
				inFlight++
			}
			digest += <-resCh
			inFlight--
			done++
		}
	}
	return benchOut{
		ops:       rounds * count,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func chainStep(rem, v uint64) uint64 {
	nextV := mix64(v)
	if rem == 0 {
		return nextV
	}
	ch := make(chan uint64, 1)
	go func() {
		ch <- chainStep(rem-1, nextV)
	}()
	return <-ch
}

func spawnChain1c(rounds uint64) benchOut {
	const chains uint64 = 16
	const depth uint64 = 256
	var digest uint64
	start := time.Now()
	for r := range rounds {
		for k := range chains {
			digest += chainStep(depth, r*chains+k+1)
		}
	}
	return benchOut{
		ops:       rounds * chains * depth,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

type rpcReq struct {
	key   uint64
	delta uint64
	reply chan uint64
}

func actorStatefulRPC(rounds uint64) benchOut {
	const clients uint64 = 4
	const perClient uint64 = 2500
	const total uint64 = clients * perClient
	allLat := make([]uint64, 0, rounds*total)
	var digest uint64
	origin := time.Now()
	for r := range rounds {
		srvCh := make(chan rpcReq, 64)
		srvDone := make(chan uint64, 1)
		go func() {
			table := make([]uint64, 256)
			for i := range 256 {
				table[i] = uint64(i + 1)
			}
			var served uint64
			for range total {
				req := <-srvCh
				idx := req.key & 255
				next := mix64(table[idx] ^ req.delta)
				table[idx] = next
				req.reply <- next
				served++
			}
			srvDone <- served
		}()
		accs := make([]uint64, clients)
		lats := make([][]uint64, clients)
		var wg sync.WaitGroup
		for cid := range clients {
			c := cid
			roundBase := r * 1000000
			wg.Go(func() {
				localLat := make([]uint64, 0, perClient)
				var acc uint64
				for i := range perClient {
					rch := make(chan uint64, 1)
					key := c*64 + (i & 63)
					delta := roundBase + c*100000 + i + 1
					t0 := uint64(time.Since(origin).Nanoseconds())
					srvCh <- rpcReq{key: key, delta: delta, reply: rch}
					v := <-rch
					localLat = append(localLat, uint64(time.Since(origin).Nanoseconds())-t0)
					acc += v
				}
				accs[c] = acc
				lats[c] = localLat
			})
		}
		wg.Wait()
		for c := range clients {
			digest += accs[c]
			allLat = append(allLat, lats[c]...)
		}
		if <-srvDone != total {
			panic("actor_stateful_rpc count mismatch")
		}
	}
	elapsedNs := uint64(time.Since(origin).Nanoseconds())
	p50, p99, p999 := percentileStats(allLat)
	return benchOut{
		ops:        rounds * total,
		digest:     digest,
		elapsedNs:  elapsedNs,
		hasLatency: true,
		p50Ns:      p50,
		p99Ns:      p99,
		p999Ns:     p999,
	}
}

type bigMsg struct {
	kind   uint64
	fromID uint64
	tag    uint64
}

func actorAllToAllBig4c(rounds uint64) benchOut {
	const nActors uint64 = 32
	const pings uint64 = 250
	var digest uint64
	start := time.Now()
	for range rounds {
		peers := make([]chan bigMsg, nActors)
		for i := range nActors {
			peers[i] = make(chan bigMsg, 64)
		}
		doneCh := make(chan uint64, nActors)
		res := make([]uint64, nActors)
		var wg sync.WaitGroup
		for i := range nActors {
			id := i
			in := peers[id]
			wg.Go(func() {
				var sent, acc uint64
				finishedSent := false
				if pings > 0 {
					target := (id + 1) % nActors
					peers[target] <- bigMsg{kind: 1, fromID: id, tag: id*1000 + sent}
					sent++
				}
				for {
					m := <-in
					if m.kind == 0 {
						res[id] = acc
						return
					}
					if m.kind == 1 {
						replyVal := mix64(m.tag ^ id)
						peers[m.fromID] <- bigMsg{kind: 2, fromID: id, tag: replyVal}
					} else {
						acc += m.tag
						if sent < pings {
							target := (id + sent*7 + 1) % nActors
							peers[target] <- bigMsg{kind: 1, fromID: id, tag: id*1000 + sent}
							sent++
						} else if !finishedSent {
							finishedSent = true
							doneCh <- id
						}
					}
				}
			})
		}
		for range nActors {
			<-doneCh
		}
		for i := range nActors {
			peers[i] <- bigMsg{kind: 0}
		}
		wg.Wait()
		for _, v := range res {
			digest += v
		}
	}
	return benchOut{
		ops:       rounds * nActors * pings * 2,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func chameneosComplement(c1, c2 uint64) uint64 {
	if c1 == c2 {
		return c1
	}
	return 3 - c1 - c2
}

type meetReply struct {
	seq       uint64
	peerColor uint64
}

type meetReq struct {
	color uint64
	reply chan meetReply
}

func actorChameneos4c(rounds uint64) benchOut {
	const meetings uint64 = 10000
	const nCreatures uint64 = 8
	var digest uint64
	start := time.Now()
	for range rounds {
		bCh := make(chan meetReq, 32)
		bDone := make(chan uint64, 1)
		go func() {
			var seq, stopped uint64
			var waiting *meetReq
			for stopped < nCreatures {
				req := <-bCh
				if seq >= meetings {
					req.reply <- meetReply{seq: 0, peerColor: 0}
					stopped++
				} else if waiting == nil {
					r := req
					waiting = &r
				} else {
					seq++
					first := waiting
					waiting = nil
					first.reply <- meetReply{seq: seq, peerColor: req.color}
					req.reply <- meetReply{seq: seq, peerColor: first.color}
				}
			}
			bDone <- seq
		}()
		res := make([]uint64, nCreatures)
		var wg sync.WaitGroup
		for i := range nCreatures {
			idx := i
			wg.Go(func() {
				color := idx % 3
				var seqSum uint64
				rch := make(chan meetReply, 1)
				for {
					bCh <- meetReq{color: color, reply: rch}
					rep := <-rch
					if rep.seq == 0 {
						res[idx] = seqSum
						return
					}
					color = chameneosComplement(color, rep.peerColor)
					seqSum += rep.seq
				}
			})
		}
		wg.Wait()
		var roundSum uint64
		for _, v := range res {
			roundSum += v
		}
		doneMeetings := <-bDone
		want := meetings * (meetings + 1)
		if doneMeetings != meetings || roundSum != want {
			panic("actor_chameneos_4c mismatch")
		}
		digest += roundSum ^ (doneMeetings << 32)
	}
	return benchOut{
		ops:       rounds * meetings,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func pipelineFanoutFanin4c(rounds uint64) benchOut {
	const workers uint64 = 4
	const perWorker uint64 = 5000
	const total uint64 = workers * perWorker
	var digest uint64
	start := time.Now()
	for r := range rounds {
		collCh := make(chan [8]uint64, 64)
		collDone := make(chan uint64, 1)
		go func() {
			var sum uint64
			for range total {
				pkt := <-collCh
				sum += pkt[0] ^ pkt[7]
			}
			collDone <- sum
		}()
		wChs := make([]chan [8]uint64, workers)
		var wg sync.WaitGroup
		for w := range workers {
			ch := make(chan [8]uint64, 16)
			wChs[w] = ch
			wg.Go(func() {
				for range perWorker {
					pkt := <-ch
					for j := range uint64(8) {
						pkt[j] = fnvWork(pkt[j]^j, 8)
					}
					collCh <- pkt
				}
			})
		}
		base := r * total
		for i := range total {
			v := base + i + 1
			wChs[i&3] <- [8]uint64{v, v * 3, v * 5, v * 7, v * 11, v * 13, v * 17, v * 19}
		}
		wg.Wait()
		digest += <-collDone
	}
	return benchOut{
		ops:       rounds * total,
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func schedHogAndShort(cores int, rounds uint64) benchOut {
	const iters uint64 = 4000
	hogs := uint64(cores - 1)
	const hogIters uint64 = 2500000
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
		hogRes := make([]uint64, hogs)
		var hwg sync.WaitGroup
		for hIdx := range hogs {
			idx := hIdx
			seed := r*31 + idx + 1
			hwg.Go(func() {
				hogRes[idx] = fnvWork(seed, hogIters)
			})
		}
		base := r * iters
		for i := range iters {
			t0 := uint64(time.Since(origin).Nanoseconds())
			ping <- base + i
			reply := <-pong
			lat = append(lat, uint64(time.Since(origin).Nanoseconds())-t0)
			digest += reply
		}
		if <-done != iters {
			panic("sched_hog_and_short count mismatch")
		}
		hwg.Wait()
		for _, v := range hogRes {
			digest += v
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

func schedBlockingBesideAsync4c(rounds uint64) benchOut {
	const asyncCount uint64 = 2048
	const blockJobs uint64 = 32
	const blockIters uint64 = 200000
	res := make([]uint64, asyncCount)
	var digest uint64
	start := time.Now()
	for r := range rounds {
		blockDone := make(chan uint64, 1)
		rseed := r * 1000
		go func() {
			var acc uint64
			for j := range blockJobs {
				acc += fnvWork(rseed+j*17+1, blockIters)
			}
			blockDone <- acc
		}()
		base := r * asyncCount
		var wg sync.WaitGroup
		for i := range asyncCount {
			idx := i
			wg.Go(func() {
				res[idx] = fnvWork(base+idx, 64)
			})
		}
		wg.Wait()
		for _, v := range res {
			digest += v
		}
		digest += <-blockDone
	}
	return benchOut{
		ops:       rounds * (asyncCount + blockJobs),
		digest:    digest,
		elapsedNs: uint64(time.Since(start).Nanoseconds()),
	}
}

func schedUnevenWorkSteal(rounds uint64) benchOut {
	const count uint64 = 2048
	res := make([]uint64, count)
	var digest uint64
	start := time.Now()
	for r := range rounds {
		base := r * count
		var wg sync.WaitGroup
		for i := range count {
			idx := i
			var iters uint64 = 16
			if (idx & 63) == 0 {
				iters = 4096
			} else if (idx & 15) == 0 {
				iters = 512
			}
			wg.Go(func() {
				res[idx] = fnvWork(base+idx, iters)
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

func parkedTasksN1c(count, rounds uint64) benchOut {
	var digest uint64
	start := time.Now()
	want := count * (count + 1) / 2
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
			panic("parked_tasks_n_1c dummy mismatch")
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
		if sum != want || joinedSum != want {
			panic("parked_tasks_n_1c sum mismatch")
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
	{"skynet_100k_1c", 1, 1},
	{"fib_fork_join_1c", 1, 2},
	{"fib_fork_join_4c", 4, 12},
	{"nqueens_fork_join_4c", 4, 60},
	{"uts_uneven_tree_4c", 4, 48},
	{"dag_wavefront_4c", 4, 24},
	{"par_reduce_tree_4c", 4, 64},
	{"par_mergesort_4c", 4, 12},
	{"par_scan_prefix_4c", 4, 80},
	{"spawn_many_batch_2c", 2, 12},
	{"spawn_many_batch_4c", 4, 12},
	{"spawn_many_batch_8c", 8, 12},
	{"spawn_payload_64b_4c", 4, 12},
	{"spawn_payload_4k_owned_4c", 4, 10},
	{"spawn_payload_4k_shared_4c", 4, 12},
	{"spawn_remote_busy_4c", 4, 10},
	{"spawn_chain_1c", 1, 12},
	{"join_ready_batch_1c", 1, 10},
	{"taskset_unordered_4c", 4, 12},
	{"actor_ping_pong_1c", 1, 10},
	{"actor_ping_pong_2c", 2, 4},
	{"actor_thread_ring_1c", 1, 8},
	{"actor_counting_4c", 4, 12},
	{"actor_stateful_rpc_1c", 1, 8},
	{"actor_stateful_rpc_4c", 4, 8},
	{"actor_all_to_all_big_4c", 4, 12},
	{"actor_chameneos_4c", 4, 6},
	{"par_map_bounded_4c", 4, 10},
	{"pipeline_linear_4c", 4, 10},
	{"pipeline_fanout_fanin_4c", 4, 10},
	{"sched_hog_and_short_2c", 2, 6},
	{"sched_hog_and_short_4c", 4, 6},
	{"sched_blocking_beside_async_4c", 4, 8},
	{"sched_uneven_work_steal_4c", 4, 12},
	{"sched_uneven_work_steal_8c", 8, 12},
	{"parked_tasks_10k_1c", 1, 1},
	{"parked_tasks_100k_1c", 1, 1},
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
	case "fib_fork_join_4c":
		out = fibForkJoin4c(rounds)
	case "nqueens_fork_join_4c":
		out = nqueensForkJoin4c(rounds)
	case "uts_uneven_tree_4c":
		out = utsUnevenTree4c(rounds)
	case "dag_wavefront_4c":
		out = dagWavefront4c(rounds)
	case "par_reduce_tree_4c":
		out = parReduceTree4c(rounds)
	case "par_mergesort_4c":
		out = parMergesort4c(rounds)
	case "par_scan_prefix_4c":
		out = parScanPrefix4c(rounds)
	case "spawn_many_batch_2c", "spawn_many_batch_4c", "spawn_many_batch_8c":
		out = spawnManyBatch4c(rounds)
	case "spawn_payload_64b_4c":
		out = spawnPayload64b4c(rounds)
	case "spawn_payload_4k_owned_4c":
		out = spawnPayload4kOwned4c(rounds)
	case "spawn_payload_4k_shared_4c":
		out = spawnPayload4kShared4c(rounds)
	case "spawn_remote_busy_4c":
		out = spawnRemoteBusy4c(rounds)
	case "spawn_chain_1c":
		out = spawnChain1c(rounds)
	case "join_ready_batch_1c":
		out = joinReadyBatch1c(rounds)
	case "taskset_unordered_4c":
		out = tasksetUnordered4c(rounds)
	case "actor_ping_pong_1c":
		out = actorPingPong(rounds, 20000)
	case "actor_ping_pong_2c":
		out = actorPingPong(rounds, 10000)
	case "actor_thread_ring_1c":
		out = actorThreadRing1c(rounds)
	case "actor_counting_4c":
		out = actorCounting4c(rounds)
	case "actor_stateful_rpc_1c", "actor_stateful_rpc_4c":
		out = actorStatefulRPC(rounds)
	case "actor_all_to_all_big_4c":
		out = actorAllToAllBig4c(rounds)
	case "actor_chameneos_4c":
		out = actorChameneos4c(rounds)
	case "par_map_bounded_4c":
		out = parMapBounded4c(rounds)
	case "pipeline_linear_4c":
		out = pipelineLinear4c(rounds)
	case "pipeline_fanout_fanin_4c":
		out = pipelineFanoutFanin4c(rounds)
	case "sched_hog_and_short_2c":
		out = schedHogAndShort(2, rounds)
	case "sched_hog_and_short_4c":
		out = schedHogAndShort(4, rounds)
	case "sched_blocking_beside_async_4c":
		out = schedBlockingBesideAsync4c(rounds)
	case "sched_uneven_work_steal_4c", "sched_uneven_work_steal_8c":
		out = schedUnevenWorkSteal(rounds)
	case "parked_tasks_10k_1c":
		out = parkedTasks10k1c(rounds)
	case "parked_tasks_100k_1c":
		out = parkedTasksN1c(100000, rounds)
	case "parked_tasks_1m_1c":
		out = parkedTasksN1c(1000000, rounds)
	default:
		os.Exit(2)
	}
	if out.hasLatency {
		fmt.Printf("%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\n", name, cores, out.elapsedNs, out.ops, out.digest, out.p50Ns, out.p99Ns, out.p999Ns)
	} else {
		fmt.Printf("%s\t%d\t%d\t%d\t%d\t-\t-\t-\n", name, cores, out.elapsedNs, out.ops, out.digest)
	}
}
