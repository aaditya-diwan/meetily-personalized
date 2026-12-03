//! "Me" / "Others" labels for transcript turns (Meeting Copilot Phase 3).
//!
//! The VAD → transcription path is unchanged: VAD still sees only the mixed signal. Before
//! each mixed window is handed to VAD, the pipeline records how loud the microphone and the
//! system audio were in short slices of that window ([`EnergyTimeline`]). When VAD closes a
//! speech segment, [`label_segment`] decides which source dominated each part of it and
//! [`split_segment`] cuts the segment's samples where the speaker changes.
//!
//! Times are milliseconds on the VAD's clock: the running total of mixed audio handed to VAD.

use super::recording_state::DeviceType;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Length of one energy slice.
pub const SLICE_MS: f64 = 100.0;
/// A source "dominates" a slice when its RMS is at least this many times the other's (~6 dB).
pub const DOMINANCE_RATIO: f32 = 2.0;
/// Turns shorter than this are absorbed by their neighbours (coughs, "mm-hm", crosstalk).
pub const MIN_TURN_MS: f64 = 1500.0;
/// Below this RMS a source counts as silent in a slice.
pub const SILENCE_RMS: f32 = 1e-4;
/// How much energy history is kept: longer than any live VAD segment should be.
pub const MAX_HISTORY_MS: f64 = 15.0 * 60.0 * 1000.0;

/// Who was talking. Stored as the existing `transcripts.speaker` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Speaker {
    /// The microphone: the user.
    #[serde(rename = "mic")]
    Me,
    /// The system audio: everyone else on the call.
    #[serde(rename = "system")]
    Others,
}

impl Speaker {
    /// The `transcripts.speaker` column value.
    pub fn as_column(self) -> &'static str {
        match self {
            Speaker::Me => "mic",
            Speaker::Others => "system",
        }
    }

    /// Transcription chunks carry the label in `AudioChunk::device_type`.
    pub fn device(self) -> DeviceType {
        match self {
            Speaker::Me => DeviceType::Microphone,
            Speaker::Others => DeviceType::System,
        }
    }

    pub fn from_device(device: &DeviceType) -> Speaker {
        match device {
            DeviceType::Microphone => Speaker::Me,
            DeviceType::System => Speaker::Others,
        }
    }

    /// Parse a stored or received label. Anything else (old rows, bad input) is no label.
    pub fn from_column(value: &str) -> Option<Speaker> {
        match value {
            "mic" => Some(Speaker::Me),
            "system" => Some(Speaker::Others),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnergySlice {
    pub start_ms: f64,
    pub duration_ms: f64,
    pub mic_rms: f32,
    pub system_rms: f32,
}

/// Per-slice microphone and system energy, on the VAD's clock.
pub struct EnergyTimeline {
    sample_rate: u32,
    slices: VecDeque<EnergySlice>,
    /// VAD-clock time at which the next window starts.
    next_start_ms: f64,
}

impl EnergyTimeline {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            slices: VecDeque::new(),
            next_start_ms: 0.0,
        }
    }

    /// Record one mixer window. `mixed_len` is the length of the mixed window handed to VAD,
    /// which is what advances the VAD clock. Missing samples in a shorter source count as
    /// silence.
    pub fn push_window(&mut self, mic: &[f32], system: &[f32], mixed_len: usize) {
        if mixed_len == 0 || self.sample_rate == 0 {
            return;
        }
        let ms_per_sample = 1000.0 / self.sample_rate as f64;
        let slice_len = ((self.sample_rate as f64 * SLICE_MS / 1000.0).round() as usize).max(1);
        let mut at = 0;
        while at < mixed_len {
            let end = (at + slice_len).min(mixed_len);
            self.slices.push_back(EnergySlice {
                start_ms: self.next_start_ms + at as f64 * ms_per_sample,
                duration_ms: (end - at) as f64 * ms_per_sample,
                mic_rms: rms(mic, at, end),
                system_rms: rms(system, at, end),
            });
            at = end;
        }
        self.next_start_ms += mixed_len as f64 * ms_per_sample;
        self.prune_before(self.next_start_ms - MAX_HISTORY_MS);
    }

    /// Slices overlapping `[start_ms, end_ms)`.
    pub fn slices_between(&self, start_ms: f64, end_ms: f64) -> Vec<EnergySlice> {
        self.slices
            .iter()
            .filter(|s| s.start_ms < end_ms && s.start_ms + s.duration_ms > start_ms)
            .copied()
            .collect()
    }

    /// Drop history that no future segment can need.
    pub fn prune_before(&mut self, ms: f64) {
        while self
            .slices
            .front()
            .is_some_and(|s| s.start_ms + s.duration_ms <= ms)
        {
            self.slices.pop_front();
        }
    }

    pub fn len(&self) -> usize {
        self.slices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slices.is_empty()
    }
}

/// RMS of `samples[start..end]`, treating samples past the end as silence.
fn rms(samples: &[f32], start: usize, end: usize) -> f32 {
    if end <= start {
        return 0.0;
    }
    let present = &samples[start.min(samples.len())..end.min(samples.len())];
    let sum: f32 = present.iter().map(|x| x * x).sum();
    (sum / (end - start) as f32).sqrt()
}

/// One labelled part of a VAD segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelledPiece {
    pub start_ms: f64,
    pub end_ms: f64,
    pub speaker: Speaker,
}

/// Label the VAD segment `[start_ms, end_ms)` from the energy slices that overlap it.
/// Pieces are contiguous, cover the whole segment and are at least [`MIN_TURN_MS`] long
/// (unless the segment itself is shorter, which gives a single piece).
pub fn label_segment(start_ms: f64, end_ms: f64, slices: &[EnergySlice]) -> Vec<LabelledPiece> {
    let whole = |speaker| {
        vec![LabelledPiece {
            start_ms,
            end_ms,
            speaker,
        }]
    };
    // Slices clipped to the segment, with each slice's vote.
    let clipped: Vec<(f64, f64, Option<Speaker>)> = slices
        .iter()
        .filter_map(|s| {
            let from = s.start_ms.max(start_ms);
            let to = (s.start_ms + s.duration_ms).min(end_ms);
            (to > from).then_some((from, to, vote(s)))
        })
        .collect();
    if clipped.is_empty() || end_ms <= start_ms {
        return whole(Speaker::Me);
    }

    // Undecided slices follow the turn they sit in: the previous decided slice, or the next
    // one for a segment that starts undecided.
    let Some(first_decided) = clipped.iter().find_map(|c| c.2) else {
        let mic: f32 = slices.iter().map(|s| s.mic_rms).sum();
        let system: f32 = slices.iter().map(|s| s.system_rms).sum();
        return whole(if system > mic {
            Speaker::Others
        } else {
            Speaker::Me
        });
    };
    let mut current = first_decided;
    let mut runs: Vec<LabelledPiece> = Vec::new();
    for (from, to, label) in clipped {
        current = label.unwrap_or(current);
        match runs.last_mut() {
            Some(run) if run.speaker == current => run.end_ms = to,
            _ => runs.push(LabelledPiece {
                start_ms: from,
                end_ms: to,
                speaker: current,
            }),
        }
    }
    runs.first_mut().unwrap().start_ms = start_ms;
    runs.last_mut().unwrap().end_ms = end_ms;
    absorb_short_turns(runs)
}

fn vote(slice: &EnergySlice) -> Option<Speaker> {
    let (mic, system) = (slice.mic_rms, slice.system_rms);
    if mic >= SILENCE_RMS && mic >= system * DOMINANCE_RATIO {
        Some(Speaker::Me)
    } else if system >= SILENCE_RMS && system >= mic * DOMINANCE_RATIO {
        Some(Speaker::Others)
    } else {
        None
    }
}

/// Merge the shortest too-short run into a neighbour until every run is long enough.
fn absorb_short_turns(mut runs: Vec<LabelledPiece>) -> Vec<LabelledPiece> {
    let length = |p: &LabelledPiece| p.end_ms - p.start_ms;
    while runs.len() > 1 {
        let (index, shortest) = runs
            .iter()
            .enumerate()
            .min_by(|a, b| length(a.1).total_cmp(&length(b.1)))
            .map(|(i, p)| (i, length(p)))
            .unwrap();
        if shortest >= MIN_TURN_MS {
            break;
        }
        // Take the label of the longer neighbour, then join runs that now match.
        let previous = index.checked_sub(1).map(|i| runs[i]);
        let next = runs.get(index + 1).copied();
        let speaker = match (previous, next) {
            (Some(p), Some(n)) if length(&n) > length(&p) => n.speaker,
            (Some(p), _) => p.speaker,
            (None, Some(n)) => n.speaker,
            (None, None) => unreachable!(),
        };
        runs[index].speaker = speaker;
        let mut merged: Vec<LabelledPiece> = Vec::with_capacity(runs.len());
        for run in runs {
            match merged.last_mut() {
                Some(last) if last.speaker == run.speaker => last.end_ms = run.end_ms,
                _ => merged.push(run),
            }
        }
        runs = merged;
    }
    runs
}

/// Cut a segment's 16 kHz samples at the pieces' boundaries. Returns each piece's samples
/// with its start time and speaker. Every sample ends up in exactly one piece.
pub fn split_segment(
    samples: &[f32],
    sample_rate: u32,
    segment_start_ms: f64,
    pieces: &[LabelledPiece],
) -> Vec<(Vec<f32>, f64, Speaker)> {
    if pieces.len() <= 1 {
        let speaker = pieces.first().map(|p| p.speaker).unwrap_or(Speaker::Me);
        return vec![(samples.to_vec(), segment_start_ms, speaker)];
    }
    let index_at = |ms: f64| {
        (((ms - segment_start_ms) * sample_rate as f64 / 1000.0)
            .round()
            .max(0.0) as usize)
            .min(samples.len())
    };
    let mut parts = Vec::with_capacity(pieces.len());
    let mut from = 0;
    for (i, piece) in pieces.iter().enumerate() {
        // The last piece takes everything left, so no sample is dropped.
        let to = if i + 1 == pieces.len() {
            samples.len()
        } else {
            index_at(piece.end_ms).max(from)
        };
        parts.push((samples[from..to].to_vec(), piece.start_ms, piece.speaker));
        from = to;
    }
    parts
}

/// Label one VAD segment from the recorded energies and cut its samples into turns.
pub fn label_and_split(
    timeline: &EnergyTimeline,
    samples: &[f32],
    sample_rate: u32,
    start_ms: f64,
    end_ms: f64,
) -> Vec<(Vec<f32>, f64, Speaker)> {
    let pieces = label_segment(start_ms, end_ms, &timeline.slices_between(start_ms, end_ms));
    split_segment(samples, sample_rate, start_ms, &pieces)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn sine(ms: u32, amplitude: f32) -> Vec<f32> {
        let n = (RATE as u64 * ms as u64 / 1000) as usize;
        (0..n)
            .map(|i| {
                amplitude * (i as f32 * 2.0 * std::f32::consts::PI * 220.0 / RATE as f32).sin()
            })
            .collect()
    }

    fn noise(ms: u32, amplitude: f32, seed: u32) -> Vec<f32> {
        let n = (RATE as u64 * ms as u64 / 1000) as usize;
        let mut state = seed.wrapping_mul(2_654_435_761).max(1);
        (0..n)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                amplitude * ((state as f32 / u32::MAX as f32) * 2.0 - 1.0)
            })
            .collect()
    }

    fn silence(ms: u32) -> Vec<f32> {
        vec![0.0; (RATE as u64 * ms as u64 / 1000) as usize]
    }

    /// Feed `mic` and `system` through the timeline in 600 ms mixer windows.
    fn timeline(mic: &[f32], system: &[f32]) -> EnergyTimeline {
        let mut timeline = EnergyTimeline::new(RATE);
        let window = (RATE as usize * 600) / 1000;
        let len = mic.len().max(system.len());
        let mut at = 0;
        while at < len {
            let end = (at + window).min(len);
            let take = |s: &[f32]| s[at.min(s.len())..end.min(s.len())].to_vec();
            timeline.push_window(&take(mic), &take(system), end - at);
            at = end;
        }
        timeline
    }

    fn labels(mic: &[f32], system: &[f32]) -> Vec<(f64, f64, Speaker)> {
        let t = timeline(mic, system);
        let end_ms = mic.len().max(system.len()) as f64 * 1000.0 / RATE as f64;
        label_segment(0.0, end_ms, &t.slices_between(0.0, end_ms))
            .into_iter()
            .map(|p| (p.start_ms, p.end_ms, p.speaker))
            .collect()
    }

    fn concat(parts: &[Vec<f32>]) -> Vec<f32> {
        parts.concat()
    }

    #[test]
    fn timeline_slices_windows_on_the_vad_clock() {
        let t = timeline(&sine(1200, 0.5), &silence(1200));
        assert_eq!(t.len(), 12);
        let slices = t.slices_between(250.0, 520.0);
        let starts: Vec<f64> = slices.iter().map(|s| s.start_ms.round()).collect();
        assert_eq!(starts, vec![200.0, 300.0, 400.0, 500.0]);
        assert!((slices[0].mic_rms - 0.5 / 2f32.sqrt()).abs() < 0.01);
        assert_eq!(slices[0].system_rms, 0.0);

        // A short last window still advances the clock by its real length.
        let mut t = EnergyTimeline::new(RATE);
        t.push_window(&sine(600, 0.5), &[], (RATE as usize * 600) / 1000);
        t.push_window(
            &sine(250, 0.5),
            &sine(250, 0.5),
            (RATE as usize * 250) / 1000,
        );
        let last = *t.slices_between(0.0, 10_000.0).last().unwrap();
        assert!((last.start_ms - 800.0).abs() < 0.01);
        assert!((last.duration_ms - 50.0).abs() < 0.01);
    }

    #[test]
    fn pruning_keeps_only_what_later_segments_can_need() {
        let mut t = timeline(&sine(3000, 0.5), &silence(3000));
        t.prune_before(2000.0);
        assert_eq!(t.len(), 10);
        assert!(t.slices_between(0.0, 1999.0).is_empty());
    }

    #[test]
    fn only_the_microphone_talking_is_me() {
        assert_eq!(
            labels(&sine(4000, 0.3), &silence(4000)),
            vec![(0.0, 4000.0, Speaker::Me)]
        );
    }

    #[test]
    fn only_system_audio_is_others_even_with_headphone_bleed() {
        // Others talk; the mic picks up a little of it (-20 dB) plus room noise.
        let system = noise(4000, 0.4, 1);
        let mic: Vec<f32> = system
            .iter()
            .zip(noise(4000, 0.002, 2))
            .map(|(s, n)| s * 0.1 + n)
            .collect();
        assert_eq!(labels(&mic, &system), vec![(0.0, 4000.0, Speaker::Others)]);
    }

    #[test]
    fn a_turn_change_splits_the_segment_near_the_change() {
        let mic = concat(&[sine(3000, 0.3), silence(3000)]);
        let system = concat(&[silence(3000), noise(3000, 0.3, 3)]);
        let pieces = labels(&mic, &system);
        assert_eq!(pieces.len(), 2);
        assert_eq!((pieces[0].0, pieces[0].2), (0.0, Speaker::Me));
        assert!(
            (pieces[0].1 - 3000.0).abs() <= SLICE_MS,
            "split at {}",
            pieces[0].1
        );
        assert_eq!(pieces[0].1, pieces[1].0);
        assert_eq!((pieces[1].1, pieces[1].2), (6000.0, Speaker::Others));
    }

    #[test]
    fn short_interjections_do_not_split_a_turn() {
        // 300 ms "mm-hm" from the other side in the middle of my 4 s turn.
        let mic = concat(&[sine(2000, 0.3), silence(300), sine(1700, 0.3)]);
        let system = concat(&[silence(2000), noise(300, 0.3, 4), silence(1700)]);
        assert_eq!(labels(&mic, &system), vec![(0.0, 4000.0, Speaker::Me)]);
    }

    #[test]
    fn crosstalk_and_pauses_follow_the_surrounding_turn() {
        // Both equally loud for 1 s, then a pause, inside an Others turn.
        let system = concat(&[
            noise(2000, 0.3, 5),
            noise(1000, 0.3, 6),
            silence(400),
            noise(2000, 0.3, 7),
        ]);
        let mic = concat(&[silence(2000), sine(1000, 0.21), silence(2400)]);
        assert_eq!(labels(&mic, &system), vec![(0.0, 5400.0, Speaker::Others)]);
    }

    #[test]
    fn undecidable_segments_go_to_the_louder_source() {
        // Equal-ish energy throughout: no slice reaches the dominance ratio.
        let mic = sine(2000, 0.25);
        let system = noise(2000, 0.35, 8);
        assert_eq!(labels(&mic, &system), vec![(0.0, 2000.0, Speaker::Others)]);
        // No energy information at all (e.g. history pruned): a single piece, Me.
        assert_eq!(
            label_segment(100.0, 900.0, &[]),
            vec![LabelledPiece {
                start_ms: 100.0,
                end_ms: 900.0,
                speaker: Speaker::Me
            }]
        );
    }

    #[test]
    fn pieces_cover_the_segment_and_respect_the_minimum_turn() {
        // Alternating 1.2 s turns are all too short: they collapse instead of flickering.
        let mut mic = Vec::new();
        let mut system = Vec::new();
        for turn in 0..6 {
            let me = turn % 2 == 0;
            mic.extend(if me { sine(1200, 0.3) } else { silence(1200) });
            system.extend(if me {
                silence(1200)
            } else {
                noise(1200, 0.3, turn)
            });
        }
        let pieces = labels(&mic, &system);
        assert_eq!(pieces.first().unwrap().0, 0.0);
        assert_eq!(pieces.last().unwrap().1, 7200.0);
        for pair in pieces.windows(2) {
            assert_eq!(pair[0].1, pair[1].0);
            assert_ne!(pair[0].2, pair[1].2);
        }
        for piece in &pieces {
            assert!(piece.1 - piece.0 >= MIN_TURN_MS, "{piece:?}");
        }
        // A segment that starts mid-slice is clipped to its own bounds.
        let t = timeline(&sine(3000, 0.3), &silence(3000));
        let clipped = label_segment(1250.0, 2730.0, &t.slices_between(1250.0, 2730.0));
        assert_eq!(
            clipped,
            vec![LabelledPiece {
                start_ms: 1250.0,
                end_ms: 2730.0,
                speaker: Speaker::Me
            }]
        );
    }

    #[test]
    fn splitting_keeps_every_sample_once() {
        let samples: Vec<f32> = (0..16_000 * 5).map(|i| i as f32).collect();
        let pieces = [
            LabelledPiece {
                start_ms: 1000.0,
                end_ms: 3500.0,
                speaker: Speaker::Me,
            },
            LabelledPiece {
                start_ms: 3500.0,
                end_ms: 6000.0,
                speaker: Speaker::Others,
            },
        ];
        let parts = split_segment(&samples, 16_000, 1000.0, &pieces);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].0.len(), 40_000);
        assert_eq!((parts[0].1, parts[0].2), (1000.0, Speaker::Me));
        assert_eq!((parts[1].1, parts[1].2), (3500.0, Speaker::Others));
        assert_eq!(parts[1].0.first(), Some(&40_000.0));
        assert_eq!(parts[0].0.len() + parts[1].0.len(), samples.len());

        // Samples a little longer than the timestamps say still all land somewhere.
        let longer: Vec<f32> = vec![0.0; 16_000 * 5 + 37];
        let parts = split_segment(&longer, 16_000, 1000.0, &pieces);
        assert_eq!(parts.iter().map(|p| p.0.len()).sum::<usize>(), longer.len());

        // One piece: the segment as it was.
        let one = [LabelledPiece {
            start_ms: 1000.0,
            end_ms: 6000.0,
            speaker: Speaker::Others,
        }];
        let parts = split_segment(&samples, 16_000, 1000.0, &one);
        assert_eq!(parts, vec![(samples.clone(), 1000.0, Speaker::Others)]);
    }

    #[test]
    fn a_vad_segment_becomes_one_chunk_per_turn() {
        let mic = concat(&[sine(3000, 0.3), silence(3000)]);
        let system = concat(&[silence(3000), noise(3000, 0.3, 9)]);
        let t = timeline(&mic, &system);
        // The VAD's 16 kHz copy of the segment 1000-6000 ms.
        let samples = vec![0.1f32; 16 * 5000];
        let parts = label_and_split(&t, &samples, 16_000, 1000.0, 6000.0);
        assert_eq!(parts.len(), 2);
        assert_eq!((parts[0].1, parts[0].2), (1000.0, Speaker::Me));
        assert_eq!(parts[1].2, Speaker::Others);
        assert!((parts[1].1 - 3000.0).abs() <= SLICE_MS);
        assert!((parts[0].0.len() as f64 - 32_000.0).abs() <= 16.0 * SLICE_MS);
        assert_eq!(parts[0].0.len() + parts[1].0.len(), samples.len());
    }

    #[test]
    fn column_values_round_trip_and_unknown_values_are_no_label() {
        for speaker in [Speaker::Me, Speaker::Others] {
            assert_eq!(Speaker::from_column(speaker.as_column()), Some(speaker));
        }
        assert_eq!(Speaker::from_column("Mic"), None);
        for speaker in [Speaker::Me, Speaker::Others] {
            assert_eq!(Speaker::from_device(&speaker.device()), speaker);
        }
        assert_eq!(Speaker::Others.device(), DeviceType::System);
        assert_eq!(Speaker::from_column(""), None);
        assert_eq!(Speaker::from_column("speaker_1"), None);
    }

    #[test]
    fn labels_serialize_as_the_existing_speaker_column_values() {
        assert_eq!(serde_json::to_string(&Speaker::Me).unwrap(), "\"mic\"");
        assert_eq!(
            serde_json::to_string(&Speaker::Others).unwrap(),
            "\"system\""
        );
    }
}
