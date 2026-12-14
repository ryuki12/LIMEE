//! 台本どおりに答える名前付きパイプのサーバー。クライアントと DLL のテスト専用で、出荷しない。
//!
//! 本物のサーバー（`lime-server`）は llama.cpp を含み、ビルドが重い。クライアントの
//! 振る舞い（最新だけ・答えなし・固まる・落ちて戻る）を確かめるには、返事の中身と間を
//! テストが決められるこちらが向く。
#![cfg(windows)]

mod server;

pub use server::{FakeServer, Script, unique_pipe_name};
