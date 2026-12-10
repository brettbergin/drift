package helpers

// Quote puts quotes round s.
func Quote(s string) string {
	return "\"" + s + "\""
}

// Dict is a map with a Get of its own.
type Dict map[string]string

// Get is a map's.
func (d Dict) Get(key string) string {
	return d[key]
}
