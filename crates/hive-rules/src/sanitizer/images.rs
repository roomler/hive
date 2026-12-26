//! What goes on in the place of an image whose data was written over.
//!
//! A tool can give the data of an image or a document in base64, and a harness hands it to the provider. With words
//! or a handle in it the data is that of no image any more. A provider refuses such a request, and as the result
//! stays in the session, it would refuse each one after it. So an image gives way to one of a single point, of the
//! type that the result names, and its shape stays. A document whose source is plain text stays as it is, since words
//! in a text leave it one. What has another type, or none, gives way to a text in the form
//! that stands in its place: a block of the kind `text`, or the text of a file as a tool that reads gives it.

use std::ops::Range;

use super::places::tokens;
use super::strings::whole;

/// An image of a single point for each type that a provider takes.
const POINTS: [(&str, &str); 4] = [
    (
        "image/gif",
        "R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==",
    ),
    (
        "image/jpeg",
        "/9j/4AAQSkZJRgABAgAAAQABAAD/2wBDAAg+Pkk+SVVVVVVVVWRdZGhoaGRkZGRoaGhwcHCDg4NwcHBoaHBwfHyDg4+Tj4eHg4eTk5ubm7q6srLZ2eD/////xABLAAEBAAAAAAAAAAAAAAAAAAAABwEBAAAAAAAAAAAAAAAAAAAAABABAAAAAAAAAAAAAAAAAAAAABEBAAAAAAAAAAAAAAAAAAAAAP/AABEIAAEAAQMBIgACEQADEQD/2gAMAwEAAhEDEQA/AL+AD//Z",
    ),
    (
        "image/png",
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR42mP4DwABAQEAHLCMmQAAAABJRU5ErkJggg==",
    ),
    (
        "image/webp",
        "UklGRhoAAABXRUJQVlA4TA0AAAAvAAAAEAcQERGIiP4HAA==",
    ),
];

/// The kinds of the blocks whose data a provider reads, with their marks.
const KINDS: [&str; 3] = ["\"image\"", "\"document\"", "\"pdf\""];

/// The beginning of a string that is the address of an image with its data in it, as a command prints one.
const ADDRESS: &str = "\"data:image/";

/// The words in the place of what has no point. They hold no character that JSON escapes.
const WORDS: &str =
    "[withheld: an image or a document whose data holds a secret, or was not searched for one]";

/// The most objects and lists around the data of an image. A harness and a provider read no block that lies deeper, and
/// a text can be nested as deep as it is long.
const DEEP: usize = 64;

/// The data of an image or a document that was written over.
#[derive(Clone)]
struct Data<'t> {
    /// Where its string stands.
    at: Range<usize>,
    /// Its type.
    media: Option<&'t [u8]>,
    /// Whether the object that holds it is that of a file which a tool read.
    is_of_a_file: bool,
}

/// An object or a list of a text of JSON that is not closed yet.
#[derive(Default)]
struct Open<'t> {
    /// Where it begins.
    at: usize,
    /// Its name in the object that holds it.
    name: Option<&'t [u8]>,
    /// What it says it is: `image`, or `base64` where it holds the data alone.
    kind: Option<&'t [u8]>,
    /// The type of its data.
    media: Option<&'t [u8]>,
    /// The string of its data, where that was written over.
    broken: Option<Range<usize>>,
    /// What was written over in the last object in it that holds data.
    within: Option<Data<'t>>,
}

impl<'t> Open<'t> {
    /// Its own data, where that was written over.
    fn data(&self) -> Option<Data<'t>> {
        if self.kind == Some(b"text") {
            return None;
        }
        Some(Data {
            at: self.broken.clone()?,
            media: self.media,
            is_of_a_file: self.name == Some(b"file"),
        })
    }
}

/// `text`, the result of a tool in which values and all that was not searched were written over, with what a
/// provider reads in the place of each image and document of which the data was. With it goes whether one gave way.
pub(super) fn mended(text: Vec<u8>) -> (Vec<u8>, bool) {
    let has_one = std::str::from_utf8(&text)
        .is_ok_and(|text| text.contains(ADDRESS) || KINDS.iter().any(|mark| text.contains(mark)));
    let edits = if has_one { edits(&text) } else { Vec::new() };
    if edits.is_empty() {
        return (text, false);
    }
    let mut mended = Vec::with_capacity(text.len());
    let mut copied = 0;
    for (at, put) in edits {
        mended.extend(&text[copied..at.start]);
        mended.extend(put.as_bytes());
        copied = at.end;
    }
    mended.extend(&text[copied..]);
    (mended, true)
}

/// What is put into `text`, each at its place, in the order of the text.
fn edits(text: &[u8]) -> Vec<(Range<usize>, String)> {
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut open: Vec<Open<'_>> = Vec::new();
    // How many more are open within the last of them.
    let mut deeper = 0_usize;
    let mut name = None;
    let mut read = 0;
    let all = tokens(text).unwrap_or_default();
    let places = all.iter().map(|token| (whole(text, token), Some(token)));
    let end = text.len()..text.len();
    for (at, token) in places.chain([(end, None)]) {
        for (mark, sign) in (read..).zip(&text[read..at.start]) {
            match sign {
                b'{' | b'[' if open.len() == DEEP => {
                    deeper += 1;
                    name = None;
                }
                b'}' | b']' if deeper > 0 => deeper -= 1,
                b'{' | b'[' => open.push(Open {
                    at: mark,
                    name: name.take(),
                    ..Open::default()
                }),
                b'}' | b']' => {
                    let Some(closed) = open.pop() else { continue };
                    if let Some((at, put)) = put(&closed, mark + 1) {
                        // What was put within it goes with it. That stands last, since the edits are in the order
                        // of the text.
                        while edits.last().is_some_and(|(last, _)| last.start >= at.start) {
                            #[cfg(test)]
                            super::steps::count(1);
                            edits.pop();
                        }
                        edits.push((at, put));
                    } else if let Some(above) = open.last_mut()
                        && let Some(data) = closed.data()
                    {
                        above.within = Some(data);
                    }
                }
                _ => {}
            }
        }
        read = at.end;
        let Some(token) = token else { break };
        let is = &text[token.at.clone()];
        if token.scalar {
            name = None;
            continue;
        }
        if text[at.end..].trim_ascii_start().first() == Some(&b':') {
            name = Some(is);
            continue;
        }
        let name = name.take();
        let is_data = matches!(name, Some(b"data" | b"base64"));
        if !is_data
            && let Some(data) = is.strip_prefix(b"data:image/").and_then(of_an_address)
            && is_written_over(data)
        {
            edits.push((at, format!("\"{WORDS}\"")));
            continue;
        }
        let Some(object) = open.last_mut().filter(|_| deeper == 0) else {
            continue;
        };
        match name {
            Some(b"type") if is.contains(&b'/') => object.media = Some(is),
            Some(b"type") => object.kind = Some(is),
            Some(b"media_type" | b"mimeType") => object.media = Some(is),
            _ if is_data && is_broken(is) => object.broken = Some(at),
            _ => {}
        }
    }
    edits
}

/// The data of an address behind its type, which holds no comma.
fn of_an_address(rest: &[u8]) -> Option<&[u8]> {
    let comma = rest.iter().position(|sign| *sign == b',')?;
    let data = &rest[comma + 1..];
    rest[..comma].ends_with(b";base64").then_some(data)
}

/// Whether `data` is that of an address in which words or a handle stand, and nothing else that is no base64: another
/// text can begin as an address does. Each of the words stands between brackets.
fn is_written_over(data: &[u8]) -> bool {
    let is_left_whole = |part: &[u8]| part.is_empty() || !is_broken(part);
    let mut left = data;
    while let Some(opens) = left.iter().position(|sign| *sign == b'[') {
        let Some(closes) = left[opens..].iter().position(|sign| *sign == b']') else {
            return false;
        };
        if !is_left_whole(&left[..opens]) {
            return false;
        }
        left = &left[opens + closes + 1..];
    }
    data.is_empty() || left.len() < data.len() && is_left_whole(left)
}

/// Whether `data` cannot be data in base64: words and a handle hold a sign that is none of it. It may be broken into
/// lines.
fn is_broken(data: &[u8]) -> bool {
    let is_of_base64 = |sign: &u8| sign.is_ascii_alphanumeric() || b"+/=-_\\".contains(sign);
    data.is_empty() || !data.iter().all(is_of_base64)
}

/// What is put in the place of `closed`, an object that ends at `end`, or of its data: nothing where it is no block of
/// [`KINDS`], and where its data stands.
fn put(closed: &Open<'_>, end: usize) -> Option<(Range<usize>, String)> {
    let kind = std::str::from_utf8(closed.kind?).ok()?;
    if !KINDS.iter().any(|mark| mark.trim_matches('"') == kind) {
        return None;
    }
    let data = closed.within.clone().or_else(|| closed.data())?;
    let point = POINTS
        .iter()
        .find(|(media, _)| kind == "image" && data.media == Some(media.as_bytes()));
    if let Some((_, point)) = point {
        return Some((data.at, format!("\"{point}\"")));
    }
    let text = if data.is_of_a_file {
        format!(
            r#"{{"type":"text","file":{{"filePath":"","content":"{WORDS}","numLines":1,"startLine":1,"totalLines":1}}}}"#
        )
    } else {
        format!(r#"{{"type":"text","text":"{WORDS}"}}"#)
    };
    Some((closed.at..end, text))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// What goes on in the place of `result`.
    fn of(result: &Value) -> Value {
        let came = result.to_string();
        let (mended, gave_way) = mended(came.clone().into_bytes());
        assert_eq!(gave_way, mended != came.as_bytes(), "{came}");
        serde_json::from_slice(&mended).expect("JSON")
    }

    const DATA: &str = "iVBORw0KGgo+/AA==";
    const HANDLE: &str = "iVBORw0KGgo[vault:shop/db]AA==";
    const NOBODY: &str = "[withheld: it was not searched for secrets in time]";

    fn point(media: &str) -> &'static str {
        let mut points = POINTS.iter().filter(|(of, _)| *of == media);
        points.next().expect("a point").1
    }

    /// A sum of the bytes of `text` and of their places.
    fn sum(text: &str) -> u64 {
        let sum = |sum: u64, sign: u8| (sum * 31 + u64::from(sign)) % 4_294_967_291;
        text.bytes().fold(0, sum)
    }

    /// The three forms in which a harness has an image: that of its own tool that reads, that of the provider, and
    /// that of a connector.
    #[test]
    fn an_image_that_was_written_over_gives_way_to_a_point_of_its_type() {
        let forms: [fn(&str, &str) -> Value; 4] = [
            |media, data| json!({ "type": "image", "file": { "base64": data, "type": media, "originalSize": 7 } }),
            |media, data| json!([{ "type": "text", "text": "a [b]" }, { "type": "image", "source": { "type": "base64", "media_type": media, "data": data } }]),
            |media, data| json!({ "content": [{ "type": "image", "data": data, "mimeType": media }], "n": [1, 2] }),
            // The kind behind the data.
            |media, data| json!([[{ "source": { "data": data, "media_type": media, "type": "base64" }, "type": "image" }], {}]),
        ];
        for form in forms {
            for (media, point) in POINTS {
                assert_eq!(of(&form(media, DATA)), form(media, DATA));
                let in_lines = "iVBO\r\nRw0K\n";
                assert_eq!(of(&form(media, in_lines)), form(media, in_lines));
                let address = format!("data:{media};base64,{HANDLE}");
                for data in [HANDLE, NOBODY, "", &address] {
                    assert_eq!(of(&form(media, data)), form(media, point), "{data}");
                }
            }
        }
    }

    /// Of a type without a point, and of a document, a text goes on in the form of its place.
    #[test]
    fn what_has_no_point_gives_way_to_a_text() {
        let block = json!({ "type": "text", "text": WORDS });
        let file = json!({ "type": "text", "file": {
            "filePath": "", "content": WORDS, "numLines": 1, "startLine": 1, "totalLines": 1,
        } });
        let source = |media: &str, data: &str| json!({ "type": "base64", "media_type": media, "data": data });
        for (result, gone) in [
            (
                json!({ "type": "image", "source": source("image/heic", HANDLE) }),
                &block,
            ),
            (
                json!({ "type": "document", "source": source("application/pdf", NOBODY) }),
                &block,
            ),
            (
                json!({ "type": "document", "source": source("image/png", NOBODY) }),
                &block,
            ),
            // What is put within the block goes with it.
            (
                json!({
                    "type": "document",
                    "context": format!("data:image/png;base64,{HANDLE}"),
                    "source": source("application/pdf", HANDLE),
                    "title": format!("data:image/png;base64,{HANDLE}"),
                }),
                &block,
            ),
            (json!({ "type": "image", "data": HANDLE }), &block),
            (
                json!({ "type": "pdf", "file": { "filePath": "a.pdf", "base64": HANDLE } }),
                &file,
            ),
            (
                json!({ "type": "image", "file": { "base64": HANDLE, "type": NOBODY } }),
                &file,
            ),
        ] {
            assert_eq!(of(&result), *gone, "{result}");
            assert_eq!(of(&json!([result, 1, result])), json!([gone, 1, gone]));
        }
        let stands = json!({ "type": "document", "source": source("application/pdf", DATA) });
        assert_eq!(of(&stands), stands);
    }

    /// What a command prints as an image is one string.
    #[test]
    fn an_address_whose_data_was_written_over_gives_way_to_words() {
        let printed = |out: &str| json!({ "stdout": out, "isImage": true });
        let address = |data: &str| format!("data:image/png;base64,{data}");
        assert_eq!(of(&printed(&address(DATA))), printed(&address(DATA)));
        assert_eq!(of(&printed(&address(HANDLE))), printed(WORDS));
        for broken in ["", "[masked]AA==", "iVBO[a b]AA[c]"] {
            assert_eq!(of(&printed(&address(broken))), printed(WORDS));
        }
        for other in [
            "data: [a]",
            "data:text/plain,[a]",
            "data:text/plain;base64,[a]",
            "a data:image/png;base64,[a]",
            // Nothing was written over in these, and the last two are other texts that begin as an address does.
            "data:image/png;base64,iVBORw0KGgo= 2x",
            "data:image/png;base64,iVBORw0KGgo%2B",
            "data:image/png;base64,iVBO, and [a] page",
            "data:image/png, and its data;base64,[a]",
            "data:image/png;base64,iVBO[a",
        ] {
            assert_eq!(of(&printed(other)), printed(other));
        }
    }

    /// Data that no provider reads as an image stays as it is, whatever stands beside it.
    #[test]
    fn what_is_no_image_stays_as_it_is() {
        for result in [
            json!({ "type": "text", "data": HANDLE, "media_type": "image/png" }),
            json!({ "data": HANDLE, "of": { "type": "image" } }),
            json!([{ "type": "image" }, { "data": HANDLE }]),
            json!({ "type": "image", "rows": [{ "data": DATA }], "text": HANDLE }),
            json!({ "type": "image", "a": { "b": { "data": HANDLE } } }),
            json!({ "kind": "image", "data": HANDLE }),
            json!({ "type": 1, "image": "image", "data": HANDLE }),
            // A text stays one, whatever stands in it.
            json!({ "type": "document", "source": { "type": "text", "media_type": "text/plain", "data": "a page [a]" } }),
            json!({ "type": "document", "source": { "data": HANDLE, "type": "text" } }),
            json!("image"),
        ] {
            assert_eq!(of(&result), result);
        }
        for text in [
            "\"image\" [",
            "{\"type\":\"image\",\"data\":\"[\"",
            "}]\"image\"",
        ] {
            assert_eq!(mended(text.into()), (text.as_bytes().to_vec(), false));
        }
        assert_eq!(point("image/png").len() % 4, 0);
    }

    /// A result can be nested as deep as it is long, and the thread of the search has a small stack. What lies deeper
    /// than [`DEEP`] is no block that a provider reads, and one behind it is.
    #[test]
    fn a_result_that_is_nested_to_its_end_is_read() {
        let image = |data: &str| json!({ "type": "image", "data": data, "mimeType": "image/png" });
        let (gone, stands) = (image(point("image/png")), image(HANDLE));
        for (opens, closes) in [
            ("{\"data\":\"\",\"a\":", "}"),
            ("[", "]"),
            ("{\"a\":", "}"),
            ("{\"data\":\"\",\"type\":\"image\",\"file\":", "}"),
        ] {
            let nested = |deep: usize| {
                let (opens, closes) = (opens.repeat(deep), closes.repeat(deep));
                format!("[{opens}{stands}{closes},{stands}]")
            };
            for (text, is_read) in [
                (nested((1 << 20) / opens.len()), false),
                (nested(DEEP - 2), true),
                (nested(DEEP - 1), false),
            ] {
                let reads = move || mended(text.into_bytes());
                let thread = std::thread::Builder::new().stack_size(256 << 10);
                let (text, gave_way) = thread.spawn(reads).expect("a thread").join().expect("read");
                let text = String::from_utf8(text).expect("a text");
                assert!(gave_way && text.ends_with(&format!("{gone}]")), "{opens}");
                // Where the objects around it say that they are images, the first of them gives way with all in it.
                let is_read = is_read && !opens.contains("image");
                let read = text.matches(&gone.to_string()).count();
                assert_eq!(read, 1 + usize::from(is_read), "{opens}");
            }
        }
    }

    /// An object that is too deep to be kept takes its name with it, so that no text behind it bears that name.
    #[test]
    fn a_name_before_what_is_not_kept_is_not_that_of_the_text_behind() {
        for deep in 0..=DEEP {
            let (opens, closes) = ("[".repeat(deep), "]".repeat(deep));
            for named in [json!({ "data": {} }), json!({ "data": [] })] {
                let image = json!({ "type": "image", "of": [named, format!("a {HANDLE} b")] });
                let text = format!("{opens}{image}{closes}").into_bytes();
                assert_eq!(mended(text.clone()), (text, false), "{deep}");
            }
        }
    }

    /// The work grows with the length of a result and not with the square of its images.
    #[test]
    fn many_images_in_one_result_take_few_steps() {
        let many = 20_000;
        for block in [
            json!({ "type": "image", "data": "" }),
            json!({ "type": "image", "data": "", "mimeType": "image/png" }),
            json!({ "type": "document", "title": "data:image/png;base64,", "data": "" }),
        ] {
            let text = Value::from(vec![block; many]).to_string();
            let read = || mended(text.into_bytes());
            let (_, gave_way) = super::super::steps::within(2 * many, read);
            assert!(gave_way);
        }
    }

    /// Each point is an image of its type, by the bytes with which one begins and ends and by its length. Whether it
    /// decodes was tried once with another program, and no test does it: what stands here is what was tried.
    #[test]
    fn each_point_is_data_of_its_type() {
        for (media, begins, ends, length) in [
            (
                "image/gif",
                "R0lGODlhAQABA",
                "AUwAOw==",
                (48, 2_251_553_355),
            ),
            ("image/jpeg", "/9j/", "AL+AD//Z", (272, 3_495_858_837)),
            (
                "image/png",
                "iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB",
                "AAAABJRU5ErkJggg==",
                (92, 1_943_986_954),
            ),
            ("image/webp", "UklGR", "ERGIiP4HAA==", (48, 1_103_933_587)),
        ] {
            let point = point(media);
            assert!(
                point.starts_with(begins) && point.ends_with(ends),
                "{media}"
            );
            assert!(!is_broken(point.as_bytes()), "{media}");
            assert_eq!((point.len(), sum(point)), length, "{media}");
        }
    }
}
