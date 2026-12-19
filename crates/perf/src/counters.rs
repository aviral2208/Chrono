//! Single-threaded measurement. Keep TLS counters allocation-free, even during teardown.
use screentime_core::{BatteryInfo, Hwnd, ProcStats, WindowInfo};
use screentime_probe::{ProbeError, ResourceProbe, WindowProbe};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Allocations {
    pub count: u64,
    pub bytes: u64,
    pub net: i64,
}
thread_local! {
 static ACTIVE:Cell<Option<Allocations>>=const {Cell::new(None)};
}
struct Counting;
#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn account(added: usize, removed: usize) {
    let _ = ACTIVE.try_with(|a| {
        if let Some(mut value) = a.get() {
            value.count += u64::from(added != 0);
            value.bytes += added as u64;
            value.net += added as i64 - removed as i64;
            a.set(Some(value));
        }
    });
}

// SAFETY: All calls preserve System's pointer and layout contract. The bookkeeping
// uses only primitive thread-local cells and never calls the allocator recursively.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        // SAFETY: The caller supplies a valid, nonzero layout.
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            account(l.size(), 0);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        // SAFETY: Forward the original valid layout to the backing allocator.
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            account(l.size(), 0);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: The pointer was allocated by System with this layout.
        unsafe { System.dealloc(p, l) };
        account(0, l.size());
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        // SAFETY: The original System allocation, layout, and requested size are unchanged.
        let q = unsafe { System.realloc(p, l, size) };
        if !q.is_null() {
            account(size, l.size());
        }
        q
    }
}

#[derive(Default, Debug, PartialEq)]
pub(crate) struct Calls {
    pub idle: Cell<u64>,
    pub snapshot: Cell<u64>,
    pub foreground: Cell<u64>,
    pub tool_owner: Cell<u64>,
    pub process: Cell<u64>,
    pub battery: Cell<u64>,
}
pub(crate) struct Counted<'a, P>(pub P, pub &'a Calls);
fn bump(c: &Cell<u64>) {
    c.set(c.get() + 1);
}
impl<P: WindowProbe> WindowProbe for Counted<'_, P> {
    fn tool_owner(&self, hwnd: Hwnd) -> Option<std::path::PathBuf> {
        bump(&self.1.tool_owner);
        self.0.tool_owner(hwnd)
    }
    fn idle_time(&self) -> Result<Duration, ProbeError> {
        bump(&self.1.idle);
        self.0.idle_time()
    }
    fn snapshot(&self) -> Result<Vec<WindowInfo>, ProbeError> {
        bump(&self.1.snapshot);
        self.0.snapshot()
    }
    fn foreground(&self) -> Result<Option<Hwnd>, ProbeError> {
        bump(&self.1.foreground);
        self.0.foreground()
    }
}
impl<P: ResourceProbe> ResourceProbe for Counted<'_, P> {
    fn process_stats(&mut self) -> Result<Vec<ProcStats>, ProbeError> {
        bump(&self.1.process);
        self.0.process_stats()
    }
    fn battery(&self) -> Result<BatteryInfo, ProbeError> {
        bump(&self.1.battery);
        self.0.battery()
    }
}

pub(crate) struct Meter {
    counting: bool,
    start: Cell<Instant>,
    times: RefCell<Vec<u64>>,
    totals: Cell<Allocations>,
}
impl Meter {
    pub fn new(counting: bool, ticks: u64) -> Self {
        Self {
            counting,
            start: Cell::new(Instant::now()),
            times: RefCell::new(Vec::with_capacity(ticks as usize)),
            totals: Cell::default(),
        }
    }
    pub fn begin(&self) {
        if self.counting {
            ACTIVE.set(Some(self.totals.get()))
        } else {
            self.start.set(Instant::now())
        }
    }
    pub fn end(&self) {
        if self.counting {
            if let Some(a) = ACTIVE.replace(None) {
                self.totals.set(a);
            }
        } else {
            let elapsed = self.start.get().elapsed();
            self.times.borrow_mut().push(elapsed.as_nanos() as u64);
        }
    }
    pub fn allocations(&self) -> Allocations {
        self.totals.get()
    }
    pub fn latency(&self) -> [f64; 4] {
        let mut ns = self.times.borrow_mut();
        ns.sort_unstable();
        let percentile = |p: usize| ns[(ns.len() * p).div_ceil(100) - 1] as f64 / 1000.0;
        [
            ns.iter().sum::<u64>() as f64 / ns.len() as f64 / 1000.0,
            percentile(50),
            percentile(95),
            percentile(99),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requested_bytes_and_free() {
        let meter = Meter::new(true, 1);
        meter.begin();
        let bytes = std::hint::black_box(vec![0_u8; 512]);
        drop(bytes);
        meter.end();
        assert_eq!(
            meter.allocations(),
            Allocations {
                count: 1,
                bytes: 512,
                net: 0
            }
        );
    }
    #[test]
    fn nearest_rank_in_microseconds() {
        let m = Meter::new(false, 100);
        m.times
            .borrow_mut()
            .extend((1..=100).rev().map(|n| n * 1000));
        assert_eq!(m.latency(), [50.5, 50.0, 95.0, 99.0]);
    }
}
