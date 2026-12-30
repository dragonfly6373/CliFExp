use clifexp_core::event::AppEvent;
use clifexp_core::state::validate_folder_name;
use clifexp_platform::bookmarks::BookmarkStore;
use egui::{Align, Button, Id, Key, Layout, Modal, RichText, TextEdit, Ui, vec2};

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
