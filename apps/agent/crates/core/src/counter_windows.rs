//! Performance counters of Windows. Whoever is in the group Performance Log Users may read them, as the
//! agent is.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Performance::{
    PDH_FMT, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};
use windows::core::PCWSTR;

/// Counters that are read together.
pub(crate) struct Counters<const N: usize> {
    query: PDH_HQUERY,
    counters: [PDH_HCOUNTER; N],
}

// SAFETY: a query belongs to no thread.
unsafe impl<const N: usize> Send for Counters<N> {}

impl<const N: usize> Counters<N> {
    pub(crate) fn open(paths: [PCWSTR; N]) -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: the query outlives the call.
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != ERROR_SUCCESS.0 {
            return None;
        }
        // From here on, dropping it closes the query.
        let mut this = Self {
            query,
            counters: [PDH_HCOUNTER::default(); N],
        };
        for (path, counter) in paths.into_iter().zip(&mut this.counters) {
            // SAFETY: the query is open, and the paths are constant.
            if unsafe { PdhAddEnglishCounterW(query, path, 0, counter) } != ERROR_SUCCESS.0 {
                return None;
            }
        }
        Some(this)
    }

    /// For each counter, the name of each thing that it counts for, and its value. Nothing for those that
    /// need a reading before.
    pub(crate) fn read(&self) -> [Vec<(String, f64)>; N] {
        // SAFETY: the query is open.
        if unsafe { PdhCollectQueryData(self.query) } != ERROR_SUCCESS.0 {
            return std::array::from_fn(|_| Vec::new());
        }
        self.counters.map(values)
    }
}

impl<const N: usize> Drop for Counters<N> {
    fn drop(&mut self) {
        // SAFETY: nothing uses the query afterwards.
        unsafe { PdhCloseQuery(self.query) };
    }
}

fn values(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
    const ITEM: usize = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    /// A processor that is faster than its base clock is at more than 100%.
    const PDH_FMT_NOCAP100: u32 = 0x8000;

    let format = PDH_FMT(PDH_FMT_DOUBLE.0 | PDH_FMT_NOCAP100);
    let (mut bytes, mut count) = (0, 0);
    // SAFETY: without a buffer, this only asks for the size.
    let asked =
        unsafe { PdhGetFormattedCounterArrayW(counter, format, &mut bytes, &mut count, None) };
    if asked != PDH_MORE_DATA {
        return Vec::new();
    }
    // The names stand behind the items, in the same buffer.
    let room = (bytes as usize).div_ceil(ITEM);
    let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); room];
    // SAFETY: the buffer has at least as many bytes as `bytes` says.
    let read = unsafe {
        let start = Some(items.as_mut_ptr());
        PdhGetFormattedCounterArrayW(counter, format, &mut bytes, &mut count, start)
    };
    if read != ERROR_SUCCESS.0 {
        return Vec::new();
    }
    let items = items.iter().take(count as usize);
    let items = items.filter(|item| item.FmtValue.CStatus == ERROR_SUCCESS.0);
    // SAFETY: Windows filled in the names, which end with a zero in the buffer that is still there, and
    // the values as the kind that was asked for.
    let values = items.filter_map(|item| unsafe {
        let name = item.szName.to_string().ok()?;
        Some((name, item.FmtValue.Anonymous.doubleValue))
    });
    values.collect()
}
