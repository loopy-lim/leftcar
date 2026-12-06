use std::{
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};
#[derive(Default)]
pub struct Engines {
    running: Mutex<usize>,
    done: Condvar,
}
pub struct Lease(Arc<Engines>);
impl Engines {
    pub fn track(self: &Arc<Self>) -> Lease {
        *self.running.lock().unwrap() += 1;
        Lease(self.clone())
    }
    pub fn active(&self) -> bool {
        *self.running.lock().unwrap() > 0
    }
    pub fn wait(&self, deadline: Duration) {
        drop(
            self.done
                .wait_timeout_while(self.running.lock().unwrap(), deadline, |n| *n > 0)
                .unwrap(),
        );
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        *self.0.running.lock().unwrap() -= 1;
        self.0.done.notify_all();
    }
}
