use ely_mail_engine::{AccountId, Mailbox, MailboxId, MessageId, Store, Summary};
use gpui::TestAppContext;

use super::{Keys, account, window};

fn from(name: Option<&str>, email: &str) -> Summary {
    Summary {
        id: MessageId(1),
        account: AccountId(1),
        mailbox: MailboxId(1),
        role: None,
        pop: false,
        from: vec![Mailbox {
            name: name.map(str::to_owned),
            email: email.into(),
        }],
        subject: Some("private words".into()),
        date: None,
        seen: false,
        flagged: false,
        attachments: None,
    }
}

#[test]
fn new_mail_names_its_senders_never_its_words() {
    let dir = tempfile::tempdir().unwrap();
    let id = Store::open(dir.path())
        .unwrap()
        .add_account(&account("ann@example.com"))
        .unwrap();
    let mut cx = TestAppContext::single();
    // As the app's start does.
    cx.update(|cx| cx.set_app_identity("ElyOffice.ElyMail", "ElyMail"));
    let (mail, vcx) = window(&mut cx, dir.path(), Keys::default());
    let arrived = vec![
        from(Some("Bob"), "bob@example.com"),
        from(None, "cy@example.com"),
        from(Some("Bob"), "bob@example.com"),
    ];
    vcx.update(|_, app| mail.update(app, |mail, cx| mail.announce(id, arrived, cx)));
    vcx.update(|_, app| {
        mail.update(app, |mail, cx| {
            mail.announce(id, vec![from(Some("Dee"), "d@example.com")], cx)
        })
    });
    vcx.update(|_, app| mail.update(app, |mail, cx| mail.announce(id, Vec::new(), cx)));
    let shown = cx.shown_system_notifications();
    let told: Vec<_> = shown
        .iter()
        .map(|each| (each.tag.to_string(), each.body.to_string()))
        .collect();
    let tag = format!("mail-new-{}", id.0);
    assert_eq!(
        told,
        [
            (
                tag.clone(),
                "3 new messages from Bob, cy@example.com".to_owned()
            ),
            (tag, "From Dee".to_owned())
        ]
    );
    assert!(
        shown.iter().all(|each| !each.body.contains("private")),
        "no subject or text"
    );
}

#[test]
fn muted_mail_tells_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let id = Store::open(dir.path())
        .unwrap()
        .add_account(&account("ann@example.com"))
        .unwrap();
    let mut cx = TestAppContext::single();
    // As the app's start does.
    cx.update(|cx| cx.set_app_identity("ElyOffice.ElyMail", "ElyMail"));
    let (mail, vcx) = window(&mut cx, dir.path(), Keys::default());
    vcx.update(|_, app| {
        ely_ui::settings::switches::set(ely_ui::settings::switches::NOTIFY, false, app)
    });
    vcx.update(|_, app| {
        mail.update(app, |mail, cx| {
            mail.announce(id, vec![from(Some("Bob"), "b@example.com")], cx)
        })
    });
    assert!(cx.shown_system_notifications().is_empty());
}

#[test]
fn hosted_mail_preserves_the_hosts_notification_handler() {
    let dir = tempfile::tempdir().unwrap();
    ely_platform::test_root();
    let mut cx = TestAppContext::single();
    cx.executor().allow_parking();
    cx.update(ely_gpui_component::init_for_tests);
    let received = std::rc::Rc::new(std::cell::Cell::new(false));
    let clicked = received.clone();
    cx.update(|app| {
        app.on_system_notification_response(move |response, _| {
            clicked.set(&*response.tag == "mail-new-1");
        });
    });
    let cx = cx.add_empty_window();
    let mail = cx.update(|window, app| crate::host(dir.path(), window, app));
    super::settle(cx, |app| mail.read(app).accounts.is_some());
    cx.simulate_system_notification_response(gpui::SystemNotificationResponse {
        tag: "mail-new-1".into(),
        action_id: None,
    });
    cx.run_until_parked();
    assert!(received.get());
}

#[test]
fn hosted_operation_feedback_keeps_message_and_severity_without_a_root_window() {
    use ely_gpui_component::primitives::Severity;
    let dir = tempfile::tempdir().unwrap();
    let mut cx = TestAppContext::single();
    let (mail, vcx) = window(&mut cx, dir.path(), Keys::default());
    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let received = heard.clone();
    vcx.update(|_, app| {
        mail.update(app, |mail, _| {
            mail.root = gpui::WeakEntity::new_invalid();
            mail.feedback = Some(std::rc::Rc::new(move |words, severity, _| {
                received.borrow_mut().push((words.to_string(), severity));
            }));
        });
        for (words, severity) in [("sending", Severity::Info), ("accepted", Severity::Success), ("refused", Severity::Danger)] {
            mail.update(app, |mail, cx| mail.toast(words.into(), severity, cx));
        }
    });
    assert_eq!(*heard.borrow(), [("sending".into(), Severity::Info), ("accepted".into(), Severity::Success), ("refused".into(), Severity::Danger)]);
}
