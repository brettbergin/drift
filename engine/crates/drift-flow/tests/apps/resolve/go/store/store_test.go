package store

import "os"

func fixture() error {
	return os.Remove("fixture")
}

// A test calls what its package has, and what the tests add.
func check() error {
	if _, err := readAll("x"); err != nil {
		return err
	}
	return fixture()
}
