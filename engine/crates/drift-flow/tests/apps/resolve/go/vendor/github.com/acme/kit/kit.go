package kit

import "os"

func Wipe(path string) error {
	return os.Remove(path)
}
