//! Tokio bridge for GPUI tasks (replaces the fork's `gpui_tokio`).
//!
//! Network, file-system and decoder work runs on a dedicated multi-thread
//! Tokio runtime; the resulting future is awaited from GPUI's background
//! executor through a join handle, so dropping the GPUI `Task` cancels the
//! Tokio task just like the original integration.

use std::{
    future::Future,
    sync::OnceLock,
};

use gpui_kit::{AppContext, Task};
use tokio::{runtime::Handle, task::JoinError};

static RUNTIME: OnceLock<Handle> = OnceLock::new();

/// Starts the shared runtime. Safe to call once at process start.
pub fn init() {
    RUNTIME.get_or_init(|| {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            // The async work is network, file and decode fan-out; a handful
            // of workers is plenty. One worker per core also created one
            // glibc malloc arena per thread, each retaining freed decode
            // buffers.
            .worker_threads(4)
            .enable_all()
            .build()
            .expect("failed to start the application runtime");
        let handle = runtime.handle().clone();
        // The runtime must outlive every spawned task for the whole process.
        std::mem::forget(runtime);
        handle
    });
}

fn handle() -> &'static Handle {
    if RUNTIME.get().is_none() {
        init();
    }
    RUNTIME.get().expect("runtime was initialized")
}

/// Spawns a future on Tokio and awaits it from GPUI's background executor.
/// Dropping the returned task aborts the Tokio task.
pub fn spawn<C, Fut, R>(cx: &C, future: Fut) -> Task<Result<R, JoinError>>
where
    C: AppContext,
    Fut: Future<Output = R> + Send + 'static,
    R: Send + 'static,
{
    let join = handle().spawn(future);
    let abort = join.abort_handle();
    cx.background_spawn(async move {
        let result = join.await;
        drop(AbortOnDrop(abort));
        result
    })
}

/// Synchronous variant used from `&App`-only contexts.
pub fn spawn_on<C, Fut, R>(cx: &C, future: Fut) -> Task<Result<R, JoinError>>
where
    C: AppContext,
    Fut: Future<Output = R> + Send + 'static,
    R: Send + 'static,
{
    spawn(cx, future)
}

/// GPUI-compatible shorthand kept so ported call sites read the same.
pub struct Tokio;

impl Tokio {
    pub fn spawn<C, Fut, R>(cx: &C, future: Fut) -> Task<Result<R, JoinError>>
    where
        C: AppContext,
        Fut: Future<Output = R> + Send + 'static,
        R: Send + 'static,
    {
        spawn(cx, future)
    }

    pub fn handle() -> Handle {
        handle().clone()
    }
}

struct AbortOnDrop(tokio::task::AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}
