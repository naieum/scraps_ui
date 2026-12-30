use super::*;

#[derive(Clone, Copy)]
enum Operation {
    Document,
    Theme,
    Project,
    Export,
    Palette,
    SaveLayout,
    OpenLayout,
    #[cfg(feature = "pdf")]
    Pdf,
}
impl Operation {
    fn name(self) -> &'static str {
        match self {
            Self::Document => "Open design or view",
            Self::Theme => "Import theme",
            Self::Project => "Save design as…",
            Self::Export => "Export view as…",
            Self::Palette => "Export theme as…",
            Self::SaveLayout => "Save layout as…",
            Self::OpenLayout => "Open layout",
            #[cfg(feature = "pdf")]
            Self::Pdf => "Open PDF",
        }
    }
}
impl Desk {
    pub(super) fn file_menu(self: &Rc<Self>, ctx: &mut EventCtx<'_>) {
        use Operation::*;
        let items = [
            Document,
            Theme,
            Project,
            Export,
            Palette,
            SaveLayout,
            OpenLayout,
            #[cfg(feature = "pdf")]
            Pdf,
        ];
        let desk = self.clone();
        popup(
            ctx,
            vec2(ctx.bounds.x, ctx.bounds.bottom() + 3.),
            225.,
            items.iter().map(|op| MenuItem::new(op.name())).collect(),
            move |ctx, i| {
                if let Some(window) = ctx.window_handle() {
                    desk.choose(&window, items[i])
                }
            },
        );
    }
    fn choose(self: &Rc<Self>, window: &WindowHandle, op: Operation) {
        use Operation::*;
        let (action, filename, ext) = match op {
            Document | Theme | OpenLayout => (FileAction::Open, "", "json"),
            Project => (FileAction::Save, "field.design.json", "json"),
            Export => (FileAction::Save, "field.bui.json", "json"),
            Palette => (FileAction::Save, "field.theme.json", "json"),
            SaveLayout => (FileAction::Save, "field.layout.json", "json"),
            #[cfg(feature = "pdf")]
            Pdf => (FileAction::Open, "", "pdf"),
        };
        let mut dialog = FileDialog::new()
            .set_title(op.name())
            .add_filter(ext.to_uppercase(), &[ext]);
        if !filename.is_empty() {
            dialog = dialog.set_file_name(filename);
        }
        let desk = self.clone();
        let owner = window.clone();
        window.file_dialog(action, dialog, move |paths| {
            let Some(path) = paths.and_then(|mut p| p.pop()) else {
                return;
            };
            match desk.perform(op, &path) {
                Ok(()) => desk
                    .status
                    .set(format!("{}  ·  {}", op.name(), path.display())),
                Err(error) => {
                    desk.status.set(error.to_string());
                    owner.message_dialog(
                        MessageDialog::new()
                            .set_title(op.name())
                            .set_level(MessageLevel::Error)
                            .set_description(format!("{}\n{error:#}", path.display())),
                        |_| {},
                    );
                }
            }
        });
    }
    fn perform(&self, op: Operation, path: &Path) -> Result<()> {
        use Operation::*;
        match op {
            Document | Theme => {
                if matches!(op, Document) {
                    self.design.open(path)?
                } else {
                    self.design.open_theme(path)?
                }
                self.show("design");
            }
            Project => self.design.snapshot().save(path)?,
            Export => self.design.snapshot().export_document(path)?,
            Palette => self.design.snapshot().export_theme(path)?,
            SaveLayout => {
                self.dock.save(path)?;
                self.layout_file.set(Some(path.to_owned()));
            }
            OpenLayout => {
                self.solo.set(None);
                self.dock.restore(path)?;
            }
            #[cfg(feature = "pdf")]
            Pdf => {
                self.pdf
                    .replace(PdfViewer::new("journal-pdf", PdfDocument::open(path)?));
                self.show("pdf");
            }
        }
        Ok(())
    }
    pub(super) fn desktop_tools(self: &Rc<Self>, ui: &Ui) -> Element {
        let t = ui.theme();
        let notify_status = self.clone();
        let manage = self.clone();
        let message = self.clone();
        let tray = self.tray.get().map(|status| status.get());
        let active = matches!(tray, Some(TrayStatus::Ready | TrayStatus::Pending));
        let tray_label = match &tray {
            Some(TrayStatus::Pending) => "Starting…",
            Some(TrayStatus::Ready) => "Remove tray menu",
            _ => "Add tray menu",
        };
        let mut tools = col![
            text("Desktop").text_size(16.).weight(650),
            tool("Show native dialog", t, false)
                .key("desk/dialog")
                .on_click(move |ctx| {
                    if let Some(w) = ctx.window_handle() {
                        let status = message.status.clone();
                        w.message_dialog(
                            MessageDialog::new()
                                .set_title("Silver Creek")
                                .set_description(
                                    "This dialog belongs to the current Workbench window.",
                                )
                                .set_buttons(MessageButtons::OkCancel),
                            move |response| status.set(format!("Dialog closed  ·  {response:?}")),
                        );
                    }
                }),
            tool("Send test notification", t, false)
                .key("desk/notify")
                .on_click(move |_| {
                    notify_status.report(
                        notify(
                            "io.github.naieum.scrapsUI.Gallery",
                            "Silver Creek",
                            "Field notes are ready for review.",
                        ),
                        "Notification submitted",
                    );
                }),
            tool(tray_label, t, false)
                .key("desk/tray")
                .on_click(move |ctx| {
                    let Some(w) = ctx.window_handle() else { return };
                    if active {
                        w.clear_tray();
                        manage.tray.replace(None);
                        return;
                    }
                    let icon = match Image::svg(
                        include_bytes!("../gallery/assets/icon.svg"),
                        Some((48, 48)),
                    ) {
                        Ok(icon) => icon,
                        Err(e) => {
                            manage.status.set(e.to_string());
                            return;
                        }
                    };
                    let menu = TrayMenu::new(
                        icon,
                        "scrapsUI Workbench",
                        [
                            TrayItem::new("show", "Show Workbench"),
                            TrayItem::new("dock", "Dock all panels"),
                            TrayItem::new("hide", "Remove tray menu"),
                        ],
                    );
                    let owner = w.clone();
                    let desk = manage.clone();
                    let status = w.set_tray(menu, move |id| match id {
                        "show" => owner.focus(),
                        "dock" => desk.dock.dock_all(),
                        "hide" => owner.clear_tray(),
                        _ => (),
                    });
                    manage.tray.replace(Some(status));
                })
        ]
        .shrink(0.)
        .gap(7.)
        .pt(10.);
        if let Some(TrayStatus::Error(error)) = tray {
            tools = tools.child(text(error).text_size(12.).text_color(t.danger))
        }
        tools
    }
}
