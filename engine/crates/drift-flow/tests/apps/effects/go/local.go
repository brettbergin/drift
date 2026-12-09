// The folder's own package, named as a standard one is, and names
// this package makes itself.
package main

import (
	"example.com/effects/http"
)

type store struct{ dir string }

func (s *store) Open(name string) string {
	return s.dir + "/" + name
}

func (s *store) Get(url string) string {
	return http.Get(url) // not: http here is the folder's own package example.com/effects/http
}

func Getenv(name string) string {
	return "unset:" + name
}

func Println(parts ...string) int {
	return len(parts)
}

func page(s *store) string {
	path := s.Open("index.html")         // not: Open is a method of this package's own type
	Println(path, Getenv("EDITOR"))      // not: Println and Getenv are this file's own functions, and neither fmt nor os is imported
	println("page", path)                // => stream::println
	return s.Get("https://example.com/") // not: Get is a method of this package's own type
}

func wait(time clock) int64 {
	return time.Now() // not: time is what the function is handed, and the package is not imported
}

type clock interface{ Now() int64 }
