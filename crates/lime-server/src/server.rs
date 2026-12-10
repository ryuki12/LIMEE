use std::future::Future;
use std::io;
use std::sync::Arc;

use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tokio::task::JoinSet;

use crate::connection::handle_connection;
use crate::converter::Converter;

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    /// 同じ名前のパイプを別のサーバーがすでに持っている。呼び出し側は静かに終了してよい。
    #[error("another lime-server already owns this pipe name")]
    AlreadyRunning,
    #[error("named pipe error: {0}")]
    Io(#[from] io::Error),
}

/// パイプ名を確保したサーバー。`run` するまで接続は受けないが、名前は先に押さえてある。
pub struct Server {
    name: String,
    converter: Arc<dyn Converter>,
    listener: NamedPipeServer,
}

impl Server {
    /// 最初のパイプインスタンスを作る。tokio のランタイムの中で呼ぶこと。
    pub fn bind(pipe_name: &str, converter: Arc<dyn Converter>) -> Result<Self, ServeError> {
        let listener = ServerOptions::new()
            // 別プロセスが同じ名前を先に取ってサーバーになりすますのを防ぐ。
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .create(pipe_name)
            .map_err(map_first_instance_error)?;
        Ok(Self {
            name: pipe_name.to_owned(),
            converter,
            listener,
        })
    }

    /// `shutdown` が完了するまで接続を受け続ける。終了時は接続中のタスクも全部止める。
    pub async fn run(self, shutdown: impl Future<Output = ()>) -> Result<(), ServeError> {
        let Self {
            name,
            converter,
            mut listener,
        } = self;
        let mut connections = JoinSet::new();
        tokio::pin!(shutdown);
        loop {
            tokio::select! {
                () = &mut shutdown => return Ok(()),
                connected = listener.connect() => connected?,
                // 終わった接続のタスクを回収する。これがないと JoinSet が際限なく増える。
                Some(_) = connections.join_next(), if !connections.is_empty() => continue,
            }
            let next = ServerOptions::new()
                .reject_remote_clients(true)
                .create(&name)?;
            let client = std::mem::replace(&mut listener, next);
            connections.spawn(handle_connection(client, Arc::clone(&converter)));
        }
    }
}

/// `Server::bind` して `run` する。
pub async fn serve(
    pipe_name: &str,
    converter: Arc<dyn Converter>,
    shutdown: impl Future<Output = ()>,
) -> Result<(), ServeError> {
    serve_with(pipe_name, converter, shutdown, || {}).await
}

/// `serve` と同じだが、パイプ名を確保できたあと、接続を受け始める前に `after_bind` を呼ぶ。
pub async fn serve_with(
    pipe_name: &str,
    converter: Arc<dyn Converter>,
    shutdown: impl Future<Output = ()>,
    after_bind: impl FnOnce(),
) -> Result<(), ServeError> {
    let server = Server::bind(pipe_name, converter)?;
    after_bind();
    server.run(shutdown).await
}

fn map_first_instance_error(e: io::Error) -> ServeError {
    // first_pipe_instance(true) で名前が使用中のとき、Windows は ERROR_ACCESS_DENIED を返す。
    if e.kind() == io::ErrorKind::PermissionDenied {
        ServeError::AlreadyRunning
    } else {
        ServeError::Io(e)
    }
}
