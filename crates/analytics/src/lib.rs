//! Pure reporting over non-overlapping UTC observations.
mod summary;
pub use summary::{summary, Metric};
mod comparison;
pub use comparison::{Comparison, Ranges, Window};
mod series;
pub use series::Point;
mod ranking;
pub use ranking::rank;
mod detail;
pub use detail::Detail;
mod heatmap;
pub use heatmap::heatmap;
mod timeline;
pub use timeline::timeline;
