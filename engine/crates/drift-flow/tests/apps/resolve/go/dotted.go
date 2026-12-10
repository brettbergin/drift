package main

import . "example.com/shop/store"

// A package's names taken in bare.
func viaDot() ([]byte, error) {
	return Load("dot.txt")
}
