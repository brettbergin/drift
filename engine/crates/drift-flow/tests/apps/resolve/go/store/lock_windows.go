//go:build windows

package store

import "os"

func lock(path string) error {
	return os.WriteFile(path, nil, 0o600)
}
