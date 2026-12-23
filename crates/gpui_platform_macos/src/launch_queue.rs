//! The launch's main-thread tasks, run ahead of AppKit's loop (neiii/faim-http#1777).
//!
//! `App::open_window` makes a window in a main-thread task, not in the call. The tasks an
//! app's launch callback spawns would wait for `[NSApp run]`, which does tens of
//! milliseconds of AppKit's own work before it reaches the main queue, and a pass of the
//! run loop ahead of `run` does the same work first. So the tasks wait here instead while
//! the callback runs. An app that called `defer_initial_window_show` then has them run in
//! order until its first window has shown, as if the callback had opened it, and what is
//! left goes to the main queue as it would have.

use std::{cell::RefCell, collections::VecDeque, time::Duration};

use gpui::{ActivityGuard, PlatformDispatcher, Priority, RunnableVariant};

use crate::AppleDispatcher;

thread_local! {
    /// The main thread's tasks in line while the app launches, `None` before and after.
    static LAUNCH: RefCell<Option<VecDeque<RunnableVariant>>> = const { RefCell::new(None) };
}

/// Apple's dispatcher, but the main thread's own tasks wait in line while the app launches.
pub(crate) struct LaunchDispatcher(AppleDispatcher);

impl LaunchDispatcher {
    pub(crate) fn new() -> Self {
        Self(AppleDispatcher::new())
    }
}

impl PlatformDispatcher for LaunchDispatcher {
    fn is_main_thread(&self) -> bool {
        self.0.is_main_thread()
    }

    fn dispatch(&self, runnable: RunnableVariant, priority: Priority) {
        self.0.dispatch(runnable, priority);
    }

    fn dispatch_on_main_thread(&self, runnable: RunnableVariant, priority: Priority) {
        // Only the main thread ever holds a line, so a task another thread wakes goes to
        // the main queue.
        let passed = LAUNCH.with(|launch| match launch.borrow_mut().as_mut() {
            Some(line) => {
                line.push_back(runnable);
                None
            }
            None => Some(runnable),
        });
        if let Some(runnable) = passed {
            self.0.dispatch_on_main_thread(runnable, priority);
        }
    }

    fn dispatch_after(&self, duration: Duration, runnable: RunnableVariant) {
        self.0.dispatch_after(duration, runnable);
    }

    fn spawn_realtime(&self, f: Box<dyn FnOnce() + Send>) {
        self.0.spawn_realtime(f);
    }

    fn prevent_app_nap(&self, reason: &str) -> ActivityGuard {
        self.0.prevent_app_nap(reason)
    }
}

/// Holds the main-thread tasks spawned on this thread from here on.
pub(crate) fn hold() {
    LAUNCH.with(|launch| *launch.borrow_mut() = Some(VecDeque::new()));
}

/// Runs the held tasks, and those they spawn, in order while `waiting`, then hands the
/// rest to the main queue and holds no more.
pub(crate) fn run_while(waiting: impl Fn() -> bool) {
    while waiting() {
        // The borrow ends before the task runs, as it may spawn another.
        let task = LAUNCH.with(|launch| launch.borrow_mut().as_mut()?.pop_front());
        let Some(task) = task else {
            break;
        };
        // As the main queue's trampoline runs one.
        let meta = task.metadata();
        gpui::profiler::update_running_task(meta.spawned, meta.location);
        task.run();
        gpui::profiler::save_task_timing();
    }
    let rest = LAUNCH.with(|launch| launch.borrow_mut().take());
    for task in rest.into_iter().flatten() {
        AppleDispatcher::new().dispatch_on_main_thread(task, Priority::default());
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc, sync::Arc};

    use gpui::ForegroundExecutor;

    use super::*;

    /// Each test has a thread of its own, which holds a line as the main thread does.
    #[test]
    fn held_tasks_run_in_order_with_those_they_spawn_until_the_wait_ends() {
        let executor = ForegroundExecutor::new(Arc::new(LaunchDispatcher::new()));
        let ran = Rc::new(RefCell::new(Vec::new()));
        let shown = Rc::new(Cell::new(false));
        hold();
        executor
            .spawn({
                let (executor, ran, shown) = (executor.clone(), ran.clone(), shown.clone());
                async move {
                    ran.borrow_mut().push("made");
                    executor
                        .spawn(async move {
                            ran.borrow_mut().push("shown");
                            shown.set(true);
                        })
                        .detach();
                }
            })
            .detach();
        let after = ran.clone();
        executor
            .spawn(async move { after.borrow_mut().push("spawned second") })
            .detach();
        assert!(ran.borrow().is_empty(), "nothing runs while it is held");
        run_while(|| !shown.get());
        assert_eq!(*ran.borrow(), ["made", "spawned second", "shown"]);
        assert!(LAUNCH.with(|launch| launch.borrow().is_none()));
    }

    #[test]
    fn a_wait_nothing_ends_stops_once_no_task_is_left() {
        hold();
        run_while(|| true);
        assert!(LAUNCH.with(|launch| launch.borrow().is_none()));
    }
}
