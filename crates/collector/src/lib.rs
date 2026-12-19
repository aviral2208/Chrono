//! Sampling loop, injectable clock, and 1-minute aggregation for `screentime`.

pub mod aggregator;
pub mod clock;
pub mod runner;
pub mod sink;

pub use aggregator::{floor_to_minute_ts, MinuteAggregator};
pub use clock::{Clock, FakeClock, SystemClock};
pub use runner::{install_ctrlc_channel, BucketSink, Collector, CollectorConfig, CollectorError};
