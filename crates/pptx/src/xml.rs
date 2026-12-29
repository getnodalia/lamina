//! A small, bounded XML DOM over Foundation events for reading parts, plus an escaping string builder for
//! writing them.
//!
//! Reading is lenient about namespaces: elements and attributes are matched by local name, which is
//! how real-world files are best understood (prefixes are conventional and stable in practice).

use std::fmt::Write as _;

use nodalia_xml::{Event, Limits, Options, to_utf8};

use crate::PptxError;

/// Maximum element nesting accepted when parsing.
pub const MAX_DEPTH: usize = 256;
/// Maximum number of elements in one part.
pub const MAX_NODES: usize = 4_000_000;
/// A compatibility branch can declare thousands of namespaces on a single element.
/// Keep a per-tag bound in addition to Foundation's part-wide attribute limit.
const MAX_PART_ATTRS_PER_TAG: usize = 4096;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct El {
    /// Qualified name as written (`p:sp`).
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    El(El),
    Text(String),
}

fn local_of(name: &str) -> &str {
    name.rsplit_once(':').map(|(_, l)| l).unwrap_or(name)
}

impl El {
    pub fn local(&self) -> &str {
        local_of(&self.name)
    }
    pub fn prefix(&self) -> &str {
        self.name.split_once(':').map(|(p, _)| p).unwrap_or("")
    }
    pub fn is(&self, local: &str) -> bool {
        self.local() == local
    }
    /// Attribute by local name (`id` matches `id`; `r:id` matches `id` only when no plain `id`
    /// exists). Pass a qualified name (`r:id`) to require that prefix's local name with any prefix.
    pub fn attr(&self, name: &str) -> Option<&str> {
        if let Some((_, l)) = name.split_once(':') {
            return self.attrs.iter().find(|(k, _)| k.contains(':') && !k.starts_with("xmlns") && local_of(k) == l).map(|(_, v)| v.as_str());
        }
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .or_else(|| self.attrs.iter().find(|(k, _)| !k.starts_with("xmlns") && local_of(k) == name))
            .map(|(_, v)| v.as_str())
    }
    pub fn has_attr(&self, name: &str) -> bool {
        self.attr(name).is_some()
    }
    pub fn set_attr(&mut self, name: &str, value: &str) {
        if let Some(a) = self.attrs.iter_mut().find(|(k, _)| k == name) {
            a.1 = value.to_string();
        } else {
            self.attrs.push((name.to_string(), value.to_string()));
        }
    }
    pub fn i64(&self, name: &str) -> Option<i64> {
        let v = self.attr(name)?.trim();
        v.parse::<i64>().ok().or_else(|| v.parse::<f64>().ok().filter(|f| f.is_finite()).map(|f| f.clamp(-9.0e18, 9.0e18) as i64))
    }
    pub fn i32(&self, name: &str) -> Option<i32> {
        self.i64(name).map(|v| v.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
    }
    pub fn u32(&self, name: &str) -> Option<u32> {
        self.i64(name).map(|v| v.clamp(0, u32::MAX as i64) as u32)
    }
    pub fn f64(&self, name: &str) -> Option<f64> {
        self.attr(name)?.trim().parse::<f64>().ok().filter(|f| f.is_finite())
    }
    pub fn bool(&self, name: &str) -> Option<bool> {
        match self.attr(name)?.trim() {
            "1" | "true" | "on" => Some(true),
            "0" | "false" | "off" => Some(false),
            _ => None,
        }
    }
    pub fn elements(&self) -> impl Iterator<Item = &El> {
        self.children.iter().filter_map(|n| match n {
            Node::El(e) => Some(e),
            Node::Text(_) => None,
        })
    }
    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut El> {
        self.children.iter_mut().filter_map(|n| match n {
            Node::El(e) => Some(e),
            Node::Text(_) => None,
        })
    }
    pub fn child(&self, local: &str) -> Option<&El> {
        self.elements().find(|e| e.is(local))
    }
    pub fn children_named<'a>(&'a self, local: &'a str) -> impl Iterator<Item = &'a El> + 'a {
        self.elements().filter(move |e| e.is(local))
    }
    /// Follow a chain of child local names.
    pub fn path(&self, names: &[&str]) -> Option<&El> {
        let mut cur = self;
        for n in names {
            cur = cur.child(n)?;
        }
        Some(cur)
    }
    /// First descendant (depth-first, bounded) with this local name.
    pub fn find(&self, local: &str) -> Option<&El> {
        fn rec<'a>(e: &'a El, local: &str, depth: usize) -> Option<&'a El> {
            if depth > MAX_DEPTH {
                return None;
            }
            for c in e.elements() {
                if c.is(local) {
                    return Some(c);
                }
                if let Some(f) = rec(c, local, depth + 1) {
                    return Some(f);
                }
            }
            None
        }
        rec(self, local, 0)
    }
    /// All descendants with this local name (bounded depth).
    pub fn find_all<'a>(&'a self, local: &str, out: &mut Vec<&'a El>) {
        fn rec<'a>(e: &'a El, local: &str, depth: usize, out: &mut Vec<&'a El>) {
            if depth > MAX_DEPTH {
                return;
            }
            for c in e.elements() {
                if c.is(local) {
                    out.push(c);
                }
                rec(c, local, depth + 1, out);
            }
        }
        rec(self, local, 0, out)
    }
    /// Concatenated text content of this element and its descendants.
    pub fn text(&self) -> String {
        let mut s = String::new();
        fn rec(e: &El, s: &mut String, depth: usize) {
            if depth > MAX_DEPTH {
                return;
            }
            for c in &e.children {
                match c {
                    Node::Text(t) => s.push_str(t),
                    Node::El(e) => rec(e, s, depth + 1),
                }
            }
        }
        rec(self, &mut s, 0);
        s
    }
    /// Value of `<x val="…"/>` child.
    pub fn child_val(&self, local: &str) -> Option<&str> {
        self.child(local).and_then(|c| c.attr("val"))
    }
    /// Serialize to a string (no XML declaration).
    pub fn to_xml(&self) -> String {
        let mut s = String::new();
        write_el(self, &mut s, 0);
        s
    }
}

fn write_el(e: &El, s: &mut String, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    s.push('<');
    s.push_str(&e.name);
    for (k, v) in &e.attrs {
        let _ = write!(s, " {}=\"{}\"", k, esc_attr(v));
    }
    if e.children.is_empty() {
        s.push_str("/>");
        return;
    }
    s.push('>');
    for c in &e.children {
        match c {
            Node::Text(t) => s.push_str(&esc(t)),
            Node::El(c) => write_el(c, s, depth + 1),
        }
    }
    s.push_str("</");
    s.push_str(&e.name);
    s.push('>');
}

/// A parsed document: its root element and the namespace declarations on the root.
#[derive(Clone, Debug, Default)]
pub struct Doc {
    pub root: El,
}

impl Doc {
    /// Namespace declarations (`xmlns:x`, `xmlns`) on the root element.
    pub fn ns_decls(&self) -> Vec<(String, String)> {
        self.root.attrs.iter().filter(|(k, _)| k == "xmlns" || k.starts_with("xmlns:")).cloned().collect()
    }
}

/// Parse XML bytes into a DOM. Bounded depth and node count; entity references are resolved.
pub fn parse(bytes: &[u8]) -> Result<Doc, PptxError> {
    parse_part(bytes, Limits { max_depth: MAX_DEPTH, max_elements: MAX_NODES, max_attrs: MAX_PART_ATTRS_PER_TAG, ..Limits::DEFAULT })
}

fn parse_part(bytes: &[u8], limits: Limits) -> Result<Doc, PptxError> {
    // Events enforce depth and attribute limits. Check source size before conversion
    // and count elements here so text fragments do not consume the element budget.
    if bytes.len() > limits.max_input {
        return Err(PptxError::Xml("document too large".into()));
    }
    let utf8 = to_utf8(bytes);
    let mut reader = Options::default().with_limits(limits).events(&utf8);
    let mut stack: Vec<El> = Vec::new();
    let mut remaining = limits.max_elements;
    loop {
        match reader.next().map_err(|e| PptxError::Xml(e.to_string()))? {
            Some(Event::Start { name, attrs }) => {
                remaining = remaining.checked_sub(1).ok_or_else(|| PptxError::Xml("document too large".into()))?;
                stack.push(El { name, attrs, children: Vec::new() });
            }
            Some(Event::Text(text) | Event::CData(text)) => {
                if let Some(parent) = stack.last_mut() {
                    push_text(parent, text);
                }
            }
            Some(Event::End { .. }) => {
                if let Some(el) = stack.pop() {
                    match stack.last_mut() {
                        Some(parent) => parent.children.push(Node::El(el)),
                        None => return Ok(Doc { root: el }),
                    }
                }
            }
            Some(Event::Comment(_) | Event::Pi { .. }) => {}
            None => break,
        }
    }
    // Preserve partial slides when the part ends before all elements close.
    let mut root = stack.pop().ok_or_else(|| PptxError::Xml("no root element".into()))?;
    while let Some(mut parent) = stack.pop() {
        parent.children.push(Node::El(root));
        root = parent;
    }
    Ok(Doc { root })
}

fn push_text(p: &mut El, text: String) {
    if text.is_empty() {
        return;
    }
    if let Some(Node::Text(t)) = p.children.last_mut() {
        t.push_str(&text);
    } else {
        p.children.push(Node::Text(text));
    }
}

// Preserve the public writer helpers while sharing the XML 1.0 escaping rules.
pub use nodalia_xml::{esc, esc_attr};

/// A string builder for XML parts.
#[derive(Default)]
pub struct W {
    pub s: String,
}

/// Attribute list builder.
#[derive(Default)]
pub struct A {
    pub v: Vec<(&'static str, String)>,
}

impl A {
    pub fn new() -> Self {
        A { v: vec![] }
    }
    pub fn a(mut self, k: &'static str, v: impl ToString) -> Self {
        self.v.push((k, v.to_string()));
        self
    }
    pub fn o<T: ToString>(mut self, k: &'static str, v: Option<T>) -> Self {
        if let Some(v) = v {
            self.v.push((k, v.to_string()));
        }
        self
    }
    /// Boolean attribute written as `1`/`0` when `Some`.
    pub fn b(mut self, k: &'static str, v: Option<bool>) -> Self {
        if let Some(v) = v {
            self.v.push((k, if v { "1" } else { "0" }.to_string()));
        }
        self
    }
    /// Boolean attribute written only when true.
    pub fn t(mut self, k: &'static str, v: bool) -> Self {
        if v {
            self.v.push((k, "1".to_string()));
        }
        self
    }
}

impl W {
    pub fn new() -> Self {
        W { s: String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n") }
    }
    pub fn frag() -> Self {
        W { s: String::new() }
    }
    fn attrs(&mut self, a: &A) {
        for (k, v) in &a.v {
            let _ = write!(self.s, " {}=\"{}\"", k, esc_attr(v));
        }
    }
    pub fn open(&mut self, name: &str, a: A) {
        self.s.push('<');
        self.s.push_str(name);
        self.attrs(&a);
        self.s.push('>');
    }
    pub fn open0(&mut self, name: &str) {
        self.s.push('<');
        self.s.push_str(name);
        self.s.push('>');
    }
    pub fn close(&mut self, name: &str) {
        self.s.push_str("</");
        self.s.push_str(name);
        self.s.push('>');
    }
    pub fn empty(&mut self, name: &str, a: A) {
        self.s.push('<');
        self.s.push_str(name);
        self.attrs(&a);
        self.s.push_str("/>");
    }
    pub fn empty0(&mut self, name: &str) {
        self.s.push('<');
        self.s.push_str(name);
        self.s.push_str("/>");
    }
    /// `<name val="v"/>`
    pub fn val(&mut self, name: &str, v: impl ToString) {
        self.empty(name, A::new().a("val", v));
    }
    pub fn text(&mut self, t: &str) {
        self.s.push_str(&esc(t));
    }
    /// `<name>text</name>`
    pub fn elt(&mut self, name: &str, t: &str) {
        self.open0(name);
        self.text(t);
        self.close(name);
    }
    pub fn raw(&mut self, xml: &str) {
        self.s.push_str(xml);
    }
    pub fn finish(self) -> Vec<u8> {
        self.s.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_cr_lf_and_lone_cr_read_as_lf_but_char_ref_stays() {
        let d = parse(b"<a:p><a:t>one\r\ntwo\rthree&#13;four</a:t><a:t><![CDATA[x\r\ny]]></a:t></a:p>").expect("parse");
        let t: Vec<String> = d.root.children_named("t").map(|t| t.text()).collect();
        assert_eq!(t, vec!["one\ntwo\nthree\rfour".to_string(), "x\ny".to_string()]);
    }

    #[test]
    fn cr_in_text_survives_write_read() {
        assert_eq!(esc("a\rb"), "a&#13;b");
        let mut w = W::default();
        w.elt("a:t", "one\rtwo\r\nthree");
        let d = parse(w.s.as_bytes()).expect("parse");
        assert_eq!(d.root.text(), "one\rtwo\r\nthree");
    }

    #[test]
    fn parse_basic_and_entities() {
        let d = parse(b"<?xml version=\"1.0\"?><a:p xmlns:a=\"x\"><a:r><a:t>A &amp; B &#x41; &lt;</a:t></a:r><a:x r:id=\"rId1\" id=\"5\"/></a:p>")
            .unwrap();
        assert_eq!(d.root.local(), "p");
        assert_eq!(d.root.find("t").map(|t| t.text()), Some("A & B A <".to_string()));
        let x = d.root.child("x").unwrap();
        assert_eq!(x.attr("id"), Some("5"));
        assert_eq!(x.attr("r:id"), Some("rId1"));
        assert_eq!(d.ns_decls().len(), 1);
    }

    #[test]
    fn truncated_and_garbage() {
        assert!(parse(b"<a><b><c>text").is_ok());
        assert!(parse(b"").is_err());
        let deep = "<a>".repeat(MAX_DEPTH + 10);
        assert!(parse(deep.as_bytes()).is_err());
    }

    #[test]
    fn utf16_parts_preserve_namespaces_whitespace_and_character_references() {
        let xml = "<?xml version='1.0' encoding='UTF-16'?><p:s xmlns:p='urn:s'><a:t xml:space='preserve'>  ñ😀&#13;<![CDATA[&]]>\r\n</a:t></p:s>";
        for little in [true, false] {
            let bytes: Vec<_> = xml.encode_utf16().flat_map(|u| if little { u.to_le_bytes() } else { u.to_be_bytes() }).collect();
            let bom = if little { [0xff, 0xfe] } else { [0xfe, 0xff] };
            let marked = [bom.as_slice(), &bytes].concat();
            for part in [&bytes, &marked] {
                let d = parse(part).unwrap();
                assert_eq!(d.ns_decls(), [("xmlns:p".into(), "urn:s".into())]);
                let t = d.root.child("t").unwrap();
                assert_eq!(t.attr("xml:space"), Some("preserve"));
                assert_eq!(t.children, [Node::Text("  ñ😀\r&\n".into())]);
            }
        }
    }

    #[test]
    fn part_limits_cover_empty_elements_and_truncated_content() {
        let limits = Limits { max_input: 64, max_depth: 2, max_elements: 2, max_attrs: 1, ..Limits::DEFAULT };
        let input = b"<s><t>before<![CDATA[+]]><!--skip--><?p i?>after";
        let d = parse_part(input, limits).unwrap();
        assert_eq!(d.root.child("t").unwrap().children, [Node::Text("before+after".into())]);
        assert!(parse_part(b"<s><t/></s>", limits).is_ok());
        assert!(parse_part(b"<s><t/><t/></s>", limits).is_err());
        assert!(parse_part(b"<s><t><br/></t></s>", Limits { max_elements: 3, ..limits }).is_err());
        assert!(parse_part(b"<s a='1' b='2'/>", limits).is_err());
        assert!(parse_part(b"<s/>", Limits { max_input: 3, ..limits }).is_err());
        assert_eq!(parse(b"<s/> <other/>").unwrap().root.name, "s");
    }

    #[test]
    fn compatibility_branch_accepts_many_namespace_declarations_but_stays_bounded() {
        let decls: String = (0..MAX_PART_ATTRS_PER_TAG).map(|i| format!(" xmlns:p{i}='urn:{i}'")).collect();
        let d = parse(format!("<mc:Fallback{decls}/>").as_bytes()).unwrap();
        assert_eq!(d.root.attrs.len(), MAX_PART_ATTRS_PER_TAG);
        assert!(parse(format!("<mc:Fallback{decls} xmlns='urn:d'/>").as_bytes()).is_err());
    }

    #[test]
    fn escape_drops_control_chars() {
        assert_eq!(esc("a\u{b}b<\u{0}"), "ab&lt;");
        assert_eq!(esc_attr("\"x\"\n"), "&quot;x&quot;&#10;");
    }

    #[test]
    fn shared_escaping_preserves_xml_wire_bytes() {
        let text = "&<>\"'\t\n\r\0\u{b}\u{fffe}\u{ffff}é😀&#13;";
        assert_eq!(esc(text), "&amp;&lt;&gt;\"'\t\n&#13;é😀&amp;#13;");
        assert_eq!(esc_attr(text), "&amp;&lt;&gt;&quot;'&#9;&#10;&#13;é😀&amp;#13;");
        assert_eq!(esc(""), "");
        assert_eq!(esc_attr(""), "");
        for code in 0..32 {
            let c = char::from_u32(code).unwrap();
            let text = c.to_string();
            match c {
                '\t' => {
                    assert_eq!(esc(&text), "\t");
                    assert_eq!(esc_attr(&text), "&#9;");
                }
                '\n' => {
                    assert_eq!(esc(&text), "\n");
                    assert_eq!(esc_attr(&text), "&#10;");
                }
                '\r' => {
                    assert_eq!(esc(&text), "&#13;");
                    assert_eq!(esc_attr(&text), "&#13;");
                }
                _ => {
                    assert_eq!(esc(&text), "");
                    assert_eq!(esc_attr(&text), "");
                }
            }
        }
    }

    #[test]
    fn roundtrip_serialize() {
        let d = parse(b"<p:sp a=\"1\"><p:t>x &amp; y</p:t><e/></p:sp>").unwrap();
        assert_eq!(d.root.to_xml(), "<p:sp a=\"1\"><p:t>x &amp; y</p:t><e/></p:sp>");
    }
}
