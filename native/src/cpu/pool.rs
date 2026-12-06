//! The threads that draw: kept alive between frames instead of started and
//! joined for every band of every frame (a frame used to start them 4-5 times).
//!
//! Each thread that draws (the walls' thread, a test, --cpu-cost) has its own
//! pool, made the first time it shares work out and ended with it: when the
//! walls end, their thread ends, its pool is dropped, and the pool's threads
//! are told to stop and joined. So nothing outlives the walls (sleep and wake
//! start new walls, and with them a new pool).
//!
//! `run(n, f)` calls f(0), ..., f(n - 1) and returns when all are done: f(0)
//! on the calling thread, the others on the pool's threads. Which thread does
//! which part changes nothing in the picture: each part writes only its own
//! rows, in the same order as before.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;

/// A part of the work, sent to a pool thread
type Job = Box<dyn FnOnce() + Send>;

struct Pool {
    /// one queue per thread (dropped first: a thread whose queue is gone stops)
    queues: Vec<Sender<Job>>,
    threads: Vec<JoinHandle<()>>,
    /// made on the process's main thread, whose pool is dropped only as the
    /// app quits (after Windows has stopped the other threads)
    on_main: bool,
    /// held by each of its threads while it runs (`alive`)
    alive: Arc<()>,
}

impl Pool {
    fn new(n: usize) -> Pool {
        // (Rust names the main thread "main")
        let on_main = std::thread::current().name() == Some("main");
        let mut pool = Pool { queues: Vec::new(), threads: Vec::new(), on_main, alive: Arc::new(()) };
        for i in 0..n {
            let (send, take) = channel::<Job>();
            let alive = pool.alive.clone();
            let made = std::thread::Builder::new().name(format!("afterglow-cpu-{i}")).spawn(move || {
                IN_POOL.with(|p| p.set(true));
                // (recv fails once the pool is dropped: then the thread ends)
                while let Ok(job) = take.recv() {
                    job();
                }
                drop(alive);
            });
            // a thread that could not be made: the work is shared over fewer
            let Ok(handle) = made else { break };
            pool.queues.push(send);
            pool.threads.push(handle);
        }
        pool
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        // their queues gone, the threads stop after the part they are on
        self.queues.clear();
        // The main thread's pool goes only as the app quits, when Windows has
        // already stopped the other threads: none is left to wait for (and
        // joining a thread stopped that way panics)
        if self.on_main {
            return;
        }
        // Wait until each has ended (a few seconds at most, so a thread stuck
        // in a part can't hold up the walls ending)
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        for t in self.threads.drain(..) {
            while !t.is_finished() && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
    }
}

thread_local! {
    /// this thread's pool, made when first needed (Rust note: a `thread_local`
    /// is dropped when its thread ends, which ends the pool's threads)
    static POOL: RefCell<Option<Pool>> = const { RefCell::new(None) };
    /// true on a pool thread, and on a thread while its pool is busy: work
    /// shared out from there is done right there, one part after the other
    static IN_POOL: Cell<bool> = const { Cell::new(false) };
}

/// How many parts `run` can do at once on this thread: 1 where the work
/// would be done in place (on a pool thread, or while this thread's pool is busy)
pub fn width(want: usize) -> usize {
    if IN_POOL.with(Cell::get) { 1 } else { want.max(1) }
}

/// Wait for the parts given to the pool's threads; the first panic among them
struct Done {
    left: Mutex<(usize, Option<Box<dyn std::any::Any + Send>>)>,
    all: Condvar,
}

/// f(0), ..., f(n - 1), f(0) on this thread and the others on the pool's
/// threads; returns when every one has returned. A panic in any part comes out
/// here, after all of them are done.
pub fn run(n: usize, f: &(dyn Fn(usize) + Sync)) {
    if n <= 1 || IN_POOL.with(Cell::get) {
        for i in 0..n {
            f(i);
        }
        return;
    }
    // Rust note: a thread kept alive can only be given work that lives for
    // ever ('static), but `f` borrows this frame's pictures. It is safe to
    // hand it over as 'static all the same because this function does not
    // return (nor unwind) until every part given out has finished with it:
    // the wait below comes before anything else can happen.
    let f: &'static (dyn Fn(usize) + Sync) = unsafe { std::mem::transmute::<&(dyn Fn(usize) + Sync), &'static (dyn Fn(usize) + Sync)>(f) };
    let done = Arc::new(Done { left: Mutex::new((0, None)), all: Condvar::new() });
    let given = POOL.with(|pool| {
        let mut pool = pool.borrow_mut();
        let pool = pool.get_or_insert_with(|| Pool::new(super::threads().saturating_sub(1)));
        let mut given = 0;
        for (i, queue) in (1..n).zip(&pool.queues) {
            let theirs = done.clone();
            done.left.lock().unwrap_or_else(|p| p.into_inner()).0 += 1;
            let job: Job = Box::new(move || {
                let failed = catch_unwind(AssertUnwindSafe(|| f(i))).err();
                let mut left = theirs.left.lock().unwrap_or_else(|p| p.into_inner());
                left.0 -= 1;
                if left.1.is_none() {
                    left.1 = failed;
                }
                theirs.all.notify_all();
            });
            if queue.send(job).is_ok() {
                given += 1;
            } else {
                // (that thread is gone: its part is done here instead, below)
                done.left.lock().unwrap_or_else(|p| p.into_inner()).0 -= 1;
                break;
            }
        }
        given
    });
    // this thread's own parts: 0, and any the pool had no thread for
    IN_POOL.with(|p| p.set(true));
    let mine = catch_unwind(AssertUnwindSafe(|| {
        f(0);
        for i in 1 + given..n {
            f(i);
        }
    }));
    IN_POOL.with(|p| p.set(false));
    let mut left = done.left.lock().unwrap_or_else(|p| p.into_inner());
    while left.0 > 0 {
        left = done.all.wait(left).unwrap_or_else(|p| p.into_inner());
    }
    let theirs = left.1.take();
    drop(left);
    if let Err(e) = mine {
        resume_unwind(e);
    }
    if let Some(e) = theirs {
        resume_unwind(e);
    }
}

/// How many threads this thread's pool has running (0 before its first use)
pub fn running() -> usize {
    POOL.with(|p| p.borrow().as_ref().map_or(0, |p| p.threads.len()))
}

/// Held by each of this thread's pool threads until it ends: once it can't be
/// upgraded, they all have ended (for tests)
pub fn alive() -> Option<std::sync::Weak<()>> {
    POOL.with(|p| p.borrow().as_ref().map(|p| Arc::downgrade(&p.alive)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn every_part_runs_once_and_the_threads_are_kept() {
        let hits: Vec<AtomicUsize> = (0..7).map(|_| AtomicUsize::new(0)).collect();
        for _ in 0..3 {
            run(7, &|i| {
                hits[i].fetch_add(1, Ordering::Relaxed);
            });
        }
        assert!(hits.iter().all(|h| h.load(Ordering::Relaxed) == 3));
        let kept = running();
        run(4, &|_| {});
        assert_eq!(running(), kept, "the same threads, not new ones");
    }

    #[test]
    fn work_shared_out_inside_a_part_is_done_in_place() {
        let total = AtomicUsize::new(0);
        run(3, &|_| {
            run(5, &|_| {
                total.fetch_add(1, Ordering::Relaxed);
            });
        });
        assert_eq!(total.load(Ordering::Relaxed), 15);
    }

    #[test]
    fn the_threads_end_with_the_thread_that_made_them() {
        let t = std::thread::spawn(|| {
            run(4, &|_| {});
            (running(), alive().unwrap())
        });
        let (had, alive) = t.join().unwrap();
        assert_eq!(had, super::super::threads() - 1);
        // the pool was dropped with its thread, and waited for its threads to end
        assert!(alive.upgrade().is_none(), "a pool thread outlived the thread that made it");
    }

    #[test]
    fn a_panic_in_a_part_comes_out_after_all_are_done() {
        let finished = AtomicUsize::new(0);
        let r = catch_unwind(AssertUnwindSafe(|| {
            run(4, &|i| {
                if i == 2 {
                    panic!("part 2");
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
                finished.fetch_add(1, Ordering::Relaxed);
            });
        }));
        assert!(r.is_err());
        assert_eq!(finished.load(Ordering::Relaxed), 3);
        // and the pool still works
        let n = AtomicUsize::new(0);
        run(4, &|_| {
            n.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(n.load(Ordering::Relaxed), 4);
    }
}
