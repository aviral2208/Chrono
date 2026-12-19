//! Identity retention under churn.
use screentime_collector::MinuteAggregator;
use screentime_core::{AppId, ProcStats};
use screentime_storage::Storage;
#[test]
fn churn_bounds_disposable_identities() {
    let mut agg = MinuteAggregator::new();
    let mut writer = Storage::open_in_memory().unwrap();
    let t = chrono::DateTime::UNIX_EPOCH;
    for i in 0..100_000 {
        let path = std::path::PathBuf::from(format!("{i}.exe"));
        let obs = ProcStats {
            pid: 1,
            exe_path: path.clone(),
            cpu_percent: 1.,
            gpu_percent: None,
            mem_bytes: 1,
        };
        agg.record_resource_sample(t, &[obs], None, false);
    }
    let excluded = agg.cached_paths();
    for i in 0..2049 {
        let path = std::path::PathBuf::from(format!("{i}.exe"));
        agg.remember_path(&AppId::from_exe_path(&path), &path);
        agg.record_resource_sample(
            t,
            &[ProcStats {
                pid: 1,
                exe_path: path,
                cpu_percent: 1.,
                gpu_percent: None,
                mem_bytes: 1,
            }],
            None,
            true,
        );
    }
    let rows = agg.drain_all();
    writer.write_minute_buckets(&rows).unwrap();
    writer.write_minute_buckets(&rows[..1]).unwrap();
    assert_eq!(
        writer
            .query_range(screentime_storage::QueryGranularity::Minute, 0, 60, None)
            .unwrap()
            .len(),
        2049
    );
    println!(
        "excluded={excluded} paths={} ids={}",
        agg.cached_paths(),
        writer.cached_ids()
    );
    assert_eq!(excluded, 0);
    assert!(agg.cached_paths() <= 1024);
    assert!(writer.cached_ids() <= 1024);
}
