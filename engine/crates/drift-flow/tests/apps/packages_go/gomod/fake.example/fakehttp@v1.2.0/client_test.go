package fakehttp

import "os/exec"

// Debug would run a program, if a test were read.
func (c *Client) Debug() error {
	return exec.Command("debugger").Run()
}
