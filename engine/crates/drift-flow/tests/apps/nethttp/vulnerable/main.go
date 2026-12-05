// A notes service written to be wrong. It is read by drift's tests and
// never built or run.
package main

import (
	"html/template"
	"net/http"
	"os/exec"
)

func listNotes(w http.ResponseWriter, r *http.Request) {
	owner := r.URL.Query().Get("owner")
	w.Write(notesFor(owner))
}

func ping(w http.ResponseWriter, r *http.Request) {
	host := r.FormValue("host")
	out, _ := exec.Command("ping", "-c", "1", host).Output()
	w.Write(out)
}

func export(w http.ResponseWriter, r *http.Request) {
	name := r.FormValue("name")
	w.Write(exportReport(name))
}

func greet(w http.ResponseWriter, r *http.Request) {
	name := r.Header.Get("X-Name")
	page := template.Must(template.New("greet").Parse("<p>{{.}}</p>"))
	page.Execute(w, template.HTML(name))
}

func main() {
	http.HandleFunc("/notes", listNotes)
	http.HandleFunc("/ping", ping)
	http.HandleFunc("/export", export)
	http.HandleFunc("/greet", greet)
	http.ListenAndServe(":8080", nil)
}
