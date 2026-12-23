use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use ely_gpui_component::documents::MarkdownBlock;
use ely_mail_engine::{Fetched, Key, MailboxId, MessageId, Role, Store};
use gpui::{App, Context, Entity, TestAppContext, VisualTestContext};

use super::{Keys, account, settle, window};
use crate::{
    letter::{self, Words},
    mail::Mail,
    reading::{Each, Open},
};

fn png() -> Vec<u8> {
    let mut bytes = Vec::new();
    image::RgbaImage::from_pixel(16, 12, image::Rgba([40, 120, 200, 255]))
        .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    bytes
}

fn picture_words() -> Words {
    Words {
        broken: "broken".into(), waiting: "waiting".into(),
        not_picture: "not picture".into(), svg: "svg".into(), unnamed: "unnamed".into(),
    }
}

fn cid_body(kind: &str, bytes: &[u8]) -> letter::Body {
    use base64::Engine as _;
    let raw = format!("Content-Type: multipart/mixed; boundary=m\r\n\r\n--m\r\nContent-Type: text/html\r\n\r\n<img src=\"cid:picture%40example.com\"><img src=\"https://example.invalid/remote.png\"><img src=\"https://example.invalid/pixel.png\" width=\"1\" height=\"1\">\r\n--m\r\nContent-Type: {kind}\r\nContent-Disposition: attachment; filename=picture.bin\r\nContent-ID: <picture@example.com>\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n--m--\r\n", base64::engine::general_purpose::STANDARD.encode(bytes));
    let mail = ely_mail_engine::read(raw.as_bytes()).unwrap();
    letter::body(&[], mail, &picture_words())
}

#[test]
fn cid_raster_bytes_override_nonstandard_and_mislabeled_mime() {
    use ely_gpui_component::documents::HeldPicture;
    let bytes = png();
    for kind in ["image/png; charset=binary", "application/octet-stream", "image/x-png", "image/jpeg"] {
        let body = cid_body(kind, &bytes);
        let expected = HeldPicture::new(gpui::ImageFormat::Png, bytes.clone());
        assert_eq!(body.pictures.get("ely-inline:0"), Some(&Ok(expected)), "{kind}");
        assert_eq!(body.files, [("picture.bin".to_owned(), Some(bytes.len() as u64))]);
        assert_eq!(body.remote, ["https://example.invalid/remote.png"]);
        assert!(!body.pictures.contains_key(&body.remote[0]), "remote stays blocked");
        assert_eq!(body.trackers, 1);
    }
}

#[test]
fn cid_non_raster_and_corrupt_payloads_are_not_held_as_pictures() {
    for (kind, bytes) in [
        ("image/png", b"<html>not an image</html>".as_slice()),
        ("application/octet-stream", b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".as_slice()),
        ("image/svg+xml; charset=utf-8", b"<svg/>".as_slice()),
        ("image/png", b"\x89PNG\r\n\x1a\ncorrupt".as_slice()),
        ("image/tiff", b"II*\0\x08\0\0\0".as_slice()),
    ] {
        let body = cid_body(kind, bytes);
        assert!(matches!(body.pictures.get("ely-inline:0"), Some(Err(_))), "{kind}");
        assert_eq!(body.files.len(), 1, "download remains available");
    }
}

#[test]
fn data_uri_and_direct_pictures_share_byte_validation() {
    use base64::Engine as _;
    use ely_gpui_component::documents::HeldPicture;
    let bytes = png();
    let raw = format!("Content-Type: text/html\r\n\r\n<img src=\"data:image/x-png;charset=binary;base64,{}\">", base64::engine::general_purpose::STANDARD.encode(&bytes));
    let body = letter::body(&[], ely_mail_engine::read(raw.as_bytes()).unwrap(), &picture_words());
    let expected = HeldPicture::new(gpui::ImageFormat::Png, bytes.clone());
    assert_eq!(body.pictures.get("ely-data:1"), Some(&Ok(expected.clone())));
    assert_eq!(letter::held(" Image/PNG ; charset=binary", bytes, &picture_words()), Ok(expected));
    assert!(letter::held("image/png", b"<html/>".to_vec(), &picture_words()).is_err());
}

#[test]
fn supported_rasters_are_detected_from_bytes_not_headers() {
    use ely_gpui_component::documents::HeldPicture;
    for (format, held) in [
        (image::ImageFormat::Png, gpui::ImageFormat::Png),
        (image::ImageFormat::Jpeg, gpui::ImageFormat::Jpeg),
        (image::ImageFormat::Gif, gpui::ImageFormat::Gif),
        (image::ImageFormat::Bmp, gpui::ImageFormat::Bmp),
        (image::ImageFormat::WebP, gpui::ImageFormat::Webp),
    ] {
        let mut bytes = Vec::new();
        image::RgbImage::from_pixel(4, 3, image::Rgb([40, 120, 200]))
            .write_to(&mut std::io::Cursor::new(&mut bytes), format).unwrap();
        let expected = HeldPicture::new(held, bytes.clone());
        assert_eq!(letter::held("application/octet-stream", bytes, &picture_words()), Ok(expected));
    }
}

#[test]
fn empty_oversized_and_overdimensioned_pictures_are_not_successes() {
    let words = picture_words();
    assert_eq!(letter::held("image/png", Vec::new(), &words), Err(words.waiting.clone()));
    assert!(letter::held("image/png", vec![0; ely_mail_engine::fetch::LARGEST as usize + 1], &words).is_err());
    let mut bytes = Vec::new();
    image::RgbaImage::new(8193, 1)
        .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
    assert!(letter::held("image/png", bytes, &words).is_err());
}

/// Serves a PNG to every request; counts them.
pub(super) fn pictures() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = Arc::new(AtomicUsize::new(0));
    let count = served.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let mut stream = stream;
            let bytes = png();
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\r\n", bytes.len());
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&bytes).unwrap();
            count.fetch_add(1, Ordering::SeqCst);
        }
    });
    (format!("http://127.0.0.1:{port}/a.png"), served)
}

/// HTML with a logo, a web picture, a waiting file.
fn letter(subject: &str, web: &str) -> Vec<u8> {
    use base64::Engine as _;
    let logo = base64::engine::general_purpose::STANDARD.encode(png());
    format!(
        "From: Ann <ann@example.com>\r\nTo: Bo <bo@example.com>\r\nSubject: {subject}\r\n\
         Date: 3 Jan 2024 10:00:00 +0000\r\n\
         Content-Type: multipart/mixed; boundary=m\r\n\r\n\
         --m\r\nContent-Type: multipart/related; boundary=r\r\n\r\n\
         --r\r\nContent-Type: text/html\r\n\r\n\
         <p>Hello <b>Bo</b></p><script>steal()</script>\
         <img src=\"cid:logo@ex\" alt=\"Logo\"><img src=\"{web}\">\r\n\
         --r\r\nContent-Type: image/png\r\nContent-ID: <logo@ex>\r\n\
         Content-Transfer-Encoding: base64\r\n\r\n{logo}\r\n--r--\r\n\
         --m\r\nContent-Type: application/pdf\r\n\
         Content-Disposition: attachment; filename=report.pdf\r\n\r\n\r\n--m--\r\n"
    )
    .into_bytes()
}

fn seeded(dir: &std::path::Path, web: &str) -> MailboxId {
    let mut store = Store::open(dir).unwrap();
    let ann = store.add_account(&account("bo@example.com")).unwrap();
    let [inbox] = store
        .set_folders(ann, &[("INBOX", Some(Role::Inbox))])
        .unwrap()
        .try_into()
        .unwrap();
    for (uid, subject) in [(1, "first"), (2, "second")] {
        let bytes = letter(subject, web);
        let missing = ["2".to_owned()];
        let text = Fetched::Text {
            bytes: &bytes,
            missing: &missing,
        };
        let key = Key::Imap {
            uidvalidity: 1,
            uid,
        };
        store.put(inbox, &key, &[], text).unwrap();
    }
    let headers = b"From: Cy <cy@example.com>\r\nSubject: old\r\n\
                    Date: 1 Jan 2024 10:00:00 +0000\r\n\r\n";
    let key = Key::Imap {
        uidvalidity: 1,
        uid: 3,
    };
    store
        .put(inbox, &key, &[], Fetched::Headers(headers))
        .unwrap();
    inbox
}

fn pick(mail: &Entity<Mail>, subject: &str, cx: &mut VisualTestContext) {
    settle(
        cx,
        |app| matches!(&mail.read(app).listing.mails, Some(Ok(rows)) if rows.len() == 3),
    );
    let key = cx.update(|_, app| {
        let rows = mail.read(app).listing.mails.clone().unwrap().unwrap();
        rows.iter()
            .find(|row| row.subject == subject)
            .unwrap()
            .key
            .clone()
    });
    cx.update(|_, app| mail.update(app, |mail, cx| mail.select(&[key], cx)));
    settle(cx, |app| opened(mail, app).is_some());
}

pub(super) fn opened<'a>(mail: &Entity<Mail>, app: &'a App) -> Option<&'a Open> {
    match &picked(mail, app)?.open {
        Ok(open) => Some(open),
        Err(error) => panic!("the letter failed: {error}"),
    }
}

/// The picked letter, once its thread is read.
pub(super) fn picked<'a>(mail: &Entity<Mail>, app: &'a App) -> Option<&'a Each> {
    let shown = mail.read(app).reading.shown.as_ref()?;
    match &shown.thread {
        Some(Ok(thread)) => thread
            .letters
            .iter()
            .find(|each| each.stored.id == shown.id),
        Some(Err(error)) => panic!("the thread failed: {error}"),
        None => None,
    }
}

/// Runs `act` on the picked letter.
pub(super) fn on_picked(
    mail: &Entity<Mail>,
    cx: &mut VisualTestContext,
    act: impl FnOnce(&mut Mail, MessageId, &mut Context<Mail>),
) {
    cx.update(|_, app| {
        let id = picked(mail, app).unwrap().stored.id;
        mail.update(app, |mail, cx| act(mail, id, cx));
    });
}

pub(super) fn picture_came(mail: &Entity<Mail>, url: &str, app: &App) -> bool {
    opened(mail, app).is_some_and(|open| matches!(open.pictures.get(url), Some(Ok(_))))
}

#[test]
fn an_html_letter_reads_without_running_or_loading() {
    let (web, served) = pictures();
    let dir = tempfile::tempdir().unwrap();
    seeded(dir.path(), &web);
    let mut cx = TestAppContext::single();
    let (mail, cx) = window(&mut cx, dir.path(), Keys::default());
    pick(&mail, "first", cx);
    cx.update(|_, app| {
        let open = opened(&mail, app).unwrap();
        let shown: Vec<String> = (open.blocks.iter())
            .map(|block| match block {
                MarkdownBlock::Paragraph(line) => line.text.clone(),
                MarkdownBlock::Image { url, .. } => url.clone(),
                other => panic!("unexpected {other:?}"),
            })
            .collect();
        assert_eq!(shown, ["Hello Bo", "ely-inline:0", web.as_str()]);
        assert!(matches!(open.pictures.get("ely-inline:0"), Some(Ok(_))));
        assert!(!open.pictures.contains_key(&web));
        let body = open.body().unwrap();
        assert_eq!(body.remote, std::slice::from_ref(&web));
        assert_eq!(body.files, [("report.pdf".to_owned(), None)]);
        assert!(!open.trusted && !open.fetching);
    });
    cx.run_until_parked();
    assert_eq!(served.load(Ordering::SeqCst), 0, "nothing was fetched");
}

#[test]
fn cid_image_in_legacy_attachment_is_rendered_without_remote_loading() {
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(16, 12, image::Rgba([40, 120, 200, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    use base64::Engine as _;
    let raw = format!("Content-Type: multipart/mixed; boundary=m\r\n\r\n--m\r\nContent-Type: text/html\r\n\r\n<p>Before</p><img src=\"cid:picture%40example.com\" alt=\"Picture\"><p>After</p>\r\n--m\r\nContent-Type: image/png\r\nContent-Disposition: attachment; filename=image.png\r\nContent-ID: <picture@example.com>\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n--m--\r\n", base64::engine::general_purpose::STANDARD.encode(&png));
    let mail = ely_mail_engine::read(raw.as_bytes()).unwrap();
    assert!(mail.inline.is_empty());
    let words = Words { broken: "broken".into(), waiting: "waiting".into(), not_picture: "not picture".into(), svg: "svg".into(), unnamed: "unnamed".into() };
    let body = letter::body(&[], mail, &words);
    let url = body.blocks.iter().find_map(|block| match block { MarkdownBlock::Image { url, .. } => Some(url), _ => None }).unwrap();
    assert!(matches!(body.pictures.get(url), Some(Ok(_))), "CID attachment must resolve to local image bytes");
    assert!(body.remote.is_empty());
    assert_eq!(body.files, [("image.png".to_owned(), Some(png.len() as u64))]);
}

#[test]
fn allowed_pictures_come_and_a_trusted_sender_needs_no_asking() {
    let (web, served) = pictures();
    let dir = tempfile::tempdir().unwrap();
    seeded(dir.path(), &web);
    let mut cx = TestAppContext::single();
    let (mail, cx) = window(&mut cx, dir.path(), Keys::default());
    pick(&mail, "first", cx);
    on_picked(&mail, cx, Mail::load_pictures);
    settle(cx, |app| picture_came(&mail, &web, app));
    assert_eq!(served.load(Ordering::SeqCst), 1);
    on_picked(&mail, cx, |mail, id, cx| mail.trust_sender(id, true, cx));
    settle(cx, |app| {
        opened(&mail, app).is_some_and(|open| open.trusted)
    });
    pick(&mail, "second", cx);
    settle(cx, |app| picture_came(&mail, &web, app));
    assert_eq!(served.load(Ordering::SeqCst), 2);
    on_picked(&mail, cx, |mail, id, cx| mail.trust_sender(id, false, cx));
    settle(cx, |app| {
        opened(&mail, app).is_some_and(|open| !open.trusted)
    });
    let store = Store::open(dir.path()).unwrap();
    assert!(!store.trusts("ann@example.com").unwrap());
}

#[test]
fn always_loads_every_letter_and_never_not_even_a_trusted_one() {
    use crate::remote::Policy;
    let (web, served) = pictures();
    let dir = tempfile::tempdir().unwrap();
    seeded(dir.path(), &web);
    let mut cx = TestAppContext::single();
    let (mail, cx) = window(&mut cx, dir.path(), Keys::default());
    mail.update(cx, |mail, cx| mail.set_policy(Policy::Always, cx));
    pick(&mail, "first", cx);
    settle(cx, |app| picture_came(&mail, &web, app));
    assert_eq!(served.load(Ordering::SeqCst), 1);
    on_picked(&mail, cx, |mail, id, cx| mail.trust_sender(id, true, cx));
    mail.update(cx, |mail, cx| mail.set_policy(Policy::Never, cx));
    pick(&mail, "second", cx);
    on_picked(&mail, cx, Mail::load_pictures);
    cx.run_until_parked();
    cx.update(|_, app| {
        let open = opened(&mail, app).unwrap();
        assert!(open.trusted && !open.pictures.contains_key(&web) && !open.fetching);
    });
    assert_eq!(
        served.load(Ordering::SeqCst),
        1,
        "Never fetched nothing more"
    );
    let saved =
        cx.update(|_, app| ely_platform::settings::Store::at(mail.read(app).settings.clone()));
    assert_eq!(
        saved.read().unwrap().get("remote_pictures"),
        Some(&"never".into())
    );
}

#[test]
fn nothing_loads_before_the_choice_is_read_and_never_stops_a_fetch() {
    use crate::remote::Policy;
    let (web, served) = pictures();
    let dir = tempfile::tempdir().unwrap();
    seeded(dir.path(), &web);
    let mut cx = TestAppContext::single();
    let (mail, cx) = window(&mut cx, dir.path(), Keys::default());
    pick(&mail, "first", cx);
    on_picked(&mail, cx, |mail, id, cx| {
        mail.remote.read = None;
        mail.load_pictures(id, cx);
        assert!(!mail.loads(true), "unread loads nothing, trusted or not");
    });
    cx.run_until_parked();
    assert_eq!(served.load(Ordering::SeqCst), 0);
    // Started, then Never before any request goes.
    on_picked(&mail, cx, |mail, id, cx| {
        mail.remote.read = Some(Ok(Policy::Ask));
        mail.load_pictures(id, cx);
        mail.set_policy(Policy::Never, cx);
    });
    cx.run_until_parked();
    cx.update(|_, app| {
        let open = opened(&mail, app).unwrap();
        assert!(!open.fetching && !open.pictures.contains_key(&web));
    });
    assert_eq!(
        served.load(Ordering::SeqCst),
        0,
        "the stopped fetch sent nothing"
    );
    mail.update(cx, |mail, cx| mail.set_policy(Policy::Always, cx));
    settle(cx, |app| picture_came(&mail, &web, app));
    assert_eq!(served.load(Ordering::SeqCst), 1);
    // Never, then Always, before the stopped batch ends.
    mail.update(cx, |mail, cx| mail.set_policy(Policy::Ask, cx));
    pick(&mail, "second", cx);
    cx.run_until_parked();
    cx.update(|_, app| assert!(!picture_came(&mail, &web, app), "Ask waits"));
    on_picked(&mail, cx, |mail, id, cx| {
        mail.load_pictures(id, cx);
        mail.set_policy(Policy::Never, cx);
        mail.set_policy(Policy::Always, cx);
    });
    settle(cx, |app| picture_came(&mail, &web, app));
    assert_eq!(served.load(Ordering::SeqCst), 2);
}

#[test]
fn a_message_with_only_headers_says_so() {
    let dir = tempfile::tempdir().unwrap();
    seeded(dir.path(), "https://example.invalid/a.png");
    let mut cx = TestAppContext::single();
    let (mail, cx) = window(&mut cx, dir.path(), Keys::default());
    pick(&mail, "old", cx);
    let id = cx.update(|_, app| {
        let each = picked(&mail, app).unwrap();
        let open = opened(&mail, app).unwrap();
        assert!(open.body().is_none());
        assert_eq!(each.sender(), Some("cy@example.com"));
        assert!(open.letter.headers.contains("Subject: old"));
        each.stored.id.0
    });
    let toggle = format!("mail-headers-{id}");
    assert!(!super::threads::seen(cx, toggle), "raw headers should not have a reader control");
}

#[test]
fn a_body_that_arrives_replaces_the_headers_shown() {
    let (web, served) = pictures();
    let dir = tempfile::tempdir().unwrap();
    let inbox = seeded(dir.path(), &web);
    let mut cx = TestAppContext::single();
    let (mail, cx) = window(&mut cx, dir.path(), Keys::default());
    pick(&mail, "first", cx);
    on_picked(&mail, cx, Mail::load_pictures);
    settle(cx, |app| picture_came(&mail, &web, app));
    // Nothing changed: the pictures stay, none fetched again.
    cx.update(|_, app| mail.update(app, |mail, cx| mail.read_mail(cx)));
    cx.run_until_parked();
    cx.update(|_, app| assert!(picture_came(&mail, &web, app)));
    assert_eq!(served.load(Ordering::SeqCst), 1);

    pick(&mail, "old", cx);
    let whole = b"From: Cy <cy@example.com>\r\nSubject: old\r\n\
                  Date: 1 Jan 2024 10:00:00 +0000\r\n\r\nThe old body\r\n";
    let key = Key::Imap {
        uidvalidity: 1,
        uid: 3,
    };
    Store::open(dir.path())
        .unwrap()
        .put(inbox, &key, &[], Fetched::Whole(whole))
        .unwrap();
    cx.update(|_, app| mail.update(app, |mail, cx| mail.read_mail(cx)));
    settle(cx, |app| {
        opened(&mail, app).is_some_and(|open| open.body().is_some())
    });
    cx.update(|_, app| {
        let open = opened(&mail, app).unwrap();
        let [MarkdownBlock::Paragraph(line)] = &open.blocks[..] else {
            panic!("{:?}", open.blocks);
        };
        assert_eq!(line.text, "The old body");
    });
}

#[test]
fn mail_never_draws_svg() {
    let words = Words {
        broken: "broken".into(),
        waiting: "waiting".into(),
        not_picture: "not a picture".into(),
        svg: "no svg".into(),
        unnamed: "unnamed".into(),
    };
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"
        xmlns:xlink="http://www.w3.org/1999/xlink" width="9" height="9">
        <image xlink:href="C:/private.png" width="9" height="9"/></svg>"#;
    for kind in ["image/svg+xml", "Image/SVG+XML"] {
        match letter::held(kind, svg.to_vec(), &words) {
            Err(why) => assert_eq!(why, "no svg"),
            Ok(_) => panic!("{kind} was held"),
        }
    }
    assert!(letter::held("image/png", png(), &words).is_ok());
    assert!(letter::held("image/png", b"\x89PNG".to_vec(), &words).is_err());
}

#[test]
fn every_body_of_a_mixed_letter_shows() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let ann = store.add_account(&account("bo@example.com")).unwrap();
    let [inbox] = store
        .set_folders(ann, &[("INBOX", Some(Role::Inbox))])
        .unwrap()
        .try_into()
        .unwrap();
    let raw = b"From: Ann <ann@example.com>\r\nSubject: visit\r\n\
                Content-Type: multipart/mixed; boundary=m\r\n\r\n\
                --m\r\nContent-Type: text/plain\r\n\r\nAppointment is at 09:00\r\n\
                --m\r\nContent-Type: text/html\r\n\r\n<p>Directions to the clinic</p>\r\n\
                --m\r\nContent-Type: multipart/alternative; boundary=a\r\n\r\n\
                --a\r\nContent-Type: text/plain\r\n\r\nBring your card\r\n\
                --a\r\nContent-Type: text/html\r\n\r\n<p>Bring your card</p>\r\n\
                --a--\r\n--m--\r\n";
    let key = Key::Imap {
        uidvalidity: 1,
        uid: 1,
    };
    let id = store.put(inbox, &key, &[], Fetched::Whole(raw)).unwrap();
    let words = Words {
        broken: "broken".into(),
        waiting: "waiting".into(),
        not_picture: "not a picture".into(),
        svg: "no svg".into(),
        unnamed: "unnamed".into(),
    };
    let kept = letter::Kept::Original(raw.to_vec());
    let read = letter::letter(&store.get(id).unwrap(), kept, &words).unwrap();
    let shown: Vec<String> = (read.body.unwrap().blocks.iter())
        .map(|block| match block {
            MarkdownBlock::Paragraph(line) => line.text.clone(),
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(
        shown,
        [
            "Appointment is at 09:00",
            "Directions to the clinic",
            "Bring your card"
        ]
    );
}

#[test]
fn an_html_table_reaches_the_reader_as_a_table() {
    let raw = b"From: Ann <ann@example.com>\r\nSubject: report\r\n\
                Content-Type: text/html\r\n\r\n\
                <table><thead><tr><th>Date</th><th>Total</th></tr></thead>\
                <tbody><tr><td>2026-10-10</td><td>1894</td></tr></tbody></table>\r\n";
    let mail = ely_mail_engine::read(raw).unwrap();
    let words = Words {
        broken: "broken".into(),
        waiting: "waiting".into(),
        not_picture: "not a picture".into(),
        svg: "no svg".into(),
        unnamed: "unnamed".into(),
    };
    let body = letter::body(&[], mail, &words);
    let [MarkdownBlock::Table { head, rows, .. }] = &body.blocks[..] else {
        panic!("HTML table was flattened: {:?}", body.blocks);
    };
    let text = |blocks: &[MarkdownBlock]| match &blocks[0] {
        MarkdownBlock::Paragraph(line) => line.text.clone(),
        other => panic!("unexpected cell block {other:?}"),
    };
    assert_eq!(
        head.iter().map(|cell| text(cell)).collect::<Vec<_>>(),
        ["Date", "Total"]
    );
    assert_eq!(
        rows[0].iter().map(|cell| text(cell)).collect::<Vec<_>>(),
        ["2026-10-10", "1894"]
    );
}