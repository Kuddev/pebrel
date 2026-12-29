//! The file and direct APC probes precede the terminating DA1 in presenterm.
//! File transfer is intentionally unsupported; falling back must still work in
//! the same PTY read. The multipart OSC 1337 form is a separate explicit choice.
use super::*;
use base64::Engine as _;

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/\
                   ScLttAAAAABJRU5ErkJggg==";
const START: &str = "\x1b]1337;MultipartFile=width=3;height=2;inline=1;preserveAspectRatio=0\x07";
const END: &str = "\x1b]1337;FileEnd\x07";

#[test]
fn capability_round_trip_keeps_direct_graphics_ahead_of_da1() {
    let wire = concat!(
        "\x1b_Gf=32,a=q,t=f,i=42,s=1,v=1;L3RtcC9kZW1v\x1b\\",
        "\x1b_Gf=32,a=q,t=d,i=43,s=1,v=1;AAAAAA==\x1b\\",
        "\x1b[c"
    );
    for split in 0..=wire.len() {
        let (mut term, mut stream, events) = setup();
        for bytes in [&wire.as_bytes()[..split], &wire.as_bytes()[split..]] {
            stream.feed(&mut term, &events, bytes);
        }
        let replies: Vec<_> = events
            .0
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                Event::PtyWrite(reply) => Some(reply.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            replies,
            ["\x1b_Gi=42;ENOTSUP\x1b\\", "\x1b_Gi=43;OK\x1b\\", "\x1b[?62;4c"],
            "split={split}"
        );
        assert!(snap(&term).image_runs.is_empty());
    }
}

#[test]
fn direct_slide_without_image_id_survives_headerless_continuation() {
    let data = base64::engine::general_purpose::STANDARD.encode([0x80u8; 40 * 20 * 4]);
    let (head, tail) = data.split_at(4096);
    let wire = format!(
        "\x1b[?1049h\x1b_Gf=32,a=T,s=40,v=20,c=4,r=1,z=-1,q=2,t=d,m=1;{head}\x1b\\\x1b_Gm=0;\
         {tail}\x1b\\"
    );
    let (mut term, mut stream, events) = setup();
    for piece in wire.as_bytes().chunks(37) {
        stream.feed(&mut term, &events, piece);
    }
    let events = events.0.lock().unwrap();
    assert_eq!(events.iter().filter(|e| matches!(e, Event::KittyImage { .. })).count(), 1);
    assert!(!events.iter().any(|e| matches!(e, Event::PtyWrite(_))));
    assert_eq!(snap(&term).image_runs.iter().map(|r| r.columns as usize).sum::<usize>(), 4);
}

#[test]
fn multipart_only_places_on_end_under_synchronized_updates() {
    let (head, tail) = PNG.split_at(13);
    let wire = format!(
        "\x1b[?2026h{START}\x1b]1337;FilePart={head}\x1b\\\x1b]1337;FilePart={tail}\x07{END}\x1b[?\
         2026l"
    );
    for split in 0..=wire.len() {
        let (mut term, mut stream, events) = setup();
        stream.feed(&mut term, &events, &wire.as_bytes()[..split]);
        if split < wire.len() {
            assert!(snap(&term).image_runs.is_empty());
        }
        stream.feed(&mut term, &events, &wire.as_bytes()[split..]);
        assert_eq!(
            snap(&term).image_runs.iter().map(|r| r.columns as usize).sum::<usize>(),
            6,
            "split={split}"
        );
        assert_eq!(
            events
                .0
                .lock()
                .unwrap()
                .iter()
                .filter(|e| matches!(e, Event::InlineImage { .. }))
                .count(),
            1
        );
    }
}

#[test]
fn multipart_accepts_reader_sized_parts_and_releases_cancelled_transfers() {
    let mut data = base64::engine::general_purpose::STANDARD.decode(PNG).unwrap();
    // Geometry is read from the header, like the regular OSC File path. The
    // large trailer exercises transfer boundaries, not the frontend decoder.
    data.resize(50_000, 0);
    let encoded = base64::engine::general_purpose::STANDARD.encode(&data);
    let mut sniffer = pebrel_terminal::osc_cwd::CwdSniffer::default();
    for cancel in [
        "\x1bc",
        "\x18",
        "\x1b]1337;FilePart=bad!\x07",
        "\x1b]1337;FilePart=ABC\x1a",
        "unrelated output",
    ] {
        let wire = format!("{START}\x1b]1337;FilePart={PNG}\x07{cancel}{END}");
        assert!(
            !sniffer
                .feed(wire.as_bytes())
                .iter()
                .any(|(_, e)| matches!(e, pebrel_terminal::osc_cwd::OscEvent::InlineImage { .. }))
        );
    }
    let open = format!("\x1b]1337;MultipartFile=inline=1;size={}\x07", data.len());
    assert!(sniffer.feed(open.as_bytes()).is_empty());
    for part in encoded.as_bytes().chunks(32 * 1024) {
        assert!(sniffer.feed(b"\x1b]1337;FilePart=").is_empty());
        assert!(sniffer.feed(part).is_empty());
        assert!(sniffer.feed(b"\x07").is_empty());
    }
    assert!(
        matches!(&sniffer.feed(END.as_bytes())[..], [(_,pebrel_terminal::osc_cwd::OscEvent::InlineImage { data: content, .. })] if *content == data)
    );
    assert!(sniffer.feed(END.as_bytes()).is_empty());
}
