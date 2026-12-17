use super::{Memory, Work};
use crate::Joined;
use std::sync::{Arc, atomic::Ordering};
use std::thread::{self, JoinHandle};

impl Memory {
    pub(super) fn ensure_service(&self, work: &mut Work) -> bool {
        let Some(owner) = &work.on_demand else {
            return true;
        };
        if !work.retired {
            return true;
        }
        // Retirement releases the work lock as the last action of run().
        if let Some(thread) = work.service.take() {
            thread.joined();
        }
        let Some(memory) = owner.upgrade() else {
            return false;
        };
        let Ok(thread) = thread::Builder::new()
            .name("hirsel-memory".into())
            .stack_size(self.plan.memory_stack_bytes)
            .spawn(move || memory.run())
        else {
            return false;
        };
        work.service = Some(thread);
        work.retired = false;
        true
    }

    pub fn start(self: &Arc<Self>, stack_bytes: usize) -> std::io::Result<MemoryThread> {
        let memory = self.clone();
        let thread = thread::Builder::new()
            .name("hirsel-memory".into())
            .stack_size(stack_bytes)
            .spawn(move || memory.run())?;
        Ok(MemoryThread {
            memory: self.clone(),
            thread: Some(thread),
        })
    }

    /// Start `hirsel-memory`, optionally pinning it to `pool_cpus` when
    /// dedicated shards are configured so Linux CFS never co-schedules it onto
    /// a dedicated physical core.
    pub(in crate::units) fn start_with_cpus(
        self: &Arc<Self>,
        stack_bytes: usize,
        pool_cpus: Option<Vec<usize>>,
    ) -> Result<MemoryThread, String> {
        let Some(cpus) = pool_cpus else {
            if self.plan.initial_units == 0 {
                let mut work = self
                    .work
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                work.on_demand = Some(Arc::downgrade(self));
                work.retired = true;
                self.decay_sleeping.store(true, Ordering::SeqCst);
                return Ok(MemoryThread {
                    memory: self.clone(),
                    thread: None,
                });
            }
            return self.start(stack_bytes).map_err(|e| e.to_string());
        };
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let memory = self.clone();
        let thread = thread::Builder::new()
            .name("hirsel-memory".into())
            .stack_size(stack_bytes)
            .spawn(move || {
                let pinned = crate::host::sys::pin_current_thread_to_cpus(&cpus);
                let ok = pinned.is_ok();
                let _ = tx.send(pinned);
                if ok {
                    memory.run();
                }
            })
            .map_err(|e| e.to_string())?;
        match rx.recv() {
            Ok(Ok(())) => Ok(MemoryThread {
                memory: self.clone(),
                thread: Some(thread),
            }),
            Ok(Err(error)) => {
                thread.joined();
                Err(error)
            }
            Err(_) => {
                thread.joined();
                Err("memory thread stopped before pinning".into())
            }
        }
    }
}

pub struct MemoryThread {
    memory: Arc<Memory>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for MemoryThread {
    fn drop(&mut self) {
        let mut work = self
            .memory
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        work.closing = true;
        let retired = work.retired;
        let handle = self.thread.take().or_else(|| work.service.take());
        drop(work);
        self.memory.ready.notify_one();
        if let Some(thread) = handle {
            thread.joined();
        }
        if retired {
            self.memory.purge_stocks(false);
            crate::task_heap::purge();
        }
    }
}
