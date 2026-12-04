//! Zero-allocation flight recorder and overload meter for the audio thread (Stage 2).

use combine_api::console::OverloadMeter;

/// A single block-timing record written on the audio thread without allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlockTimingRecord {
    pub frame: u64,
    pub work_ns: u64,
    pub budget_ns: u64,
    pub overloaded: bool,
}

/// Fixed-capacity ring buffer holding recent block timings.
///
/// Capacity is fixed at compile time (`N`) so `record` never allocates.
pub struct FlightRecorder<const N: usize = 256> {
    records: [BlockTimingRecord; N],
    head: usize,
    len: usize,
    overload: OverloadMeter,
}

impl<const N: usize> FlightRecorder<N> {
    pub const fn new() -> Self {
        Self {
            records: [BlockTimingRecord {
                frame: 0,
                work_ns: 0,
                budget_ns: 0,
                overloaded: false,
            }; N],
            head: 0,
            len: 0,
            overload: OverloadMeter {
                overloaded: false,
                overload_count: 0,
                busy_ratio: 0.0,
            },
        }
    }

    /// Record a completed audio block. Never allocates.
    pub fn record_block(&mut self, frame: u64, work_ns: u64, budget_ns: u64) {
        let overloaded = budget_ns > 0 && work_ns > budget_ns;
        self.overload.overloaded = overloaded;
        if overloaded {
            self.overload.overload_count = self.overload.overload_count.saturating_add(1);
        }
        self.overload.busy_ratio = if budget_ns > 0 {
            work_ns as f32 / budget_ns as f32
        } else {
            0.0
        };

        if N > 0 {
            self.records[self.head] = BlockTimingRecord {
                frame,
                work_ns,
                budget_ns,
                overloaded,
            };
            self.head = (self.head + 1) % N;
            if self.len < N {
                self.len += 1;
            }
        }
    }

    #[inline]
    pub const fn overload(&self) -> OverloadMeter {
        self.overload
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl<const N: usize> Default for FlightRecorder<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// Serializable flight-recorder dump (formatted with `std::fmt::Write`, zero `serde` dep).
#[derive(Debug, Clone, PartialEq)]
pub struct FlightDump {
    pub trigger: &'static str,
    pub overload: OverloadMeter,
    pub records_count: usize,
}

impl FlightDump {
    pub fn from_recorder<const N: usize>(trigger: &'static str, rec: &FlightRecorder<N>) -> Self {
        Self {
            trigger,
            overload: rec.overload(),
            records_count: rec.len(),
        }
    }

    pub fn to_json(&self) -> String {
        use std::fmt::Write;
        let mut out = String::with_capacity(160);
        let _ = write!(
            out,
            "{{\"trigger\":\"{}\",\"overloaded\":{},\"overload_count\":{},\"busy_ratio\":{:.4},\"records_count\":{}}}",
            self.trigger,
            self.overload.overloaded,
            self.overload.overload_count,
            self.overload.busy_ratio,
            self.records_count
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_overload_and_wraps_ring() {
        let mut fr: FlightRecorder<4> = FlightRecorder::new();
        assert!(fr.is_empty());

        fr.record_block(0, 500_000, 1_000_000);
        assert!(!fr.overload().overloaded);
        assert_eq!(fr.overload().overload_count, 0);
        assert!((fr.overload().busy_ratio - 0.5).abs() < 1e-6);

        fr.record_block(256, 1_500_000, 1_000_000);
        assert!(fr.overload().overloaded);
        assert_eq!(fr.overload().overload_count, 1);

        for i in 2..6 {
            fr.record_block(i * 256, 200_000, 1_000_000);
        }
        assert_eq!(fr.len(), 4);
        assert!(!fr.overload().overloaded);
        assert_eq!(fr.overload().overload_count, 1);
    }
}
