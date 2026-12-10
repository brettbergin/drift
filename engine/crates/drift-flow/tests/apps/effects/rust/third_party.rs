// Read, never run. Crates that are read where cargo put them, and are
// in no table: no call here is an effect site.
use reqwest::Client;
use tokio::fs;
use tokio::net::TcpStream;
use tokio::time::Instant;

pub async fn fetch(url: &str) -> Result<String, reqwest::Error> {
    let body = reqwest::get(url).await?.text().await?;
    let client = Client::new();
    let saved = fs::read("cache.bin").await;
    let stream = TcpStream::connect("127.0.0.1:6379").await;
    let started = Instant::now();
    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    let _ = (client, saved, stream, started);
    Ok(body)
}
