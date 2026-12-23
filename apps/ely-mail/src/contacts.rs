//! Contacts: kept, imported, exported, and offered as addresses (C12.19).

use std::{path::PathBuf, rc::Rc};

use ely_gpui_component::{
    buttons::{Button, ButtonVariant, IconButton},
    feedback::{Alert, EmptyState, InlineMessage, Suspense},
    forms::{FormField, Input, TextInput},
    lists::ListItem,
    overlays::{ConfirmDialog, Dialog},
    primitives::{IconName, Severity},
    theme::{ActiveTheme as _, ControlSize},
    typography::Heading,
};
use ely_mail_engine::{Contact, ContactId, Error, vcard};
use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Styled as _, Window, WindowHandle, div, px, uniform_list,
};

use crate::{
    compose::Compose,
    mail::{Mail, text},
};

/// The contacts as last read.
pub struct People {
    /// Rejects reads superseded by another request or a successful mutation.
    pub read: u64,
    pub list: Option<Result<Rc<Vec<Contact>>, String>>,
    loading: bool,
    error: Option<String>,
    editor: Option<ContactEditor>,
    deleting: Option<ContactDeletion>,
    importing: bool,
}

struct ContactEditor {
    name: Entity<TextInput>,
    address: Entity<TextInput>,
    /// Editing never changes a saved contact's address.
    existing_address: Option<String>,
    saving: bool,
    visible: bool,
    error: Option<String>,
}

struct ContactDeletion {
    id: ContactId,
    address: String,
    saving: bool,
    visible: bool,
    error: Option<String>,
}

impl Mail {
    pub fn read_contacts(&mut self, cx: &mut Context<Self>) {
        self.asked += 1;
        let read = self.asked;
        let people = self.people.get_or_insert_with(|| People {
            read,
            list: None,
            loading: false,
            error: None,
            editor: None,
            deleting: None,
            importing: false,
        });
        people.read = read;
        people.loading = true;
        people.error = None;
        self.with_store(cx, |store| store.contacts(), move |mail, list, cx| {
            if let Some(people) = mail.people.as_mut().filter(|each| each.read == read) {
                people.loading = false;
                match list {
                    Ok(list) => people.list = Some(Ok(Rc::new(list))),
                    Err(error) if matches!(people.list, Some(Ok(_))) => people.error = Some(error),
                    Err(error) => people.list = Some(Err(error)),
                }
            }
            mail.notify(cx);
        });
    }

    /// The contacts a new message offers as addresses.
    pub fn offer_contacts(&self, window: WindowHandle<Compose>, cx: &mut Context<Self>) {
        self.with_store(
            cx,
            |store| store.contacts(),
            move |mail, list, cx| match list {
                Ok(list) => {
                    window
                        .update(cx, |compose, _, cx| compose.offer(list, cx))
                        .ok();
                }
                Err(error) => mail.failed("mail.contacts.unread", &error, cx),
            },
        );
    }

    fn open_contact(&mut self, contact: Option<Contact>, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only.is_some() {
            return;
        }
        let Some(people) = self.people.as_mut() else { return };
        if people.loading || people.importing || people.editor.is_some() || people.deleting.is_some() {
            return;
        }
        let name = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).label_key("mail.contacts.name");
            input.set_text(contact.as_ref().and_then(|each| each.name.clone()).unwrap_or_default(), cx);
            input
        });
        let address = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).label_key("mail.contacts.address");
            if let Some(contact) = &contact {
                input.set_text(contact.address.clone(), cx);
                input.set_disabled(true, cx);
            }
            input
        });
        people.editor = Some(ContactEditor {
            name,
            address,
            existing_address: contact.map(|each| each.address),
            saving: false,
            visible: true,
            error: None,
        });
        self.notify(cx);
    }

    fn save_contact(&mut self, cx: &mut Context<Self>) {
        if self.read_only.is_some() {
            return;
        }
        let Some(editor) = self.people.as_mut().and_then(|people| people.editor.as_mut()) else { return };
        if editor.saving {
            return;
        }
        let name = editor.name.read(cx).text().trim().to_owned();
        let address = editor.existing_address.clone()
            .unwrap_or_else(|| editor.address.read(cx).text().trim().to_owned());
        if !ely_mail_engine::compose::is_address(&address) {
            editor.error = Some(text(cx, "mail.contacts.invalid_address", &[]).to_string());
            self.notify(cx);
            return;
        }
        editor.saving = true;
        editor.error = None;
        editor.name.update(cx, |field, cx| field.set_disabled(true, cx));
        editor.address.update(cx, |field, cx| field.set_disabled(true, cx));
        self.notify(cx);
        let saved_name = name.clone();
        let saved_address = address.clone();
        self.with_store(cx, move |store| store.add_contact(&name, &address), move |mail, added, cx| {
            let Some(people) = mail.people.as_mut() else { return };
            match added {
                Ok(id) => {
                    if let Some(Ok(list)) = people.list.as_mut() {
                        let list = Rc::make_mut(list);
                        let old = list.iter().position(|each| each.id == id).map(|index| list.remove(index));
                        let name = if saved_name.is_empty() || saved_name.eq_ignore_ascii_case(&saved_address) {
                            old.as_ref().and_then(|each| each.name.clone())
                        } else {
                            Some(saved_name)
                        };
                        let contact = Contact { id, name, address: saved_address, sent: old.map_or(0, |each| each.sent) };
                        let at = list.partition_point(|each| contact_order(each, &contact).is_lt());
                        list.insert(at, contact);
                    }
                    mail.asked += 1;
                    people.read = mail.asked;
                    people.loading = false;
                    people.editor = None;
                }
                Err(error) => {
                    if let Some(editor) = people.editor.as_mut() {
                        editor.saving = false;
                        editor.visible = true;
                        editor.error = Some(text(cx, "mail.contacts.unsaved", &[("error", &error)]).to_string());
                        editor.name.update(cx, |field, cx| field.set_disabled(false, cx));
                        let editing = editor.existing_address.is_some();
                        editor.address.update(cx, |field, cx| field.set_disabled(editing, cx));
                    }
                }
            }
            mail.notify(cx);
        });
    }

    fn request_remove_contact(&mut self, contact: &Contact, cx: &mut Context<Self>) {
        if self.read_only.is_some() {
            return;
        }
        let Some(people) = self.people.as_mut() else { return };
        if people.loading || people.importing || people.editor.is_some() || people.deleting.is_some() {
            return;
        }
        people.deleting = Some(ContactDeletion {
            id: contact.id,
            address: contact.address.clone(),
            saving: false,
            visible: true,
            error: None,
        });
        self.notify(cx);
    }

    fn remove_contact(&mut self, cx: &mut Context<Self>) {
        if self.read_only.is_some() {
            return;
        }
        let Some(deleting) = self.people.as_mut().and_then(|people| people.deleting.as_mut()) else { return };
        if deleting.saving {
            return;
        }
        deleting.saving = true;
        deleting.error = None;
        let id = deleting.id;
        self.notify(cx);
        self.with_store(cx, move |store| store.remove_contact(id), move |mail, removed, cx| {
            let Some(people) = mail.people.as_mut() else { return };
            match removed {
                Ok(()) => {
                    if let Some(Ok(list)) = people.list.as_mut() {
                        Rc::make_mut(list).retain(|each| each.id != id);
                    }
                    mail.asked += 1;
                    people.read = mail.asked;
                    people.loading = false;
                    people.deleting = None;
                }
                Err(error) => {
                    if let Some(deleting) = people.deleting.as_mut() {
                        deleting.saving = false;
                        deleting.visible = true;
                        deleting.error = Some(text(cx, "mail.contacts.unremoved", &[("error", &error)]).to_string());
                    }
                }
            }
            mail.notify(cx);
        });
    }

    fn import_contacts(&mut self, cx: &mut Context<Self>) {
        if self.read_only.is_some() || self.people.as_ref().is_none_or(|people| people.loading
            || people.importing || people.editor.is_some() || people.deleting.is_some()) {
            return;
        }
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        let picked = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let path = match picked.await {
                Ok(Ok(Some(mut paths))) => paths.remove(0),
                Ok(Ok(None)) => return log::info!("mail: importing contacts was cancelled"),
                Ok(Err(error)) => return log::error!("mail: the import panel failed: {error}"),
                Err(error) => return log::error!("mail: the import panel went away: {error}"),
            };
            this.update(cx, |mail, cx| mail.import_from(path, cx)).ok();
        })
        .detach();
    }

    fn import_from(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.read_only.is_some() {
            return;
        }
        let Some(people) = self.people.as_mut() else { return };
        if people.importing || people.editor.is_some() || people.deleting.is_some() {
            return;
        }
        people.importing = true;
        people.error = None;
        self.notify(cx);
        let work = move |store: &mut ely_mail_engine::Store| {
            let bytes = std::fs::read(&path).map_err(|err| Error::Store(err.to_string()))?;
            let text = String::from_utf8(bytes)
                .map_err(|_| Error::Invalid("the file is not UTF-8".into()))?;
            let cards = vcard::read(text.strip_prefix('\u{feff}').unwrap_or(&text))?;
            store.import_contacts(&cards)
        };
        self.with_store(cx, work, |mail, imported, cx| {
            if let Some(people) = mail.people.as_mut() {
                people.importing = false;
            }
            match imported {
            Ok(done) => {
                let counts = [
                    ("added", done.added.to_string()),
                    ("renamed", done.renamed.to_string()),
                    ("unchanged", done.unchanged.to_string()),
                    ("skipped", done.without_address.to_string()),
                ];
                let counts: Vec<(&str, &str)> = counts
                    .iter()
                    .map(|(key, value)| (*key, value.as_str()))
                    .collect();
                mail.toast(
                    text(cx, "mail.contacts.imported", &counts),
                    Severity::Success,
                    cx,
                );
                mail.read_contacts(cx);
            }
            Err(error) => {
                if let Some(people) = mail.people.as_mut() {
                    people.error = Some(text(cx, "mail.contacts.unimported", &[("error", &error)]).to_string());
                }
                mail.failed("mail.contacts.unimported", &error, cx);
            }
            }
        });
    }

    fn export_contacts(&mut self, cx: &mut Context<Self>) {
        let Some(dirs) = directories::UserDirs::new() else {
            return self.failed(
                "mail.contacts.unexported",
                &ely_ui::i18n::text(cx, "error.no_home", &[]),
                cx,
            );
        };
        let dir = dirs.document_dir().unwrap_or(dirs.home_dir()).to_path_buf();
        let chosen = cx.prompt_for_new_path(&dir, Some("contacts.vcf"));
        cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(path))) => path,
                Ok(Ok(None)) => return log::info!("mail: exporting contacts was cancelled"),
                Ok(Err(error)) => return log::error!("mail: the export panel failed: {error}"),
                Err(error) => return log::error!("mail: the export panel went away: {error}"),
            };
            this.update(cx, |mail, cx| mail.export_to(path, cx)).ok();
        })
        .detach();
    }

    fn export_to(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let target = path.clone();
        let work = move |store: &mut ely_mail_engine::Store| {
            let cards = store.export_contacts()?;
            ely_files::export(&target, None, cards.as_bytes(), 0)
                .map_err(|err| Error::Store(err.to_string()))?;
            Ok(())
        };
        self.with_store(cx, work, move |mail, written, cx| match written {
            Ok(()) => mail.saved_file(path, cx),
            Err(error) => mail.failed("mail.contacts.unexported", &error, cx),
        });
    }

    pub fn contacts_page(&self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let people = self.people.as_ref();
        let busy = people.is_none_or(|people| people.loading || people.importing
            || people.editor.is_some() || people.deleting.is_some());
        let writable = self.read_only.is_none();
        let ready = people.is_some_and(|people| matches!(people.list, Some(Ok(_))));
        let this = cx.weak_entity();
        let add = Button::new("mail-contact-add", text(cx, "mail.contacts.add", &[]))
            .variant(ButtonVariant::Primary)
            .size(ControlSize::Sm)
            .disabled(!writable || !ready || busy)
            .on_click({
                let this = this.clone();
                move |_, window, cx| {
                    this.update(cx, |mail, cx| mail.open_contact(None, window, cx)).ok();
                }
            });
        let button = |id: &'static str, key: &str, act: fn(&mut Mail, &mut Context<Mail>), disabled, cx: &mut Context<Self>| {
            let this = this.clone();
            Button::new(id, text(cx, key, &[]))
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Sm)
                .disabled(disabled)
                .on_click(move |_, _, cx| { this.update(cx, act).ok(); })
        };
        let import = button("mail-contacts-import", "mail.contacts.import", Mail::import_contacts, !writable || busy, cx);
        let export = button("mail-contacts-export", "mail.contacts.export", Mail::export_contacts, !ready, cx);
        let controls = div().flex().flex_wrap().items_center().gap_2()
            .child(Heading::h2(text(cx, "mail.boxes.contacts", &[])))
            .child(div().flex_1())
            .child(div().debug_selector(|| "mail-contacts-import".into()).child(import))
            .child(div().debug_selector(|| "mail-contacts-export".into()).child(export))
            .child(div().debug_selector(|| "mail-contact-add".into()).child(add));
        let rows = match people.and_then(|people| people.list.as_ref()) {
            None => Suspense::new::<AnyElement>("mail-contacts-loading", None).into_any_element(),
            Some(Err(error)) => Alert::new("mail-contacts-unread", Severity::Danger,
                text(cx, "mail.contacts.unread", &[("error", error)]))
                .action(button("mail-contacts-retry", "mail.contacts.retry", Mail::read_contacts,
                    people.is_some_and(|people| people.loading), cx))
                .into_any_element(),
            Some(Ok(list)) if list.is_empty() => EmptyState::new("mail-contacts-none", IconName::Users,
                text(cx, "mail.contacts.empty", &[])).into_any_element(),
            Some(Ok(list)) => self.contact_rows(Rc::clone(list), !writable || busy, cx),
        };
        let error = people.and_then(|people| people.error.as_ref())
            .map(|error| InlineMessage::new(Severity::Danger, error.clone()));
        let loading = people.filter(|people| people.loading && people.list.is_some() || people.importing)
            .map(|_| Suspense::new::<AnyElement>("mail-contacts-refreshing", None));
        div().debug_selector(|| "mail-contacts".into()).size_full().relative()
            .text_color(cx.theme().colors.fg)
            .child(div().size_full().max_w(px(960.)).flex().flex_col().gap_3().p_4()
                .child(controls).children(error).children(loading)
                .child(div().flex_1().min_h_0().child(rows)))
            .children(self.contact_editor(cx))
            .children(self.contact_delete_dialog(cx))
            .into_any_element()
    }

    fn contact_editor(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.people.as_ref()?.editor.as_ref().filter(|editor| editor.visible)?;
        let this = cx.weak_entity();
        let dismiss = this.clone();
        let saving = editor.saving;
        let blocked = saving || self.read_only.is_some();
        let title = text(cx, if editor.existing_address.is_some() { "mail.contacts.edit" } else { "mail.contacts.add" }, &[]);
        let cancel = text(cx, "mail.cancel", &[]);
        let save = text(cx, "mail.contacts.save", &[]);
        let name = FormField::new("mail-contact-name-field", text(cx, "mail.contacts.name", &[]))
            .description(text(cx, if editor.existing_address.is_some() {
                "mail.contacts.edit_name_hint"
            } else {
                "mail.contacts.optional_name"
            }, &[]))
            .child(div().debug_selector(|| "mail-contact-name".into()).child(Input::new(&editor.name)));
        let mut address = FormField::new("mail-contact-address-field", text(cx, "mail.contacts.address", &[]))
            .required()
            .child(div().debug_selector(|| "mail-contact-address".into()).child(Input::new(&editor.address)));
        if editor.existing_address.is_some() {
            address = address.description(text(cx, "mail.contacts.fixed_address", &[]));
        }
        Some(Dialog::new("mail-contact-editor", title, move |_, cx| {
            dismiss.update(cx, |mail, cx| {
                if let Some(people) = mail.people.as_mut() {
                    if let Some(editor) = people.editor.as_mut().filter(|editor| editor.saving) {
                        editor.visible = false;
                    } else {
                        people.editor = None;
                    }
                }
                mail.notify(cx);
            }).ok();
        })
        .width(px(520.)).held().child(name).child(address)
        .children(editor.error.as_ref().map(|error| InlineMessage::new(Severity::Danger, error.clone())))
        .action(move |close| Button::new("mail-contact-cancel", cancel)
            .variant(ButtonVariant::Ghost).on_click(move |_, window, cx| close(window, cx)))
        .action(move |_| div().debug_selector(|| "mail-contact-save".into())
            .child(Button::new("mail-contact-save", save).variant(ButtonVariant::Primary)
                .loading(saving).disabled(blocked)
                .on_click(move |_, _, cx| { this.update(cx, Mail::save_contact).ok(); })))
        .into_any_element())
    }

    fn contact_delete_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let deleting = self.people.as_ref()?.deleting.as_ref().filter(|deleting| deleting.visible)?;
        let this = cx.weak_entity();
        let dismiss = this.clone();
        let mut dialog = ConfirmDialog::new("mail-contact-delete", text(cx, "mail.contacts.remove", &[]),
            text(cx, "mail.contacts.remove_confirm", &[("address", &deleting.address)]), move |_, cx| {
                dismiss.update(cx, |mail, cx| {
                    if let Some(people) = mail.people.as_mut() {
                        if let Some(deleting) = people.deleting.as_mut().filter(|deleting| deleting.saving) {
                            deleting.visible = false;
                        } else {
                            people.deleting = None;
                        }
                    }
                    mail.notify(cx);
                }).ok();
            })
            .confirm(text(cx, "mail.contacts.remove", &[])).destructive().keep_open()
            .loading(deleting.saving).disabled(self.read_only.is_some())
            .on_confirm(move |_, cx| { this.update(cx, Mail::remove_contact).ok(); });
        if let Some(error) = &deleting.error {
            dialog = dialog.error(error.clone());
        }
        Some(div().debug_selector(|| "mail-contact-delete-dialog".into()).child(dialog).into_any_element())
    }

    /// Only the rows in view are drawn, sharing the immutable snapshot.
    fn contact_rows(&self, list: Rc<Vec<Contact>>, disabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let remove = text(cx, "mail.contacts.remove", &[]);
        let edit = text(cx, "mail.contacts.edit", &[]);
        let this = cx.weak_entity();
        uniform_list("mail-contact-rows", list.len(), move |range, _, _| {
            range.map(|index| {
                let contact = &list[index];
                let id = contact.id;
                let edit_this = this.clone();
                let edit_list = Rc::clone(&list);
                let edit = IconButton::new(("mail-contact-edit", id.0 as u64), IconName::Pencil)
                    .variant(ButtonVariant::Ghost).size(ControlSize::Sm).tooltip(edit.clone()).disabled(disabled)
                    .on_click(move |_, window, cx| {
                        edit_this.update(cx, |mail, cx| mail.open_contact(Some(edit_list[index].clone()), window, cx)).ok();
                    });
                let remove_this = this.clone();
                let remove_list = Rc::clone(&list);
                let remove = IconButton::new(("mail-contact-remove", id.0 as u64), IconName::Trash2)
                    .variant(ButtonVariant::Ghost).size(ControlSize::Sm).tooltip(remove.clone()).disabled(disabled)
                    .on_click(move |_, _, cx| {
                        remove_this.update(cx, |mail, cx| mail.request_remove_contact(&remove_list[index], cx)).ok();
                    });
                // Every row has two lines, including nameless contacts, so virtualization measures one height.
                let name = contact.name.as_deref().filter(|name| !name.trim().is_empty());
                ListItem::new(("mail-contact", id.0 as u64), name.unwrap_or(&contact.address).to_owned())
                    .description(if name.is_some() { contact.address.clone() } else { " ".into() })
                    .tooltip(contact.address.clone()).place(index + 1, list.len())
                    .trailing(div().flex().items_center().gap_1()
                        .child(div().debug_selector(move || format!("mail-contact-edit-{}", id.0)).child(edit))
                        .child(div().debug_selector(move || format!("mail-contact-remove-{}", id.0)).child(remove)))
            }).collect()
        }).size_full().into_any_element()
    }
}

/// Matches the Store's sent-first SQLite NOCASE order without allocating sort keys.
fn contact_order(left: &Contact, right: &Contact) -> std::cmp::Ordering {
    let nocase = |left: &str, right: &str| {
        left.bytes().map(|byte| byte.to_ascii_lowercase())
            .cmp(right.bytes().map(|byte| byte.to_ascii_lowercase()))
    };
    right.sent.cmp(&left.sent)
        .then_with(|| nocase(left.name.as_deref().unwrap_or(&left.address), right.name.as_deref().unwrap_or(&right.address)))
        .then_with(|| nocase(&left.address, &right.address))
}
