package fakehttp

import (
	"net/http"
	"os"
)

// Client sends requests.
type Client struct {
	inner *http.Client
	base  string
}

// New makes a client.
func New() *Client {
	return &Client{inner: &http.Client{}, base: os.Getenv("BASE")}
}

// Get sends a GET.
func (c *Client) Get(url string) (*http.Response, error) {
	req, _ := http.NewRequest("GET", c.base+url, nil)
	return c.send(req)
}

func (c *Client) send(req *http.Request) (*http.Response, error) {
	return c.inner.Do(req)
}
