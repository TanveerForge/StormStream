use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Zero-copy HTML5 handle slab scoped to a single plugin invocation.
/// Parsed documents and matched element snapshots stay inside Rust memory;
/// only compact `u32` handle IDs cross the QuickJS <-> Rust boundary.
#[derive(Default)]
pub struct HtmlSlab {
    docs: Vec<Html>,
    nodes: Vec<ElementRecord>,
    pub parses: u64,
    pub selects: u64,
    pub extracts: u64,
}

#[derive(Debug, Clone)]
struct ElementRecord {
    text: String,
    href: Option<String>,
    src: Option<String>,
    attrs: BTreeMap<String, String>,
    data: BTreeMap<String, String>,
    html_fragment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attrs: Option<BTreeMap<String, String>>,
}

impl HtmlSlab {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.docs.clear();
        self.nodes.clear();
    }

    pub fn parse(&mut self, html: &str) -> u32 {
        let doc = Html::parse_document(html);
        let id = self.docs.len() as u32;
        self.docs.push(doc);
        self.parses += 1;
        id
    }

    pub fn select(&mut self, doc_handle: u32, css: &str) -> Result<Vec<u32>, String> {
        let doc = self
            .docs
            .get(doc_handle as usize)
            .ok_or_else(|| format!("Invalid HTML document handle {doc_handle}"))?;
        let selector = Selector::parse(css).map_err(|e| format!("Invalid CSS selector '{css}': {e:?}"))?;
        self.selects += 1;

        let mut handles = Vec::new();
        for el in doc.select(&selector) {
            let text = el
                .text()
                .collect::<Vec<_>>()
                .join("")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let mut attrs = BTreeMap::new();
            let mut data = BTreeMap::new();
            let mut href = None;
            let mut src = None;
            for (k, v) in el.value().attrs() {
                attrs.insert(k.to_string(), v.to_string());
                if k == "href" {
                    href = Some(v.to_string());
                } else if k == "src" {
                    src = Some(v.to_string());
                }
                if let Some(dk) = k.strip_prefix("data-") {
                    data.insert(dk.to_string(), v.to_string());
                }
            }
            let html_fragment = el.html();
            let id = self.nodes.len() as u32;
            self.nodes.push(ElementRecord {
                text,
                href,
                src,
                attrs,
                data,
                html_fragment,
            });
            handles.push(id);
        }
        Ok(handles)
    }

    pub fn select_one(&mut self, doc_handle: u32, css: &str) -> Result<Option<u32>, String> {
        Ok(self.select(doc_handle, css)?.into_iter().next())
    }

    pub fn extract(&mut self, handle: u32, fields: Option<&[String]>) -> Result<ExtractedInfo, String> {
        let rec = self
            .nodes
            .get(handle as usize)
            .ok_or_else(|| format!("Invalid HTML element handle {handle}"))?;
        self.extracts += 1;
        let include = |name: &str| -> bool {
            match fields {
                None => true,
                Some(list) => list.iter().any(|f| f == name),
            }
        };
        Ok(ExtractedInfo {
            text: include("text").then(|| rec.text.clone()),
            href: include("href").then(|| rec.href.clone()).flatten(),
            src: include("src").then(|| rec.src.clone()).flatten(),
            data: include("data").then(|| rec.data.clone()),
            attrs: fields
                .is_some_and(|l| l.iter().any(|f| f == "attrs"))
                .then(|| rec.attrs.clone()),
        })
    }

    pub fn extract_many(
        &mut self,
        handles: &[u32],
        fields: Option<&[String]>,
    ) -> Result<Vec<ExtractedInfo>, String> {
        let mut out = Vec::with_capacity(handles.len());
        for &h in handles {
            out.push(self.extract(h, fields)?);
        }
        Ok(out)
    }

    pub fn text(&self, handle: u32) -> Result<String, String> {
        self.nodes
            .get(handle as usize)
            .map(|r| r.text.clone())
            .ok_or_else(|| format!("Invalid HTML element handle {handle}"))
    }

    pub fn attr(&self, handle: u32, name: &str) -> Result<Option<String>, String> {
        self.nodes
            .get(handle as usize)
            .map(|r| r.attrs.get(name).cloned())
            .ok_or_else(|| format!("Invalid HTML element handle {handle}"))
    }

    pub fn outer_html(&self, handle: u32) -> Result<String, String> {
        self.nodes
            .get(handle as usize)
            .map(|r| r.html_fragment.clone())
            .ok_or_else(|| format!("Invalid HTML element handle {handle}"))
    }
}
