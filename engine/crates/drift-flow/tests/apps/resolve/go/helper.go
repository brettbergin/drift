package main

import "os"

func helper(path string) ([]byte, error) {
	return os.ReadFile(path)
}
