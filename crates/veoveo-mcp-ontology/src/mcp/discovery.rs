//! Navigation for explicit review. Nothing here contributes a current source.
use super::{OntologyMcp, reading::error};
use crate::{
    contract::*,
    lore::{EntryKind, Node, ReadError, Reader},
    okf,
};
use rmcp::{RoleServer, service::RequestContext};
use std::{collections::BTreeSet, time::Duration};
use veoveo_hub_sdk::hosting::ToolError;
use veoveo_mcp_repo::contract as repo;

const PAGE: usize = 48;
const FOLDERS: usize = 12;
const HISTORY: u32 = 16;

fn window<T>(rows: Vec<T>, offset: u32, size: usize) -> Result<(Vec<T>, Option<u32>), ReadError> {
    let start = offset as usize;
    if start > rows.len() {
        return Err(ReadError::Changed);
    }
    let next = (start + size < rows.len()).then_some(offset + size as u32);
    Ok((rows.into_iter().skip(start).take(size).collect(), next))
}

fn repositories(list: repo::FileListing, offset: u32) -> Result<ReviewEntries, ReadError> {
    if list.repository.is_some()
        || list.branch.is_some()
        || list.path.is_some()
        || !list.entries.is_empty()
    {
        return Err(ReadError::Invalid);
    }
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for row in list.repositories {
        let repository = RepositoryId::parse(row.id.as_str()).map_err(|_| ReadError::Invalid)?;
        if !seen.insert(repository.clone())
            || row.name.trim().is_empty()
            || row.name.len() > 512
            || row.name.chars().any(char::is_control)
        {
            return Err(ReadError::Invalid);
        }
        rows.push(ReviewRepository {
            repository,
            name: row.name,
        });
    }
    rows.sort_by_cached_key(|row| (row.name.to_lowercase(), row.repository.clone()));
    let (items, next) = window(rows, offset, PAGE)?;
    Ok(ReviewEntries::Repositories { items, next })
}

fn revisions(
    repository: RepositoryId,
    history: repo::Activity,
) -> Result<ReviewEntries, ReadError> {
    if history.pushes.len() > HISTORY as usize
        || history
            .next
            .as_ref()
            .is_some_and(|c| c.is_empty() || c.len() > 16384)
    {
        return Err(ReadError::Invalid);
    }
    let mut items = Vec::new();
    for push in history.pushes {
        if push.repository.as_str() != repository.as_str() || push.branch.as_str().len() > 1000 {
            return Err(ReadError::Invalid);
        }
        items.push(ReviewRevision {
            revision: Revision::parse(push.revision.as_str()).map_err(|_| ReadError::Invalid)?,
            branch: push.branch.to_string(),
            message: push
                .message
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_control())
                .take(180)
                .collect(),
            at: push.at,
        });
    }
    Ok(ReviewEntries::Revisions {
        repository,
        items,
        next: history.next,
    })
}

async fn entries(reader: &Reader, target: ReviewTargetPage) -> Result<ReviewEntries, ReadError> {
    match target {
        ReviewTargetPage::Repositories { offset } => {
            let listing = reader
                .caller()
                .call(repo::ListFilesRequest::default())
                .await
                .map_err(|_| ReadError::Unavailable)?;
            repositories(listing, offset)
        }
        ReviewTargetPage::Revisions { repository, cursor } => {
            if cursor
                .as_ref()
                .is_some_and(|c| c.is_empty() || c.len() > 16384)
            {
                return Err(ReadError::Invalid);
            }
            let request = repo::ActivityRequest {
                repository: Some(
                    repo::RepositoryId::parse(repository.as_str())
                        .map_err(|_| ReadError::Invalid)?,
                ),
                branch: None,
                cursor,
                limit: Some(HISTORY),
            };
            let history = reader
                .caller()
                .call(request)
                .await
                .map_err(|_| ReadError::Unavailable)?;
            revisions(repository, history)
        }
        ReviewTargetPage::Folders { selection, offset } => {
            let Node::Folder(folder) = reader.node(&selection, None, true).await? else {
                return Err(ReadError::Invalid);
            };
            let mut folders = Vec::new();
            for entry in folder {
                if entry.kind == EntryKind::Directory && !entry.name.starts_with('.') {
                    let Ok(name) = RelativePath::parse(entry.name) else {
                        continue;
                    };
                    if let Ok(path) = selection.root.join(&name) {
                        folders.push(
                            BundleRoot::parse(path.to_string()).map_err(|_| ReadError::Invalid)?,
                        );
                    }
                }
            }
            folders.sort();
            let (items, next) = window(folders, offset, FOLDERS)?;
            Ok(ReviewEntries::Folders {
                selection,
                items,
                next,
            })
        }
        ReviewTargetPage::Index { selection } => {
            let index = RelativePath::parse("index.md").expect("OKF index path");
            let title = if reader.path_exists(&selection, &index).await? {
                okf::index_title(&reader.file(&selection, &index).await?.bytes)
            } else {
                None
            };
            Ok(ReviewEntries::Index { selection, title })
        }
    }
}

pub(super) async fn browse(
    domain: OntologyMcp,
    read: BrowseReview,
    context: RequestContext<RoleServer>,
) -> Result<ReviewPage, ToolError> {
    let reader = domain.reader(&context)?;
    let page = tokio::time::timeout(Duration::from_secs(25), entries(&reader, read.target))
        .await
        .map_err(|_| error(ReadError::Incomplete))?
        .map_err(error)?;
    Ok(ReviewPage { page })
}
