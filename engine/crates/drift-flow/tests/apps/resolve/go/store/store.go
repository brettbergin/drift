package store

import "os"

// Name is a type, and no function.
type Name string

// Disk is a store on a disk.
type Disk struct{}

func Load(path string) ([]byte, error) {
	return os.ReadFile(path)
}

// Save is a method: `store.Save` is not it.
func (d *Disk) Save(path string, data []byte) error {
	return os.WriteFile(path, data, 0o600)
}

func Settings() ([]byte, error) {
	return Load("settings.json")
}
