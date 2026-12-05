use crate::*;
use std::collections::VecDeque;

#[derive(Clone, Default)]
pub(crate) struct Inputs(Arc<Mutex<Option<Pending>>>);
#[derive(Default)]
struct Pending {
    enabled: bool,
    batch: Batch,
}
#[derive(Default)]
pub(crate) struct Batch {
    pub events: VecDeque<InputEvent>,
    pub presented: u64,
    pub status: Option<bool>,
}
impl Inputs {
    pub fn activate(&self) {
        *self.0.lock().unwrap() = Some(Pending::default());
    }
    pub fn stop(&self) {
        *self.0.lock().unwrap() = None;
    }
    pub fn reproof(&self) {
        if let Some(p) = self.0.lock().unwrap().as_mut() {
            *p = Pending::default();
        }
    }
    pub fn permission(&self, enabled: bool) {
        if let Some(p) = self.0.lock().unwrap().as_mut() {
            p.enabled = enabled;
            if !enabled {
                p.batch.events.clear();
            }
        }
    }
    pub fn take_ready(&self, reliable_ready: bool) -> Option<Batch> {
        let mut lock = self.0.lock().unwrap();
        let batch = &mut lock.as_mut()?.batch;
        let mut next = Batch {
            presented: std::mem::take(&mut batch.presented),
            status: batch.status.take(),
            ..Batch::default()
        };
        let mut ready = reliable_ready;
        while let Some(i) = batch.events.iter().position(|e| {
            ready || matches!(e, InputEvent::PointerMove { .. } | InputEvent::ReleaseAll)
        }) {
            let e = batch.events.remove(i).unwrap();
            ready &= matches!(e, InputEvent::PointerMove { .. });
            next.events.push_back(e);
        }
        Some(next)
    }
    pub fn presented(&self) {
        if let Some(b) = self.0.lock().unwrap().as_mut() {
            b.batch.presented = b.batch.presented.saturating_add(1);
        }
    }
    pub fn status(&self, on: bool) {
        if let Some(b) = self.0.lock().unwrap().as_mut() {
            b.batch.status = Some(on);
        }
    }
    pub fn input(&self, event: InputEvent) -> Result<(), EngineError> {
        let mut batch = self.0.lock().unwrap();
        let pending = batch
            .as_mut()
            .ok_or_else(|| EngineError::State("no active stream".into()))?;
        if !pending.enabled && !matches!(event, InputEvent::ReleaseAll) {
            return Ok(());
        }
        let b = &mut pending.batch;
        let is_move = |e: &InputEvent| matches!(e, InputEvent::PointerMove { .. });
        match event {
            InputEvent::ReleaseAll => b.events.clear(),
            InputEvent::PointerMove { .. } => b.events.retain(|e| !is_move(e)),
            InputEvent::Text(text) => {
                let room = 64 - b.events.iter().filter(|e| !is_move(e)).count();
                let mut rest = text.as_str();
                let mut chunks = Vec::new();
                while !rest.is_empty() {
                    if chunks.len() == room {
                        return Err(EngineError::State("reliable input queue full".into()));
                    }
                    let n = rest.floor_char_boundary(rest.len().min(400));
                    let (chunk, tail) = rest.split_at(n);
                    chunks.push(InputEvent::Text(chunk.into()));
                    rest = tail;
                }
                b.events.extend(chunks);
                return Ok(());
            }
            _ if b.events.len() >= 64 && b.events.iter().filter(|e| !is_move(e)).count() >= 64 => {
                return Err(EngineError::State("reliable input queue full".into()));
            }
            _ => {}
        }
        b.events.push_back(event);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_reliable_queue_preserves_keys_and_latest_move() {
        let queue = Inputs::default();
        queue.activate();
        queue.permission(true);
        for key_code in 0..64 {
            queue
                .input(InputEvent::Key {
                    key_code,
                    meta_state: 0,
                    down: true,
                    repeat: 0,
                })
                .unwrap();
        }
        for x in 0..100 {
            queue
                .input(InputEvent::PointerMove {
                    x,
                    y: 0,
                    buttons: 0,
                })
                .unwrap();
        }
        assert!(queue.input(InputEvent::Text("over cap".into())).is_err());
        let mut moves = queue.take_ready(false).unwrap().events;
        assert!(matches!(
            moves.pop_front(),
            Some(InputEvent::PointerMove { x: 99, .. })
        ));
        assert!(moves.is_empty());
        for n in 0..64 {
            let mut batch = queue.take_ready(true).unwrap().events;
            assert!(
                matches!(batch.pop_front(), Some(InputEvent::Key {key_code, ..}) if key_code == n)
            );
            assert!(batch.is_empty());
        }
    }
    #[test]
    fn pointer_flood_releases_in_one_flush() {
        let queue = Inputs::default();
        queue.activate();
        queue.permission(true);
        for x in 0..2000 {
            queue
                .input(InputEvent::PointerMove {
                    x,
                    y: 0,
                    buttons: 1,
                })
                .unwrap();
            queue.presented();
        }
        queue.input(InputEvent::ReleaseAll).unwrap();
        let batch = queue.take_ready(false).unwrap();
        assert_eq!(batch.presented, 2000);
        assert!(matches!(
            batch.events.as_slices(),
            ([InputEvent::ReleaseAll], [])
        ));
    }
}
