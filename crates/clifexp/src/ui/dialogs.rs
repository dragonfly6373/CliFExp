use clifexp_core::event::AppEvent;
use clifexp_core::state::validate_folder_name;
use clifexp_platform::bookmarks::BookmarkStore;
use clifexp_platform::print::{MAX_COPIES, PrintJobOptions, PrinterInfo, parse_page_ranges};
use egui::{Align, Button, ComboBox, Id, Key, Layout, Modal, RichText, TextEdit, Ui, vec2};

use super::{BookmarkPromptMode, DesktopRequest, DrawCtx};

const LICENSE: &str = env!("CARGO_PKG_LICENSE");
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn new_folder(ui: &Ui, ctx: &mut DrawCtx<'_>) {
    let Some(prompt) = ctx.ui_state.new_folder.as_mut() else {
        return;
    };
    let mut submit = false;
    let mut cancel = false;
    let modal = Modal::new(Id::unique("new-folder")).show(ui.ctx(), |ui| {
        ui.set_width(340.0);
        ui.heading("New Folder");
        ui.add_space(4.0);
        ui.label(RichText::new(prompt.parent.to_string_lossy()).weak().small());
        ui.add_space(8.0);
        let edit = ui.add(
            TextEdit::singleline(&mut prompt.name)
                .hint_text("Folder name")
                .desired_width(f32::INFINITY),
        );
        if !prompt.focused {
            edit.request_focus();
            prompt.focused = true;
        }
        if edit.changed() {
            prompt.error = None;
        }
        if let Some(error) = prompt.error {
            ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
        }
        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            submit = true;
        }
        ui.add_space(8.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let valid = validate_folder_name(&prompt.name).is_ok();
            if ui
                .add_enabled(valid, Button::new("Create").min_size(vec2(80.0, 30.0)))
                .clicked()
            {
                submit = true;
            }
            if ui.add(Button::new("Cancel").min_size(vec2(80.0, 30.0))).clicked() {
                cancel = true;
            }
        });
    });
    if modal.should_close() {
        cancel = true;
    }
    if submit {
        match validate_folder_name(&prompt.name) {
            Ok(name) => {
                ctx.intents.push(AppEvent::NewFolder {
                    parent: prompt.parent.clone(),
                    name: name.to_owned(),
                });
                cancel = true;
            }
            Err(error) => prompt.error = Some(error),
        }
    }
    if cancel {
        ctx.ui_state.new_folder = None;
    }
}

pub fn bookmark(ui: &Ui, ctx: &mut DrawCtx<'_>) {
    let Some(prompt) = ctx.ui_state.bookmark_dialog.as_mut() else {
        return;
    };
    let mut submit = false;
    let mut cancel = false;
    let (heading, subtitle, confirm_label) = match &prompt.mode {
        BookmarkPromptMode::Add { path } => {
            ("Add Bookmark", Some(path.to_string_lossy().into_owned()), "Save")
        }
        BookmarkPromptMode::Rename { old_name } => (
            "Rename Bookmark",
            Some(format!("Current name: {old_name}")),
            "Rename",
        ),
    };
    let modal = Modal::new(Id::unique("bookmark-dialog")).show(ui.ctx(), |ui| {
        ui.set_width(340.0);
        ui.heading(heading);
        if let Some(sub) = subtitle {
            ui.add_space(4.0);
            ui.label(RichText::new(sub).weak().small());
        }
        ui.add_space(8.0);
        let edit = ui.add(
            TextEdit::singleline(&mut prompt.name)
                .hint_text("Bookmark name (letters, digits, _ or -)")
                .desired_width(f32::INFINITY),
        );
        if !prompt.focused {
            edit.request_focus();
            prompt.focused = true;
        }
        if edit.changed() {
            prompt.error = None;
        }
        if let Some(error) = &prompt.error {
            ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
        }
        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            submit = true;
        }
        ui.add_space(8.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let valid = BookmarkStore::is_valid_name(prompt.name.trim());
            if ui
                .add_enabled(valid, Button::new(confirm_label).min_size(vec2(80.0, 30.0)))
                .clicked()
            {
                submit = true;
            }
            if ui.add(Button::new("Cancel").min_size(vec2(80.0, 30.0))).clicked() {
                cancel = true;
            }
        });
    });
    if modal.should_close() {
        cancel = true;
    }
    if submit {
        let trimmed = prompt.name.trim().to_owned();
        if BookmarkStore::is_valid_name(&trimmed) {
            let req = match &prompt.mode {
                BookmarkPromptMode::Add { path } => DesktopRequest::AddBookmark {
                    path: path.clone(),
                    name: Some(trimmed),
                },
                BookmarkPromptMode::Rename { old_name } => DesktopRequest::RenameBookmark {
                    old_name: old_name.clone(),
                    new_name: trimmed,
                },
            };
            ctx.desktop_requests.push(req);
            cancel = true;
        } else {
            prompt.error = Some("use letters, digits, _ or -".to_owned());
        }
    }
    if cancel {
        ctx.ui_state.bookmark_dialog = None;
    }
}

pub fn about(ui: &Ui, ctx: &mut DrawCtx<'_>) {
    if !ctx.ui_state.about_open {
        return;
    }
    let modal = Modal::new(Id::unique("about")).show(ui.ctx(), |ui| {
        ui.set_width(320.0);
        ui.vertical_centered(|ui| {
            ui.heading("CliFExp");
            ui.label(RichText::new(format!("Version {VERSION}")).weak());
            ui.add_space(8.0);
            ui.label("A file explorer driven by a command line.");
            ui.add_space(8.0);
            ui.label(RichText::new(format!("License: {LICENSE}")).small());
            ui.hyperlink(REPOSITORY);
            ui.add_space(8.0);
            ui.button("Close").clicked()
        })
        .inner
    });
    if modal.inner || modal.should_close() {
        ctx.ui_state.about_open = false;
    }
}

fn printer_label(printer: &PrinterInfo) -> String {
    let mut label = printer.name.clone();
    if printer.is_default {
        label.push_str(" (default)");
    }
    if !printer.info.is_empty() && printer.info != printer.name {
        label.push_str(" — ");
        label.push_str(&printer.info);
    }
    label
}

fn print_dialog_subtitle(title: &str, host: &str) -> String {
    format!("{title} · CUPS ({host})")
}

pub fn print(ui: &Ui, ctx: &mut DrawCtx<'_>) {
    let Some(prompt) = ctx.ui_state.print_dialog.as_mut() else {
        return;
    };
    if prompt.printers.is_empty() {
        ctx.intents.push(AppEvent::ClosePrintDialog);
        ctx.ui_state.print_dialog = None;
        return;
    }
    if prompt.selected_printer >= prompt.printers.len() {
        prompt.selected_printer = 0;
    }
    let mut submit = false;
    let mut cancel = false;
    let parsed_ranges = parse_page_ranges(&prompt.page_range);
    let valid_ranges = parsed_ranges.is_ok();
    let modal = Modal::new(Id::unique("cups-print-dialog")).show(ui.ctx(), |ui| {
        ui.set_width(380.0);
        ui.heading("Print PDF");
        ui.add_space(4.0);
        ui.label(
            RichText::new(print_dialog_subtitle(&prompt.title, &prompt.host))
                .weak()
                .small(),
        );
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            ui.label("Printer:");
            let current_label = printer_label(&prompt.printers[prompt.selected_printer]);
            ComboBox::from_id_salt("cups-printer-select")
                .selected_text(current_label)
                .width(280.0)
                .show_ui(ui, |ui| {
                    for (idx, printer) in prompt.printers.iter().enumerate() {
                        let text = printer_label(printer);
                        let _ = ui.selectable_value(&mut prompt.selected_printer, idx, text);
                    }
                });
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Copies:");
            if ui
                .add_enabled(prompt.copies > 1, Button::new("−").min_size(vec2(28.0, 24.0)))
                .clicked()
            {
                prompt.copies = prompt.copies.saturating_sub(1).max(1);
            }
            ui.label(RichText::new(prompt.copies.to_string()).strong());
            if ui
                .add_enabled(
                    prompt.copies < MAX_COPIES,
                    Button::new("+").min_size(vec2(28.0, 24.0)),
                )
                .clicked()
            {
                prompt.copies = (prompt.copies + 1).min(MAX_COPIES);
            }
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Pages:");
            let edit = ui.add(
                TextEdit::singleline(&mut prompt.page_range)
                    .hint_text("All pages (e.g. 1-3, 5)")
                    .desired_width(f32::INFINITY),
            );
            if edit.changed() {
                prompt.error = None;
            }
            if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                submit = true;
            }
        });

        if let Err(err) = &parsed_ranges {
            ui.add_space(4.0);
            ui.label(RichText::new(err).color(ui.visuals().error_fg_color).small());
        } else if let Some(err) = &prompt.error {
            ui.add_space(4.0);
            ui.label(RichText::new(err).color(ui.visuals().error_fg_color).small());
        }

        ui.add_space(12.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(valid_ranges, Button::new("Print").min_size(vec2(84.0, 30.0)))
                .clicked()
            {
                submit = true;
            }
            if ui.add(Button::new("Cancel").min_size(vec2(84.0, 30.0))).clicked() {
                cancel = true;
            }
        });
    });
    if modal.should_close() {
        cancel = true;
    }
    if submit {
        match parse_page_ranges(&prompt.page_range) {
            Ok(page_ranges) => {
                let printer = prompt.printers[prompt.selected_printer].name.clone();
                ctx.intents.push(AppEvent::SubmitCupsPrint {
                    path: prompt.path.clone(),
                    title: prompt.title.clone(),
                    options: PrintJobOptions {
                        printer,
                        copies: prompt.copies.clamp(1, MAX_COPIES),
                        page_ranges,
                        endpoint: prompt.endpoint.clone(),
                    },
                });
                ctx.ui_state.print_dialog = None;
            }
            Err(err) => prompt.error = Some(err),
        }
    } else if cancel {
        ctx.intents.push(AppEvent::ClosePrintDialog);
        ctx.ui_state.print_dialog = None;
    }
}

#[cfg(test)]
mod tests {
    use super::print_dialog_subtitle;

    #[test]
    fn print_dialog_subtitle_shows_not_encrypted_next_to_a_remote_host() {
        assert_eq!(
            print_dialog_subtitle("report.pdf", "print.example, not encrypted"),
            "report.pdf · CUPS (print.example, not encrypted)"
        );
        assert_eq!(
            print_dialog_subtitle("report.pdf", "workstation"),
            "report.pdf · CUPS (workstation)"
        );
    }
}
