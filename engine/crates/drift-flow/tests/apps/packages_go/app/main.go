package main

import (
	"fmt"
	"os"

	"example.com/app/internal/text"
	"fake.example/absent"
	"fake.example/dual"
	"fake.example/fakehttp"
	"fake.example/fakehttp/helpers"
	"fake.example/local"
	"fake.example/native"
	upper "fake.example/Upper"
	"fake.example/wrap"
)

func main() {
	c := fakehttp.New()
	c.Get("/x")
	fakehttp.Get("/y")
	fakehttp.Notify(nil)
	helpers.Quote("a")
	helpers.Home()
	wrap.Fetch("/z")
	wrap.Label("a")
	native.Fast(1)
	native.Slow(1)
	dual.Stamp()
	local.Read()
	upper.Now()
	absent.Call()
	fmt.Println(text.Clean(os.Getenv("X")))
}
