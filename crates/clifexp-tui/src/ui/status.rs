use std::path::Path;

use clifexp_platform::path::display_path;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::ui::Theme;
use clifexp_core::state::{
    AppState, CliMode, CompletionView, Focus, MessageLevel, Overlay, TabKind, ViewMode,
};
use clifexp_render::pdf::PageRotation;
use ratatui::style::Modifier;

const SPINNER_UTF8: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const SPINNER_ASCII: [&str; 4] = ["|", "/", "-", "\\"];
const STATUS_CWD_MAX: usize = 40;
pub(crate) const MAX_CANDIDATES: usize = 8;

pub fn render(state: &AppState, frame: &mut Frame<'_>, area: Rect, theme: &Theme, image_protocol: &str) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    if let Some(view) = completion(state) {
        frame.render_widget(
            Paragraph::new(Line::from(candidate_spans(view, theme))).style(theme.status_bar),
            area,
        );
        return;
    }

    if let Some(msg) = &state.status.message {
        let (style, text) = match msg.level {
            MessageLevel::Info => (theme.msg_info, msg.text.clone()),
            MessageLevel::Warn => (theme.msg_warn, format!("WARN: {}", msg.text)),
            MessageLevel::Error => (theme.msg_error, format!("ERROR: {}", msg.text)),
        };
        let text = if theme.ascii {
            crate::ui::ascii_text(&text).into_owned()
        } else {
            text
        };
        frame.render_widget(Paragraph::new(Line::from(text)).style(style), area);
        return;
    }

    let segments = build_segments(state, theme, image_protocol);
    let mut spans: Vec<Span<'_>> = Vec::with_capacity(segments.len().saturating_mul(2));
    for (idx, seg) in segments.into_iter().enumerate() {
        if idx > 0 {
            spans.push(Span::styled(theme.symbols.sep, theme.status_sep));
        }
        let seg = if theme.ascii {
            crate::ui::ascii_text(&seg).into_owned()
        } else {
            seg
        };
        spans.push(Span::styled(seg, theme.status_bar));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)).style(theme.status_bar), area);
}

fn completion(state: &AppState) -> Option<&CompletionView> {
    if state.focus != Focus::Cli(CliMode::Command) {
        return None;
    }
    state
        .cli
        .completion
        .as_ref()
        .filter(|view| view.line == state.cli.buffer && view.rows() > 0)
}

pub(crate) fn candidate_labels(view: &CompletionView) -> (Vec<(&str, bool)>, usize) {
    let labels: Vec<&str> = view
        .items
        .iter()
        .map(|item| item.value.as_str())
        .chain(view.history.iter().map(|matched| matched.line.as_str()))
        .collect();
    let start = view.selected.saturating_sub(MAX_CANDIDATES - 1);
    let end = (start + MAX_CANDIDATES).min(labels.len());
    let hidden = view.total.saturating_sub(view.items.len()) + labels.len() - (end - start);
    let shown = labels[start..end]
        .iter()
        .enumerate()
        .map(|(offset, label)| (*label, start + offset == view.selected))
        .collect();
    (shown, hidden)
}

fn candidate_spans<'a>(view: &'a CompletionView, theme: &Theme) -> Vec<Span<'a>> {
    let (shown, hidden) = candidate_labels(view);
    let mut spans = Vec::with_capacity(shown.len() * 2 + 1);
    for (idx, (label, selected)) in shown.into_iter().enumerate() {
        if idx > 0 {
            spans.push(Span::styled("  ", theme.status_bar));
        }
        let style = if selected {
            theme.status_bar.add_modifier(Modifier::REVERSED)
        } else {
            theme.status_bar
        };
        spans.push(Span::styled(label, style));
    }
    if hidden > 0 {
        spans.push(Span::styled(format!("  (+{hidden} more)"), theme.status_sep));
    }
    spans
}

fn build_segments(state: &AppState, theme: &Theme, image_protocol: &str) -> Vec<String> {
    if let Overlay::Image(modal) = &state.overlay {
        let mut segs = Vec::new();
        let file = modal
            .current_path()
            .and_then(Path::file_name)
            .map_or_else(|| "image".to_owned(), |n| n.to_string_lossy().into_owned());
        segs.push(format!("{file} ({}/{})", modal.index + 1, modal.gallery.len()));
        if let Some((w, h)) = modal.decoded_size {
            segs.push(format!("{w}{}{h}", theme.symbols.cross));
        }
        segs.push(image_protocol.to_owned());
        segs.push("n/p: Next/Prev  Esc: Close".to_owned());
        return segs;
    }
    if state.output_panel.focused
        && let Some(out) = state.output_panel.shown()
    {
        let total = out.total_lines().max(1);
        let mut segs = vec![
            "Output".to_owned(),
            format!("Line {}/{total}", (out.cursor + 1).min(total)),
        ];
        segs.extend(out.search.status());
        if let Some((first, last)) = state.output_panel.selection() {
            segs.push(format!("{} selected", last - first + 1));
        }
        segs.push("+/-: Resize  g o: Back to View".to_owned());
        return segs;
    }

    match &state.tabs.active_tab().kind {
        TabKind::Explorer => {
            let mut segs = Vec::new();
            let home = state.config.home_dir.as_deref().unwrap_or_else(|| Path::new(""));
            segs.push(display_path(&state.explorer.cwd.path, home, STATUS_CWD_MAX));

            let total = state.explorer.entries.len();
            let hidden = state.explorer.entries.iter().filter(|e| e.is_hidden).count();
            if hidden > 0 {
                segs.push(format!("{total} items ({hidden} hidden)"));
            } else {
                segs.push(format!("{total} items"));
            }

            if !state.explorer.filter.is_empty() {
                segs.push(format!("filter: {}", state.explorer.filter));
            }

            if let Some(git) = &state.explorer.git {
                if let Some(label) = git.branch_label() {
                    segs.push(label);
                }
                if let Some(reason) = git.skipped {
                    segs.push(reason.status_note().to_owned());
                }
            }

            if state.status.active_jobs > 0 {
                let spinner = if theme.ascii {
                    SPINNER_ASCII[usize::from(state.status.spinner_tick) % SPINNER_ASCII.len()]
                } else {
                    SPINNER_UTF8[usize::from(state.status.spinner_tick) % SPINNER_UTF8.len()]
                };
                let label = if state.status.active_jobs == 1 {
                    "job"
                } else {
                    "jobs"
                };
                segs.push(format!("{spinner} {} {label}", state.status.active_jobs));
            }
            segs
        }
        TabKind::Document(doc) => {
            if doc.view.mode == ViewMode::Page {
                let mut segs = vec![
                    format!("TAB {}/{}", state.tabs.active + 1, state.tabs.tabs.len()),
                    "PDF".to_owned(),
                ];
                if let Some((page, pages)) = doc.view.page_position() {
                    segs.push(format!("Page {page}/{pages}"));
                }
                if let Some(pdf) = doc.view.pdf.as_deref() {
                    segs.push(pdf.display_zoom_label());
                    if pdf.rotation != PageRotation::Deg0 {
                        let rot = if theme.ascii {
                            format!("{} deg", pdf.rotation.degrees())
                        } else {
                            format!("{}°", pdf.rotation.degrees())
                        };
                        segs.push(rot);
                    }
                }
                segs.push(image_protocol.to_owned());
                segs.extend(doc.view.search.status());
                segs.push("Ctrl+Tab: Next Tab  :q Close Tab".to_owned());
                return segs;
            }
            let mut segs = vec![
                format!("TAB {}/{}", state.tabs.active + 1, state.tabs.tabs.len()),
                if doc.is_help() {
                    "Help"
                } else {
                    doc_kind_label(&doc.path)
                }
                .to_owned(),
                doc_position(doc.view.position(state.doc_rows())),
            ];
            if let Some((page, pages)) = doc.view.page_position() {
                segs.push(format!("page {page}/{pages}"));
            }
            segs.extend(doc.view.search.status());
            segs.push("Ctrl+Tab: Next Tab  :q Close Tab".to_owned());
            segs
        }
        TabKind::Settings(_) => vec![
            format!("TAB {}/{}", state.tabs.active + 1, state.tabs.tabs.len()),
            "Settings".to_owned(),
            "h/l: Change  j/k: Choose".to_owned(),
            "Ctrl+Tab: Next Tab  :q Close Tab".to_owned(),
        ],
        TabKind::Output(out) => {
            let total = out.total_lines();
            let line_seg = if total > 0 {
                let line_no = (out.scroll + 1).min(total);
                let pct = (line_no * 100) / total;
                format!("Line {line_no}/{total} ({pct}%)")
            } else {
                "Line 1".to_owned()
            };
            let mut segs = vec![
                format!("TAB {}/{}", state.tabs.active + 1, state.tabs.tabs.len()),
                "Output".to_owned(),
                line_seg,
            ];
            segs.extend(out.search.status());
            if out.has_targets() {
                segs.push("Enter: Open Result".to_owned());
            }
            segs.push("Ctrl+Tab: Next Tab  :q Close Tab".to_owned());
            segs
        }
    }
}

fn doc_position((line, total, pct): (usize, usize, usize)) -> String {
    if total == 0 {
        "Line 1".to_owned()
    } else {
        format!("Line {line}/{total} ({pct}%)")
    }
}

fn doc_kind_label(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("md" | "markdown") => "Markdown",
        Some("html" | "htm") => "HTML",
        Some("pdf") => "PDF",
        Some("rs" | "py" | "js" | "ts" | "c" | "cpp" | "h" | "go" | "java" | "toml" | "json") => "Code",
        _ => "Text",
    }
}
