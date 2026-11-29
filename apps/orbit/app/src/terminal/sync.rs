//! A mutex the PTY thread cannot starve the UI out of.
//!
//! A plain mutex has no queue: a thread that unlocks and locks again in a
//! tight loop (the PTY reader, during a flood of output) can win every time.
//! Here a second lock is the queue. `lock` takes its place in line first;
//! the reader holds a `lease` on the line while it works and so lets a
//! waiting UI thread in between reads.

use std::sync::{Mutex, MutexGuard, TryLockError};

pub struct FairMutex<T> {
    data: Mutex<T>,
    next: Mutex<()>,
}

impl<T> FairMutex<T> {
    pub fn new(data: T) -> Self {
        FairMutex {
            data: Mutex::new(data),
            next: Mutex::new(()),
        }
    }

    /// Hold a place in line without holding the data.
    pub fn lease(&self) -> MutexGuard<'_, ()> {
        self.next.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Wait in line, then lock.
    pub fn lock(&self) -> MutexGuard<'_, T> {
        let _next = self.lease();
        self.lock_unfair()
    }

    /// Lock without waiting in line (for whoever holds the lease).
    pub fn lock_unfair(&self) -> MutexGuard<'_, T> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn try_lock_unfair(&self) -> Option<MutexGuard<'_, T>> {
        match self.data.try_lock() {
            Ok(guard) => Some(guard),
            Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }
}
