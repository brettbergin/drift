package envpkg

import (
	"os"
	"strconv"
	"strings"
)

// Render as go-md2man's does: the environment says whether to wrap
// what renders, and nothing of it is handed back.
func Render(doc string) string {
	var r renderer = plain{}
	if v, _ := strconv.ParseBool(os.Getenv("ENVPKG_DEBUG")); v {
		r = traced{inner: r}
	}
	return run(doc, r)
}

// Token hands back what it read.
func Token() string {
	return os.Getenv("ENVPKG_TOKEN")
}

// Settings is what Load gives back.
type Settings struct {
	Home string
}

// Load stores what it read in what it gives back.
func Load() *Settings {
	s := &Settings{}
	s.Home = os.Getenv("ENVPKG_HOME")
	return s
}

type renderer interface {
	render(string) string
}

type plain struct{}

func (plain) render(doc string) string { return doc }

type traced struct {
	inner renderer
}

func (t traced) render(doc string) string { return t.inner.render(doc) }

func run(doc string, r renderer) string {
	return strings.TrimSpace(r.render(doc))
}
