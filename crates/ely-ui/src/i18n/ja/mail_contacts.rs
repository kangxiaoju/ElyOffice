//! Japanese contacts for ElyMail.

pub(super) const JA: &[(&str, &str)] = &[
    ("mail.boxes.contacts", "連絡先"),
    ("mail.contacts.name", "名前"),
    ("mail.contacts.address", "メールアドレス"),
    ("mail.contacts.add", "連絡先を追加"),
    ("mail.contacts.remove", "連絡先を削除"),
    ("mail.contacts.edit", "連絡先を編集"),
    ("mail.contacts.save", "連絡先を保存"),
    ("mail.contacts.retry", "再試行"),
    ("mail.contacts.optional_name", "任意です。名前を追加すると連絡先を識別しやすくなります。"),
    ("mail.contacts.edit_name_hint", "空欄にすると保存済みの名前を保持します。"),
    ("mail.contacts.fixed_address", "既存の連絡先のメールアドレスは変更できません。"),
    ("mail.contacts.invalid_address", "有効なメールアドレスを入力してください。"),
    ("mail.contacts.remove_confirm", "連絡先から {address} を削除しますか？メールは削除されません。"),
    ("mail.contacts.unremoved", "連絡先を削除できませんでした: {error}"),
    ("mail.contacts.import", "vCard をインポート…"),
    ("mail.contacts.export", "vCard をエクスポート…"),
    (
        "mail.contacts.empty",
        "連絡先はまだありません。メールを送った相手がここに追加されます。",
    ),
    (
        "mail.contacts.unread",
        "連絡先を読み取れませんでした: {error}",
    ),
    (
        "mail.contacts.unsaved",
        "連絡先を保存できませんでした: {error}",
    ),
    (
        "mail.contacts.imported",
        "インポートしました: 追加 {added} 件、名前の変更 {renamed} 件、既存 {unchanged} 件。アドレスのないカード {skipped} 件",
    ),
    (
        "mail.contacts.unimported",
        "vCard ファイルをインポートできませんでした: {error}",
    ),
    (
        "mail.contacts.unexported",
        "連絡先をエクスポートできませんでした: {error}",
    ),
];
