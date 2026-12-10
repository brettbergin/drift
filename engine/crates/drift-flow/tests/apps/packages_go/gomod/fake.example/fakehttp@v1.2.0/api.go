package fakehttp

import "net/http"

// Get sends a GET with a client of its own.
func Get(url string) (*http.Response, error) {
	return New().Get(url)
}
