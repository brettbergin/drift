package main

import (
	"io"
	"os"
	"path/filepath"
)

func exportReport(name string) []byte {
	file, err := os.Open(filepath.Join("reports", name))
	if err != nil {
		return nil
	}
	defer file.Close()
	data, _ := io.ReadAll(file)
	return data
}
