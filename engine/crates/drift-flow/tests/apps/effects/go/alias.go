// Packages under other names: an alias, and a dot import that puts a
// package's names in the file bare.
package main

import (
	crand "crypto/rand"
	"crypto/sha256"
	"io"
	mrand "math/rand"
	stdhttp "net/http"
	. "os"
)

func roll() int {
	return mrand.Intn(6) + 1 // => random:math/rand:Intn
}

func key() ([]byte, error) {
	made := make([]byte, 32)
	if _, err := crand.Read(made); err != nil { // => random.secure:crypto/rand:Read
		return nil, err
	}
	_, err := io.ReadFull(crand.Reader, made) // => random.secure:crypto/rand:Reader
	return made, err
}

func sum(path string) ([32]byte, error) {
	text, err := ReadFile(path) // => fs.read:os:ReadFile
	if err != nil {
		return [32]byte{}, err
	}
	return sha256.Sum256(text), nil // => crypto.digest:crypto/sha256:Sum256
}

func home() string {
	if dir := Getenv("HOME"); dir != "" { // => env:os:Getenv
		return dir
	}
	Stdout.WriteString("no home\n") // => stream:os:Stdout
	return "."
}

func head(url string) error {
	_, err := stdhttp.Head(url) // => net.http:net/http:Head
	return err
}

func keep(path string, text []byte) error {
	return WriteFile(path, text, 0o600) // => fs.write:os:WriteFile
}
