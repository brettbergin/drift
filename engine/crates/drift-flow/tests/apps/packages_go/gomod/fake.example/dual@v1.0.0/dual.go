package dual

import "time"

// Stamp is the time.
func Stamp() int64 {
	return time.Now().Unix()
}
