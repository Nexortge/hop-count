//! Leest een Discogs-dump als stroom van records.
//!
//! Een dump is één groot XML-document met daarin miljoenen kleine records
//! (`<artist>`, `<master>`, `<release>`). Het document past niet in het
//! geheugen, één record wel: elk record wordt een kleine boom van
//! [`Element`]en die de aanroeper uitleest en dan weggooit.

use std::io::BufRead;

use anyhow::Context;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

/// Een XML-element van één record.
#[derive(Debug, Default)]
pub struct Element {
    pub name: String,
    attrs: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<Element>,
}

impl Element {
    /// De waarde van een attribuut.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Het eerste kind met deze naam.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|child| child.name == name)
    }

    /// Alle kinderen met deze naam.
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// De tekst van het eerste kind met deze naam, als die niet leeg is.
    pub fn child_text(&self, name: &str) -> Option<&str> {
        self.child(name)
            .map(|child| child.text.trim())
            .filter(|text| !text.is_empty())
    }

    /// De kinderen van het kind `list`, met naam `item`; leeg als `list` ontbreekt.
    pub fn list<'a>(&'a self, list: &str, item: &'a str) -> impl Iterator<Item = &'a Element> {
        self.child(list)
            .into_iter()
            .flat_map(move |list| list.children_named(item))
    }
}

/// Roept `on_record` aan voor elk element `record` direct onder de wortel.
/// Kinderen met een naam uit `skip` (zoals `videos` of `notes`) worden
/// overgeslagen zonder ze in het geheugen op te bouwen.
pub fn for_each_record(
    input: impl BufRead,
    record: &str,
    skip: &[&str],
    mut on_record: impl FnMut(Element) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let mut reader = Reader::from_reader(input);
    let mut buf = Vec::new();
    let mut skip_buf = Vec::new();
    // Open elementen binnen het huidige record; leeg buiten een record.
    let mut open: Vec<Element> = Vec::new();
    let mut depth = 0usize;

    loop {
        let event = reader
            .read_event_into(&mut buf)
            .with_context(|| format!("XML-fout rond byte {}", reader.buffer_position()))?;
        match event {
            Event::Start(start) => {
                depth += 1;
                let name = name_of(&start);
                let in_record = !open.is_empty() || (depth == 2 && name == record);
                if !in_record {
                    continue;
                }
                if !open.is_empty() && skip.contains(&name.as_str()) {
                    reader.read_to_end_into(start.name(), &mut skip_buf)?;
                    skip_buf.clear();
                    depth -= 1;
                    continue;
                }
                open.push(element_from(&start, name));
            }
            Event::Empty(start) => {
                if !open.is_empty() {
                    let name = name_of(&start);
                    let element = element_from(&start, name);
                    open.last_mut().unwrap().children.push(element);
                }
            }
            Event::End(_) => {
                depth -= 1;
                if let Some(element) = open.pop() {
                    match open.last_mut() {
                        Some(parent) => parent.children.push(element),
                        None => on_record(element)?,
                    }
                }
            }
            Event::Text(text) => {
                if let Some(element) = open.last_mut() {
                    match text.unescape() {
                        Ok(text) => element.text.push_str(&text),
                        Err(_) => element.text.push_str(&String::from_utf8_lossy(&text)),
                    }
                }
            }
            Event::CData(data) => {
                if let Some(element) = open.last_mut() {
                    element.text.push_str(&String::from_utf8_lossy(&data));
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(())
}

fn name_of(start: &BytesStart) -> String {
    String::from_utf8_lossy(start.name().as_ref()).into_owned()
}

fn element_from(start: &BytesStart, name: String) -> Element {
    let attrs = start
        .attributes()
        .flatten()
        .map(|attr| {
            let key = String::from_utf8_lossy(attr.key.as_ref()).into_owned();
            let value = attr
                .unescape_value()
                .map(|value| value.into_owned())
                .unwrap_or_else(|_| String::from_utf8_lossy(&attr.value).into_owned());
            (key, value)
        })
        .collect();
    Element {
        name,
        attrs,
        ..Element::default()
    }
}
