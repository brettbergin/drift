//go:build js && wasm

package helpers

import "os/exec"

// Home is a home folder, in a browser.
func Home() string {
	out, _ := exec.Command("whoami").Output()
	return string(out)
}
