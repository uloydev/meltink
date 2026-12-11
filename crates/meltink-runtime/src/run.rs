//! Host ↔ guest execution bridge: feed items into a node and collect routed
//! items out. This is the primitive the scheduler (T2.10) drives per node.
//!
//! `std::sync::Mutex` is used here on purpose: every critical section is
//! synchronous (no `.await` is held), so the async-mutex rule does not apply.
#![allow(clippy::disallowed_types)]

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use wasmtime::StoreContextMut;
use wasmtime::component::{Source, StreamConsumer, StreamResult};

use crate::bindings::meltink::engine::types::NodeError;

/// A collected output from a node: a routed item or a per-item error.
#[derive(Debug, Clone)]
pub enum NodeOutput {
    /// An item emitted on `port`.
    Item {
        /// Output port name.
        port: String,
        /// The item.
        item: crate::bindings::meltink::engine::types::Item,
    },
    /// A per-item error.
    Error(NodeError),
}

/// A `StreamConsumer` that collects every item into a shared `Vec` and flips a
/// `done` flag when the stream ends.
///
pub(crate) struct CollectConsumer<T> {
    items: Arc<Mutex<Vec<T>>>,
    done: Arc<AtomicBool>,
    count: Arc<std::sync::atomic::AtomicUsize>,
    waker: Option<std::task::Waker>,
}

impl<T> CollectConsumer<T> {
    pub(crate) fn new(
        items: Arc<Mutex<Vec<T>>>,
        done: Arc<AtomicBool>,
        count: Arc<std::sync::atomic::AtomicUsize>,
    ) -> Self {
        Self {
            items,
            done,
            count,
            waker: None,
        }
    }
}

impl<T, D> StreamConsumer<D> for CollectConsumer<T>
where
    T: wasmtime::component::Lift + Send + Sync + 'static,
    D: 'static,
{
    type Item = T;

    fn poll_consume(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        store: StoreContextMut<D>,
        mut src: Source<Self::Item>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        // Vec::remaining_capacity drives how many items transfer, so reserve room.
        let mut buf: Vec<T> = Vec::with_capacity(256);
        src.read(store, &mut buf)?;
        let buf_len = buf.len();
        let empty = buf.is_empty();
        let n = buf.len();
        if let Ok(mut guard) = self.items.lock() {
            guard.extend(buf);
            self.count.store(guard.len(), Ordering::SeqCst);
        }
        let _ = n;
        let _ = empty;
        if finish {
            self.done.store(true, Ordering::SeqCst);
            if let Some(w) = self.waker.take() {
                w.wake();
            }
            return Poll::Ready(Ok(StreamResult::Dropped));
        }
        let _ = (buf_len, cx);
        // Return Completed so the guest's write finishes; completion is detected
        // by the driver once the guest task goes idle (see Instance::run_execute).
        Poll::Ready(Ok(StreamResult::Completed))
    }
}
