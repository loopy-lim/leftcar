use crate::*;
use std::{collections::VecDeque, sync::Condvar, time::Duration};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stalled_reader_never_gets_an_orphan_au() {
        for decoded in [false, true] {
            stalled_generation(decoded);
        }
    }

    #[test]
    fn nonblocking_reader_gets_pending_events_and_observes_disconnect() {
        let (events, rx) = Events::channel();
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        let remaining_sender = events.clone();
        events
            .send(ViewerEvent::Pairing(PairingState::Pending))
            .unwrap();
        drop(events);
        assert!(matches!(rx.try_recv(), Ok(ViewerEvent::Pairing(_))));
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        assert!(matches!(
            rx.recv_timeout(Duration::ZERO),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        remaining_sender
            .send(ViewerEvent::Pairing(PairingState::Pending))
            .unwrap();
        drop(remaining_sender);
        assert!(matches!(rx.try_recv(), Ok(ViewerEvent::Pairing(_))));
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        assert!(matches!(
            rx.recv_timeout(Duration::ZERO),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
    }

    fn stalled_generation(decoded: bool) {
        let (events, rx) = Events::channel();
        for n in [1, 2] {
            let (generation, _) = events.advance();
            events
                .send(ViewerEvent::DecoderConfig(DecoderConfig {
                    generation,
                    codec: VideoCodec::H264,
                    vps: None,
                    sps: Some(vec![n]),
                    pps: None,
                }))
                .unwrap();
            if n == 1 {
                assert!(matches!(rx.recv().unwrap(), ViewerEvent::DecoderConfig(_)));
            }
            if decoded {
                events
                    .send(ViewerEvent::Frame(frame(generation, n.into())))
                    .unwrap();
            } else {
                assert!(events.access_unit(AccessUnit {
                    generation,
                    pts_us: n.into(),
                    keyframe: true,
                    data: vec![]
                }));
            }
        }
        drop(events);
        let mut configured = 0;
        let mut last_au = 0;
        while let Ok(event) = rx.try_recv() {
            match event {
                ViewerEvent::DecoderConfig(c) => configured = c.sps.unwrap()[0] as i64,
                ViewerEvent::AccessUnit(au) => {
                    assert_eq!(au.pts_us, configured);
                    last_au = au.pts_us;
                }
                ViewerEvent::Frame(f) => {
                    assert_eq!(f.pts_us, configured);
                    last_au = f.pts_us;
                }
                other => panic!("unexpected event {other:?}"),
            }
        }
        assert_eq!(last_au, 2);
    }
    fn frame(generation: u64, pts_us: i64) -> DecodedFrame {
        DecodedFrame {
            generation,
            width: 2,
            height: 2,
            y: vec![0; 4],
            y_stride: 2,
            u: vec![0],
            u_stride: 1,
            v: vec![0],
            v_stride: 1,
            pts_us,
        }
    }
    #[test]
    fn paused_reader_gets_latest_pending_frame() {
        let (events, rx) = Events::channel();
        events
            .send(ViewerEvent::Pairing(PairingState::Pending))
            .unwrap();
        for pts_us in 0..1000 {
            events.send(ViewerEvent::Frame(frame(0, pts_us))).unwrap();
        }
        drop(events);
        assert!(matches!(rx.recv().unwrap(), ViewerEvent::Pairing(_)));
        assert!(matches!(
            rx.recv().unwrap(),
            ViewerEvent::Frame(DecodedFrame { pts_us: 999, .. })
        ));
        assert!(rx.recv().is_err());
    }
}

#[derive(Default)]
struct Pending {
    generation: u64,
    queue: VecDeque<ViewerEvent>,
    senders_closed: bool,
    receiver_closed: bool,
}
impl Pending {
    fn waiting(&self) -> bool {
        self.queue.is_empty() && !self.senders_closed
    }
}

#[derive(Default)]
struct Channel {
    pending: Mutex<Pending>,
    ready: Condvar,
}

#[derive(Default)]
pub struct EventReceiver(Option<Arc<Channel>>);

impl EventReceiver {
    pub fn try_recv(&self) -> Result<ViewerEvent, mpsc::TryRecvError> {
        let channel = self.0.as_ref().ok_or(mpsc::TryRecvError::Disconnected)?;
        let mut p = channel.pending.lock().unwrap();
        p.queue.pop_front().ok_or(if p.senders_closed {
            mpsc::TryRecvError::Disconnected
        } else {
            mpsc::TryRecvError::Empty
        })
    }

    pub fn recv(&self) -> Result<ViewerEvent, mpsc::RecvError> {
        let channel = self.0.as_ref().ok_or(mpsc::RecvError)?;
        let mut p = channel
            .ready
            .wait_while(channel.pending.lock().unwrap(), |p| p.waiting())
            .unwrap();
        p.queue.pop_front().ok_or(mpsc::RecvError)
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Result<ViewerEvent, mpsc::RecvTimeoutError> {
        let channel = self
            .0
            .as_ref()
            .ok_or(mpsc::RecvTimeoutError::Disconnected)?;
        let (mut p, _) = channel
            .ready
            .wait_timeout_while(channel.pending.lock().unwrap(), timeout, |p| p.waiting())
            .unwrap();
        p.queue.pop_front().ok_or(if p.senders_closed {
            mpsc::RecvTimeoutError::Disconnected
        } else {
            mpsc::RecvTimeoutError::Timeout
        })
    }
}

impl Drop for EventReceiver {
    fn drop(&mut self) {
        if let Some(channel) = &self.0 {
            let mut p = channel.pending.lock().unwrap();
            p.receiver_closed = true;
            p.queue.clear();
        }
    }
}

struct Senders(Arc<Channel>);

impl Drop for Senders {
    fn drop(&mut self) {
        self.0.pending.lock().unwrap().senders_closed = true;
        self.0.ready.notify_all();
    }
}

#[derive(Clone)]
pub(crate) struct Events(Arc<Senders>);

impl Events {
    pub fn channel() -> (Self, EventReceiver) {
        let channel = Arc::new(Channel::default());
        (
            Self(Arc::new(Senders(channel.clone()))),
            EventReceiver(Some(channel)),
        )
    }
    pub fn advance(&self) -> (u64, u64) {
        let mut p = self.channel_ref().pending.lock().unwrap();
        p.generation += 1;
        let mut dropped = 0;
        p.queue.retain(|e| match e {
            ViewerEvent::AccessUnit(_) => {
                dropped += 1;
                false
            }
            ViewerEvent::Frame(_) | ViewerEvent::DecoderConfig(_) => false,
            _ => true,
        });
        (p.generation, dropped)
    }
    pub fn current(&self, generation: u64) -> bool {
        self.channel_ref().pending.lock().unwrap().generation == generation
    }
    pub fn send(&self, event: ViewerEvent) -> Result<(), ()> {
        let channel = self.channel_ref();
        let mut p = channel.pending.lock().unwrap();
        if p.receiver_closed {
            return Err(());
        }
        if matches!(&event, ViewerEvent::Frame(f) if f.generation != p.generation) {
            return Ok(());
        }
        let q = &mut p.queue;
        if matches!(
            event,
            ViewerEvent::Frame(_) | ViewerEvent::Stats(_) | ViewerEvent::InputStatus { .. }
        ) {
            let kind = std::mem::discriminant(&event);
            if let Some(i) = q
                .iter()
                .enumerate()
                .rev()
                .take_while(|(_, e)| {
                    !matches!(
                        e,
                        ViewerEvent::Terminated { .. } | ViewerEvent::StreamStarted { .. }
                    )
                })
                .find_map(|(i, e)| (std::mem::discriminant(e) == kind).then_some(i))
            {
                q.remove(i);
            }
        }
        q.push_back(event);
        drop(p);
        channel.ready.notify_one();
        Ok(())
    }
    pub fn access_unit(&self, au: AccessUnit) -> bool {
        let channel = self.channel_ref();
        let mut p = channel.pending.lock().unwrap();
        if p.receiver_closed || au.generation != p.generation {
            return false;
        }
        let q = &mut p.queue;
        if q.iter()
            .filter(|e| matches!(e, ViewerEvent::AccessUnit(_)))
            .count()
            >= 8
        {
            return false;
        }
        q.push_back(ViewerEvent::AccessUnit(au));
        drop(p);
        channel.ready.notify_one();
        true
    }
    fn channel_ref(&self) -> &Channel {
        &self.0.as_ref().0
    }
}
