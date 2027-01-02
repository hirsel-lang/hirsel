package main

import (
	"sync"
	"time"
)

func poolSemaphore(n uint64) benchResult {
	p := make(chan struct{}, 4)
	start := time.Now()
	for range n {
		p <- struct{}{}
		<-p
	}
	elapsed := uint64(time.Since(start))
	if len(p) != 0 {
		panic("lost permit")
	}
	return benchResult{elapsedNs: elapsed, ops: n, digest: n}
}

func poolMutex(n uint64) benchResult {
	var m sync.Mutex
	var value uint64
	start := time.Now()
	for range n {
		m.Lock()
		value++
		m.Unlock()
	}
	return benchResult{elapsedNs: uint64(time.Since(start)), ops: n, digest: value}
}

func poolResource(n uint64) benchResult {
	p := make(chan uint64, 8)
	for i := range uint64(8) {
		p <- i
	}
	var digest uint64
	start := time.Now()
	for range n {
		x := <-p
		x++
		digest += x
		p <- x
	}
	return benchResult{elapsedNs: uint64(time.Since(start)), ops: n, digest: digest}
}

func poolWorkQueue(n uint64) benchResult {
	p := make(chan uint64, 8)
	var digest uint64
	start := time.Now()
	for i := range n {
		p <- i
		digest += <-p
	}
	return benchResult{elapsedNs: uint64(time.Since(start)), ops: n, digest: digest}
}

func poolWaitGroup(n uint64) benchResult {
	var group sync.WaitGroup
	start := time.Now()
	for range n {
		group.Add(1)
		group.Done()
		group.Wait()
	}
	return benchResult{elapsedNs: uint64(time.Since(start)), ops: n, digest: n}
}
