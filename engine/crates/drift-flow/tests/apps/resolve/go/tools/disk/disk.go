package disk

import "os"

func Wipe(path string) error {
	return os.RemoveAll(path)
}
