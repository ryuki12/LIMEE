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

pub use converter::Converter;
pub use neural::{
    find_model_dir, inference_threads, KarukanRefiner, LoadTimings, NeuralConverter, NeuralError,
    GGUF_NAME, MAX_THREADS, MODEL_SUBDIR,
};
pub use refiner::{Refiner, RefinerConverter};
#[cfg(windows)]
pub use server::{serve, serve_with, ServeError, Server};
