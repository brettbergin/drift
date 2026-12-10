package store

import "os"

func readAll(name string) ([]byte, error) {
	return os.ReadFile(name)
}
