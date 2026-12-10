package local

import "os"

// Read reads a file.
func Read() ([]byte, error) {
	return os.ReadFile("data")
}
