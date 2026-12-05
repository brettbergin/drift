// The notes service with the calls that carried a request's data to
// SQL, a shell, a file's path, and a template taken out. It is read by
// drift's tests and never built or run.
package main

import (
	"html/template"
	"net/http"
)

func listNotes(w http.ResponseWriter, r *http.Request) {
	owner := r.URL.Query().Get("owner")
	w.Write([]byte(owner))
}

func ping(w http.ResponseWriter, r *http.Request) {
	host := r.FormValue("host")
	w.Write([]byte(host))
}

func export(w http.ResponseWriter, r *http.Request) {
	name := r.FormValue("name")
	w.Write([]byte(name))
}

func greet(w http.ResponseWriter, r *http.Request) {
	name := r.Header.Get("X-Name")
	page := template.Must(template.New("greet").Parse("<p>{{.}}</p>"))
	page.Execute(w, name)
}

func main() {
	http.HandleFunc("/notes", listNotes)
	http.HandleFunc("/ping", ping)
	http.HandleFunc("/export", export)
	http.HandleFunc("/greet", greet)
	http.ListenAndServe(":8080", nil)
}
