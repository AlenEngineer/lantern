//! Work for the library's background threads, in two lanes: what a view
//! is waiting on goes first, and what is warmed ahead of it ([`Lane::Ahead`])
//! fills the time in between.
//!
//! Each job is held once from when it is asked for until it is finished,
//! so a view asking every frame, or a scan warming the whole library again,
//! never queues it twice. Warming takes at most `ahead_at_once` threads,
//! so with more threads than that one is always free for a view.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

/// Which lane a job waits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lane {
    /// Something on screen is waiting for it.
    Now,
    /// Warmed ahead of being looked at: done when nothing is waiting.
    Ahead,
}

struct Lanes<T> {
    now: VecDeque<T>,
    ahead: VecDeque<T>,
    /// Every job asked for and not finished yet, waiting or being done,
    /// and the lane it is in.
    held: HashMap<T, Lane>,
    /// How many [`Lane::Ahead`] jobs are being done.
    ahead_running: usize,
    /// The ahead lane waits: something on the projector comes first.
    ahead_held: bool,
}

/// Jobs of type `T`, each held once until finished.
pub(crate) struct Queue<T> {
    lanes: Mutex<Lanes<T>>,
    ready: Condvar,
    ahead_at_once: usize,
}

impl<T: Clone + Eq + Hash> Queue<T> {
    /// An empty queue whose ahead lane is worked on by at most
    /// `ahead_at_once` threads at a time.
    pub(crate) fn new(ahead_at_once: usize) -> Arc<Queue<T>> {
        Arc::new(Queue {
            lanes: Mutex::new(Lanes {
                now: VecDeque::new(),
                ahead: VecDeque::new(),
                held: HashMap::new(),
                ahead_running: 0,
                ahead_held: false,
            }),
            ready: Condvar::new(),
            ahead_at_once: ahead_at_once.max(1),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Lanes<T>> {
        self.lanes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks for `job` in `lane`. Already held, it isn't queued again; one
    /// waiting ahead that a view now waits on moves to the front lane.
    /// Returns whether it was queued or moved.
    pub(crate) fn ask(&self, job: T, lane: Lane) -> bool {
        let mut lanes = self.lock();
        match (lanes.held.get(&job).copied(), lane) {
            (None, _) => {
                lanes.held.insert(job.clone(), lane);
                match lane {
                    Lane::Now => lanes.now.push_back(job),
                    Lane::Ahead => lanes.ahead.push_back(job),
                }
            }
            (Some(Lane::Ahead), Lane::Now) => {
                let Some(at) = lanes.ahead.iter().position(|waiting| *waiting == job) else {
                    // Being done already: it will be there soon.
                    return false;
                };
                lanes.ahead.remove(at);
                lanes.held.insert(job.clone(), Lane::Now);
                lanes.now.push_back(job);
            }
            (Some(_), _) => return false,
        }
        drop(lanes);
        self.ready.notify_one();
        true
    }

    /// The next job to do, waiting up to `patience` for one: the front
    /// lane first, then the ahead lane while few enough threads are on it.
    /// Hand it back to [`finished`](Self::finished) when done.
    pub(crate) fn take(&self, patience: Duration) -> Option<(T, Lane)> {
        let mut lanes = self.lock();
        loop {
            if let Some(job) = lanes.now.pop_front() {
                return Some((job, Lane::Now));
            }
            if !lanes.ahead_held
                && lanes.ahead_running < self.ahead_at_once
                && let Some(job) = lanes.ahead.pop_front()
            {
                lanes.ahead_running += 1;
                return Some((job, Lane::Ahead));
            }
            let (again, waited) = self
                .ready
                .wait_timeout(lanes, patience)
                .unwrap_or_else(PoisonError::into_inner);
            lanes = again;
            if waited.timed_out() {
                return None;
            }
        }
    }

    /// `job`, taken from `lane`, is done: it can be asked for again.
    pub(crate) fn finished(&self, job: &T, lane: Lane) {
        let mut lanes = self.lock();
        lanes.held.remove(job);
        if lane == Lane::Ahead {
            lanes.ahead_running = lanes.ahead_running.saturating_sub(1);
        }
        drop(lanes);
        self.ready.notify_all();
    }

    /// Holds the ahead lane, or lets it go on: what a view waits on is
    /// still done. A job of it being done is finished.
    pub(crate) fn hold_ahead(&self, hold: bool) {
        let mut lanes = self.lock();
        if lanes.ahead_held == hold {
            return;
        }
        lanes.ahead_held = hold;
        drop(lanes);
        self.ready.notify_all();
    }

    /// Whether `job` is waiting or being done.
    #[cfg(test)]
    pub(crate) fn holds(&self, job: &T) -> bool {
        self.lock().held.contains_key(job)
    }

    /// How many jobs are waiting or being done.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.lock().held.len()
    }
}

/// Runs `work` on each job of `queue` on a thread of its own, until the
/// queue has no one left to ask anything of it.
pub(crate) fn spawn<T: Clone + Eq + Hash + Send + 'static>(
    queue: &Arc<Queue<T>>,
    mut work: impl FnMut(&T, Lane) + Send + 'static,
) {
    let queue: Weak<Queue<T>> = Arc::downgrade(queue);
    std::thread::spawn(move || {
        loop {
            // Held only while working or waiting a little, so the queue
            // goes once whatever asked of it has gone.
            let Some(queue) = queue.upgrade() else {
                return;
            };
            let Some((job, lane)) = queue.take(Duration::from_secs(1)) else {
                continue;
            };
            work(&job, lane);
            queue.finished(&job, lane);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_WAIT: Duration = Duration::from_millis(1);

    #[test]
    fn a_job_is_queued_once_until_it_is_finished() {
        let queue = Queue::new(1);
        assert!(queue.ask("hymn.mp3", Lane::Ahead));
        assert!(
            !queue.ask("hymn.mp3", Lane::Ahead),
            "warmed twice, kept once"
        );
        assert!(
            queue.ask("hymn.mp3", Lane::Now),
            "a view waits: it moves up"
        );
        assert!(!queue.ask("hymn.mp3", Lane::Now));
        assert_eq!(queue.len(), 1);
        let (job, lane) = queue.take(NO_WAIT).unwrap();
        assert_eq!((job, lane), ("hymn.mp3", Lane::Now));
        assert!(!queue.ask("hymn.mp3", Lane::Ahead), "being done: not again");
        assert!(queue.take(NO_WAIT).is_none(), "nothing else waits");
        queue.finished(&job, lane);
        assert!(!queue.holds(&job));
        assert!(queue.ask("hymn.mp3", Lane::Ahead), "finished: asked anew");
    }

    #[test]
    fn what_a_view_waits_on_goes_before_what_is_warmed() {
        let queue = Queue::new(1);
        for job in ["a", "b", "c"] {
            queue.ask(job, Lane::Ahead);
        }
        queue.ask("seen", Lane::Now);
        assert_eq!(queue.take(NO_WAIT), Some(("seen", Lane::Now)));
        assert_eq!(queue.take(NO_WAIT), Some(("a", Lane::Ahead)));
        // One thread on the ahead lane already: the next one waits for a
        // view, and a view's job is still taken.
        assert_eq!(queue.take(NO_WAIT), None);
        queue.ask("seen too", Lane::Now);
        assert_eq!(queue.take(NO_WAIT), Some(("seen too", Lane::Now)));
        queue.finished(&"a", Lane::Ahead);
        // Held, as while a service runs: only what a view waits on.
        queue.hold_ahead(true);
        assert_eq!(queue.take(NO_WAIT), None);
        queue.ask("seen again", Lane::Now);
        assert_eq!(queue.take(NO_WAIT), Some(("seen again", Lane::Now)));
        queue.hold_ahead(false);
        assert_eq!(queue.take(NO_WAIT), Some(("b", Lane::Ahead)));
    }

    #[test]
    fn a_thread_works_through_the_queue_and_goes_with_it() {
        let queue = Queue::new(1);
        let (done, seen) = std::sync::mpsc::channel();
        spawn(&queue, move |job: &u32, lane| {
            let _ = done.send((*job, lane));
        });
        queue.ask(7, Lane::Ahead);
        queue.ask(8, Lane::Now);
        let mut got = [
            seen.recv_timeout(Duration::from_secs(5)).unwrap(),
            seen.recv_timeout(Duration::from_secs(5)).unwrap(),
        ];
        got.sort_by_key(|(job, _)| *job);
        assert_eq!(got, [(7, Lane::Ahead), (8, Lane::Now)]);
        drop(queue);
        // The thread lets go within its patience, and the channel closes.
        assert!(seen.recv_timeout(Duration::from_secs(5)).is_err());
    }
}
