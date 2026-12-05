// A notes service written to be wrong. It is read by drift's tests and
// never built or run.
mod db;
mod reports;

use std::process::Command;

use axum::extract::{Form, Query};
use axum::response::Html;
use axum::routing::get;
use axum::Router;
use serde::Deserialize;

use db::notes_for;
use reports::export_report;

#[derive(Deserialize)]
struct Params {
    owner: String,
    host: String,
    name: String,
}

async fn list_notes(Query(params): Query<Params>) -> String {
    notes_for(&params.owner).join("\n")
}

async fn ping(Form(params): Form<Params>) -> String {
    let out = Command::new("ping").args(["-c", "1", &params.host]).output();
    out.map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default()
}

async fn export(Query(params): Query<Params>) -> String {
    export_report(&params.name)
}

async fn greet(Query(params): Query<Params>) -> Html<String> {
    Html(format!("<p>{}</p>", params.name))
}

#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/notes", get(list_notes))
        .route("/ping", get(ping))
        .route("/export", get(export))
        .route("/greet", get(greet));
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
