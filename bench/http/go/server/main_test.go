package main

import (
	"os"
	"strconv"
	"testing"
)

// Make the test allocations escape to the heap.
var keptAllocations [32]*[16]byte

func TestPublishAllocations(t *testing.T) {
	file, err := os.CreateTemp(t.TempDir(), "allocations")
	if err != nil {
		t.Fatal(err)
	}
	defer file.Close()

	sample := func() uint64 {
		publishAllocations(file)
		var data [20]byte
		if _, err := file.ReadAt(data[:], 0); err != nil {
			t.Fatal(err)
		}
		count, err := strconv.ParseUint(string(data[:]), 10, 64)
		if err != nil || count == 0 {
			t.Fatalf("invalid Go allocation count %q (%v)", data, err)
		}
		return count
	}

	before := sample()
	defer clear(keptAllocations[:])
	for i := range keptAllocations {
		keptAllocations[i] = new([16]byte)
		keptAllocations[i][0] = byte(i)
	}
	after := sample()
	// The test process can also allocate in background runtime goroutines.
	if after < before || after-before < uint64(len(keptAllocations)) {
		t.Fatalf("Go allocations went from %d to %d after 32 new objects", before, after)
	}
}
