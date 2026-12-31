//! An admission reader for OKF 0.3 concept documents. Frontmatter and body
//! stay in their original source spelling, including unknown nested fields.
use crate::{
    contract::{Freshness, RelativePath, TrustTier, valid_segment},
    lore::ReadError,
};
use chrono::{DateTime, NaiveDate, Utc};
use pulldown_cmark::{Event, Options, Parser, Tag};
use std::collections::BTreeSet;
use yaml_serde::{Mapping, Value};

const MAX_FRONTMATTER: usize = 64 * 1024;
const MAX_SOURCES: usize = 64;
const MAX_LINKS: usize = 128;
#[derive(Clone)]
pub(crate) struct Source {
    pub id: Option<String>,
    pub resource: String,
}
pub(crate) struct Document {
    pub frontmatter: String,
    pub body: String,
    pub kind: String,
    pub title: String,
    pub description: Option<String>,
    pub resource: Option<String>,
    pub tags: Vec<String>,
    pub sources: Vec<Source>,
    pub links: Vec<String>,
    pub status: String,
    pub replacement: Option<String>,
    pub trust: TrustTier,
    pub freshness: Freshness,
    pub warnings: Vec<String>,
}
impl Document {
    pub fn stable(&self) -> bool {
        self.status == "stable"
    }
}

fn key<'a>(map: &'a Mapping, name: &str) -> Option<&'a Value> {
    map.get(Value::String(name.to_owned()))
        .filter(|value| !absent(value))
}
fn absent(value: &Value) -> bool {
    value.is_null()
        || value.as_str().is_some_and(|text| text.trim().is_empty())
        || value.as_sequence().is_some_and(Vec::is_empty)
}
fn text(map: &Mapping, name: &str) -> Option<String> {
    key(map, name)?.as_str().map(str::to_owned)
}
fn timestamp(value: &Value) -> Option<DateTime<Utc>> {
    let text = value.as_str()?;
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|date| date.with_timezone(&Utc))
        .or_else(|| {
            if text.len() != 10 {
                return None;
            }
            NaiveDate::parse_from_str(text, "%Y-%m-%d")
                .ok()?
                .and_hms_opt(0, 0, 0)
                .map(|date| date.and_utc())
        })
}
fn items(value: &Value) -> Vec<&Value> {
    if let Some(items) = value.as_sequence() {
        items.iter().collect()
    } else {
        vec![value]
    }
}

/// Exact frontmatter delimiters, allowing the source's original CRLF spelling.
/// The raw YAML and the Markdown body can be shown without reserializing either.
fn split(source: &str) -> Result<Option<(&str, &str)>, ReadError> {
    let Some((start, rest)) = source.split_once('\n') else {
        return Ok(None);
    };
    if start.trim_end_matches('\r') != "---" {
        return Ok(None);
    }
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']) == "---" {
            if offset > MAX_FRONTMATTER {
                return Err(ReadError::Bound);
            }
            return Ok(Some((&rest[..offset], &rest[offset + line.len()..])));
        }
        offset += line.len();
        if offset > MAX_FRONTMATTER {
            return Err(ReadError::Bound);
        }
    }
    Err(ReadError::Invalid)
}

/// A directory label is only a hint for review. It admits no concepts.
pub(crate) fn index_title(bytes: &[u8]) -> Option<String> {
    let (front, _) = split(std::str::from_utf8(bytes).ok()?).ok()??;
    let map: Mapping = yaml_serde::from_str(front).ok()?;
    if text(&map, "okf_version")?.trim() != "0.3" {
        return None;
    }
    let name = text(&map, "title")?;
    (!name.trim().is_empty() && name.len() <= 256 && !name.chars().any(char::is_control))
        .then(|| name.trim().to_owned())
}

/// Only actual Markdown files with an OKF type are concepts. Reserved names
/// and hidden paths are excluded by the caller before any parsing.
pub(crate) fn decode(
    path: &RelativePath,
    bytes: &[u8],
    now: DateTime<Utc>,
) -> Result<Option<Document>, ReadError> {
    let source = std::str::from_utf8(bytes).map_err(|_| ReadError::Invalid)?;
    let Some((frontmatter, body)) = split(source)? else {
        return Ok(None);
    };
    let map: Mapping = yaml_serde::from_str(frontmatter).map_err(|_| ReadError::Invalid)?;
    let Some(kind) = text(&map, "type") else {
        return Ok(None);
    };
    let title = text(&map, "title").unwrap_or_else(|| {
        path.as_str()
            .rsplit('/')
            .next()
            .unwrap_or(path.as_str())
            .trim_end_matches(".md")
            .to_owned()
    });
    if title.trim().is_empty() || title.len() > 1024 || title.chars().any(char::is_control) {
        return Err(ReadError::Invalid);
    }
    let mut warnings = Vec::new();
    let tags = key(&map, "tags")
        .map(items)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|value| {
            if let Some(tag) = value.as_str().filter(|text| !text.trim().is_empty()) {
                Some(tag.to_owned())
            } else {
                warnings.push("An incomplete tag was ignored.".into());
                None
            }
        })
        .collect();
    let raw_sources = key(&map, "sources").map(items).unwrap_or_default();
    if raw_sources.len() > MAX_SOURCES {
        return Err(ReadError::Bound);
    }
    let mut sources = Vec::new();
    let mut ids = BTreeSet::new();
    for value in raw_sources {
        let Some(entry) = value.as_mapping() else {
            warnings.push("An incomplete source was ignored.".into());
            continue;
        };
        let Some(resource) = text(entry, "resource") else {
            warnings.push("An incomplete source was ignored.".into());
            continue;
        };
        let id = text(entry, "id");
        if id.as_ref().is_some_and(|id| !ids.insert(id.clone())) {
            return Err(ReadError::Invalid);
        }
        sources.push(Source { id, resource });
    }
    let status = if key(&map, "status").is_none() {
        "stable".to_owned()
    } else {
        text(&map, "status").unwrap_or_else(|| {
            warnings.push("The lifecycle status is unknown.".into());
            "unknown".into()
        })
    };
    let freshness = match key(&map, "stale_after") {
        None => Freshness::Unspecified,
        Some(value) => match timestamp(value) {
            Some(at) if now >= at => Freshness::Stale,
            Some(_) => Freshness::Current,
            None => {
                warnings.push("The freshness date is unreadable.".into());
                Freshness::Unknown
            }
        },
    };
    let generation = key(&map, "generated");
    let generated_at = generation
        .and_then(Value::as_mapping)
        .and_then(|generation| key(generation, "at"))
        .and_then(timestamp);
    let generation_valid = generation.is_none() || generated_at.is_some();
    if !generation_valid {
        warnings.push("The generation time is unreadable.".into());
    }
    let mut trust = TrustTier::Unverified;
    for value in key(&map, "verified").map(items).unwrap_or_default() {
        let Some(event) = value.as_mapping() else {
            warnings.push("An incomplete verification was ignored.".into());
            continue;
        };
        let Some(actor) = text(event, "by") else {
            warnings.push("An incomplete verification was ignored.".into());
            continue;
        };
        let Some(at) = key(event, "at").and_then(timestamp) else {
            warnings.push("An unreadable verification time was ignored.".into());
            continue;
        };
        if !generation_valid || generated_at.is_some_and(|generated| at < generated) {
            continue;
        }
        if actor
            .strip_prefix("human:")
            .is_some_and(|id| !id.trim().is_empty())
        {
            trust = TrustTier::HumanReviewed;
        } else if trust == TrustTier::Unverified {
            trust = TrustTier::MachineConfirmed;
        }
    }
    let mut links = BTreeSet::new();
    for event in Parser::new_ext(body, Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES) {
        if let Event::Start(Tag::Link { dest_url, .. }) = event {
            links.insert(dest_url.into_string());
            if links.len() > MAX_LINKS {
                return Err(ReadError::Bound);
            }
        }
    }
    Ok(Some(Document {
        frontmatter: frontmatter.to_owned(),
        body: body.to_owned(),
        kind,
        title,
        description: text(&map, "description"),
        resource: text(&map, "resource"),
        tags,
        sources,
        links: links.into_iter().collect(),
        status,
        replacement: text(&map, "superseded_by"),
        trust,
        freshness,
        warnings,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reference {
    Path(RelativePath),
    Authored,
    Native,
}
/// Strictly decode URI path segments without permitting decoded separators
/// or encoded dot components. Literal dot components are resolved relative
/// to the document and can never leave the admitted bundle root.
fn path_reference(from: &RelativePath, destination: &str) -> Result<RelativePath, ReadError> {
    let (path, _) = destination.split_once('#').unwrap_or((destination, ""));
    if path.contains(['?', '\\']) || path.starts_with("//") {
        return Err(ReadError::Invalid);
    }
    if path.is_empty() {
        return Ok(from.clone());
    }
    let mut segments = if path.starts_with('/') {
        Vec::new()
    } else {
        let mut segments = from
            .as_str()
            .split('/')
            .map(str::to_owned)
            .collect::<Vec<_>>();
        segments.pop();
        segments
    };
    for part in path.strip_prefix('/').unwrap_or(path).split('/') {
        if part == "." {
            continue;
        }
        if part == ".." {
            if segments.pop().is_none() {
                return Err(ReadError::Invalid);
            }
            continue;
        }
        let bytes = part.as_bytes();
        let mut offset = 0;
        while offset < bytes.len() {
            if bytes[offset] == b'%' {
                if bytes.len() - offset < 3
                    || !bytes[offset + 1].is_ascii_hexdigit()
                    || !bytes[offset + 2].is_ascii_hexdigit()
                {
                    return Err(ReadError::Invalid);
                }
                offset += 3;
            } else {
                offset += 1;
            }
        }
        let decoded = percent_encoding::percent_decode_str(part)
            .decode_utf8()
            .map_err(|_| ReadError::Invalid)?;
        if !valid_segment(&decoded) {
            return Err(ReadError::Invalid);
        }
        segments.push(decoded.into_owned());
    }
    RelativePath::parse(segments.join("/")).map_err(|_| ReadError::Bound)
}

/// Classify only concrete bundle paths as locators. A population descriptor
/// remains authored text. No absolute URL is fetched by this parser.
pub(crate) fn reference(
    from: &RelativePath,
    value: &str,
    paths: &BTreeSet<RelativePath>,
    markdown: bool,
) -> Result<Reference, ReadError> {
    if let Ok(url) = url::Url::parse(value) {
        return Ok(
            if matches!(url.scheme(), "http" | "https" | "mailto" | "urn" | "doi") {
                Reference::Authored
            } else {
                Reference::Native
            },
        );
    }
    if value.starts_with("//") {
        return Ok(Reference::Authored);
    }
    let explicit = markdown
        || value.starts_with(['/', '.'])
        || value.contains('/')
        || value
            .rsplit('/')
            .next()
            .is_some_and(|leaf| leaf.contains('.'));
    let decoded = path_reference(from, value);
    match decoded {
        Ok(path) if explicit || paths.contains(&path) => {
            // A literal percent spelling and its decoded spelling must not
            // silently select two distinct authored files.
            if value.contains('%') {
                let raw = value.replace('%', "%25");
                if let Ok(alternative) = path_reference(from, &raw)
                    && alternative != path
                    && paths.contains(&alternative)
                {
                    return Err(ReadError::Invalid);
                }
            }
            Ok(Reference::Path(path))
        }
        Ok(_) => Ok(Reference::Authored),
        Err(error) if explicit => Err(error),
        Err(_) => Ok(Reference::Authored),
    }
}

pub(crate) fn candidate(path: &RelativePath) -> bool {
    let name = path.as_str().rsplit('/').next().unwrap_or("");
    name.ends_with(".md")
        && !matches!(name, "index.md" | "log.md")
        && !path
            .as_str()
            .split('/')
            .any(|segment| segment.starts_with('.'))
}

/// Prepare one reviewable draft. The entire existing mapping is retained so
/// nested extensions and verification events survive edits. Only the named
/// editorial fields are changed, and a cited ID keeps its original resource.
pub(crate) fn prepare(
    request: &crate::contract::PrepareConcept,
    before: Option<&crate::contract::ConceptRecord>,
    target: Option<&str>,
    now: DateTime<Utc>,
) -> Result<String, ReadError> {
    use crate::contract::DraftSource;
    if !candidate(&request.path)
        || request.kind.trim().is_empty()
        || request.kind.len() > 256
        || request.kind.chars().any(char::is_control)
        || request.title.trim().is_empty()
        || request.title.len() > 1024
        || request.title.chars().any(char::is_control)
        || request.body.len() > crate::lore::MAX_FILE_BYTES
        || request.sources.len() > MAX_SOURCES
        || request
            .description
            .as_ref()
            .is_some_and(|text| text.len() > MAX_FRONTMATTER)
    {
        return Err(ReadError::Invalid);
    }
    let mut map: Mapping = before
        .map(|record| yaml_serde::from_str(&record.frontmatter))
        .transpose()
        .map_err(|_| ReadError::Invalid)?
        .unwrap_or_default();
    let original = map.clone();
    let key = |name: &str| Value::String(name.to_owned());
    let set = |map: &mut Mapping, name: &str, value: &str| {
        map.insert(key(name), Value::String(value.to_owned()));
    };
    set(&mut map, "type", &request.kind);
    set(&mut map, "title", &request.title);
    match request
        .description
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        Some(description) => set(&mut map, "description", description),
        None => {
            map.remove(key("description"));
        }
    }
    let mut sources = request.sources.clone();
    match request.kind.to_ascii_lowercase().as_str() {
        "feedback" => {
            let target = target.ok_or(ReadError::Invalid)?;
            if text(&map, "resource").is_some_and(|existing| existing != target) {
                return Err(ReadError::Invalid);
            }
            set(&mut map, "resource", target);
        }
        "correction" => {
            let target = target.ok_or(ReadError::Invalid)?;
            if !sources.iter().any(|source| source.resource == target) {
                sources.push(DraftSource {
                    id: None,
                    resource: target.to_owned(),
                });
            }
        }
        _ if target.is_some() => return Err(ReadError::Invalid),
        _ => {}
    }
    if !sources.is_empty() {
        let old = map
            .get(key("sources"))
            .filter(|value| !absent(value))
            .map(items)
            .unwrap_or_default();
        let mut entries = Vec::new();
        let mut seen = BTreeSet::new();
        let mut used = BTreeSet::new();
        for source in sources {
            if source.resource.trim().is_empty() || source.resource.len() > MAX_FRONTMATTER {
                return Err(ReadError::Invalid);
            }
            let id = match source.id {
                Some(id) => id,
                None => {
                    let existing = old
                        .iter()
                        .filter_map(|value| {
                            let map = value.as_mapping()?;
                            (text(map, "resource").as_deref() == Some(source.resource.as_str()))
                                .then(|| text(map, "id"))
                                .flatten()
                        })
                        .collect::<BTreeSet<_>>();
                    if existing.len() > 1 {
                        return Err(ReadError::Invalid);
                    }
                    existing.into_iter().next().unwrap_or_else(|| {
                        use sha2::{Digest as _, Sha384};
                        let digest = Sha384::digest(source.resource.as_bytes());
                        let hex = digest[..12]
                            .iter()
                            .map(|byte| format!("{byte:02x}"))
                            .collect::<String>();
                        format!("source-{hex}")
                    })
                }
            };
            if id.trim().is_empty()
                || id.len() > 128
                || id.chars().any(char::is_control)
                || !seen.insert(id.clone())
            {
                return Err(ReadError::Invalid);
            }
            let existing = old.iter().enumerate().find(|(_, value)| {
                value
                    .as_mapping()
                    .and_then(|entry| text(entry, "id"))
                    .as_ref()
                    == Some(&id)
            });
            let entry = if let Some((index, entry)) = existing {
                let entry = entry.as_mapping().ok_or(ReadError::Invalid)?;
                if text(entry, "resource").as_deref() != Some(&source.resource) {
                    return Err(ReadError::Invalid);
                }
                used.insert(index);
                entry.clone()
            } else {
                // A previously unlabelled entry can acquire an ID without
                // discarding its credibility signals or extension fields.
                let old_entry = old.iter().enumerate().find(|(index, value)| {
                    !used.contains(index)
                        && value.as_mapping().is_some_and(|entry| {
                            text(entry, "id").is_none()
                                && text(entry, "resource").as_deref() == Some(&source.resource)
                        })
                });
                let mut entry = old_entry.map_or_else(Mapping::new, |(index, value)| {
                    used.insert(index);
                    value.as_mapping().expect("matched mapping").clone()
                });
                set(&mut entry, "id", &id);
                set(&mut entry, "resource", &source.resource);
                entry
            };
            entries.push(Value::Mapping(entry));
        }
        for (index, entry) in old.into_iter().enumerate() {
            if !used.contains(&index) {
                entries.push(entry.clone());
            }
        }
        if entries.len() > MAX_SOURCES {
            return Err(ReadError::Bound);
        }
        // Preserve singleton spelling and generation when supplied entries
        // retain the same ordering and values.
        let original_entries = map
            .get(key("sources"))
            .filter(|value| !absent(value))
            .map(items)
            .unwrap_or_default();
        if original_entries.iter().copied().ne(entries.iter()) {
            map.insert(key("sources"), Value::Sequence(entries));
        }
    }
    let sources_for = |map: &Mapping| {
        map.get(key("sources"))
            .filter(|value| !absent(value))
            .map(items)
            .unwrap_or_default()
            .into_iter()
            .cloned()
            .collect::<Vec<_>>()
    };
    let old_sources = sources_for(&original);
    let mut new_sources = sources_for(&map);
    let sources_changed = old_sources.len() != new_sources.len()
        || old_sources.iter().any(|old| {
            if let Some(index) = new_sources.iter().position(|new| new == old) {
                new_sources.swap_remove(index);
                false
            } else {
                true
            }
        });
    let mut editorial = map.clone();
    editorial.remove(key("sources"));
    let mut previous = original.clone();
    previous.remove(key("sources"));
    let changed = editorial != previous
        || sources_changed
        || before.is_none_or(|record| record.body != request.body);
    if changed {
        let mut generated = match map.get(key("generated")) {
            None => Mapping::new(),
            Some(value) if absent(value) => Mapping::new(),
            Some(value) => value.as_mapping().ok_or(ReadError::Invalid)?.clone(),
        };
        set(
            &mut generated,
            "by",
            concat!("veoveo-mcp-ontology/", env!("CARGO_PKG_VERSION")),
        );
        set(
            &mut generated,
            "at",
            &now.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
        );
        map.insert(key("generated"), Value::Mapping(generated));
    }
    set(&mut map, "status", "draft");
    // Preserve the original spelling when no frontmatter field changed. For a
    // meaningful edit, serialize the retained YAML values and validate again.
    let encoded = if let Some(before) = before.filter(|_| map == original) {
        before.frontmatter.clone()
    } else {
        let encoded = yaml_serde::to_string(&map).map_err(|_| ReadError::Invalid)?;
        let decoded: Mapping = yaml_serde::from_str(&encoded).map_err(|_| ReadError::Invalid)?;
        if decoded != map {
            return Err(ReadError::Invalid);
        }
        encoded
    };
    let file = format!(
        "---\n{}{}---\n{}",
        encoded,
        if encoded.ends_with('\n') { "" } else { "\n" },
        request.body
    );
    if file.len() > crate::lore::MAX_FILE_BYTES {
        return Err(ReadError::Bound);
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn path(value: &str) -> RelativePath {
        RelativePath::parse(value).unwrap()
    }
    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-19T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }
    #[test]
    fn index_hints_require_an_explicit_supported_version_and_a_safe_label() {
        assert_eq!(
            index_title(b"---\nokf_version: \"0.3\"\ntitle: Delivery history\n---\n").as_deref(),
            Some("Delivery history")
        );
        for source in [
            "---\ntitle: No version\n---\n",
            "---\nokf_version: \"0.4\"\ntitle: Unknown version\n---\n",
            "---\nokf_version: \"0.3\"\ntitle: \"bad\\nlabel\"\n---\n",
            "---\nokf_version: \"0.3\"\ntitle: Unclosed",
        ] {
            assert_eq!(index_title(source.as_bytes()), None);
        }
    }
    #[test]
    fn optional_metadata_and_unknown_fields_are_preserved() {
        let source = "---\r\ntype: New Kind\r\ntags: 'one,two'\r\nverified: {by: 'human:reviewer', at: 2026-12-19, x-nested: {a: [b]}}\r\ngenerated: {by: machine, at: 2026-12-18}\r\nstale_after: 2026-12-19\r\nsources: {resource: all queries in project X, x-extra: {value: 17}}\r\n---\r\nExample body";
        let doc = decode(&path("new.md"), source.as_bytes(), now())
            .unwrap()
            .unwrap();
        assert_eq!(doc.kind, "New Kind");
        assert_eq!(doc.title, "new");
        assert_eq!(doc.tags, ["one,two"]);
        assert_eq!(doc.status, "stable");
        assert_eq!(doc.trust, TrustTier::HumanReviewed);
        assert_eq!(doc.freshness, Freshness::Stale);
        assert!(doc.frontmatter.contains("x-nested: {a: [b]}"));
        assert!(doc.frontmatter.contains("x-extra: {value: 17}"));
        assert_eq!(doc.body, "Example body");
        let stale=decode(&path("new.md"),b"---\ntype: Fact\ngenerated: {by: machine, at: invalid}\nverified: {by: 'human:reader', at: 2026-12-19}\nstale_after: not-a-date\nstatus: draft\n---\n",now()).unwrap().unwrap();
        assert_eq!(stale.trust, TrustTier::Unverified);
        assert_eq!(stale.freshness, Freshness::Unknown);
        assert!(!stale.stable());
    }
    #[test]
    fn reserved_names_paths_and_markdown_links_follow_bundle_rules() {
        assert!(!candidate(&path("nested/index.md")));
        assert!(!candidate(&path(".hidden/one.md")));
        let doc = decode(
            &path("sub/new.md"),
            b"---\ntype: Term\n---\n[real](../terms/a%20b.md) `[literal](missing.md)`",
            now(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(doc.links, ["../terms/a%20b.md"]);
        let paths = BTreeSet::from([path("terms/a b.md")]);
        assert_eq!(
            reference(&path("sub/new.md"), &doc.links[0], &paths, true).unwrap(),
            Reference::Path(path("terms/a b.md"))
        );
        for invalid in [
            "../../outside.md",
            "/terms/%2e%2e/a.md",
            "/terms/a%2fb.md",
            "/terms/%xx.md",
        ] {
            assert!(reference(&path("sub/new.md"), invalid, &paths, true).is_err());
        }
        assert_eq!(
            reference(
                &path("sub/new.md"),
                "all queries in project X",
                &paths,
                false
            )
            .unwrap(),
            Reference::Authored
        );
        assert_eq!(
            reference(
                &path("sub/new.md"),
                "artifact://artifacts/one",
                &paths,
                false
            )
            .unwrap(),
            Reference::Native
        );
    }
}
