package helpers

import "os"

// Home is a home folder, on Windows.
func Home() string {
	return os.Getenv("USERPROFILE")
}
