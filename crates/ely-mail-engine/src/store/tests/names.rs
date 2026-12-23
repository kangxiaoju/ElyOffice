use super::{account, old_folders};
use crate::{Change, Fetched, Key, Role, Store, push::Dropped};

#[test]
fn an_old_name_that_does_not_decode_still_goes() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let ann = store.add_account(&account("ann@example.com")).unwrap();
    let held = [("INBOX", Some(Role::Inbox)), ("caf\u{e9}", None)];
    let [inbox, old] = old_folders(&store, ann, &held).try_into().unwrap();
    let err = store.folders(ann).unwrap_err().to_string();
    assert!(err.contains("caf\u{e9}"), "{err}");
    store.open_mailbox(inbox, 7).unwrap();
    store.open_mailbox(old, 7).unwrap();
    let key = Key::Imap {
        uidvalidity: 7,
        uid: 1,
    };
    let message = store
        .put(
            inbox,
            &key,
            &[],
            Fetched::Whole(b"From: a@example.com\r\n\r\nhi\r\n"),
        )
        .unwrap();
    store.change(&[message], Change::Move(old)).unwrap();
    store
        .set_folders(ann, &[("INBOX", Some(Role::Inbox))])
        .unwrap();
    assert_eq!(
        store.take_dropped(ann).unwrap(),
        [Dropped::Vanished("caf\u{e9}".into())]
    );
    assert_eq!(store.folders(ann).unwrap().len(), 1);
}

#[test]
fn existing_null_roles_resolve_without_changing_stored_names() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let ann = store.add_account(&account("ann@example.com")).unwrap();
    let held = [
        ("Deleted Messages", None),
        ("Drafts", None),
        ("Junk", None),
        ("Sent Messages", None),
        ("Sent", Some(Role::Archive)),
        ("INBOX/Sent", None),
        ("My Drafts", None),
        ("&UXZO1mWHTvZZOQ-", None),
    ];
    let ids = old_folders(&store, ann, &held);
    let expected = [Some(Role::Trash), Some(Role::Drafts), Some(Role::Junk), Some(Role::Sent), Some(Role::Archive), None, None, None];
    let folders = store.folders(ann).unwrap();
    for ((id, (name, stored_role)), role) in ids.iter().zip(held).zip(expected) {
        let folder = folders.iter().find(|folder| folder.id == *id).unwrap();
        assert_eq!(folder.name, name);
        assert_eq!(folder.role, role, "{name}");
        let shown = if name == "&UXZO1mWHTvZZOQ-" { "其他文件夹" } else { name };
        assert_eq!(folder.shown, shown);
        let stored: (String, Option<String>) = store.conn.query_row(
            "SELECT name, role FROM mailboxes WHERE id = ?1",
            [id.0],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        assert_eq!(stored, (name.into(), stored_role.map(|role| role.name().into())));
    }
}

#[test]
fn imported_system_names_do_not_gain_server_roles() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let ann = store.add_account(&account("ann@example.com")).unwrap();
    let held = [("INBOX", None), ("Deleted Messages", None), ("Drafts", None), ("Junk", None), ("Sent Messages", None)];
    old_folders(&store, ann, &held);
    store.conn.execute("UPDATE mailboxes SET local = 1 WHERE account = ?1", [ann.0]).unwrap();
    for folder in store.folders(ann).unwrap() {
        assert!(folder.local);
        assert_eq!(folder.role, None, "{}", folder.name);
        assert_eq!(folder.shown, folder.name);
    }
}
