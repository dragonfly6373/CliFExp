use std::io;
use std::thread::{self, JoinHandle};

use crossbeam_channel::{Receiver, Sender};

pub struct RepaintBridge<T> {
    tx: Sender<T>,
    handle: JoinHandle<()>,
}

impl<T: Send + 'static> RepaintBridge<T> {
    pub fn spawn(app_tx: Sender<T>, wake: impl Fn() + Send + 'static) -> io::Result<Self> {
        let (tx, rx) = crossbeam_channel::unbounded::<T>();
        let handle = thread::Builder::new()
            .name("repaint-bridge".into())
            .spawn(move || forward(&rx, &app_tx, &wake))?;
        Ok(Self { tx, handle })
    }

    pub const fn sender(&self) -> &Sender<T> {
        &self.tx
    }

    pub fn join(self) {
        drop(self.tx);
        let _ = self.handle.join();
    }
}

fn forward<T>(rx: &Receiver<T>, app_tx: &Sender<T>, wake: &impl Fn()) {
    for event in rx {
        if app_tx.send(event).is_err() {
            break;
        }
        wake();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    #[test]
    fn forwards_every_event_in_order_and_wakes_once_per_event() {
        let (app_tx, app_rx) = crossbeam_channel::unbounded();
        let wakes = Arc::new(AtomicUsize::new(0));
        let bridge = RepaintBridge::spawn(app_tx, {
            let wakes = Arc::clone(&wakes);
            move || {
                wakes.fetch_add(1, Ordering::SeqCst);
            }
        })
        .expect("bridge");
        let worker_tx = bridge.sender().clone();
        for i in 0..3 {
            worker_tx.send(i).expect("send");
        }
        let got: Vec<i32> = (0..3)
            .map(|_| app_rx.recv_timeout(Duration::from_secs(5)).expect("event"))
            .collect();
        assert_eq!(got, vec![0, 1, 2]);
        drop(worker_tx);
        bridge.join();
        assert_eq!(wakes.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn idle_bridge_never_wakes_and_stops_when_senders_drop() {
        let (app_tx, app_rx) = crossbeam_channel::unbounded::<u8>();
        let wakes = Arc::new(AtomicUsize::new(0));
        let bridge = RepaintBridge::spawn(app_tx, {
            let wakes = Arc::clone(&wakes);
            move || {
                wakes.fetch_add(1, Ordering::SeqCst);
            }
        })
        .expect("bridge");
        thread::sleep(Duration::from_millis(50));
        bridge.join();
        assert_eq!(wakes.load(Ordering::SeqCst), 0);
        assert!(app_rx.try_recv().is_err());
    }

    #[test]
    fn stops_when_the_app_receiver_is_gone() {
        let (app_tx, app_rx) = crossbeam_channel::unbounded::<u8>();
        drop(app_rx);
        let bridge = RepaintBridge::spawn(app_tx, || {}).expect("bridge");
        let tx = bridge.sender().clone();
        let _ = tx.send(1);
        drop(tx);
        bridge.join();
    }
}
