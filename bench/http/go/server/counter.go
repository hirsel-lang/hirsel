package main

import (
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
)

// recordSize is one counter record: the value and its complement, little-endian.
// A record whose halves disagree was torn or overwritten and is refused on reopen.
const recordSize = 16

// errTorn reports a counter record that is short or whose check word disagrees.
var errTorn = errors.New("counter record is torn")

// counterFile is the part of *os.File the counter uses, so a test can order or
// fail the fsync.
type counterFile interface {
	io.ReaderAt
	io.WriterAt
	Sync() error
	Close() error
}

// Only the counter owner reads and updates this file.
type counter struct {
	file counterFile
}

func encode(value uint64) [recordSize]byte {
	var record [recordSize]byte
	binary.LittleEndian.PutUint64(record[:8], value)
	binary.LittleEndian.PutUint64(record[8:], ^value)
	return record
}

func decode(record []byte) (uint64, error) {
	if len(record) != recordSize {
		return 0, errTorn
	}
	value := binary.LittleEndian.Uint64(record[:8])
	if binary.LittleEndian.Uint64(record[8:]) != ^value {
		return 0, errTorn
	}
	return value, nil
}

// createCounter makes a fresh counter at path holding 0. An existing path is
// refused, as a trial always starts from a new file. The record and its directory
// entry are both durable on return.
func createCounter(path string) (*counter, error) {
	file, err := os.OpenFile(path, os.O_RDWR|os.O_CREATE|os.O_EXCL, 0o600)
	if err != nil {
		return nil, err
	}
	c := &counter{file: file}
	if err := c.store(0, true); err != nil {
		file.Close()
		return nil, err
	}
	dir, err := os.Open(filepath.Dir(path))
	if err != nil {
		file.Close()
		return nil, err
	}
	defer dir.Close()
	if err := dir.Sync(); err != nil {
		file.Close()
		return nil, err
	}
	return c, nil
}

// openCounter reopens a counter after a crash or a clean stop and refuses a torn record.
func openCounter(path string) (*counter, error) {
	file, err := os.OpenFile(path, os.O_RDWR, 0)
	if err != nil {
		return nil, err
	}
	c := &counter{file: file}
	if _, err := c.load(); err != nil {
		file.Close()
		return nil, fmt.Errorf("%s: %w", path, err)
	}
	return c, nil
}

func (c *counter) load() (uint64, error) {
	var record [recordSize]byte
	n, err := c.file.ReadAt(record[:], 0)
	if n == recordSize {
		return decode(record[:])
	}
	if err == nil || err == io.EOF {
		return 0, errTorn
	}
	return 0, err
}

func (c *counter) store(value uint64, sync bool) error {
	record := encode(value)
	if _, err := c.file.WriteAt(record[:], 0); err != nil {
		return err
	}
	if sync {
		return c.file.Sync()
	}
	return nil
}

// The last write syncs the entire group before any value can be sent.
func (c *counter) increment(last bool) (uint64, error) {
	value, err := c.load()
	if err != nil {
		return 0, err
	}
	if err := c.store(value+1, last); err != nil {
		return 0, err
	}
	return value + 1, nil
}

func (c *counter) Close() error {
	return c.file.Close()
}
