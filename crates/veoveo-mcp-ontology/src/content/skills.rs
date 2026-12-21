//! Load only this MCP's declared skills at Hub's serving revisions.
//! No manifest or file survives a request.
use crate::{
    contract::{BundleRoot, BundleSelection, RelativePath},
    lore::{ActiveSource, EntryKind, Node, ReadError, Reader},
};
use rmcp::ErrorData;
use std::time::Duration;
use veoveo_hub_sdk::skills::{ScopedSkill, SkillPackageId, SkillUri};
use veoveo_skills::{MAX_BYTES, MAX_FILES, valid_skill_name};

fn package(source: &ActiveSource) -> SkillPackageId {
    SkillPackageId::parse(&format!(
        "lore.{}.{}.{}",
        source.deployment, source.id, source.revision
    ))
    .expect("canonical deployment and native IDs")
}

pub(super) async fn load(
    reader: &Reader,
    address: Option<&SkillUri>,
) -> Result<Vec<ScopedSkill>, ErrorData> {
    match tokio::time::timeout(Duration::from_secs(30), read(reader, address)).await {
        Ok(Ok(skills)) => Ok(skills),
        Ok(Err(ReadError::Unavailable | ReadError::Changed)) => Ok(Vec::new()),
        _ => Err(ErrorData::internal_error(
            "Content skills unavailable",
            None,
        )),
    }
}

async fn sources(reader: &Reader) -> Result<Vec<ActiveSource>, ReadError> {
    Ok(reader
        .active_sources()
        .await?
        .into_iter()
        .filter(|row| {
            row.server == super::publication().slug && row.roots.iter().any(|root| root == "skills")
        })
        .collect())
}

async fn read(reader: &Reader, address: Option<&SkillUri>) -> Result<Vec<ScopedSkill>, ReadError> {
    let selected = sources(reader).await?;
    let mut skills = Vec::new();
    let mut budget = Budget {
        entries: MAX_FILES,
        bytes: MAX_BYTES,
    };
    for source in &selected {
        let key = package(source);
        if address.is_some_and(|a| a.package() != Some(&key)) {
            continue;
        }
        let selection = BundleSelection {
            repository: source.id.clone(),
            revision: source.revision.clone(),
            root: BundleRoot::parse("skills").expect("skills root"),
        };
        let Node::Folder(entries) = reader.node(&selection, None, true).await? else {
            return Err(ReadError::Invalid);
        };
        budget.entries = budget
            .entries
            .checked_sub(entries.len())
            .ok_or(ReadError::Bound)?;
        for entry in entries {
            if entry.kind != EntryKind::Directory
                || !valid_skill_name(&entry.name)
                || address.is_some_and(|a| a.name() != entry.name)
            {
                continue;
            }
            let files = files(reader, &selection, &entry.name, &mut budget).await?;
            skills.push(
                ScopedSkill::from_files(key.clone(), &entry.name, files)
                    .map_err(|_| ReadError::Invalid)?,
            );
        }
    }
    if !skills.is_empty() && sources(reader).await? != selected {
        return Err(ReadError::Changed);
    }
    Ok(skills)
}

struct Budget {
    entries: usize,
    bytes: u64,
}

async fn files(
    reader: &Reader,
    selection: &BundleSelection,
    name: &str,
    budget: &mut Budget,
) -> Result<Vec<(String, Vec<u8>)>, ReadError> {
    let mut dirs = vec![String::new()];
    let mut files = Vec::new();
    while let Some(prefix) = dirs.pop() {
        let dir = RelativePath::parse(format!("{name}{prefix}")).map_err(|_| ReadError::Invalid)?;
        let Node::Folder(entries) = reader.node(selection, Some(&dir), true).await? else {
            return Err(ReadError::Invalid);
        };
        budget.entries = budget
            .entries
            .checked_sub(entries.len())
            .ok_or(ReadError::Bound)?;
        for entry in entries {
            let path = format!("{prefix}/{}", entry.name);
            match entry.kind {
                EntryKind::Directory => dirs.push(path),
                EntryKind::Link => return Err(ReadError::Invalid),
                EntryKind::File => {
                    budget.bytes = budget
                        .bytes
                        .checked_sub(entry.size)
                        .ok_or(ReadError::Bound)?;
                    let relative = RelativePath::parse(format!("{name}{path}"))
                        .map_err(|_| ReadError::Invalid)?;
                    let file = reader.file(selection, &relative).await?;
                    if file.receipt.contributor != file.receipt.logical
                        || file.bytes.len() as u64 != entry.size
                    {
                        return Err(ReadError::Invalid);
                    }
                    files.push((path[1..].to_owned(), file.bytes));
                }
            }
        }
    }
    Ok(files)
}
