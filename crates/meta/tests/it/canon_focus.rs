use craft_tiff::{IfdBuilder, TiffWriter, Value, tags};
use lightcraft_meta::{FocusPoint, Rect, extract, focus, try_extract};

fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut bytes = u32::try_from(body.len() + 8).unwrap().to_be_bytes().to_vec();
    bytes.extend_from_slice(kind);
    bytes.extend_from_slice(body);
    bytes
}

/// Write independent TIFF streams in the CR3 metadata boxes, with 17 stored slots.
fn cr3(model: &str, orientation: u16, mode: u16, hit: [u16; 2], cropped: bool, leading_padding: usize) -> Vec<u8> {
    let mut identity = IfdBuilder::new();
    identity.set(tags::MAKE, Value::Ascii("Canon".into()));
    identity.set(tags::MODEL, Value::Ascii(model.into()));
    identity.set(tags::ORIENTATION, Value::Short(vec![orientation]));
    let mut maker = IfdBuilder::new();
    let mut words = vec![0, 22, 17, 17, 6000, 4000, 6000, 4000];
    words.extend([200; 17]);
    words.extend([300; 17]);
    let mut xs = [2800; 17];
    xs[0] = -1200;
    xs[16] = 1600;
    words.extend(xs.map(|x: i16| x as u16));
    words.extend([800; 17]);
    words.extend(hit);
    // The wide selection mask includes slot 1, which lies outside both in-focus frames.
    words.extend([u16::MAX, 1]);
    words[0] = u16::try_from(words.len() * 2).unwrap();
    maker.set(0x0026, Value::Short(words));
    maker.set(0x0001, Value::Short(vec![16, 0, 0, 0, 0, 0, 0, mode]));
    let aspect = if cropped { vec![1, 4000, 4000, 1000, 0] } else { vec![0, 6000, 4000, 0, 0] };
    maker.set(0x009a, Value::Long(aspect));
    let writer = TiffWriter::default();
    let mut uuid = 0x85c0b687820f11e08111f4ce462b6a48u128.to_be_bytes().to_vec();
    uuid.extend(bx(b"CMT1", &writer.write(&[identity]).unwrap()));
    uuid.extend(bx(b"CMT3", &writer.write(&[maker]).unwrap()));
    [bx(b"ftyp", b"crx \0\0\0\x01crx isom"), bx(b"free", &vec![0; leading_padding]), bx(b"moov", &bx(b"uuid", &uuid))].concat()
}

fn header(file: &[u8], len: usize) -> std::io::Result<focus::HeaderRead> {
    focus::read_header(len as u64, &mut |offset, buf| {
        let start = usize::try_from(offset).unwrap();
        let bytes = file.get(start..start + buf.len()).ok_or_else(|| std::io::Error::from(std::io::ErrorKind::UnexpectedEof))?;
        buf.copy_from_slice(bytes);
        Ok(())
    })
}

fn rect(focus: Option<FocusPoint>) -> Rect {
    focus.expect("the records mark AF frames in focus").rect
}

#[test]
fn r10_uses_in_focus_slots_and_turns_the_box_with_the_photo() {
    let one = rect(extract(&cr3("Canon EOS R10", 1, 0, [1, 0], false, 0)).focus);
    let two_file = cr3("Canon EOS R10", 1, 0, [1, 1], false, 0);
    let points = extract(&two_file).focus.expect("two recorded frames");
    let two = points.rect;
    assert!(two.x1 > one.x1 && two.x1 < 0.9, "the second mask word adds slot 16, while the selected slots add nothing");
    assert!(one.center().x < 0.5 && one.center().y < 0.5, "negative X is left and positive Y is up");
    let [left, right] = points.frames.as_slice() else { panic!("only the two in-focus slots: {points:?}") };
    assert_eq!(*left, one);
    assert!(left.x1 < right.x0, "the frames retain the gap between them");
    assert_eq!(left.union(right), two);

    let portrait = cr3("Canon EOS R10", 6, 0, [1, 1], false, 0);
    let portrait_point = try_extract(&portrait).unwrap().focus.expect("the rotated frames");
    let turned = portrait_point.rect;
    assert!(turned.center().x > 0.5 && turned.height() > turned.width(), "EXIF rotation turns both the centre and the frame");
    let [top, bottom] = portrait_point.frames.as_slice() else { panic!("both frames rotate: {portrait_point:?}") };
    assert!(top.y1 < bottom.y0 && top.width() > top.height(), "both frames turn with the upright image");
    assert_eq!(header(&portrait, portrait.len()).unwrap().focus, extract(&portrait).focus);
}

#[test]
fn r10_omits_unconfirmed_or_unmapped_frames() {
    for file in [
        cr3("Canon EOS R10", 1, 0, [0, 0], false, 0),
        cr3("Canon EOS R10", 1, 3, [1, 0], false, 0),
        cr3("Canon EOS R10", 1, 0, [1, 0], true, 0),
        cr3("Canon EOS R100", 1, 0, [1, 0], false, 0),
    ] {
        assert!(extract(&file).focus.is_none());
    }
}

#[test]
fn r10_backfill_reads_a_later_metadata_box_within_the_header_budget() {
    let mut file = cr3("Canon EOS R10", 8, 0, [1, 0], false, 70 * 1024);
    let whole = extract(&file).focus;
    assert!(whole.is_some());
    file.extend(bx(b"mdat", &vec![0; 3 << 20]));
    let read = header(&file, file.len()).unwrap();
    assert_eq!(read.focus, whole);
    assert!(read.bytes_read <= focus::MAX_HEADER_BYTES && read.bytes_read < file.len() as u64);
    assert!(header(&file[..32 * 1024], file.len()).is_err(), "a short read stays an I/O error");
}

#[test]
fn r8_mark_ii_reads_the_r10_record_and_other_bodies_stay_out() {
    let r10 = extract(&cr3("Canon EOS R10", 1, 0, [1, 0], false, 0)).focus;
    let r8m2 = extract(&cr3("Canon EOS R8 Mark II", 1, 0, [1, 0], false, 0)).focus;
    assert!(r8m2.is_some());
    assert_eq!(r8m2, r10, "the R8 Mark II writes the same AFInfo2 layout");
    assert!(focus::file_supported("Canon Canon EOS R8 Mark II", "cr3"));
    assert!(extract(&cr3("Canon EOS R8", 1, 0, [1, 0], false, 0)).focus.is_none());
    assert!(!focus::file_supported("Canon Canon EOS R8", "cr3"));
}
