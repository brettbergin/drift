package errors

import "os"

// New keeps a note of the error in a file.
func New(text string) error {
	return os.WriteFile("errors.log", []byte(text), 0o600)
}
