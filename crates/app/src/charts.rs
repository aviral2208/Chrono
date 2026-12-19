use screentime_analytics::Point;
use std::f64::consts::TAU;
use std::fmt::Write;

pub(crate) fn bars(points: &[Point], width: f64, height: f64) -> ([String; 4], u64) {
    let mut paths = [const { String::new() }; 4];
    let buckets: Vec<_> = points
        .iter()
        .map(|p| {
            let t = &p.totals;
            [t.focused_s, t.visible_s, t.hidden_s, t.background_s]
        })
        .collect();
    let peak = buckets
        .iter()
        .map(|b| b.iter().sum::<u64>())
        .max()
        .unwrap_or_default();
    let hours = peak.div_ceil(4 * 3600).max(1) * 4;
    let slot = width / buckets.len().max(1) as f64;
    for (i, bucket) in buckets.iter().enumerate() {
        let x = (i as f64 + 0.22) * slot;
        let mut bottom = height;
        for (path, seconds) in paths.iter_mut().zip(bucket) {
            if *seconds == 0 {
                continue;
            }
            let h = height * (*seconds as f64) / (hours * 3600) as f64;
            let _ = write!(
                path,
                "M{x:.2} {bottom:.2}v-{h:.2}h{:.2}v{h:.2}Z ",
                slot * 0.56
            );
            bottom -= h;
        }
    }
    (paths, hours)
}

pub(crate) fn donut(fractions: &[f64], diameter: f64) -> Vec<String> {
    let cx = diameter / 2.0;
    let cy = diameter / 2.0;
    let r_out = diameter / 2.0;
    let r_in = diameter * 0.36;

    let total: f64 = fractions.iter().sum();
    let mut start_angle = -TAU / 4.0; // 12 o'clock
    let gap = if fractions.len() == 1 { 0.0005 } else { 0.025 }; // small clean visual gap between slices

    fractions
        .iter()
        .map(|&v| {
            let sweep = ((v / total) * TAU - gap).max(0.01);
            let a0 = start_angle + gap * 0.5;
            let a1 = a0 + sweep;
            start_angle += (v / total) * TAU;

            let large_arc = if sweep > std::f64::consts::PI { 1 } else { 0 };
            let (ox0, oy0) = (cx + r_out * a0.cos(), cy + r_out * a0.sin());
            let (ox1, oy1) = (cx + r_out * a1.cos(), cy + r_out * a1.sin());
            let (ix1, iy1) = (cx + r_in * a1.cos(), cy + r_in * a1.sin());
            let (ix0, iy0) = (cx + r_in * a0.cos(), cy + r_in * a0.sin());

            format!(
                "M {ox0:.2} {oy0:.2} A {r_out:.2} {r_out:.2} 0 {large_arc} 1 {ox1:.2} {oy1:.2} \
                 L {ix1:.2} {iy1:.2} A {r_in:.2} {r_in:.2} 0 {large_arc} 0 {ix0:.2} {iy0:.2} Z"
            )
        })
        .collect()
}
