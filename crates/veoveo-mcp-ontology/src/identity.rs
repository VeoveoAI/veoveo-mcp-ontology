//! Stable vocabulary IRIs, distinguished from versioned native resource URIs.
use crate::{
    contract::{BundleRoot, BundleSelection, OntologyResource, RelativePath, RepositoryId},
    lore::{DomainMetadata, ReadError},
};
use url::Url;
use veoveo_hub_sdk::ontology::{Concept, Domain, NativeRevision, VocabularyIri};
use veoveo_types::{ResourceAddress as _, ResourceUri};

pub(crate) fn iri(value: &str) -> VocabularyIri {
    VocabularyIri::new(value).expect("declared vocabulary IRI")
}
pub(crate) fn skos() -> VocabularyIri {
    iri("http://www.w3.org/2004/02/skos/core#Concept")
}
pub(crate) fn entity() -> VocabularyIri {
    iri("http://www.w3.org/ns/prov#Entity")
}
pub(crate) fn references() -> VocabularyIri {
    iri("http://purl.org/dc/terms/references")
}
pub(crate) fn derives_from() -> VocabularyIri {
    iri("http://www.w3.org/ns/prov#wasDerivedFrom")
}
pub(crate) fn replaced_by() -> VocabularyIri {
    iri("http://purl.org/dc/terms/isReplacedBy")
}
pub(crate) fn types() -> Vec<VocabularyIri> {
    vec![skos(), entity()]
}

pub(crate) fn address(resource: OntologyResource) -> Result<ResourceUri, ReadError> {
    resource.to_uri().map_err(|_| ReadError::Invalid)
}
fn term_url(
    origin: &Url,
    repository: &RepositoryId,
    root: Option<&BundleRoot>,
    path: Option<&RelativePath>,
) -> Url {
    let mut url = origin.clone();
    {
        let mut segments = url
            .path_segments_mut()
            .expect("trusted installation origin");
        segments
            .clear()
            .extend(["ontology", "vocab", "repositories", repository.as_str()]);
        if let Some(root) = root {
            segments.push("bundles").push(&root.key());
        }
        if let Some(path) = path {
            segments.push("concepts").extend(path.as_str().split('/'));
        }
    }
    url
}
fn term_iri(
    origin: &Url,
    repository: &RepositoryId,
    root: Option<&BundleRoot>,
    path: Option<&RelativePath>,
) -> Result<VocabularyIri, ReadError> {
    VocabularyIri::new(term_url(origin, repository, root, path).as_str())
        .map_err(|_| ReadError::Invalid)
}
pub(crate) fn domain_iri(
    origin: &Url,
    repository: &RepositoryId,
) -> Result<VocabularyIri, ReadError> {
    term_iri(origin, repository, None, None)
}
pub(crate) fn scope_iri(
    origin: &Url,
    repository: &RepositoryId,
    root: &BundleRoot,
) -> Result<VocabularyIri, ReadError> {
    term_iri(origin, repository, Some(root), None)
}
pub(crate) fn domain(origin: &Url, row: &DomainMetadata) -> Result<Domain, ReadError> {
    Ok(Domain {
        domain: domain_iri(origin, &row.id)?,
        scope: scope_iri(
            origin,
            &row.id,
            &BundleRoot::parse("knowledge").expect("current bundle root"),
        )?,
        label: row.name.clone(),
        owner: address(OntologyResource::Domain(row.id.clone()))?,
    })
}
pub(crate) fn concept(
    origin: &Url,
    selection: &BundleSelection,
    path: &RelativePath,
    title: &str,
) -> Result<Concept, ReadError> {
    Ok(Concept {
        domain: domain_iri(origin, &selection.repository)?,
        scope: scope_iri(origin, &selection.repository, &selection.root)?,
        term: term_iri(
            origin,
            &selection.repository,
            Some(&selection.root),
            Some(path),
        )?,
        label: title.to_owned(),
        resource: address(OntologyResource::concept(selection, path.clone()))?,
        revision: NativeRevision::new(selection.revision.as_str())
            .map_err(|_| ReadError::Invalid)?,
        types: types(),
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Qualified {
    pub repository: RepositoryId,
    pub root: Option<BundleRoot>,
    pub path: Option<RelativePath>,
}
pub(crate) fn qualified(origin: &Url, iri: &VocabularyIri) -> Result<Qualified, ReadError> {
    let url = Url::parse(iri.as_str()).map_err(|_| ReadError::Invalid)?;
    if url.origin() != origin.origin()
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(ReadError::Invalid);
    }
    let mut parts = url.path_segments().ok_or(ReadError::Invalid)?;
    if parts.next() != Some("ontology")
        || parts.next() != Some("vocab")
        || parts.next() != Some("repositories")
    {
        return Err(ReadError::Invalid);
    }
    let repository = RepositoryId::parse(parts.next().ok_or(ReadError::Invalid)?)
        .map_err(|_| ReadError::Invalid)?;
    let root = match parts.next() {
        None => None,
        Some("bundles") => Some(
            BundleRoot::from_key(parts.next().ok_or(ReadError::Invalid)?)
                .map_err(|_| ReadError::Invalid)?,
        ),
        _ => return Err(ReadError::Invalid),
    };
    let path = match parts.next() {
        None => None,
        Some("concepts") if root.is_some() => {
            let segments = parts
                .map(|part| {
                    let decoded = percent_encoding::percent_decode_str(part)
                        .decode_utf8()
                        .map_err(|_| ReadError::Invalid)?;
                    if !crate::contract::valid_segment(&decoded) {
                        return Err(ReadError::Invalid);
                    }
                    Ok(decoded.into_owned())
                })
                .collect::<Result<Vec<_>, ReadError>>()?;
            Some(RelativePath::parse(segments.join("/")).map_err(|_| ReadError::Invalid)?)
        }
        _ => return Err(ReadError::Invalid),
    };
    if term_url(origin, &repository, root.as_ref(), path.as_ref()).as_str() != iri.as_str() {
        return Err(ReadError::Invalid);
    }
    Ok(Qualified {
        repository,
        root,
        path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn root_boundaries_and_revision_independent_term_iris_are_exact() {
        let origin = Url::parse("https://installation.example/").unwrap();
        let repository = RepositoryId::parse("a".repeat(32)).unwrap();
        let a = BundleRoot::parse("knowledge").unwrap();
        let b = BundleRoot::parse("knowledge/terms").unwrap();
        let a_path = RelativePath::parse("terms/value.md").unwrap();
        let b_path = RelativePath::parse("value.md").unwrap();
        let first = term_iri(&origin, &repository, Some(&a), Some(&a_path)).unwrap();
        let second = term_iri(&origin, &repository, Some(&b), Some(&b_path)).unwrap();
        assert_ne!(first, second);
        assert_eq!(
            qualified(&origin, &first).unwrap(),
            Qualified {
                repository,
                root: Some(a),
                path: Some(a_path)
            }
        );
        let bad = VocabularyIri::new(first.as_str().replace("value.md", "%76alue.md")).unwrap();
        assert!(qualified(&origin, &bad).is_err());
    }
}
