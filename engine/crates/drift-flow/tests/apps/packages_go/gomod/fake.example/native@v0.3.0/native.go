package native

/*
#include <stdlib.h>
*/
import "C"

// Fast is done in C.
func Fast(n int) int {
	return int(C.abs(C.int(n)))
}

// Slow is done here.
func Slow(n int) int {
	return n * 2
}
