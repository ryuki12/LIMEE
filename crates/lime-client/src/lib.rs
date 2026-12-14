//! IME の DLL に入れる、変換サーバーへのクライアント。tokio は使わない。
//!
//! 打鍵の経路は `Client::submit` と、答えを受け取る `Client::with_listener`。
//! 同期の `Client::convert` は、答えを待ってよい呼び出し側（ベンチ・テスト）のために残している。

#![cfg(windows)]

mod client;
mod error;
mod event;
mod inbox;
mod pipe;
mod shared;
mod worker;

pub use client::Client;
pub use error::ClientError;
pub use lime_protocol::Segment;
pub use worker::REQUEST_DEADLINE;

/// サーバーが `kana` に返した答え。1 つの表記にまとめてある（ニューラルは文節に分けない）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub kana: String,
    pub surface: String,
}

/// 答えを受け取る関数。ワーカーのスレッドで呼ばれる。
pub(crate) type Listener = Box<dyn Fn(Answer) + Send + 'static>;
