package main

import (
	"encoding/json"
	"fmt"
	"io"
	"os"
	"strconv"
	"sync"
	"time"
)

const capacity = 4

type message struct{ id, sent uint64 }
type result struct {
	Latency   []uint64 `json:"latency_ns"`
	Messages  int      `json:"messages"`
	Digest    uint64   `json:"digest"`
	Elapsed   int64    `json:"total_ns"`
	Completed uint64   `json:"completed"`
	Settled   uint64   `json:"settled"`
	Cancelled uint64   `json:"cancelled"`
	Dropped   uint64   `json:"dropped"`
	sum       uint64
}

func now(origin time.Time) uint64 { return uint64(time.Since(origin).Nanoseconds()) }

func fanout(p, n int) result {
	origin := time.Now()
	r := result{Latency: make([]uint64, 0, p*n)}
	q := make(chan message, capacity)
	ready := make(chan uint64, p)
	seen := make([]int, p)
	var jobs sync.WaitGroup
	for x := range p {
		jobs.Go(func() {
			ready <- uint64(x * n)
			for seq := 1; seq <= n; seq++ {
				q <- message{uint64(x*n + seq), now(origin)}
			}
		})
	}
	for range p {
		<-ready
	}
	for range p * n {
		m := <-q
		r.Latency = append(r.Latency, now(origin)-m.sent)
		x := (int(m.id) - 1) / n
		seen[x]++
		if seen[x] > n || x*n+seen[x] != int(m.id) {
			panic("producer out of sequence")
		}
		r.sum += m.id
	}
	jobs.Wait()
	r.Completed = uint64(p)
	return r
}

func cancel(p, n int) result {
	origin := time.Now()
	r := result{Latency: make([]uint64, 0, capacity*p*n)}
	for wave := range n {
		ready := make(chan uint64, 3*p)
		stop := make(chan struct{})
		queues := make([]chan message, p)
		var jobs sync.WaitGroup
		for x := range p {
			q := make(chan message, capacity)
			queues[x] = q
			base := (wave*p + x) * (capacity + 1)
			jobs.Go(func() {
				defer close(q)
				for seq := 1; seq <= capacity; seq++ {
					q <- message{uint64(base + seq), now(origin)}
				}
				pending := message{uint64(base + capacity + 1), now(origin)}
				ready <- pending.id
				select {
				case q <- pending:
					panic("send completed on full queue")
				case <-stop:
				}
			})
			jobs.Go(func() {
				empty := make(chan message, capacity)
				ready <- 0
				select {
				case <-empty:
					panic("receive completed on empty queue")
				case <-stop:
				}
			})
			jobs.Go(func() {
				timer := time.NewTimer(time.Minute)
				ready <- 0
				select {
				case <-timer.C:
					panic("long timer fired")
				case <-stop:
					timer.Stop()
				}
			})
		}
		offers := 0
		for range 3 * p {
			if <-ready != 0 {
				offers += capacity + 1
			}
		}
		close(stop)
		jobs.Wait()
		r.Cancelled += uint64(3 * p)
		before := len(r.Latency)
		for x := p - 1; x >= 0; x-- {
			q := queues[x]
			base := (wave*p + x) * (capacity + 1)
			for seq := 1; seq <= capacity; seq++ {
				m := <-q
				r.Latency = append(r.Latency, now(origin)-m.sent)
				if m.id != uint64(base+seq) {
					panic("wrong drain sequence")
				}
				r.sum += m.id
			}
			if _, open := <-q; open {
				panic("queue not drained")
			}
		}
		r.Dropped += uint64(offers - (len(r.Latency) - before))
	}
	return r
}

func timerProducer(base int, started chan<- chan time.Time) result {
	const count = 8
	r := result{Latency: make([]uint64, 0, 4)}
	ready := make(chan uint64, count)
	stop := make(chan struct{})
	type wake struct{ id, late uint64 }
	outcomes := make([]wake, count)
	var jobs sync.WaitGroup
	gate := make(chan time.Time, 1)
	started <- gate
	deadline := <-gate
	for i := range count {
		jobs.Go(func() {
			timer := time.NewTimer(time.Until(deadline))
			ready <- 0
			if i%2 == 0 {
				select {
				case <-stop:
					timer.Stop()
					return
				case <-timer.C:
					// The timer won the race with cancellation.
				}
			} else {
				<-timer.C
			}
			late := time.Since(deadline)
			if late < 0 {
				panic("early timer")
			}
			outcomes[i] = wake{uint64(base + i + 1), uint64(late)}
		})
	}
	for range count {
		<-ready
	}
	close(stop)
	jobs.Wait()
	for i := count - 1; i >= 0; i-- {
		w := outcomes[i]
		id := uint64(base + i + 1)
		if w.id == 0 && i%2 == 0 {
			r.Cancelled++
			r.sum += id
			continue
		}
		if w.id != id {
			panic("wrong timer")
		}
		if i%2 == 1 {
			r.Latency = append(r.Latency, w.late)
		}
		r.sum += w.id
		r.Completed++
	}
	return r
}

func timers(p, n int) result {
	r := result{Latency: make([]uint64, 0, 4*p*n)}
	for wave := range n {
		started := make(chan chan time.Time, p)
		gates := make([]chan time.Time, p)
		batches := make([]result, p)
		var jobs sync.WaitGroup
		for x := range p {
			jobs.Go(func() { batches[x] = timerProducer(8*(wave*p+x), started) })
		}
		for i := range p {
			gates[i] = <-started
		}
		deadline := time.Now().Add(10 * time.Millisecond)
		for _, gate := range gates {
			gate <- deadline
		}
		jobs.Wait()
		for _, b := range batches {
			r.Latency = append(r.Latency, b.Latency...)
			r.sum += b.sum
			r.Cancelled += b.Cancelled
			r.Completed += b.Completed + 1
		}
	}
	if r.Cancelled == 0 {
		panic("no timer cancelled")
	}
	return r
}

type request struct {
	value uint64
	reply chan uint64
}

func reply(p, n int) result {
	origin := time.Now()
	r := result{Latency: make([]uint64, 0, p*n)}
	var hops, clients sync.WaitGroup
	var first chan request
	for range 3 {
		q := make(chan request, capacity)
		next := first
		hops.Go(func() {
			for range p * n {
				req := <-q
				req.value++
				if next != nil {
					next <- req
				} else {
					req.reply <- req.value
				}
			}
		})
		first = q
	}
	type batch struct {
		sum uint64
		lat []uint64
	}
	results := make([]batch, p)
	for x := range p {
		clients.Go(func() {
			answers := make(chan uint64, 1)
			lat := make([]uint64, 0, n)
			var sum uint64
			for seq := 1; seq <= n; seq++ {
				id := uint64(x*n + seq)
				start := now(origin)
				first <- request{id, answers}
				answer := <-answers
				lat = append(lat, now(origin)-start)
				if answer != id+3 {
					panic("wrong reply")
				}
				sum += answer
			}
			results[x] = batch{sum, lat}
		})
	}
	clients.Wait()
	for _, b := range results {
		r.Latency = append(r.Latency, b.lat...)
		r.sum += b.sum
		r.Completed++
	}
	hops.Wait()
	r.Completed += 3
	return r
}

func run(mode string, p, n int) result {
	var r result
	switch mode {
	case "fanout":
		r = fanout(p, n)
	case "cancel":
		r = cancel(p, n)
	case "timers":
		r = timers(p, n)
	case "reply":
		r = reply(p, n)
	default:
		panic("unknown family")
	}
	r.Messages = len(r.Latency)
	r.Settled = r.Completed + r.Cancelled
	r.Digest = r.sum + 1000003*r.Settled + 1000037*r.Dropped
	return r
}

func check(err error) {
	if err != nil {
		panic(err)
	}
}
func perf(cmd string) {
	ctl, err := os.OpenFile("perf.ctl", os.O_WRONLY, 0)
	check(err)
	_, err = ctl.WriteString(cmd)
	check(err)
	check(ctl.Close())
	ack, err := os.Open("perf.ack")
	check(err)
	var buf [5]byte
	_, err = io.ReadFull(ack, buf[:])
	check(err)
	check(ack.Close())
	if string(buf[:]) != "ack\n\x00" {
		panic("missing perf acknowledgement")
	}
}
func main() {
	out := json.NewEncoder(os.Stdout)
	mode := os.Args[1]
	if mode == "smoke" {
		values := make(map[string]uint64)
		for _, family := range []string{"fanout", "cancel", "timers", "reply"} {
			n := 16
			if family == "cancel" || family == "timers" {
				n = 1
			}
			for _, p := range []int{1, 4, 16, 64} {
				values[fmt.Sprintf("%s-p%d", family, p)] = run(family, p, n).Digest
			}
		}
		check(out.Encode(values))
		return
	}
	p, err := strconv.Atoi(os.Args[2])
	check(err)
	n, err := strconv.Atoi(os.Args[3])
	check(err)
	window := len(os.Args) > 4 && os.Args[4] == "--perf"
	if window {
		perf("enable\n")
	}
	start := time.Now()
	r := run(mode, p, n)
	r.Elapsed = time.Since(start).Nanoseconds()
	if window {
		perf("disable\n")
	}
	check(out.Encode(r))
}
