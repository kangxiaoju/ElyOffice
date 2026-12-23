//! German contacts messages.

pub(super) const DE: &[(&str, &str)] = &[
    ("mail.boxes.contacts", "Kontakte"),
    ("mail.contacts.name", "Name"),
    ("mail.contacts.address", "E-Mail-Adresse"),
    ("mail.contacts.add", "Kontakt hinzufügen"),
    ("mail.contacts.remove", "Kontakt entfernen"),
    ("mail.contacts.edit", "Kontakt bearbeiten"),
    ("mail.contacts.save", "Kontakt speichern"),
    ("mail.contacts.retry", "Erneut versuchen"),
    ("mail.contacts.optional_name", "Optional. Fügen Sie einen Namen hinzu, um den Kontakt leichter zu erkennen."),
    ("mail.contacts.edit_name_hint", "Leer lassen, um den gespeicherten Namen beizubehalten."),
    ("mail.contacts.fixed_address", "Die E-Mail-Adresse eines bestehenden Kontakts kann nicht geändert werden."),
    ("mail.contacts.invalid_address", "Geben Sie eine gültige E-Mail-Adresse ein."),
    ("mail.contacts.remove_confirm", "{address} aus Ihren Kontakten löschen? Es werden keine E-Mails gelöscht."),
    ("mail.contacts.unremoved", "Der Kontakt wurde nicht gelöscht: {error}"),
    ("mail.contacts.import", "vCard importieren…"),
    ("mail.contacts.export", "vCard exportieren…"),
    (
        "mail.contacts.empty",
        "Noch keine Kontakte. Personen, denen Sie schreiben, werden hier hinzugefügt.",
    ),
    (
        "mail.contacts.unread",
        "Die Kontakte konnten nicht gelesen werden: {error}",
    ),
    (
        "mail.contacts.unsaved",
        "Der Kontakt wurde nicht gespeichert: {error}",
    ),
    (
        "mail.contacts.imported",
        "Importiert: {added} hinzugefügt, {renamed} umbenannt, {unchanged} schon vorhanden; {skipped} Karten hatten keine Adresse",
    ),
    (
        "mail.contacts.unimported",
        "Die vCard-Datei wurde nicht importiert: {error}",
    ),
    (
        "mail.contacts.unexported",
        "Die Kontakte wurden nicht exportiert: {error}",
    ),
];
