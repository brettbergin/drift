// Written before the assertions: each a second way, accepted as debt.
package legacy

import (
	"crypto/aes"
	"crypto/rand"
	"crypto/sha256"
	"net/http"
	"os/exec"
)

func Seal(key []byte) {
	aes.NewCipher(key)
}

func Digest(data []byte) {
	sha256.Sum256(data)
}

func Nonce(into []byte) {
	rand.Read(into)
}

func Fetch(url string) {
	http.Get(url)
}

func Run(command string) {
	exec.Command(command)
}
