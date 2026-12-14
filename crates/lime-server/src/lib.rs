//! LIME の変換サーバー。ユーザーごとに 1 つ動き、名前付きパイプで DLL からの要求を受ける。

#[cfg(windows)]
mod connection;
mod converter;
#[cfg(windows)]
mod inbox;
mod neural;
mod refiner;
#[cfg(windows)]
mod server;

pub use converter::{Converter, Outcome};
pub use neural::{
    GGUF_NAME, KarukanRefiner, LoadTimings, MAX_THREADS, MODEL_SUBDIR, NeuralConverter,
    NeuralError, find_model_dir, inference_threads,
};
pub use refiner::{Refiner, RefinerConverter};
#[cfg(windows)]
pub use server::{ServeError, Server, serve, serve_with};
