package main

import (
	st "example.com/shop/store"
	other "example.com/shop/other/store"
)

// By the name the file gives the package.
func viaAlias() ([]byte, error) {
	return st.Load("alias.txt")
}

// Another package whose path ends the same: the import says which.
func viaOther() error {
	return other.Load("other.txt")
}
