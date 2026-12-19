//! A self-contained App with the shared Hub UI bridge.
use veoveo_hub_sdk::apps::AppHtml;

const DOCUMENT: &str = include_str!("../../assets/review.html");
const SCRIPT_MARK: &str = "/*APP_SCRIPT*/";

pub(super) fn document() -> std::io::Result<AppHtml> {
    AppHtml::new(DOCUMENT.replacen(SCRIPT_MARK, veoveo_hub_ui::APP_SCRIPT, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_document_uses_the_shared_bridge_and_loads_nothing_else() {
        assert_eq!(DOCUMENT.matches(SCRIPT_MARK).count(), 1);
        assert!(!DOCUMENT.contains("postMessage"));
        let html = document().unwrap();
        assert_eq!(html.as_str().matches("const veoveoApp =").count(), 1);
        assert!(!html.as_str().contains(SCRIPT_MARK));
        for remote in ["src=", "href=", "<iframe", "import ", "fetch("] {
            assert!(!html.as_str().contains(remote), "{remote}");
        }
    }
}
