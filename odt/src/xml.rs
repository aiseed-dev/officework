//! A small tree of an XML part. The parts of an odt are small, and the
//! style chain and the body both want to look around in them, so the tree is
//! read whole. Names keep the prefix as written (`text:p`): LibreOffice and
//! Word write the standard ones.

use quick_xml::events::Event;
use quick_xml::Reader;

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub kids: Vec<Kid>,
}

#[derive(Debug, Clone)]
pub enum Kid {
    Node(Node),
    Text(String),
}

impl Node {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    /// The child elements
    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.kids.iter().filter_map(|k| match k {
            Kid::Node(n) => Some(n),
            Kid::Text(_) => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Node> {
        self.nodes().find(|n| n.name == name)
    }

    /// The element written out as XML text (names as they were read)
    pub fn to_xml(&self) -> String {
        let mut s = String::new();
        self.write_xml(&mut s);
        s
    }

    fn write_xml(&self, s: &mut String) {
        s.push('<');
        s.push_str(&self.name);
        for (k, v) in &self.attrs {
            s.push(' ');
            s.push_str(k);
            s.push_str("=\"");
            escape(v, s, true);
            s.push('"');
        }
        if self.kids.is_empty() {
            s.push_str("/>");
            return;
        }
        s.push('>');
        for k in &self.kids {
            match k {
                Kid::Node(n) => n.write_xml(s),
                Kid::Text(t) => escape(t, s, false),
            }
        }
        s.push_str("</");
        s.push_str(&self.name);
        s.push('>');
    }
}

fn escape(t: &str, s: &mut String, attr: bool) {
    for c in t.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' if attr => s.push_str("&quot;"),
            _ => s.push(c),
        }
    }
}

/// Parse a part; a part that does not parse gives what was read up to the
/// error, since a damaged odt is better shown in part than not at all
pub fn parse(xml: &str) -> Node {
    let mut r = Reader::from_str(xml);
    let mut stack: Vec<Node> = vec![Node { name: "#root".into(), ..Default::default() }];
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => stack.push(open(&e)),
            Ok(Event::Empty(e)) => {
                let n = open(&e);
                if let Some(top) = stack.last_mut() {
                    top.kids.push(Kid::Node(n));
                }
            }
            Ok(Event::End(_)) => {
                if stack.len() > 1 {
                    let n = stack.pop().expect("stack");
                    if let Some(top) = stack.last_mut() {
                        top.kids.push(Kid::Node(n));
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if let (Ok(s), Some(top)) = (t.unescape(), stack.last_mut()) {
                    top.kids.push(Kid::Text(s.into_owned()));
                }
            }
            Ok(Event::CData(t)) => {
                if let Some(top) = stack.last_mut() {
                    top.kids.push(Kid::Text(String::from_utf8_lossy(&t).into_owned()));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    while stack.len() > 1 {
        let n = stack.pop().expect("stack");
        if let Some(top) = stack.last_mut() {
            top.kids.push(Kid::Node(n));
        }
    }
    stack.pop().unwrap_or_default()
}

fn open(e: &quick_xml::events::BytesStart<'_>) -> Node {
    let attrs = e
        .attributes()
        .flatten()
        .filter_map(|a| {
            let v = a.unescape_value().ok()?.into_owned();
            Some((String::from_utf8_lossy(a.key.as_ref()).into_owned(), v))
        })
        .collect();
    Node { name: String::from_utf8_lossy(e.name().as_ref()).into_owned(), attrs, kids: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_read_into_a_tree() {
        let t = parse(r#"<a x="1"><b>hi &amp; bye</b><c/></a>"#);
        let a = t.child("a").expect("a");
        assert_eq!(a.attr("x"), Some("1"));
        let b = a.child("b").expect("b");
        assert!(matches!(&b.kids[0], Kid::Text(s) if s == "hi & bye"));
        assert!(a.child("c").is_some());
    }

    #[test]
    fn a_node_is_written_out_again() {
        let t = parse(r#"<a x="1&quot;&amp;"><b>hi &amp; bye &lt;</b><c/></a>"#);
        let a = t.child("a").expect("a");
        assert_eq!(a.to_xml(), r#"<a x="1&quot;&amp;"><b>hi &amp; bye &lt;</b><c/></a>"#);
    }

    #[test]
    fn a_broken_part_gives_what_was_read() {
        let t = parse("<a><b>x</b><c>");
        assert!(t.child("a").and_then(|a| a.child("b")).is_some());
    }
}
