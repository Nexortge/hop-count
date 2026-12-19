//! Reads a Discogs dump as a stream of records.
//!
//! A dump is one big XML document containing millions of small records
//! (`<artist>`, `<master>`, `<release>`). The document doesn't fit in
//! memory, but a single record does: each record becomes a small tree of
//! [`Element`]s that the caller reads and then throws away.

use std::io::BufRead;

use anyhow::Context;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

/// An XML element of one record.
#[derive(Debug, Default)]
pub struct Element {
    pub name: String,
    attrs: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<Element>,
}

impl Element {
    /// The value of an attribute.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// The first child with this name.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|child| child.name == name)
    }

    /// All children with this name.
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// The text of the first child with this name, if it is not empty.
    pub fn child_text(&self, name: &str) -> Option<&str> {
        self.child(name)
            .map(|child| child.text.trim())
            .filter(|text| !text.is_empty())
    }

    /// The children named `item` of the child `list`; empty if `list` is missing.
    pub fn list<'a>(&'a self, list: &str, item: &'a str) -> impl Iterator<Item = &'a Element> {
        self.child(list)
            .into_iter()
            .flat_map(move |list| list.children_named(item))
    }
}

/// Calls `on_record` for each `record` element directly under the root.
/// Children with a name from `skip` (such as `videos` or `notes`) are
/// skipped without building them in memory.
pub fn for_each_record(
    input: impl BufRead,
    record: &str,
    skip: &[&str],
    mut on_record: impl FnMut(Element) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let mut reader = Reader::from_reader(input);
    let mut buf = Vec::new();
    let mut skip_buf = Vec::new();
    // Open elements within the current record; empty outside a record.
    let mut open: Vec<Element> = Vec::new();
    let mut depth = 0usize;

    loop {
        let event = reader
            .read_event_into(&mut buf)
            .with_context(|| format!("XML error around byte {}", reader.buffer_position()))?;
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
