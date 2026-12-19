use std::fmt::Write;

/// Preserve missing intervals instead of drawing lines through them.
pub(crate) fn trend(values: &[Option<f64>]) -> String {
    let peak = values
        .iter()
        .flatten()
        .copied()
        .fold(0., f64::max)
        .max(0.001);
    let mut path = String::new();
    let mut connected = false;
    for (i, v) in values.iter().enumerate() {
        if let Some(value) = v {
            let x = 100. * i as f64 / values.len().saturating_sub(1).max(1) as f64;
            let y = 29. - 27. * value / peak;
            let op = if connected { 'L' } else { 'M' };
            let _ = write!(path, "{op}{x:.2} {y:.2}h0.1 ");
        }
        connected = v.is_some();
    }
    path
}

pub(crate) fn ceiling(seconds: u64) -> u64 {
    let step = seconds.div_ceil(4);
    4 * [
        15, 30, 60, 120, 300, 600, 900, 1200, 1800, 3600, 7200, 10800, 14400, 21600, 43200, 86400,
        172800, 360000, 720000, 1440000,
    ]
    .into_iter()
    .find(|n| *n >= step)
    .unwrap_or(step)
}
