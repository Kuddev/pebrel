package storage

import (
	"encoding/json"
	"os"
	"path/filepath"

	"queuekeeper/internal/runner"
)

type Journal struct {
	path string
	file *os.File
	size int64
}

func OpenJournal(dir string) (*Journal, error) {
	if err := os.MkdirAll(dir, 0700); err != nil {
		return nil, err
	}
	j := &Journal{path: filepath.Join(dir, "events.jsonl")}
	return j, j.open()
}

func (j *Journal) open() error {
	f, err := os.OpenFile(j.path, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0600)
	if err != nil {
		return err
	}
	info, err := f.Stat()
	if err != nil {
		f.Close()
		return err
	}
	j.file, j.size = f, info.Size()
	return nil
}

// 只记录状态变化，固定保留两份各约 1 MiB 的日志，不随每秒请求数无限增长。
func (j *Journal) Write(event runner.Event) error {
	if j.size >= 1<<20 {
		if err := j.file.Close(); err != nil {
			return err
		}
		previous := j.path + ".1"
		if err := os.Remove(previous); err != nil && !os.IsNotExist(err) {
			return err
		}
		if err := os.Rename(j.path, previous); err != nil {
			return err
		}
		if err := j.open(); err != nil {
			return err
		}
	}
	b, err := json.Marshal(event)
	if err != nil {
		return err
	}
	n, err := j.file.Write(append(b, '\n'))
	j.size += int64(n)
	return err
}

func (j *Journal) Close() error { return j.file.Close() }
