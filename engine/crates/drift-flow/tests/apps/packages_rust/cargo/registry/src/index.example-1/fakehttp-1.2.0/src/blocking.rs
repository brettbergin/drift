use crate::{Error, Response};

/// Hands on to the crate's own `get`.
pub fn get(url: &str) -> Result<Response, Error> {
    crate::get(url)
}
