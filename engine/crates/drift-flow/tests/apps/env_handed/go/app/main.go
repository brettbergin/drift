package main

import "fake.example/envpkg"

func main() {
	envpkg.Render("a")
	envpkg.Token()
	envpkg.Load()
}
