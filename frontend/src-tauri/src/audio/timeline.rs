use std::collections::VecDeque;

// Each queue starts at the shared read cursor. Capture timestamps denote
// callback ends. Keep contiguous samples through normal callback jitter.
#[derive(Default)]
struct Track {
    samples: VecDeque<f32>,
    next: Option<u64>,
}

impl Track {
    fn push(&mut self, cursor: u64, end: u64, data: &[f32], jitter: u64) {
        let observed = end.saturating_sub(data.len() as u64);
        let start = self
            .next
            .filter(|n| n.abs_diff(observed) <= jitter)
            .unwrap_or(observed);
        let buffered = cursor + self.samples.len() as u64;
        let skipped = buffered.saturating_sub(start) as usize;
        if skipped >= data.len() {
            return;
        }
        if start > buffered {
            self.samples.resize((start - cursor) as usize, 0.0);
        }
        self.samples.extend(&data[skipped..]);
        self.next = Some(cursor + self.samples.len() as u64);
    }

    fn take(&mut self, count: usize) -> Vec<f32> {
        let mut samples: Vec<_> = self
            .samples
            .drain(..count.min(self.samples.len()))
            .collect();
        samples.resize(count, 0.0);
        samples
    }
}

pub(super) struct Timeline {
    rate: u32,
    cursor: u64,
    latest: u64,
    mic: Track,
    system: Track,
}

impl Timeline {
    pub(super) fn new(rate: u32) -> Self {
        Self {
            rate,
            cursor: 0,
            latest: 0,
            mic: Track::default(),
            system: Track::default(),
        }
    }

    pub(super) fn advance(&mut self, seconds: f64) {
        self.latest = self.latest.max((seconds * self.rate as f64).round() as u64);
    }

    pub(super) fn push(&mut self, microphone: bool, seconds: f64, data: &[f32]) {
        let end = (seconds * self.rate as f64).round() as u64;
        self.latest = self.latest.max(end);
        let track = if microphone {
            &mut self.mic
        } else {
            &mut self.system
        };
        track.push(self.cursor, end, data, self.rate as u64 / 12);
    }

    // Leave 200 ms for the slower device. A missing WASAPI callback during
    // silence must neither stall the other device nor advance time twice.
    pub(super) fn take(&mut self, stop: Option<f64>) -> Option<(f64, Vec<f32>, Vec<f32>)> {
        let rate = self.rate as u64;
        let limit = stop
            .map(|t| (t * rate as f64).round() as u64)
            .unwrap_or_else(|| self.latest.saturating_sub(rate / 5));
        let count = (rate / 20).min(limit.saturating_sub(self.cursor));
        if count == 0 || (stop.is_none() && count < rate / 20) {
            return None;
        }
        let start = self.cursor as f64 / rate as f64;
        self.cursor += count;
        Some((
            start,
            self.mic.take(count as usize),
            self.system.take(count as usize),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simultaneous_sources_have_one_clock() {
        for seconds in [300, 2400, 5400] {
            let mut timeline = Timeline::new(1000);
            for i in 1..=seconds * 10 {
                let t = i as f64 / 10.0;
                timeline.push(false, t, &[2.; 100]);
                timeline.push(true, t + 0.002, &[1.; 100]);
                while let Some((start, mic, system)) = timeline.take(None) {
                    assert!(start < t);
                    if start > 0.0 {
                        assert_eq!(mic, [1.; 50]);
                    }
                    assert_eq!(system, [2.; 50]);
                }
            }
            while timeline.take(Some(seconds as f64)).is_some() {}
            assert_eq!(timeline.cursor, seconds * 1000);
        }
    }

    #[test]
    fn missing_source_returns_without_replaying_old_audio() {
        let mut timeline = Timeline::new(1000);
        timeline.push(false, 0.1, &[2.; 100]);
        timeline.push(true, 0.5, &[1.; 500]);
        while timeline.take(None).is_some() {}
        timeline.push(false, 0.5, &[3.; 100]);
        let mut tail = vec![];
        while let Some((_, mic, sys)) = timeline.take(Some(0.475)) {
            assert!(mic.iter().all(|v| *v == 1.));
            tail.extend(sys);
        }
        assert_eq!(tail[..100], [0.; 100]);
        assert_eq!(tail[100..], [3.; 75]);
        assert!(timeline.take(Some(0.475)).is_none());
    }

    #[test]
    fn staggered_callbacks_preserve_the_final_partial_window() {
        let mut timeline = Timeline::new(48000);
        for i in 1..=100 {
            timeline.push(true, i as f64 / 100., &[1.; 480]);
            if i % 5 == 0 {
                timeline.push(false, i as f64 / 100., &[2.; 2400]);
            }
            while let Some((_, mic, system)) = timeline.take(None) {
                assert_eq!(mic, [1.; 2400]);
                assert_eq!(system, [2.; 2400]);
            }
        }
        timeline.advance(1.35);
        while timeline.take(None).is_some() {}
        assert_eq!(timeline.cursor, 55200);
        while timeline.take(Some(1.375)).is_some() {}
        assert_eq!(timeline.cursor, 66000);
    }
}
