//! drift's language server client.
//!
//! A language server is another program, spoken to over its standard
//! input and output in JSON-RPC as the Language Server Protocol lays it
//! out. This crate is the speaking: how a message travels
//! ([`framing`]), how a file is named ([`uri`]), one server's life from
//! being started to being let go ([`client`]), how a server's copy of
//! a document is kept in step with the editor's ([`sync`]), how a
//! column is counted the server's way and the editor's ([`columns`]),
//! and what servers answer, read into one shape each ([`read`]). It knows nothing of documents
//! or windows; the kernel does that part.
//!
//! [`fake`] is a server that follows a script, for tests: drift's own
//! are run against it, as a program at the end of real pipes.
//!
//! Nothing here waits on a server from the thread that types. Reading
//! and writing are on threads of their own, and what arrives is handed
//! over when it is asked for.

pub mod client;
pub mod columns;
pub mod fake;
pub mod framing;
pub mod pipe;
pub mod read;
pub mod sync;
pub mod uri;
