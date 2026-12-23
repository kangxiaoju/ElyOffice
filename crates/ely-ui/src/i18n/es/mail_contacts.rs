//! Spanish contacts for ElyMail.

pub(super) const ES: &[(&str, &str)] = &[
    ("mail.boxes.contacts", "Contactos"),
    ("mail.contacts.name", "Nombre"),
    ("mail.contacts.address", "Dirección de correo"),
    ("mail.contacts.add", "Añadir contacto"),
    ("mail.contacts.remove", "Eliminar contacto"),
    ("mail.contacts.edit", "Editar contacto"),
    ("mail.contacts.save", "Guardar contacto"),
    ("mail.contacts.retry", "Reintentar"),
    ("mail.contacts.optional_name", "Opcional. Añada un nombre para reconocer este contacto."),
    ("mail.contacts.edit_name_hint", "Déjelo vacío para conservar el nombre guardado."),
    ("mail.contacts.fixed_address", "No se puede cambiar el correo de un contacto existente."),
    ("mail.contacts.invalid_address", "Introduzca una dirección de correo válida."),
    ("mail.contacts.remove_confirm", "¿Eliminar {address} de sus contactos? No se eliminará ningún correo."),
    ("mail.contacts.unremoved", "No se eliminó el contacto: {error}"),
    ("mail.contacts.import", "Importar vCard…"),
    ("mail.contacts.export", "Exportar vCard…"),
    (
        "mail.contacts.empty",
        "Aún no hay contactos. Aquí se añaden las personas a las que escribe.",
    ),
    (
        "mail.contacts.unread",
        "No se pudieron leer los contactos: {error}",
    ),
    ("mail.contacts.unsaved", "No se guardó el contacto: {error}"),
    (
        "mail.contacts.imported",
        "Importación: {added} añadidos, {renamed} con nombre cambiado, {unchanged} ya existentes; {skipped} tarjetas no tenían dirección",
    ),
    (
        "mail.contacts.unimported",
        "No se importó el archivo vCard: {error}",
    ),
    (
        "mail.contacts.unexported",
        "No se exportaron los contactos: {error}",
    ),
];
