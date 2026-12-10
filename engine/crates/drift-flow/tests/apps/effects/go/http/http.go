// Package http is the folder's own, named as net/http is.
package http

import (
	"io"
	nethttp "net/http"
)

// Get is the folder's one way to ask for a page.
func Get(url string) string {
	answer, err := nethttp.Get(url) // => net.http:net/http:Get
	if err != nil {
		return ""
	}
	defer answer.Body.Close()
	text, _ := io.ReadAll(answer.Body)
	return string(text)
}
