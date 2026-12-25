use std::collections::VecDeque;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use clifexp_core::event::AppEvent;
use clifexp_core::input::{KeyCode, KeyInput, KeyModifiers};
use crossbeam_channel::Sender;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;

pub const CSV_ENV: &str = "CLIFEXP_PERF_CSV";
pub const REPLAY_INTERVAL: Duration = Duration::from_millis(20);
pub const LATENCY_BUDGET: Duration = Duration::from_millis(16);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub key: String,
    pub latency: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    pub keys: usize,
    pub p50: Duration,
    pub p99: Duration,
    pub max: Duration,
}

#[derive(Debug, Default)]
struct Inner {
    pending: VecDeque<(Instant, String)>,
    handled: Vec<(Instant, String)>,
    samples: Vec<Sample>,
}

#[derive(Debug, Default)]
pub struct Recorder {
    inner: Mutex<Inner>,
}

impl Recorder {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn key_read(&self, at: Instant, key: &KeyInput) {
        self.lock().pending.push_back((at, key_label(key)));
    }

    pub fn key_handled(&self, at: Instant, needs_frame: bool) {
        let mut inner = self.lock();
        let Some((read, key)) = inner.pending.pop_front() else {
            return;
        };
        if needs_frame {
            inner.handled.push((read, key));
        } else {
            inner.samples.push(Sample {
                key,
                latency: at.saturating_duration_since(read),
            });
        }
    }

    pub fn frame_flushed(&self, at: Instant) {
        let mut inner = self.lock();
        let handled = std::mem::take(&mut inner.handled);
        inner
            .samples
            .extend(handled.into_iter().map(|(read, key)| Sample {
                key,
                latency: at.saturating_duration_since(read),
            }));
    }

    pub fn summary(&self) -> Summary {
        summarize(&self.lock().samples)
    }

    pub fn write_csv(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(out, "seq,key,latency_us")?;
        for (seq, sample) in self.lock().samples.iter().enumerate() {
            writeln!(
                out,
                "{seq},{},{}",
                csv_field(&sample.key),
                sample.latency.as_micros()
            )?;
        }
        Ok(())
    }

    pub fn finish(&self) -> io::Result<String> {
        let path = csv_path(std::env::var_os(CSV_ENV).map(PathBuf::from), std::process::id());
        let mut file = io::BufWriter::new(std::fs::File::create(&path)?);
        self.write_csv(&mut file)?;
        file.flush()?;
        Ok(format!(
            "perf-hud: {} — CSV {}",
            hud_text(self.summary()),
            path.display()
        ))
    }
}

pub fn csv_path(env: Option<PathBuf>, pid: u32) -> PathBuf {
    env.unwrap_or_else(|| std::env::temp_dir().join(format!("clifexp-perf-{pid}.csv")))
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

pub fn summarize(samples: &[Sample]) -> Summary {
    let mut latencies: Vec<Duration> = samples.iter().map(|s| s.latency).collect();
    latencies.sort_unstable();
    Summary {
        keys: latencies.len(),
        p50: percentile(&latencies, 50),
        p99: percentile(&latencies, 99),
        max: latencies.last().copied().unwrap_or_default(),
    }
}

pub fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    let rank = (sorted.len() * percent).div_ceil(100).max(1);
    sorted[rank.min(sorted.len()) - 1]
}

fn millis(value: Duration) -> f64 {
    value.as_secs_f64() * 1000.0
}

pub fn hud_text(summary: Summary) -> String {
    format!(
        "keys {} · p50 {:.1} ms · p99 {:.1} ms · max {:.1} ms",
        summary.keys,
        millis(summary.p50),
        millis(summary.p99),
        millis(summary.max)
    )
}

pub fn render_hud(frame: &mut Frame<'_>, summary: Summary) {
    let text = hud_text(summary);
    let area = frame.area();
    let width = u16::try_from(text.chars().count() + 2)
        .unwrap_or(u16::MAX)
        .min(area.width);
    if width == 0 || area.height == 0 {
        return;
    }
    let rect = Rect::new(area.right() - width, area.y, width, 1);
    let over = summary.p99 >= LATENCY_BUDGET;
    let style = Style::default()
        .fg(Color::Black)
        .bg(if over { Color::Red } else { Color::Green })
        .add_modifier(Modifier::BOLD);
    frame.render_widget(Span::styled(format!(" {text} "), style), rect);
}

pub fn key_label(key: &KeyInput) -> String {
    let mut label = String::new();
    for (flag, prefix) in [
        (KeyModifiers::CONTROL, "C-"),
        (KeyModifiers::ALT, "A-"),
        (KeyModifiers::SHIFT, "S-"),
        (KeyModifiers::SUPER, "D-"),
    ] {
        if key.modifiers.contains(flag) {
            label.push_str(prefix);
        }
    }
    match key.code {
        KeyCode::Char(' ') => label.push_str("Space"),
        KeyCode::Char(ch) => label.push(ch),
        KeyCode::F(n) => label.push_str(&format!("F{n}")),
        code => label.push_str(&format!("{code:?}")),
    }
    label
}

fn named_key(name: &str) -> Option<KeyCode> {
    Some(match name {
        "Enter" | "CR" => KeyCode::Enter,
        "Esc" => KeyCode::Esc,
        "Tab" => KeyCode::Tab,
        "BackTab" => KeyCode::BackTab,
        "BS" | "Backspace" => KeyCode::Backspace,
        "Del" | "Delete" => KeyCode::Delete,
        "Insert" => KeyCode::Insert,
        "Left" => KeyCode::Left,
        "Right" => KeyCode::Right,
        "Up" => KeyCode::Up,
        "Down" => KeyCode::Down,
        "Home" => KeyCode::Home,
        "End" => KeyCode::End,
        "PageUp" => KeyCode::PageUp,
        "PageDown" => KeyCode::PageDown,
        "Space" => KeyCode::Char(' '),
        "lt" => KeyCode::Char('<'),
        _ => {
            let number = name.strip_prefix('F')?.parse::<u8>().ok()?;
            KeyCode::F(number)
        }
    })
}

fn parse_special(token: &str) -> Result<KeyInput, String> {
    let mut rest = token;
    let mut modifiers = KeyModifiers::NONE;
    loop {
        let flag = match rest.get(..2) {
            Some("C-") => KeyModifiers::CONTROL,
            Some("A-") => KeyModifiers::ALT,
            Some("S-") => KeyModifiers::SHIFT,
            _ => break,
        };
        modifiers |= flag;
        rest = &rest[2..];
    }
    let mut chars = rest.chars();
    let code = match (chars.next(), chars.next()) {
        (Some(ch), None) => KeyCode::Char(ch),
        _ => named_key(rest).ok_or_else(|| format!("unknown key <{token}>"))?,
    };
    Ok(KeyInput::new(code, modifiers))
}

pub fn parse_keys(script: &str) -> Result<Vec<KeyInput>, String> {
    let mut keys = Vec::new();
    for (number, line) in script.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        for token in line.split_whitespace() {
            let mut rest = token;
            while let Some(ch) = rest.chars().next() {
                if ch == '<'
                    && let Some(close) = rest.find('>')
                    && close > 1
                {
                    let key = parse_special(&rest[1..close])
                        .map_err(|err| format!("line {}: {err}", number + 1))?;
                    keys.push(key);
                    rest = &rest[close + 1..];
                } else {
                    keys.push(KeyInput::new(KeyCode::Char(ch), KeyModifiers::NONE));
                    rest = &rest[ch.len_utf8()..];
                }
            }
        }
    }
    Ok(keys)
}

pub fn load_replay(path: &Path) -> io::Result<Vec<KeyInput>> {
    let script = std::fs::read_to_string(path)?;
    parse_keys(&script)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {err}", path.display())))
}

pub fn spawn_replay(
    keys: Vec<KeyInput>,
    interval: Duration,
    tx: Sender<AppEvent>,
    recorder: Arc<Recorder>,
) -> io::Result<()> {
    thread::Builder::new().name("replay".into()).spawn(move || {
        for key in keys {
            thread::sleep(interval);
            recorder.key_read(Instant::now(), &key);
            if tx.send(AppEvent::Key(key)).is_err() {
                break;
            }
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(ch: char) -> KeyInput {
        KeyInput::new(KeyCode::Char(ch), KeyModifiers::NONE)
    }

    #[test]
    fn percentiles_use_the_nearest_rank() {
        let sorted: Vec<Duration> = (1..=100).map(Duration::from_millis).collect();
        assert_eq!(percentile(&sorted, 50), Duration::from_millis(50));
        assert_eq!(percentile(&sorted, 99), Duration::from_millis(99));
        assert_eq!(percentile(&sorted[..1], 99), Duration::from_millis(1));
        assert_eq!(percentile(&[], 99), Duration::ZERO);
    }

    #[test]
    fn keys_are_measured_from_read_to_the_next_flush_in_order() {
        let recorder = Recorder::new();
        let start = Instant::now();
        recorder.key_read(start, &key('j'));
        recorder.key_read(start + Duration::from_millis(1), &key('k'));
        recorder.key_read(start + Duration::from_millis(2), &key('g'));
        recorder.key_handled(start + Duration::from_millis(3), true);
        recorder.frame_flushed(start + Duration::from_millis(4));
        recorder.key_handled(start + Duration::from_millis(5), true);
        recorder.key_handled(start + Duration::from_millis(6), false);
        recorder.frame_flushed(start + Duration::from_millis(9));
        recorder.frame_flushed(start + Duration::from_millis(30));
        let summary = recorder.summary();
        assert_eq!(summary.keys, 3);
        assert_eq!(summary.p50, Duration::from_millis(4));
        assert_eq!(summary.max, Duration::from_millis(8));
        let mut csv = Vec::new();
        recorder.write_csv(&mut csv).unwrap();
        assert_eq!(
            String::from_utf8(csv).unwrap(),
            "seq,key,latency_us\n0,j,4000\n1,g,4000\n2,k,8000\n"
        );
    }

    #[test]
    fn the_key_script_reads_literals_names_and_modifiers() {
        let keys = parse_keys("# comment\njj<Down> <C-d>\n/fi<Space><lt><Esc> <F5><S-Tab>\n").unwrap();
        let labels: Vec<String> = keys.iter().map(key_label).collect();
        assert_eq!(
            labels,
            [
                "j", "j", "Down", "C-d", "/", "f", "i", "Space", "<", "Esc", "F5", "S-Tab"
            ]
        );
        assert_eq!(parse_keys("<Nope>").unwrap_err(), "line 1: unknown key <Nope>");
    }

    #[test]
    fn the_replay_fixture_has_a_thousand_keys_then_quits() {
        let keys = parse_keys(include_str!("../../../tests/fixtures/perf/replay-10k.keys")).unwrap();
        assert_eq!(keys.len(), 1_003);
        let tail: Vec<String> = keys[1_000..].iter().map(key_label).collect();
        assert_eq!(tail, [":", "q", "Enter"]);
    }

    #[test]
    fn the_csv_path_defaults_to_the_temp_dir() {
        assert_eq!(
            csv_path(Some(PathBuf::from("/x.csv")), 7),
            PathBuf::from("/x.csv")
        );
        assert_eq!(csv_path(None, 7), std::env::temp_dir().join("clifexp-perf-7.csv"));
        assert_eq!(csv_field("a,b"), "\"a,b\"");
    }

    #[test]
    fn the_hud_turns_red_at_the_budget() {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 3)).unwrap();
        let summary = Summary {
            keys: 3,
            p50: Duration::from_millis(2),
            p99: Duration::from_millis(16),
            max: Duration::from_millis(20),
        };
        let _ = terminal.draw(|frame| render_hud(frame, summary)).unwrap();
        let buffer = terminal.backend().buffer();
        let line: String = (0..60).map(|x| buffer[(x, 0)].symbol()).collect();
        assert!(
            line.ends_with(" keys 3 · p50 2.0 ms · p99 16.0 ms · max 20.0 ms "),
            "{line}"
        );
        assert_eq!(buffer[(59, 0)].bg, Color::Red);
    }
}
