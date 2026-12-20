package main

import (
	"encoding/binary"
	"encoding/json"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"os"
	"runtime"
	"strconv"
	"time"

	"hirsel-http-bench/payload"
)

type message struct {
	Message string `json:"message"`
}

func serveStore(listener net.Listener, c *counter, limit int) error {
	pending := make(chan net.Conn, 64)
	done := make(chan struct{})
	go func() {
		defer close(done)
		for first := range pending {
			batch := []net.Conn{first}
		drain:
			for len(batch) < limit {
				select {
				case conn, ok := <-pending:
					if !ok {
						break drain
					}
					batch = append(batch, conn)
				default:
					break drain
				}
			}
			if err := commitBatch(c, batch); err != nil {
				log.Println(err)
			}
		}
	}()
	defer func() { close(pending); <-done }()
	for {
		client, err := listener.Accept()
		if err != nil {
			return err
		}
		var hello [1]byte
		client.SetReadDeadline(time.Now().Add(5 * time.Second))
		if _, err := io.ReadFull(client, hello[:]); err != nil || hello[0] != 0xa3 {
			log.Printf("skipped unexpected loopback connection from %s", client.RemoteAddr())
			client.Close()
			continue
		}
		pending <- client
	}
}

func commitBatch(c *counter, batch []net.Conn) error {
	defer func() {
		for _, conn := range batch {
			conn.Close()
		}
	}()
	values := make([]uint64, len(batch))
	for i := range batch {
		value, err := c.increment(i == len(batch)-1)
		if err != nil {
			return err
		}
		values[i] = value
	}
	for i, client := range batch {
		var reply [8]byte
		binary.LittleEndian.PutUint64(reply[:], values[i])
		client.SetWriteDeadline(time.Now().Add(5 * time.Second))
		client.Write(reply[:])
	}
	return nil
}

func storeValue(address string) (uint64, error) {
	deadline := time.Now().Add(5 * time.Second)
	conn, err := net.DialTimeout("tcp4", address, time.Until(deadline))
	if err != nil {
		return 0, err
	}
	defer conn.Close()
	if err := conn.SetWriteDeadline(deadline); err != nil {
		return 0, err
	}
	if _, err := conn.Write([]byte{0xa3}); err != nil {
		return 0, err
	}
	if err := conn.SetReadDeadline(deadline); err != nil {
		return 0, err
	}
	var reply [8]byte
	_, err = io.ReadFull(conn, reply[:])
	return binary.LittleEndian.Uint64(reply[:]), err
}

func publishAllocations(file *os.File) {
	var stats runtime.MemStats
	runtime.ReadMemStats(&stats)
	var digits [20]byte
	value := strconv.AppendUint(digits[:0], stats.Mallocs, 10)
	var buf [20]byte
	for i := range buf {
		buf[i] = '0'
	}
	copy(buf[len(buf)-len(value):], value)
	if _, err := file.WriteAt(buf[:], 0); err != nil {
		log.Fatal(err)
	}
}

func observeAllocations(file *os.File) {
	ticker := time.NewTicker(time.Second)
	defer ticker.Stop()
	for range ticker.C {
		publishAllocations(file)
	}
}

func main() {
	runtime.GOMAXPROCS(1)
	if len(os.Args) < 2 {
		log.Fatal("expected a fresh counter path")
	}
	bulkMode := false
	route, limit := "/store/fsync-per-tx", 1
	for _, flag := range os.Args[2:] {
		switch flag {
		case "--bulk":
			bulkMode = true
		case "--group-commit":
			route, limit = "/store/group-commit", 64
		default:
			log.Fatalf("unknown flag %q", flag)
		}
	}
	store, err := createCounter(os.Args[1])
	if err != nil {
		log.Fatal(err)
	}
	defer store.Close()
	place, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		log.Fatal(err)
	}
	defer place.Close()
	go func() { log.Fatal(serveStore(place, store, limit)) }()
	placeAddress := place.Addr().String()
	mux := http.NewServeMux()
	mux.HandleFunc("GET /plaintext", func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", "text/plain")
		io.WriteString(w, "Hello, world")
	})
	mux.HandleFunc("GET /json", func(w http.ResponseWriter, _ *http.Request) {
		body, err := json.Marshal(message{Message: "Hello, world"})
		if err != nil {
			http.Error(w, err.Error(), http.StatusInternalServerError)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		w.Write(body)
	})
	if bulkMode {
		bulk := payload.Bytes()
		bulkLength := strconv.Itoa(len(bulk))
		mux.HandleFunc("GET /bulk", func(w http.ResponseWriter, _ *http.Request) {
			w.Header().Set("Content-Type", "application/octet-stream")
			// Without a declared length, net/http would chunk a body this large.
			w.Header().Set("Content-Length", bulkLength)
			w.Write(bulk)
		})
	}
	mux.HandleFunc("GET "+route, func(w http.ResponseWriter, _ *http.Request) {
		value, err := storeValue(placeAddress)
		if err != nil {
			log.Println(err)
			http.Error(w, "store operation failed", http.StatusServiceUnavailable)
			return
		}
		w.Header().Set("Content-Type", "text/plain")
		fmt.Fprint(w, value)
	})
	if path := os.Getenv("HTTP_BENCH_GO_ALLOC"); path != "" {
		file, err := os.Create(path)
		if err != nil {
			log.Fatal(err)
		}
		defer file.Close()
		publishAllocations(file)
		go observeAllocations(file)
	}
	listener, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		log.Fatal(err)
	}
	fmt.Println("LISTEN", listener.Addr())
	server := http.Server{Handler: mux, ReadHeaderTimeout: 10 * time.Second}
	log.Fatal(server.Serve(listener))
}
