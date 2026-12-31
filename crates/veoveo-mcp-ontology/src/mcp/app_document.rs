//! A self-contained App with the shared Hub UI bridge.
use veoveo_hub_sdk::apps::AppHtml;

const DOCUMENT: &str = include_str!("../../assets/review.html");
const SCRIPT_MARK: &str = "/*APP_SCRIPT*/";
const SOURCES: &str = include_str!("../../assets/sources.js");
const STYLE: &str = include_str!("../../assets/sources.css");

pub(super) fn document() -> std::io::Result<AppHtml> {
    AppHtml::new(
        DOCUMENT
            .replacen(SCRIPT_MARK, veoveo_hub_ui::APP_SCRIPT, 1)
            .replacen("/*SOURCES_JS*/", SOURCES, 1)
            .replacen("/*SOURCES_CSS*/", STYLE, 1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Inspect start-tag attributes. The inline script and style bodies are
    // raw text, so a property comparison or inert string there is not markup.
    fn has_resource_markup(html: &str) -> bool {
        let html = html.to_ascii_lowercase();
        let mut rest = html.as_str();
        while let Some((_, tag)) = rest.split_once('<') {
            if let Some(comment) = tag.strip_prefix("!--") {
                rest = comment.split_once("-->").map_or("", |(_, after)| after);
                continue;
            }
            let boundary = |c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>');
            let name_end = tag.find(boundary).unwrap_or(tag.len());
            let name = &tag[..name_end];
            if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
                rest = tag;
                continue;
            }
            if name == "iframe" {
                return true;
            }
            let mut attributes = &tag[name_end..];
            loop {
                attributes =
                    attributes.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
                if let Some(after) = attributes.strip_prefix('>') {
                    rest = after;
                    break;
                }
                if attributes.is_empty() {
                    return false;
                }
                let end = attributes
                    .find(|c: char| boundary(c) || c == '=')
                    .unwrap_or(attributes.len());
                if end == 0 {
                    attributes = &attributes[1..];
                    continue;
                }
                if matches!(&attributes[..end], "src" | "href") {
                    return true;
                }
                attributes = attributes[end..].trim_start();
                if let Some(value) = attributes.strip_prefix('=') {
                    let value = value.trim_start();
                    attributes = if let Some(quote) =
                        value.chars().next().filter(|c| matches!(*c, '\'' | '"'))
                    {
                        value[1..].split_once(quote).map_or("", |(_, after)| after)
                    } else {
                        value.trim_start_matches(|c: char| !c.is_ascii_whitespace() && c != '>')
                    };
                }
            }
            if matches!(name, "script" | "style") {
                let close = format!("</{name}");
                rest = rest
                    .split_once(close.as_str())
                    .map_or("", |(_, after)| after);
            }
        }
        false
    }

    #[test]
    fn markup_attributes_are_distinct_from_inert_script_and_quoted_text() {
        for markup in [
            r#"<img SRC = 'https://example.invalid/image'>"#,
            r#"<link Href="https://example.invalid/style">"#,
            r#"<script src = https://example.invalid/app></script>"#,
            "<IFRAME></IFRAME>",
        ] {
            assert!(has_resource_markup(markup), "{markup}");
        }
        assert!(!has_resource_markup(
            r#"<div data-note="href='inert'"></div>
            <script>const same = url.href===value; const tag = '<img src="inert">';</script>"#
        ));
        assert!(has_resource_markup(
            r#"<script>const same = url.href===value;</script><img src='external'>"#
        ));
    }

    #[test]
    fn sandbox_actions_do_not_depend_on_native_form_submission() {
        let html = document().unwrap();
        for id in [
            "find-sources",
            "search-form",
            "world-resolve",
            "claim-compare-form",
        ] {
            let (_, rest) = html
                .as_str()
                .split_once(&format!(r#"<form id="{id}""#))
                .unwrap();
            let (controls, _) = rest.split_once("</form>").unwrap();
            assert!(controls.contains(r#"<button type="button""#), "{id}");
            assert!(html.as_str().contains(&format!(r#"localAction("{id}","#)));
        }
    }

    #[test]
    fn the_document_uses_the_shared_bridge_and_loads_nothing_else() {
        assert_eq!(DOCUMENT.matches(SCRIPT_MARK).count(), 1);
        assert!(!DOCUMENT.contains("postMessage"));
        let html = document().unwrap();
        assert_eq!(html.as_str().matches("const veoveoApp =").count(), 1);
        assert!(!html.as_str().contains(SCRIPT_MARK));
        assert!(html.as_str().contains("View native evidence"));
        assert!(html.as_str().contains("nativeEvidenceAddress(citation)"));
        for fragment in [
            "Inspect a retained world",
            "Parent classes",
            "Directly typed entities",
            "Instances of these entities",
            "Involved facts",
            "Raw verified world record",
            "Directed relationship map",
            "veoveoApp.onToolInput",
        ] {
            assert!(html.as_str().contains(fragment), "{fragment}");
        }
        for authoring in [
            "prepare_concept",
            "draft-form",
            "id=\"historical\"",
            "id=\"resolve-value\"",
        ] {
            assert!(!DOCUMENT.contains(authoring), "{authoring}");
        }
        assert!(!has_resource_markup(html.as_str()));
        for remote in ["import ", "fetch("] {
            assert!(!html.as_str().contains(remote), "{remote}");
        }
    }
}
