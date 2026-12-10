//! IME の DLL に入れる、変換サーバーへの同期クライアント。tokio は使わない。

#![cfg(windows)]

mod client;
mod error;
mod pipe;
mod worker;

pub use client::Client;
pub use error::ClientError;
pub use lime_protocol::Segment;
