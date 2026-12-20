package main

import (
	"encoding/binary"
	"errors"
	"io"
	"net"
	"os"
	"path/filepath"
	"testing"
	"time"
)

// A process that stops without closing loses nothing it replied with: reopening
// continues from the last fsynced value.
func TestCounterReopensAfterCrash(t *testing.T) {
	path := filepath.Join(t.TempDir(), "counter")
	c, err := createCounter(path)
	if err != nil {
		t.Fatal(err)
	}
	for want := uint64(1); want <= 3; want++ {
		if got, err := c.increment(true); err != nil || got != want {
			t.Fatalf("increment %d = %d, %v", want, got, err)
		}
	}
	// No Close: the crashed process's descriptor is simply abandoned.
	again, err := openCounter(path)
	if err != nil {
		t.Fatal(err)
	}
	defer again.Close()
	if got, err := again.increment(true); err != nil || got != 4 {
		t.Fatalf("increment after reopen = %d, %v, want 4", got, err)
	}
	if _, err := createCounter(path); !errors.Is(err, os.ErrExist) {
		t.Fatalf("a trial reused an existing counter: %v", err)
	}
}

func TestCounterRefusesTornRecord(t *testing.T) {
	for name, record := range map[string][]byte{
		"short":      {1, 0, 0, 0, 0, 0, 0, 0},
		"half write": {2, 0, 0, 0, 0, 0, 0, 0, 0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff},
		"empty":      {},
	} {
		path := filepath.Join(t.TempDir(), "counter")
		if err := os.WriteFile(path, record, 0o600); err != nil {
			t.Fatal(err)
		}
		if c, err := openCounter(path); !errors.Is(err, errTorn) {
			if c != nil {
				c.Close()
			}
			t.Fatalf("%s record reopened: %v", name, err)
		}
	}
}

// gatedFile holds each fsync until the test releases it, and can fail it.
type gatedFile struct {
	record [recordSize]byte
	synced chan struct{}
	fail   error
}

func (f *gatedFile) ReadAt(p []byte, off int64) (int, error) { return copy(p, f.record[off:]), nil }
func (f *gatedFile) WriteAt(p []byte, off int64) (int, error) {
	return copy(f.record[off:], p), nil
}
func (f *gatedFile) Sync() error {
	<-f.synced
	return f.fail
}
func (f *gatedFile) Close() error { return nil }

func serve(t *testing.T, file *gatedFile) string {
	listener, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { listener.Close() })
	go serveStore(listener, &counter{file: file}, 1)
	return listener.Addr().String()
}

// The loopback owner replies only after the record's fsync returns.
func TestStoreRepliesAfterFsync(t *testing.T) {
	zero := encode(0)
	file := &gatedFile{record: zero, synced: make(chan struct{})}
	address := serve(t, file)
	type reply struct {
		value uint64
		err   error
	}
	replies := make(chan reply, 1)
	go func() {
		value, err := storeValue(address)
		replies <- reply{value, err}
	}()
	select {
	case r := <-replies:
		t.Fatalf("replied %d, %v before fsync", r.value, r.err)
	case <-time.After(200 * time.Millisecond):
	}
	close(file.synced)
	if r := <-replies; r.err != nil || r.value != 1 {
		t.Fatalf("store reply = %d, %v, want 1", r.value, r.err)
	}
}

// A failed fsync sends no value, so the client never sees an undurable count.
func TestStoreSendsNothingWhenFsyncFails(t *testing.T) {
	synced := make(chan struct{})
	close(synced)
	file := &gatedFile{record: encode(0), synced: synced, fail: errors.New("EIO")}
	if value, err := storeValue(serve(t, file)); err == nil {
		t.Fatalf("store replied %d after a failed fsync", value)
	}
}

func TestGroupCommitsOnceBeforeAnyReply(t *testing.T) {
	file := &gatedFile{record: encode(0), synced: make(chan struct{})}
	var clients, peers []net.Conn
	for i := 0; i < 64; i++ {
		client, peer := net.Pipe()
		clients = append(clients, client)
		peers = append(peers, peer)
		defer peer.Close()
	}
	done := make(chan error, 1)
	go func() { done <- commitBatch(&counter{file: file}, clients) }()
	select {
	case file.synced <- struct{}{}:
	case <-time.After(time.Second):
		t.Fatal("no group sync before replies")
	}
	if got, err := decode(file.record[:]); err != nil || got != 64 {
		t.Fatalf("sync covered %d, %v", got, err)
	}
	for i, peer := range peers {
		peer.SetReadDeadline(time.Now().Add(time.Second))
		var bytes [8]byte
		if _, err := io.ReadFull(peer, bytes[:]); err != nil || binary.LittleEndian.Uint64(bytes[:]) != uint64(i+1) {
			t.Fatalf("reply %d: %x, %v", i, bytes, err)
		}
	}
	if err := <-done; err != nil {
		t.Fatal(err)
	}
}
