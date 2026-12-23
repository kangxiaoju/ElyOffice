//! French contacts messages.

pub(super) const FR: &[(&str, &str)] = &[
    ("mail.boxes.contacts", "Contacts"),
    ("mail.contacts.name", "Nom"),
    ("mail.contacts.address", "Adresse électronique"),
    ("mail.contacts.add", "Ajouter un contact"),
    ("mail.contacts.remove", "Supprimer le contact"),
    ("mail.contacts.edit", "Modifier le contact"),
    ("mail.contacts.save", "Enregistrer le contact"),
    ("mail.contacts.retry", "Réessayer"),
    ("mail.contacts.optional_name", "Facultatif. Ajoutez un nom pour reconnaître ce contact."),
    ("mail.contacts.edit_name_hint", "Laissez vide pour conserver le nom enregistré."),
    ("mail.contacts.fixed_address", "L’adresse d’un contact existant ne peut pas être modifiée."),
    ("mail.contacts.invalid_address", "Saisissez une adresse électronique valide."),
    ("mail.contacts.remove_confirm", "Supprimer {address} de vos contacts ? Aucun e-mail ne sera supprimé."),
    ("mail.contacts.unremoved", "Le contact n’a pas été supprimé : {error}"),
    ("mail.contacts.import", "Importer une vCard…"),
    ("mail.contacts.export", "Exporter en vCard…"),
    (
        "mail.contacts.empty",
        "Aucun contact pour l’instant. Les personnes à qui vous écrivez sont ajoutées ici.",
    ),
    (
        "mail.contacts.unread",
        "Les contacts n’ont pas pu être lus : {error}",
    ),
    (
        "mail.contacts.unsaved",
        "Le contact n’a pas été enregistré : {error}",
    ),
    (
        "mail.contacts.imported",
        "Importés : {added} ajoutés, {renamed} renommés, {unchanged} déjà présents ; {skipped} cartes sans adresse",
    ),
    (
        "mail.contacts.unimported",
        "Le fichier vCard n’a pas été importé : {error}",
    ),
    (
        "mail.contacts.unexported",
        "Les contacts n’ont pas été exportés : {error}",
    ),
];
