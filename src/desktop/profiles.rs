//! Local management of manual registrations. File operations run off the GTK thread.
use super::{clear, entry_row, heading};
use crate::{model::*, privacy::PrivatePath, storage::Registry};
use adw::{glib, gtk, prelude::*};
use gtk::accessible::Property;
use std::{cell::Cell, path::PathBuf, rc::Rc};

#[derive(Clone)]
struct Manager {
    registry: Result<Registry, &'static str>,
    dialog: glib::WeakRef<adw::Dialog>,
    body: glib::WeakRef<gtk::Box>,
    error: glib::WeakRef<adw::Banner>,
    changed: Rc<Cell<bool>>,
}

pub(super) fn present(parent: &impl IsA<gtk::Widget>, refresh: impl Fn() + 'static) {
    open(parent, Registry::from_environment(), refresh);
}
pub(super) fn open(
    parent: &impl IsA<gtk::Widget>,
    registry: Result<Registry, &'static str>,
    refresh: impl Fn() + 'static,
) -> adw::Dialog {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_top(16);
    body.set_margin_bottom(24);
    body.set_margin_start(16);
    body.set_margin_end(16);
    let error = adw::Banner::builder()
        .use_markup(false)
        .revealed(false)
        .build();
    let page = adw::PreferencesPage::new();
    let content_group = adw::PreferencesGroup::new();
    content_group.add(&body);
    page.add(&content_group);
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 0);
    inner.append(&error);
    inner.append(&page);
    let shell = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(false);
    let close = gtk::Button::with_label("Close profiles");
    header.pack_end(&close);
    shell.add_top_bar(&header);
    shell.set_content(Some(&inner));
    let dialog = adw::Dialog::builder()
        .title("Manual profiles")
        .content_width(600)
        .content_height(560)
        .width_request(300)
        .height_request(360)
        .child(&shell)
        .build();
    let showing = Rc::new(Cell::new(false));
    let weak = dialog.downgrade();
    let flag = showing.clone();
    close.connect_clicked(move |_| {
        if flag.get()
            && let Some(dialog) = weak.upgrade()
        {
            dialog.close();
        }
    });
    let manager = Manager {
        registry,
        dialog: dialog.downgrade(),
        body: body.downgrade(),
        error: error.downgrade(),
        changed: Rc::default(),
    };
    let changed = manager.changed.clone();
    let flag = showing.clone();
    dialog.connect_closed(move |_| {
        flag.set(false);
        if changed.get() {
            refresh();
        }
    });
    showing.set(true);
    dialog.present(Some(parent));
    manager.list();
    dialog
}

impl Manager {
    fn work<T: Send + 'static>(
        &self,
        job: impl FnOnce(Registry) -> Result<T, &'static str> + Send + 'static,
        done: impl FnOnce(Self, T) + 'static,
    ) {
        let (Some(dialog), Some(body), Some(error)) = (
            self.dialog.upgrade(),
            self.body.upgrade(),
            self.error.upgrade(),
        ) else {
            return;
        };
        body.set_sensitive(false);
        error.set_revealed(false);
        dialog.set_can_close(false);
        let manager = self.clone();
        let registry = self.registry.clone();
        glib::spawn_future_local(async move {
            let result = gtk::gio::spawn_blocking(move || job(registry?))
                .await
                .unwrap_or(Err("The profile operation could not finish."));
            dialog.set_can_close(true);
            body.set_sensitive(true);
            match result {
                Ok(value) => done(manager, value),
                Err(message) => {
                    error.set_title(message);
                    error.set_revealed(true);
                    let _ = body.child_focus(gtk::DirectionType::TabForward);
                }
            }
        });
    }
    fn page(&self, title: &str) -> Option<gtk::Box> {
        let body = self.body.upgrade()?;
        clear(&body);
        self.error.upgrade()?.set_revealed(false);
        if title != "Manual profiles" {
            body.append(&heading(title, "title-2", 1));
        }
        Some(body)
    }
    fn list(&self) {
        let Some(body) = self.page("Manual profiles") else {
            return;
        };
        let add = gtk::Button::with_label("Add profile");
        add.set_halign(gtk::Align::Start);
        add.add_css_class("suggested-action");
        body.append(&add);
        let manager = self.clone();
        add.connect_clicked(move |_| manager.edit(None));
        self.work(
            |registry| registry.list(),
            move |manager, keys| {
                if keys.is_empty() {
                    body.append(&super::empty_state(
                        "folder-symbolic",
                        "No manual profiles yet",
                        "Add a game folder to assess an installation outside the launcher library.",
                        gtk::Widget::NONE,
                    ));
                    return;
                }
                let group = adw::PreferencesGroup::builder()
                    .title("Registered game folders")
                    .build();
                for key in keys {
                    let row = super::action_row(
                        &key.game_id.to_string(),
                        Some(&key.profile_id.to_string()),
                    );
                    row.set_activatable(false);
                    for (caption, remove) in [("Edit", false), ("Remove", true)] {
                        let button = gtk::Button::with_label(caption);
                        button.set_valign(gtk::Align::Center);
                        button.add_css_class("flat");
                        button.update_property(&[Property::Description(&format!(
                            "{caption} manual profile {} for {}",
                            key.profile_id, key.game_id
                        ))]);
                        let manager = manager.clone();
                        let key = key.clone();
                        button.connect_clicked(move |_| {
                            let key = key.clone();
                            manager.work(
                                move |r| r.load(&key.game_id, &key.profile_id),
                                move |manager, record| {
                                    if remove {
                                        manager.confirm_remove(record);
                                    } else {
                                        manager.edit(Some(record));
                                    }
                                },
                            );
                        });
                        row.add_suffix(&button);
                    }
                    group.add(&row);
                }
                body.append(&group);
            },
        );
    }
    fn confirm_remove(&self, record: Registration) {
        let Some(parent) = self.dialog.upgrade() else {
            return;
        };
        let prompt = adw::AlertDialog::builder().heading("Remove manual profile?")
            .body(format!("Remove the saved profile “{}” for “{}” from GameSetupAdvisor? The game folder stays on disk.", record.profile_id, record.id)).build();
        prompt.add_responses(&[("cancel", "Cancel"), ("remove", "Remove profile")]);
        prompt.set_default_response(Some("cancel"));
        prompt.set_close_response("cancel");
        prompt.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        let manager = self.clone();
        prompt.connect_response(Some("remove"), move |_, _| {
            let original = record.clone();
            manager.work(
                move |r| r.remove(&original),
                |manager, ()| {
                    manager.changed.set(true);
                    manager.list();
                },
            );
        });
        prompt.present(Some(&parent));
    }
    fn edit(&self, original: Option<Registration>) {
        let Some(body) = self.page(if original.is_some() {
            "Edit profile"
        } else {
            "Add profile"
        }) else {
            return;
        };
        let id_group = adw::PreferencesGroup::new();
        if original.is_none() {
            id_group.set_description(Some(
                "Use lowercase letters, numbers, hyphens or underscores for the IDs.",
            ));
        }
        let make_entry = |name: &str, value: &str| {
            let row = entry_row(name);
            row.set_text(value);
            row.set_widget_name(name);
            row.upcast_ref::<gtk::Widget>()
                .update_property(&[Property::Label(name)]);
            if let Some(delegate) = row.delegate() {
                delegate.update_property(&[Property::Label(name)]);
            }
            id_group.add(&row);
            row
        };
        let game = make_entry(
            "Game ID",
            &original
                .as_ref()
                .map(|r| r.id.to_string())
                .unwrap_or_default(),
        );
        let profile = make_entry(
            "Profile ID",
            &original
                .as_ref()
                .map_or_else(|| "default".into(), |r| r.profile_id.to_string()),
        );
        game.set_editable(original.is_none());
        profile.set_editable(original.is_none());
        let path = original
            .as_ref()
            .map(|r| {
                r.installation
                    .for_local_storage()
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_default();
        let folder = make_entry("Game folder", &path);
        let browse = gtk::Button::with_label("Choose folder…");
        browse.set_valign(gtk::Align::Center);
        let field = folder.downgrade();
        let error = self.error.clone();
        browse.connect_clicked(move |button| {
            let parent = button.root().and_downcast::<gtk::Window>();
            let field = field.clone();
            let error = error.clone();
            glib::spawn_future_local(async move {
                if let Ok(file) = gtk::FileDialog::builder()
                    .title("Choose game folder")
                    .build()
                    .select_folder_future(parent.as_ref())
                    .await
                    && let (Some(field), Some(path)) = (field.upgrade(), file.path())
                {
                    if let Some(path) = path.to_str() {
                        field.set_text(path);
                        if let Some(error) = error.upgrade() {
                            error.set_revealed(false);
                        }
                    } else if let Some(error) = error.upgrade() {
                        error.set_title(
                            "Choose a folder with a UTF-8 path to save it in a profile.",
                        );
                        error.set_revealed(true);
                    }
                }
            });
        });
        folder.add_suffix(&browse);
        body.append(&id_group);

        let api_choices = [
            None,
            Some(GraphicsApi::D3d11),
            Some(GraphicsApi::D3d12),
            Some(GraphicsApi::Vulkan),
        ];
        let fg_choices = [
            None,
            Some(FrameGeneration::Disabled),
            Some(FrameGeneration::Dlss),
            Some(FrameGeneration::Fsr),
            Some(FrameGeneration::External),
        ];
        let launch = original
            .as_ref()
            .map(|r| r.profile.clone())
            .unwrap_or_default();
        let options_group = adw::PreferencesGroup::builder()
            .title("Optional overrides")
            .build();
        let api = choice_row(
            &options_group,
            "Graphics API",
            &["Unspecified", "Direct3D 11", "Direct3D 12", "Vulkan"],
            &api_choices,
            launch.features.graphics_api.value,
        );
        let fg = choice_row(
            &options_group,
            "Frame generation",
            &["Unspecified", "Off", "DLSS", "FSR", "External"],
            &fg_choices,
            launch.features.frame_generation.value,
        );
        body.append(&options_group);

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let cancel = gtk::Button::with_label("Cancel");
        let manager = self.clone();
        cancel.connect_clicked(move |_| manager.list());
        actions.append(&cancel);
        let save = gtk::Button::with_label("Save profile");
        save.add_css_class("suggested-action");
        actions.append(&save);
        body.append(&actions);
        let manager = self.clone();
        if original.is_some() {
            folder.grab_focus();
        } else {
            game.grab_focus();
        }
        save.connect_clicked(move |_| {
            let id = game.text().to_string();
            let profile_id = profile.text().to_string();
            let folder = folder.text().to_string();
            let original = original.clone();
            let mut launch = launch.clone();
            launch.features.graphics_api =
                Fact::manual(api_choices[api.selected() as usize], FactKind::Configured);
            launch.features.frame_generation =
                Fact::manual(fg_choices[fg.selected() as usize], FactKind::Configured);
            let same_path = folder == path;
            manager.work(
                move |registry| {
                    let installation = if same_path && let Some(record) = &original {
                        record.installation.clone()
                    } else {
                        PrivatePath::new(PathBuf::from(folder))?
                    };
                    let edited = Registration {
                        id: id.try_into()?,
                        profile_id: profile_id.try_into()?,
                        installation,
                        profile: launch,
                    };
                    match original {
                        Some(original) => registry.update(&original, &edited),
                        None => registry.register(&edited),
                    }
                },
                |manager, ()| {
                    manager.changed.set(true);
                    manager.list();
                },
            );
        });
    }
}

fn choice_row<T: PartialEq>(
    group: &adw::PreferencesGroup,
    name: &str,
    labels: &[&str],
    choices: &[Option<T>],
    value: Option<T>,
) -> adw::ComboRow {
    let model = gtk::StringList::new(labels);
    let row = adw::ComboRow::builder()
        .title(name)
        .use_markup(false)
        .model(&model)
        .selected(choices.iter().position(|v| *v == value).unwrap_or(0) as u32)
        .build();
    row.upcast_ref::<gtk::Widget>()
        .update_property(&[Property::Label(name)]);
    group.add(&row);
    row
}
