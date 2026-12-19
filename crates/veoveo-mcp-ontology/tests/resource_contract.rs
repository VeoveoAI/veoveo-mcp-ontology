#![cfg(feature = "contract")]
use veoveo_hub_sdk::{calls::ResourceRead, definition::TemplateRead, ontology::OntologyMarker};
use veoveo_mcp_ontology::contract::{
    BundleRoot, BundleSelection, OntologyResource, ReadBundle, ReadConcept, ReadDescription,
    RelativePath, RepositoryId, Revision,
};
use veoveo_types::{ResourceAddress, ResourceTemplateUri};

#[test]
fn exact_native_routes_keep_nested_scope_and_path_distinct() {
    let selection = BundleSelection {
        repository: RepositoryId::parse("a".repeat(32)).unwrap(),
        revision: Revision::parse("b".repeat(64)).unwrap(),
        root: BundleRoot::parse("examples/nexus/knowledge").unwrap(),
    };
    let path = RelativePath::parse("terms/Delivery evidence.md").unwrap();
    let read = ReadConcept {
        selection: selection.clone(),
        path: path.clone(),
    };
    let description = ReadDescription {
        selection: selection.clone(),
        path: path.clone(),
    };
    let uri = read.uri().unwrap();
    let paired = description.uri().unwrap();
    let parsed = OntologyResource::parse(uri.as_str()).unwrap();
    assert_eq!(
        ReadConcept::from_address(&parsed).unwrap().uri().unwrap(),
        uri
    );
    assert_eq!(
        OntologyResource::parse(paired.as_str()).unwrap(),
        OntologyResource::description(&selection, path.clone())
    );
    let source = ResourceTemplateUri::new(ReadConcept::TEMPLATE).unwrap();
    let target = ResourceTemplateUri::new(ReadDescription::TEMPLATE).unwrap();
    let marker = OntologyMarker::new(&source, target).unwrap();
    assert_eq!(marker.description_uri(&source, &uri).unwrap(), paired);
    let root_uri = ReadBundle {
        selection: selection.clone(),
    }
    .uri()
    .unwrap();
    assert_eq!(
        ReadBundle::from_address(&OntologyResource::parse(root_uri.as_str()).unwrap())
            .unwrap()
            .uri()
            .unwrap(),
        root_uri
    );
    let nested = BundleSelection {
        root: BundleRoot::parse("examples/nexus/knowledge/terms").unwrap(),
        ..selection
    };
    let other = OntologyResource::concept(
        &nested,
        RelativePath::parse("Delivery evidence.md").unwrap(),
    )
    .to_uri()
    .unwrap();
    assert_ne!(uri, other);
    for wire in [
        uri.as_str().replace("terms/", "terms%2F"),
        uri.as_str().replace("terms/", "terms/../"),
        format!("{uri}?branch=main"),
        format!("{uri}#body"),
        uri.as_str().replace("Delivery", "%44elivery"),
    ] {
        assert!(OntologyResource::parse(&wire).is_err(), "{wire}");
    }
}

#[test]
fn roots_and_revisions_have_one_wire_identity() {
    let root = BundleRoot::parse("knowledge/sub").unwrap();
    assert_eq!(BundleRoot::from_key(&root.key()).unwrap(), root);
    assert!(BundleRoot::from_key(&format!("{}=", root.key())).is_err());
    assert_eq!(BundleRoot::from_key("_").unwrap().as_str(), "");
    for invalid in ["../outside", "a//b", "/root", "a/b/", "a/./b", "a\\b"] {
        assert!(BundleRoot::parse(invalid).is_err(), "{invalid}");
    }
    assert!(Revision::parse("main").is_err());
    assert!(Revision::parse("A".repeat(64)).is_err());
}
