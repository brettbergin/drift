// The notes service with the calls that carried a request's data to
// SQL, a shell, a file's path, and a template taken out. It is read by
// drift's tests and never built or run.
mod db;
mod reports;

use axum::extract::{Form, Query};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;

#[derive(Deserialize)]
struct Params {
    owner: String,
    host: String,
    name: String,
}

async fn list_notes(Query(params): Query<Params>) -> String {
    params.owner
}

async fn ping(Form(params): Form<Params>) -> String {
    params.host
}

async fn export(Query(params): Query<Params>) -> String {
    params.name
}

async fn greet(Query(params): Query<Params>) -> String {
    format!("Hello, {}", params.name.len())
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
