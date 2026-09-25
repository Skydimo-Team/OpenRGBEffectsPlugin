// The native ABI supplies cumulative elapsed seconds, not a frame duration.
#[derive(Default)]
pub(crate) struct FrameClock {
    previous_elapsed: Option<f64>,
}

impl FrameClock {
    pub(crate) fn delta(&mut self, elapsed_seconds: f64) -> f32 {
        if !elapsed_seconds.is_finite() || elapsed_seconds < 0.0 {
            self.previous_elapsed = None;
            return 0.0;
        }
        let previous = self.previous_elapsed.replace(elapsed_seconds);
        previous.map_or(0.0, |value| (elapsed_seconds - value).clamp(0.0, 0.25) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::FrameClock;

    #[test]
    fn cumulative_elapsed_uses_the_difference() {
        let mut clock = FrameClock::default();
        assert_eq!(clock.delta(90.0), 0.0);
        assert!((clock.delta(90.01) - 0.01).abs() < 0.000001);
        assert_eq!(clock.delta(90.01), 0.0);
    }

    #[test]
    fn elapsed_time_is_independent_of_render_rate() {
        for fps in [30, 60, 120] {
            let mut clock = FrameClock::default();
            clock.delta(0.0);
            let total: f32 = (1..=fps).map(|frame| clock.delta(frame as f64 / fps as f64)).sum();
            assert!((total - 1.0).abs() < 0.00001);
        }
    }

    #[test]
    fn discontinuities_never_create_negative_or_unbounded_steps() {
        let mut clock = FrameClock::default();
        clock.delta(10.0);
        assert_eq!(clock.delta(9.0), 0.0);
        assert_eq!(clock.delta(99.0), 0.25);
        assert_eq!(clock.delta(f64::NAN), 0.0);
        assert_eq!(clock.delta(100.0), 0.0);
        assert_eq!(clock.delta(-1.0), 0.0);
    }
}
