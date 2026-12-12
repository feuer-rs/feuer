use std::{
    any::{Any, TypeId},
    array::from_fn,
    future::Future,
    ptr,
    sync::{Arc, OnceLock, Weak},
};

use futures_util::{
    FutureExt,
    future::{BoxFuture, Shared},
};
use parking_lot::Mutex;
use rustc_hash::FxHashMap;

use super::{FetchResult, ObjectKeyHash};

const PENDING_FETCH_SHARDS: usize = 64;

type FetchKey = (ObjectKeyHash, TypeId);
type PendingFetchShard = Mutex<FxHashMap<FetchKey, Weak<dyn Any + Send + Sync>>>;

#[derive(Clone)]
pub(super) struct PendingFetches {
    shards: Arc<[PendingFetchShard; PENDING_FETCH_SHARDS]>,
}

impl Default for PendingFetches {
    fn default() -> Self {
        Self {
            shards: Arc::new(from_fn(|_| Mutex::default())),
        }
    }
}

impl PendingFetches {
    fn shard(&self, key: ObjectKeyHash) -> &PendingFetchShard {
        &self.shards[key.0 as usize & (PENDING_FETCH_SHARDS - 1)]
    }

    /// Removes `key` from the registry when its entry still points to `entry_ptr`.
    /// Existing waiters keep the completed result. Pointer identity protects a newer fetch.
    fn remove(&self, key: &FetchKey, entry_ptr: *const ()) {
        let mut entries = self.shard(key.0).lock();
        if entries
            .get(key)
            .is_some_and(|entry| ptr::addr_eq(entry.as_ptr(), entry_ptr))
        {
            entries.remove(key);
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.shards.iter().map(|shard| shard.lock().len()).sum()
    }
}

/// Removes the pending fetch entry once the shared future completes or is cancelled.
/// Holding a `Weak` keeps the `Arc` allocation address reserved until pointer comparison finishes.
struct RemoveOnDrop {
    key: FetchKey,
    registry: PendingFetches,
    entry: Weak<dyn Any + Send + Sync>,
}

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        self.registry.remove(&self.key, self.entry.as_ptr().cast());
    }
}

/// A disk-or-source fetch owned by its callers. The registry holds weak references.
/// Any waiter can drive the fetch. Dropping the last caller cancels it.
pub(super) struct PendingFetch<E> {
    key: FetchKey,
    registry: PendingFetches,
    result: OnceLock<Shared<BoxFuture<'static, FetchResult<E>>>>,
}

impl<E: Send + Sync + 'static> PendingFetch<E> {
    pub(super) fn join(registry: &PendingFetches, key: ObjectKeyHash) -> Arc<Self> {
        let fetch_key = (key, TypeId::of::<E>());
        let mut entries = registry.shard(key).lock();
        if let Some(fetch) = entries.get(&fetch_key).and_then(Weak::upgrade) {
            return fetch.downcast().expect("fetch key includes its error type");
        }
        let fetch = Arc::new(Self {
            key: fetch_key,
            registry: registry.clone(),
            result: OnceLock::new(),
        });
        entries.insert(
            fetch_key,
            Arc::downgrade(&(fetch.clone() as Arc<dyn Any + Send + Sync>)),
        );
        fetch
    }
}

impl<E: Clone + Send + Sync + 'static> PendingFetch<E> {
    pub(super) fn shared<F, Fut>(self: &Arc<Self>, make_future: F) -> Shared<BoxFuture<'static, FetchResult<E>>>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = FetchResult<E>> + Send + 'static,
    {
        self.result
            .get_or_init(|| {
                let future = make_future();
                let guard = RemoveOnDrop {
                    key: self.key,
                    registry: self.registry.clone(),
                    entry: Arc::downgrade(&(self.clone() as Arc<dyn Any + Send + Sync>)),
                };
                async move {
                    let _guard = guard;
                    future.await
                }
                .boxed()
                .shared()
            })
            .clone()
    }
}

impl<E> Drop for PendingFetch<E> {
    fn drop(&mut self) {
        if self.result.get_mut().is_none() {
            self.registry.remove(&self.key, (self as *const Self).cast());
        }
    }
}
