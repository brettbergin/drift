// A small service that reaches Go's doors as they are most often
// written. It is read by drift's tests and never built or run.
package main

import (
	"database/sql"
	"fmt"
	"net/http"
	"os"
	"os/exec"
	"time"

	"github.com/go-resty/resty/v2"
	_ "github.com/mattn/go-sqlite3" // not: a blank import calls nothing
)

func main() {
	port := os.Getenv("PORT")                // => env:os:Getenv
	db, err := sql.Open("sqlite3", "app.db") // => db:database/sql:Open
	if err != nil {
		fmt.Fprintln(os.Stderr, err) // => stream:os:Stderr
		os.Exit(1)                   // not: leaving is no effect
	}
	rows, _ := db.Query("SELECT 1") // maybe: db:database/sql:DB.Query a method of the value sql.Open handed back: sure only when its type is known
	defer rows.Close()
	fmt.Println("listening on", port)  // => stream:fmt:Println
	http.ListenAndServe(":"+port, nil) // => net:net/http:ListenAndServe
}

func status(url string) (int, error) {
	started := time.Now()        // => clock:time:Now
	answer, err := http.Get(url) // => net.http:net/http:Get
	if err != nil {
		return 0, err
	}
	defer answer.Body.Close()
	fmt.Printf("%s took %s\n", url, time.Since(started)) // => stream:fmt:Printf ; clock:time:Since
	return answer.StatusCode, nil
}

func send(url string) error {
	ask, err := http.NewRequest("POST", url, nil) // not: a request made and not sent
	if err != nil {
		return err
	}
	_, err = http.DefaultClient.Do(ask) // => net.http:net/http:DefaultClient.Do
	if err != nil {
		client := &http.Client{Timeout: time.Second}
		_, err = client.Do(ask) // maybe: net.http:net/http:Client.Do a method of an http.Client: sure only when its type is known
	}
	return err
}

func viaLibrary(url string) error {
	_, err := resty.New().R().Get(url) // not: resty is a package, and no door: it is read
	return err
}

func rebuild(dir string) error {
	time.Sleep(time.Second)                  // => clock.sleep:time:Sleep
	build := exec.Command("make", "-C", dir) // => proc:os/exec:Command
	build.Stdout = os.Stdout                 // => stream:os:Stdout
	return build.Run()                       // maybe: proc:os/exec:Cmd.Run a method of the value exec.Command handed back: sure only when its type is known
}
