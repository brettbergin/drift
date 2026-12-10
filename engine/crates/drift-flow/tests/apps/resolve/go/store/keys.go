package store

// A function of this package, in another of its files.
func Keys() ([]byte, error) {
	return readAll("keys")
}

// One written twice, for two systems: which is built is not said here.
func Lock() error {
	return lock("keys.lock")
}

