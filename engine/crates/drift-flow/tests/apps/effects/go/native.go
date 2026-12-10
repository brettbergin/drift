// cgo: C called from Go. What C does, drift cannot read.
package main

/*
#include <stdio.h>
#include <stdlib.h>
*/
import "C"

import (
	"syscall"
	"unsafe"
)

func shout(text string) {
	raw := C.CString(text)            // => native:C:CString
	defer C.free(unsafe.Pointer(raw)) // => native:C:free
	C.puts(raw)                       // => native:C:puts
}

func replace(program string, args []string) error {
	return syscall.Exec(program, args, syscall.Environ()) // => proc:syscall:Exec ; env:syscall:Environ
}
