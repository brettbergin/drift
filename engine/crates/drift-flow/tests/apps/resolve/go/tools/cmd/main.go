package main

import (
	"example.com/shop/store"
	"example.com/tools/disk"
)

// A package of this module, by this module's own go.mod.
func wipe() error {
	return disk.Wipe("x")
}

// A package of the other module of the folder.
func load() ([]byte, error) {
	return store.Load("x")
}
