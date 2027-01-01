use super::*;
use std::{
    pin::Pin,
    sync::Arc,
    task::{Poll, Wake, Waker},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    OpenFile,
    OpenFolder,
    ExportEdits,
    ExportPanels(export::ExportFormat),
    ImportEdits,
}

type Selection = Pin<Box<dyn Future<Output = Option<PathBuf>>>>;

pub(super) struct Dialog {
    action: Action,
    selection: Option<Selection>,
}

struct Repaint(Context);

impl Wake for Repaint {
    fn wake(self: Arc<Self>) {
        self.0.request_repaint();
    }
}

impl Action {
    // On macOS a synchronous runModal inside winit can dispatch another event
    // before the current handler returns. Use an attached, asynchronous sheet.
    fn begin(self, frame: &eframe::Frame, title: &str) -> Selection {
        let dialog = rfd::AsyncFileDialog::new().set_parent(frame);
        let title = title.to_owned();
        Box::pin(async move {
            let file = match self {
                Self::OpenFile => {
                    let extensions: Vec<_> = book::EXTENSIONS
                        .iter()
                        .flat_map(|ext| [ext.to_string(), ext.to_ascii_uppercase()])
                        .collect();
                    dialog
                        .add_filter("Comics and images", &extensions)
                        .add_filter("All files", &["*"])
                        .pick_file()
                        .await
                }
                Self::OpenFolder => dialog.pick_folder().await,
                Self::ExportEdits => {
                    dialog
                        .set_file_name(format!("{title}.panelight.json"))
                        .add_filter("Panelight edits", &["json"])
                        .save_file()
                        .await
                }
                Self::ExportPanels(export::ExportFormat::Cbz) => {
                    dialog
                        .set_file_name(format!("{title} (panels).cbz"))
                        .add_filter("Comic archive (CBZ)", &["cbz"])
                        .save_file()
                        .await
                }
                Self::ExportPanels(export::ExportFormat::Cbt) => {
                    dialog
                        .set_file_name(format!("{title} (panels).cbt"))
                        .add_filter("Comic archive (CBT)", &["cbt"])
                        .save_file()
                        .await
                }
                Self::ExportPanels(export::ExportFormat::Folder) => dialog.pick_folder().await,
                Self::ImportEdits => {
                    dialog
                        .add_filter("Panelight edits", &["json"])
                        .pick_file()
                        .await
                }
            }?;
            Some(file.path().to_owned())
        })
    }
}

impl Reader {
    pub(super) fn choose(&mut self, action: Action) {
        if self.dialog.is_some() {
            return;
        }
        match action {
            Action::ExportEdits if self.layouts.is_empty() => {
                self.notice = None;
                self.error = Some("No custom panel edits to export for this comic.".into());
                return;
            }
            Action::ExportPanels(_)
                if self.export_status.is_some() || self.current_path.is_none() =>
            {
                return;
            }
            Action::ImportEdits if self.progress.is_none() => return,
            _ => {}
        }
        self.peek_at = None;
        self.dialog = Some(Dialog {
            action,
            selection: None,
        });
    }

    pub(super) fn poll_dialog(&mut self, ctx: &Context, frame: &eframe::Frame) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let action = dialog.action;
        let selection = dialog
            .selection
            .get_or_insert_with(|| action.begin(frame, &self.title));
        let waker = Waker::from(Arc::new(Repaint(ctx.clone())));
        let Poll::Ready(path) = selection
            .as_mut()
            .poll(&mut std::task::Context::from_waker(&waker))
        else {
            return;
        };
        self.dialog = None;
        ctx.request_repaint();
        let Some(path) = path else {
            if matches!(action, Action::ExportPanels(_)) {
                self.pending_export = None;
            }
            return;
        };
        match action {
            Action::OpenFile | Action::OpenFolder => self.open(ctx, path),
            Action::ExportEdits => {
                if let Err(e) = std::fs::write(path, progress::export_layouts_json(&self.layouts)) {
                    self.error = Some(format!("Could not export panel edits. {e}"));
                }
            }
            Action::ExportPanels(format) => {
                if let Some(mut config) = self.pending_export.take() {
                    config.format = format;
                    if format.is_archive() && config.approved.is_none() && path.exists() {
                        let Some(src) = &self.current_path else {
                            return;
                        };
                        match export::replacement(src, &path) {
                            Ok(handle) => config.approved = Some(handle),
                            Err(e) => {
                                self.error = Some(e);
                                return;
                            }
                        }
                        let prompt = rfd::AsyncMessageDialog::new()
                            .set_parent(frame)
                            .set_title("Replace existing archive?")
                            .set_description(path.display().to_string())
                            .set_buttons(rfd::MessageButtons::OkCancel);
                        self.pending_export = Some(config);
                        self.dialog = Some(Dialog {
                            action,
                            selection: Some(Box::pin(async move {
                                (prompt.show().await == rfd::MessageDialogResult::Ok)
                                    .then_some(path)
                            })),
                        });
                        return;
                    }
                    self.start_export(ctx, path, config);
                }
            }
            Action::ImportEdits => self.import_edits(path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_dialog_ignores_other_requests_and_cancel_keeps_the_book() {
        let ctx = Context::default();
        let frame = eframe::Frame::_new_kittest();
        let mut reader = Reader::new();
        reader.current_path = Some("current.cbz".into());
        reader.choose(Action::OpenFile);
        let mut first = true;
        reader.dialog.as_mut().unwrap().selection =
            Some(Box::pin(std::future::poll_fn(move |cx| {
                if std::mem::take(&mut first) {
                    cx.waker().wake_by_ref();
                    Poll::Pending
                } else {
                    Poll::Ready(None)
                }
            })));
        reader.poll_dialog(&ctx, &frame);
        reader.choose(Action::ExportPanels(export::ExportFormat::Cbz));
        assert_eq!(reader.dialog.as_ref().unwrap().action, Action::OpenFile);
        reader.poll_dialog(&ctx, &frame);
        assert!(reader.dialog.is_none());
        assert!(reader.opening.target.is_none());
        assert_eq!(reader.current_path, Some("current.cbz".into()));
    }

    #[test]
    fn a_selection_queues_one_open_and_releases_the_dialog() {
        for action in [Action::OpenFile, Action::OpenFolder] {
            let mut reader = Reader::new();
            reader.choose(action);
            let path = asset(SAMPLE);
            reader.dialog.as_mut().unwrap().selection =
                Some(Box::pin(std::future::ready(Some(path.clone()))));
            reader.poll_dialog(&Context::default(), &eframe::Frame::_new_kittest());
            assert!(reader.dialog.is_none());
            assert_eq!(reader.opening.target, Some(path));
        }
    }
}
