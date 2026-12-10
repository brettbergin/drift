package dual

import "math/rand"

// Stamp is a number.
func Stamp() int64 {
	return int64(rand.Int())
}
