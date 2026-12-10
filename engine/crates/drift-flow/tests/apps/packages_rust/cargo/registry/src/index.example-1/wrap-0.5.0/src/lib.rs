use fakehttp::Client;

pub fn fetch(url: &str) -> u16 {
    let client = Client::new();
    match client.get(url) {
        Ok(response) => response.status,
        Err(_) => 0,
    }
}

pub fn label(text: &str) -> String {
    text.to_uppercase()
}

pub fn stamp() -> u64 {
    dual::stamp()
}
