//! Row geometry for windowed lists. Owners commit a candidate index with its View frame.
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

pub const MAX_ROWS: usize = crate::protocol::limits::LIST_ROWS;
const MAX_HEIGHT: f64 = 16_384.0;
/// How far the measured mean may drift from the estimate before unmeasured rows move.
const ESTIMATE_SLACK: f64 = 1.0;

pub(crate) fn item_key(value: &str) -> String {
    format!("key:{}", serde_json::to_string(value).unwrap())
}

pub(crate) fn decode_item_keys(value: &serde_json::Value) -> Result<Vec<String>, String> {
    let list = value.as_array().ok_or("VIEW_LIST: invalid itemKeys")?;
    if list.len() > MAX_ROWS {
        return Err("VIEW_LIST: too many itemKeys".into());
    }
    let mut keys = Vec::with_capacity(list.len());
    let mut seen = HashSet::with_capacity(list.len());
    let mut approx_bytes = 2usize;
    for entry in list {
        let key = entry.as_str().ok_or("VIEW_LIST: invalid itemKeys")?;
        approx_bytes = approx_bytes.saturating_add(key.len() + 3);
        if approx_bytes > crate::protocol::limits::ITEM_KEY_BYTES {
            return Err("VIEW_LIST: itemKeys budget exceeded".into());
        }
        // JSON escapes at most six bytes per input byte. Short keys fit even
        // after escaping, so validating a roster need not serialize each one.
        const ALWAYS_FITS: usize = (256 - "key:\"\"".len()) / 6;
        if (key.len() > ALWAYS_FITS && item_key(key).len() > 256) || !seen.insert(key) {
            return Err("VIEW_LIST: invalid or duplicate itemKey".into());
        }
        keys.push(key.to_owned());
    }
    Ok(keys)
}

#[derive(Clone, Debug)]
pub struct ListMetrics {
    estimate: f64,
    measured: Vec<Option<f64>>,
    /// Two Fenwick trees over the rows: measured heights, and how many rows are unmeasured.
    /// Kept apart, a new estimate moves no node and a count change touches only its rows.
    sums: Vec<f64>,
    unmeasured: Vec<u32>,
    /// Sum and count of measured heights: unmeasured rows are estimated at their mean.
    measured_total: f64,
    measured_rows: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub rows: Range<usize>,
    pub leading: f64,
    pub trailing: f64,
    pub total: f64,
    pub offset: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    #[allow(dead_code)]
    End,
    Row {
        index: usize,
        align: Align,
    },
}

impl ListMetrics {
    pub fn new(count: usize, estimate: f64) -> Result<Self, String> {
        validate_count(count)?;
        validate_estimate(estimate)?;
        let mut result = Self {
            estimate,
            measured: vec![None; count],
            sums: Vec::new(),
            unmeasured: Vec::new(),
            measured_total: 0.0,
            measured_rows: 0,
        };
        result.rebuild();
        Ok(result)
    }

    pub fn len(&self) -> usize {
        self.measured.len()
    }

    pub fn is_empty(&self) -> bool {
        self.measured.is_empty()
    }

    pub fn total(&self) -> f64 {
        self.prefix(self.len())
    }

    /// Half-open row window, with caller-selected overscan on both sides.
    pub fn window(&self, offset: f64, viewport: f64, overscan: f64) -> Result<Window, String> {
        validate_viewport(offset, viewport)?;
        if !overscan.is_finite() || overscan < 0.0 {
            return Err("VIEW_LIST: invalid overscan".into());
        }
        let total = self.total();
        let offset = self.clamp_offset(offset, viewport);
        let start = (offset - overscan).max(0.0);
        let end = (offset + viewport + overscan).min(total);
        let rows = if viewport == 0.0 || end <= start {
            let index = self.partition(start, true);
            index..index
        } else {
            self.partition(start, true)..(self.partition(end, false) + 1).min(self.len())
        };
        Ok(Window {
            leading: self.prefix(rows.start),
            trailing: (total - self.prefix(rows.end)).max(0.0),
            rows,
            total,
            offset,
        })
    }

    /// The spacer heights before and after `rows`.
    pub(crate) fn spacers(&self, rows: Range<usize>) -> (f64, f64) {
        let end = rows.end.min(self.len());
        (
            self.prefix(rows.start.min(end)),
            (self.total() - self.prefix(end)).max(0.0),
        )
    }

    /// Apply a measured batch atomically, keeping the first visible row at the same pixel.
    pub fn measure(
        &mut self,
        rows: &[(usize, f64)],
        offset: f64,
        viewport: f64,
    ) -> Result<f64, String> {
        validate_viewport(offset, viewport)?;
        if rows.len() > self.len() {
            return Err("VIEW_LIST: too many measurements".into());
        }
        let mut seen = HashSet::new();
        for &(index, height) in rows {
            if index >= self.len()
                || !height.is_finite()
                || !(0.0..=MAX_HEIGHT).contains(&height)
                || !seen.insert(index)
            {
                return Err("VIEW_LIST: invalid measurement".into());
            }
        }
        let position = self.position(offset, viewport);
        for &(index, height) in rows {
            match self.measured[index].replace(height) {
                Some(old) if old == height => continue,
                Some(old) => self.measured_total += height - old,
                None => {
                    self.measured_total += height;
                    self.measured_rows += 1;
                }
            }
            let mut node = index + 1;
            while node <= self.len() {
                self.rebuild_node(node);
                node += low_bit(node);
            }
        }
        Ok(self.restore(position, viewport))
    }

    /// Estimates unmeasured rows at the measured mean, keeping the first visible row in place:
    /// a window predicted from a stale estimate misses rows and costs a second render.
    pub fn adapt_estimate(&mut self, offset: f64, viewport: f64) -> Result<f64, String> {
        validate_viewport(offset, viewport)?;
        // Whole pixels, as layout rounds boxes: a fractional estimate would shift the spacers.
        let mean = (self.measured_total / self.measured_rows.max(1) as f64).round();
        if self.measured_rows == 0
            || (mean - self.estimate).abs() <= ESTIMATE_SLACK
            || !(mean > 0.0 && mean <= MAX_HEIGHT)
        {
            return Ok(self.clamp_offset(offset, viewport));
        }
        let position = self.position(offset, viewport);
        self.estimate = mean;
        Ok(self.restore(position, viewport))
    }

    /// Existing row indices retain measurements; removed rows cannot revive on growth.
    pub fn resize(&mut self, count: usize, offset: f64, viewport: f64) -> Result<f64, String> {
        validate_count(count)?;
        validate_viewport(offset, viewport)?;
        if count == self.len() {
            return Ok(self.clamp_offset(offset, viewport));
        }
        let position = self.position(offset, viewport);
        for height in self.measured.iter().skip(count).flatten() {
            self.measured_total -= height;
            self.measured_rows -= 1;
        }
        let kept = self.len().min(count);
        self.measured.resize(count, None);
        // A node covers only rows at or below its index: the first `kept` nodes stand.
        self.sums.truncate(kept + 1);
        self.unmeasured.truncate(kept + 1);
        self.sums.resize(count + 1, 0.0);
        self.unmeasured.resize(count + 1, 0);
        for node in kept + 1..=count {
            self.rebuild_node(node);
        }
        Ok(self.restore(position, viewport))
    }

    /// Rows keyed `old` become `new`: a row keeps its measurement wherever its key moved, and
    /// the first visible row (or the first after it that stayed) keeps its pixel, so rows
    /// inserted or removed above the reader do not move what they read.
    pub fn rekey(
        &mut self,
        old: &[String],
        new: &[String],
        offset: f64,
        viewport: f64,
    ) -> Result<f64, String> {
        validate_count(new.len())?;
        validate_viewport(offset, viewport)?;
        if old.len() != self.len() {
            return self.resize(new.len(), offset, viewport);
        }
        let (index, within) = self.position(offset, viewport);
        let at: HashMap<&str, usize> = new
            .iter()
            .enumerate()
            .map(|(row, key)| (key.as_str(), row))
            .collect();
        let kept = old[index.min(old.len())..]
            .iter()
            .enumerate()
            .find_map(|(n, key)| Some((*at.get(key.as_str())?, if n == 0 { within } else { 0.0 })));
        let mut measured = vec![None; new.len()];
        for (row, key) in old.iter().enumerate() {
            if let Some(&to) = at.get(key.as_str()) {
                measured[to] = self.measured[row];
            }
        }
        self.measured = measured;
        self.measured_total = self.measured.iter().flatten().sum();
        self.measured_rows = self.measured.iter().flatten().count();
        self.rebuild();
        Ok(self.restore(kept.unwrap_or((new.len(), 0.0)), viewport))
    }

    /// Width/font changes invalidate measurements while preserving the first visible row index.
    pub fn invalidate(&mut self, estimate: f64, offset: f64, viewport: f64) -> Result<f64, String> {
        validate_estimate(estimate)?;
        validate_viewport(offset, viewport)?;
        let position = self.position(offset, viewport);
        self.estimate = estimate;
        self.measured.fill(None);
        self.measured_total = 0.0;
        self.measured_rows = 0;
        self.rebuild();
        Ok(self.restore(position, viewport))
    }

    /// Call only when the declarative anchor (including its sequence) changes.
    pub fn anchor_offset(&self, anchor: Anchor, viewport: f64) -> Result<f64, String> {
        validate_viewport(0.0, viewport)?;
        let offset = match anchor {
            Anchor::End => self.total(),
            Anchor::Row { index, align } => {
                if index >= self.len() {
                    return Err("VIEW_LIST: anchor index out of range".into());
                }
                match align {
                    Align::Start => self.prefix(index),
                    Align::End => self.prefix(index + 1) - viewport,
                }
            }
        };
        Ok(self.clamp_offset(offset, viewport))
    }

    fn height(&self, index: usize) -> f64 {
        self.measured[index].unwrap_or(self.estimate)
    }

    fn clamp_offset(&self, offset: f64, viewport: f64) -> f64 {
        offset.clamp(0.0, (self.total() - viewport).max(0.0))
    }

    fn position(&self, offset: f64, viewport: f64) -> (usize, f64) {
        let offset = self.clamp_offset(offset, viewport);
        let index = self.partition(offset, true);
        (index, (offset - self.prefix(index)).max(0.0))
    }

    fn restore(&self, (index, within): (usize, f64), viewport: f64) -> f64 {
        let offset = if index < self.len() {
            self.prefix(index) + within.min(self.height(index))
        } else {
            self.total()
        };
        self.clamp_offset(offset, viewport)
    }

    /// The height of the rows `node` covers in the trees.
    fn node(&self, node: usize) -> f64 {
        self.sums[node] + self.estimate * f64::from(self.unmeasured[node])
    }

    fn prefix(&self, mut count: usize) -> f64 {
        let mut sum = 0.0;
        while count > 0 {
            sum += self.node(count);
            count -= low_bit(count);
        }
        sum
    }

    // Largest prefix whose height is <= target (or < target for the trailing edge).
    fn partition(&self, target: f64, inclusive: bool) -> usize {
        let mut index = 0;
        let mut sum = 0.0;
        let mut step = self.len().next_power_of_two();
        while step > 0 {
            let next = index + step;
            if next <= self.len() {
                let candidate = sum + self.node(next);
                if candidate < target || (inclusive && candidate == target) {
                    index = next;
                    sum = candidate;
                }
            }
            step >>= 1;
        }
        index
    }

    fn rebuild(&mut self) {
        self.sums.resize(self.len() + 1, 0.0);
        self.unmeasured.resize(self.len() + 1, 0);
        for node in 1..=self.len() {
            self.rebuild_node(node);
        }
    }

    fn rebuild_node(&mut self, node: usize) {
        // Sum nonnegative children instead of accumulating deltas: repeated measuring
        // and collapsing rows must not leave negative or phantom extents from cancellation.
        let lower = node - low_bit(node);
        let mut cursor = node - 1;
        let mut sum = self.measured[node - 1].unwrap_or(0.0);
        let mut unmeasured = u32::from(self.measured[node - 1].is_none());
        while cursor > lower {
            sum += self.sums[cursor];
            unmeasured += self.unmeasured[cursor];
            cursor -= low_bit(cursor);
        }
        self.sums[node] = sum;
        self.unmeasured[node] = unmeasured;
    }
}

fn low_bit(value: usize) -> usize {
    value.isolate_lowest_one()
}

fn validate_count(count: usize) -> Result<(), String> {
    if count > MAX_ROWS {
        return Err("VIEW_LIST: row count exceeds limit".into());
    }
    Ok(())
}

fn validate_estimate(estimate: f64) -> Result<(), String> {
    if !estimate.is_finite() || estimate <= 0.0 || estimate > MAX_HEIGHT {
        return Err("VIEW_LIST: invalid estimated height".into());
    }
    Ok(())
}

fn validate_viewport(offset: f64, viewport: f64) -> Result<(), String> {
    if !offset.is_finite() || !viewport.is_finite() || viewport < 0.0 {
        return Err("VIEW_LIST: invalid viewport".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roster_validation_matches_the_escaped_key_limit() {
        for unit in ["a", "\0", "\n", "\"", "\\", "界"] {
            for n in [41, 42, 83, 84, 125, 126, 250, 251] {
                let key = unit.repeat(n);
                let roster = serde_json::json!([key]);
                assert_eq!(
                    decode_item_keys(&roster).is_ok(),
                    item_key(&key).len() <= 256
                );
            }
        }
        assert!(decode_item_keys(&serde_json::json!(["a", "a"])).is_err());
    }

    #[test]
    fn thousand_rows_only_request_the_visible_window_and_buffer() {
        let list = ListMetrics::new(1000, 100.0).unwrap();
        assert_eq!(
            list.window(12_345.0, 600.0, 600.0).unwrap(),
            Window {
                rows: 117..136,
                leading: 11_700.0,
                trailing: 86_400.0,
                total: 100_000.0,
                offset: 12_345.0,
            }
        );
        assert_eq!(list.window(100.0, 100.0, 0.0).unwrap().rows, 1..2);
        assert_eq!(list.window(-50.0, 100.0, 0.0).unwrap().rows, 0..1);
        assert_eq!(list.window(f64::MAX, 100.0, 0.0).unwrap().rows, 999..1000);
        assert!(list.window(100.0, 0.0, 600.0).unwrap().rows.is_empty());
    }

    #[test]
    fn measuring_above_the_viewport_preserves_the_visible_row_and_inset() {
        let mut list = ListMetrics::new(1000, 100.0).unwrap();
        let offset = list
            .measure(&[(0, 200.0), (4, 50.0)], 12_345.0, 600.0)
            .unwrap();
        assert_eq!(offset, 12_395.0);
        assert_eq!(list.position(offset, 600.0), (123, 45.0));
        let offset = list.measure(&[(123, 20.0)], offset, 600.0).unwrap();
        assert_eq!(list.position(offset, 600.0), (124, 0.0));
        assert_eq!(list.invalidate(80.0, offset, 600.0).unwrap(), 124.0 * 80.0);
    }

    #[test]
    fn rekeyed_rows_keep_their_heights_and_the_row_the_reader_sees() {
        let keys = |names: &str| names.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let mut list = ListMetrics::new(6, 100.0).unwrap();
        let all: Vec<_> = (0..6).map(|row| (row, 50.0)).collect();
        let offset = list.measure(&all, 110.0, 100.0).unwrap();
        assert_eq!(list.position(offset, 100.0), (1, 10.0));
        // Two rows loaded above: row b is still 10 px into the top.
        let old = keys("a b c d e f");
        let grown = keys("y z a b c d e f");
        let offset = list.rekey(&old, &grown, offset, 100.0).unwrap();
        assert_eq!(offset, 2.0 * 100.0 + 50.0 + 10.0);
        assert_eq!(list.height(3), 50.0, "b kept its height");
        // b removed: the next row that stayed takes its place, at its top.
        let shrunk = keys("y z a c d e f");
        let offset = list.rekey(&grown, &shrunk, offset, 100.0).unwrap();
        assert_eq!(list.position(offset, 100.0), (3, 0.0));
        // Everything from there on removed: the list rests at its end.
        let offset = list.rekey(&shrunk, &keys("y z a"), offset, 100.0).unwrap();
        assert_eq!(offset, 250.0 - 100.0);
    }

    #[test]
    fn anchor_alignment_and_count_changes_use_measured_geometry() {
        let mut list = ListMetrics::new(10, 100.0).unwrap();
        list.measure(&[(0, 200.0), (8, 300.0)], 0.0, 200.0).unwrap();
        assert_eq!(
            list.anchor_offset(
                Anchor::Row {
                    index: 8,
                    align: Align::Start
                },
                200.0
            )
            .unwrap(),
            900.0
        );
        assert_eq!(
            list.anchor_offset(
                Anchor::Row {
                    index: 8,
                    align: Align::End
                },
                200.0
            )
            .unwrap(),
            1000.0
        );
        assert_eq!(list.anchor_offset(Anchor::End, 200.0).unwrap(), 1100.0);
        assert_eq!(list.resize(5, 1100.0, 200.0).unwrap(), 400.0);
        list.resize(10, 400.0, 200.0).unwrap();
        assert_eq!(list.total(), 1100.0);
        assert_eq!(list.measured[0], Some(200.0));
        assert_eq!(list.measured[8], None);
        assert_eq!(list.resize(0, 400.0, 200.0).unwrap(), 0.0);
        assert_eq!(list.anchor_offset(Anchor::End, 200.0).unwrap(), 0.0);
        assert!(
            list.anchor_offset(
                Anchor::Row {
                    index: 0,
                    align: Align::Start
                },
                200.0
            )
            .is_err()
        );
        assert_eq!(list.window(0.0, 200.0, 200.0).unwrap().rows, 0..0);
    }

    #[test]
    fn invalid_updates_leave_measurements_and_geometry_unchanged() {
        let mut list = ListMetrics::new(4, 100.0).unwrap();
        let before = list.window(20.0, 80.0, 0.0).unwrap();
        for rows in [
            vec![(0, 50.0), (4, 1.0)],
            vec![(0, 50.0), (1, f64::NAN)],
            vec![(0, 50.0), (0, 60.0)],
            vec![(0, -1.0)],
        ] {
            assert!(list.measure(&rows, 20.0, 80.0).is_err());
            assert_eq!(list.window(20.0, 80.0, 0.0).unwrap(), before);
            assert!(list.measured.iter().all(Option::is_none));
        }
        assert!(list.resize(MAX_ROWS + 1, 20.0, 80.0).is_err());
        assert!(list.invalidate(0.0, 20.0, 80.0).is_err());
        assert!(list.measure(&[(0, 50.0)], f64::NAN, 80.0).is_err());
        assert_eq!(list.window(20.0, 80.0, 0.0).unwrap(), before);
        assert!(ListMetrics::new(MAX_ROWS + 1, 100.0).is_err());
        assert!(ListMetrics::new(1, f64::INFINITY).is_err());
        assert!(list.window(0.0, f64::NAN, 0.0).is_err());
        assert!(list.window(0.0, 100.0, -1.0).is_err());
    }

    #[test]
    fn unmeasured_rows_take_the_measured_mean_and_keep_the_visible_row() {
        let mut list = ListMetrics::new(100, 64.0).unwrap();
        let offset = list
            .measure(&[(10, 57.0), (11, 57.0), (12, 58.0)], 640.0, 200.0)
            .unwrap();
        let offset = list.adapt_estimate(offset, 200.0).unwrap();
        assert_eq!(list.total(), 99.0 * 57.0 + 58.0);
        assert_eq!(list.position(offset, 200.0), (10, 0.0));
        let unchanged = list.adapt_estimate(offset, 200.0).unwrap();
        assert_eq!(unchanged, offset);
    }

    #[test]
    fn collapsed_rows_do_not_leave_phantom_extent() {
        let mut list = ListMetrics::new(1000, 0.1).unwrap();
        for index in 0..1000 {
            list.measure(&[(index, 0.0)], 0.0, 10.0).unwrap();
        }
        assert_eq!(list.total(), 0.0);
        assert!(list.window(0.0, 10.0, 10.0).unwrap().rows.is_empty());
        list.measure(&[(500, 5.0)], 0.0, 10.0).unwrap();
        assert_eq!(list.window(0.0, 10.0, 0.0).unwrap().rows, 500..501);
    }

    #[test]
    fn variable_windows_match_a_linear_reference_after_repeated_measurement() {
        let mut list = ListMetrics::new(67, 10.0).unwrap();
        let mut heights = vec![10.0; 67];
        let mut random = 13_u64;
        for _ in 0..2000 {
            random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
            let index = (random >> 32) as usize % heights.len();
            let height = ((random >> 16) % 161) as f64 / 8.0;
            heights[index] = height;
            list.measure(&[(index, height)], 0.0, 20.0).unwrap();
            let total: f64 = heights.iter().sum();
            assert_eq!(list.total(), total);
            let viewport = 1.0 + (random % 80) as f64;
            let overscan = ((random >> 8) % 20) as f64;
            let requested = ((random >> 24) % 2000) as f64;
            let offset = requested.min((total - viewport).max(0.0));
            let start = (offset - overscan).max(0.0);
            let end = (offset + viewport + overscan).min(total);
            let mut y = 0.0;
            let mut visible = Vec::new();
            for (i, &h) in heights.iter().enumerate() {
                if h > 0.0 && y < end && y + h > start {
                    visible.push(i);
                }
                y += h;
            }
            let expected = *visible.first().unwrap()..visible.last().unwrap() + 1;
            let window = list.window(requested, viewport, overscan).unwrap();
            assert_eq!(window.rows, expected);
            assert_eq!(
                window.leading,
                heights[..expected.start].iter().sum::<f64>()
            );
            assert_eq!(window.trailing, heights[expected.end..].iter().sum::<f64>());
        }
    }

    #[test]
    fn growing_shrinking_and_new_estimates_match_a_linear_reference() {
        let mut list = ListMetrics::new(5, 40.0).unwrap();
        let mut heights: Vec<Option<f64>> = vec![None; 5];
        let mut random = 7_u64;
        for step in 0..3000 {
            random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
            match (random >> 40) % 8 {
                0..=3 if !heights.is_empty() => {
                    let index = (random >> 8) as usize % heights.len();
                    let height = ((random >> 20) % 161) as f64 / 4.0;
                    heights[index] = Some(height);
                    list.measure(&[(index, height)], 0.0, 100.0).unwrap();
                }
                4 | 5 => {
                    // Mostly appends, as a chat grows; sometimes a cut.
                    let count = if (random >> 12).is_multiple_of(4) {
                        (random >> 16) as usize % (heights.len() + 1)
                    } else {
                        heights.len() + 1 + (random >> 16) as usize % 3
                    };
                    heights.resize(count, None);
                    list.resize(count, 0.0, 100.0).unwrap();
                }
                6 => {
                    list.adapt_estimate(0.0, 100.0).unwrap();
                }
                _ if step % 500 == 0 => {
                    heights.fill(None);
                    list.invalidate(32.0, 0.0, 100.0).unwrap();
                }
                _ => {}
            }
            let row = |h: &Option<f64>| h.unwrap_or(list.estimate);
            let total: f64 = heights.iter().map(row).sum();
            assert_eq!(list.total(), total, "step {step}");
            let cut = (random >> 24) as usize % (heights.len() + 1);
            assert_eq!(
                list.prefix(cut),
                heights[..cut].iter().map(row).sum::<f64>()
            );
            if total > 0.0 {
                let offset = ((random >> 28) % 1000) as f64 / 1000.0 * total;
                let window = list.window(offset, 50.0, 0.0).unwrap();
                assert_eq!(window.leading, list.prefix(window.rows.start));
                assert!(window.leading <= window.offset.max(0.0));
            }
        }
    }

    // A 90 000-row list growing by one row, as a chat does with each message.
    #[test]
    #[ignore = "measurement: cargo test -p lingxia-view --lib growing_list -- --ignored --nocapture"]
    fn growing_list_cost() {
        let mut list = ListMetrics::new(90_000, 40.0).unwrap();
        let rows: Vec<_> = (89_980..90_000)
            .map(|i| (i, 38.0 + (i % 5) as f64))
            .collect();
        list.measure(&rows, 3_599_000.0, 800.0).unwrap();
        let started = std::time::Instant::now();
        for n in 1..=100 {
            let count = 90_000 + n;
            let offset = list.resize(count, list.total(), 800.0).unwrap();
            let offset = list
                .measure(&[(count - 1, 30.0 + (n % 20) as f64)], offset, 800.0)
                .unwrap();
            list.adapt_estimate(offset, 800.0).unwrap();
        }
        println!(
            "90k-row list, one row appended and measured: {} us each",
            started.elapsed().as_micros() / 100
        );
    }
}
