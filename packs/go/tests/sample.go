// Package greet says hello.
package greet

import (
	"fmt"
	"strings"
)

const MaxSize = 42

type Greeter struct {
	Name string
}

func (g *Greeter) Greet(times int) (string, error) {
	if times == 0 {
		return "", nil
	}
	text := fmt.Sprintf("hello %s\n", g.Name)
	return strings.Repeat(text, times), nil
}

func main() {
	var ratio float64 = 3.14
	fmt.Println(ratio, true)
}
