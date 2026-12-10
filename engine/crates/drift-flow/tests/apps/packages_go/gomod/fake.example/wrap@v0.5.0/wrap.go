package wrap

import "fake.example/fakehttp"

// Fetch gets url.
func Fetch(url string) error {
	_, err := fakehttp.Get(url)
	return err
}

// Label puts brackets round s.
func Label(s string) string {
	return "[" + s + "]"
}
