package main

import (
	"errors"
	"os"

	"example.com/shop/store"
	"github.com/acme/kit"
	"github.com/else/where"
)

// A package of the folder, by its path under the module.
func start() ([]byte, error) {
	return store.Load("start.txt")
}

// The same name in another file of this package.
func again() ([]byte, error) {
	return helper("again.txt")
}

// The standard library's errors, not the folder's errors package.
func fail() error {
	return errors.New("no")
}

// A method of a value: by its name only.
func save(disk *store.Disk) error {
	return disk.Save("a", nil)
}

// A package the folder keeps under vendor.
func vendored() error {
	return kit.Wipe("x")
}

// A package that is nowhere in the folder: its Load is not store's.
func elsewhere() {
	where.Load("x")
}

// What the function is handed under a package's name is a value.
func shadowed(store *os.File) {
	store.Load("x")
}

// A type of the package written as a call is no function of it.
func converted(name string) store.Name {
	return store.Name(name)
}

// A type of the package in what a function hands back hides nothing.
func typed() (store.Name, error) {
	_, err := store.Load("x")
	return "", err
}
