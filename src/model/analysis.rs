//! What the audio analysis found, and the beat / bar grid built on it.

use serde::{Deserialize, Serialize};

/// What the audio analysis found.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
pub struct Analysis {
    pub bpm: f64,
    /// Time of the first downbeat (seconds).
    pub offset: f64,
    pub beats_per_bar: u32,
    pub duration: f64,
    /// Overall loudness envelope at ENV_FPS (0..1). Saved with 2 bytes per value.
    #[serde(with = "super::codec::env16")]
    pub env: Vec<f32>,
    pub kicks: Vec<f64>,
    pub snares: Vec<f64>,
    /// Accents found (stacchi / colpi d'insieme), seconds + strength.
    pub accents: Vec<(f64, f32)>,
    /// Stops: (start, duration).
    pub stops: Vec<(f64, f64)>,
    pub character: String,
    pub mean_intensity: f32,
    #[serde(default)]
    pub used_click: bool,
    /// Extra downbeats placed by the user: from each one the bars restart,
    /// so the bar just before it can be shorter (e.g. a 2/4 bar).
    #[serde(default)]
    pub downbeats: Vec<f64>,
    /// The tempo changes during the song: no click, no bar grid, no snapping
    /// (bpm is only an average, for the speed of the effects).
    #[serde(default)]
    pub free_time: bool,
}

impl Analysis {
    pub fn spb(&self) -> f64 {
        60.0 / self.bpm.max(1.0)
    }
    pub fn bar_len(&self) -> f64 {
        self.spb() * self.beats_per_bar.max(1) as f64
    }
    /// First downbeat plus the extra downbeats, sorted.
    pub fn anchors(&self) -> Vec<f64> {
        let mut v = vec![self.offset];
        for &d in &self.downbeats {
            if d > self.offset + 0.05 && d < self.duration.max(self.offset + 0.1) {
                v.push(d);
            }
        }
        v.sort_by(|a, b| a.total_cmp(b));
        v.dedup_by(|a, b| (*a - *b).abs() < 0.02);
        v
    }
    /// Beat number at which each anchor starts.
    fn bases(&self, anchors: &[f64]) -> Vec<f64> {
        let spb = self.spb();
        let mut b = vec![0.0];
        for k in 1..anchors.len() {
            let prev = b[k - 1];
            b.push(prev + ((anchors[k] - anchors[k - 1]) / spb).round().max(1.0));
        }
        b
    }
    fn seg(anchors: &[f64], t: f64) -> usize {
        anchors.partition_point(|&a| a <= t).saturating_sub(1)
    }
    /// Beat position (in beats, from the first downbeat) at time t.
    pub fn beat_at(&self, t: f64) -> f64 {
        let a = self.anchors();
        let b = self.bases(&a);
        let k = Self::seg(&a, t);
        b[k] + (t - a[k]) / self.spb()
    }
    /// Snap to the nearest 1/div of a beat (respecting the extra downbeats).
    pub fn snap(&self, t: f64, div: f64) -> f64 {
        if self.free_time {
            return t.max(0.0);
        }
        let a = self.anchors();
        let k = Self::seg(&a, t);
        let spb = self.spb();
        let local = ((t - a[k]) / spb * div).round() / div;
        let mut r = a[k] + local * spb;
        if let Some(&next) = a.get(k + 1) {
            if r > next || (t - next).abs() < (t - r).abs() {
                r = next;
            }
        }
        r.max(0.0)
    }
    /// Start times of all bars (from the first downbeat to the end).
    pub fn bar_starts(&self) -> Vec<f64> {
        let a = self.anchors();
        let bar = self.bar_len().max(0.05);
        let end_all = self.duration.max(self.offset + bar);
        let mut out = vec![];
        for k in 0..a.len() {
            let end = a.get(k + 1).copied().unwrap_or(end_all);
            let mut t = a[k];
            while t < end - 1e-3 && out.len() < 20000 {
                out.push(t);
                t += bar;
            }
        }
        out
    }
    /// All beats as (time, is_downbeat).
    pub fn beat_times(&self) -> Vec<(f64, bool)> {
        let starts = self.bar_starts();
        let spb = self.spb().max(0.05);
        let end_all = self.duration.max(self.offset);
        let mut out = vec![];
        for (i, &s) in starts.iter().enumerate() {
            let next = starts.get(i + 1).copied().unwrap_or(end_all);
            let mut t = s;
            let mut first = true;
            while t < next - 0.01 {
                out.push((t, first));
                first = false;
                t += spb;
            }
        }
        out
    }
    /// Nearest bar start.
    pub fn snap_bar(&self, t: f64) -> f64 {
        if self.free_time {
            return t;
        }
        let s = self.bar_starts();
        s.iter().copied().min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs())).unwrap_or(t)
    }
    /// 1-based number of the bar containing t (0 before the first downbeat).
    pub fn bar_number(&self, t: f64) -> i64 {
        self.bar_starts().partition_point(|&s| s <= t + 1e-6) as i64
    }
    /// "bar.beat" label (1-based).
    pub fn bar_beat(&self, t: f64) -> String {
        let s = self.bar_starts();
        let i = s.partition_point(|&x| x <= t + 1e-6);
        if i == 0 {
            let before = ((self.offset - t) / self.spb()).ceil() as i64;
            return format!("0.-{}", before.max(1));
        }
        let beat = ((t - s[i - 1]) / self.spb() + 1e-6).floor().max(0.0) as i64 + 1;
        format!("{}.{}", i, beat)
    }
}
