package store

import "os"

func Load(path string) error {
	return os.Remove(path)
}
