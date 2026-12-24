use std::{path::Path, time::UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{filesystem, Git};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Worktree {
    pub(in crate::memory) staged: u32,
    pub(in crate::memory) unstaged: u32,
    pub(in crate::memory) untracked: u32,
    pub(in crate::memory) removed: u32,
    pub(in crate::memory) renamed: u32,
    pub(in crate::memory) conflicted: u32,
    pub(in crate::memory) incomplete: bool,
    pub(in crate::memory) ahead: Option<u32>,
    pub(in crate::memory) behind: Option<u32>,
}

impl Worktree {
    /// Há algo a registrar, resolver ou enviar.
    pub(in crate::memory) fn pending(&self) -> bool {
        self.staged + self.unstaged + self.untracked + self.conflicted > 0
            || self.ahead.is_some_and(|ahead| ahead > 0)
    }
}

fn staged(bytes: &[u8]) -> Option<Worktree> {
    let mut result = Worktree::default();
    if !bytes.is_empty() && !bytes.ends_with(&[0]) {
        return None;
    }
    let mut parts = bytes.split(|&byte| byte == 0);
    while let Some(status) = parts.next().filter(|part| !part.is_empty()) {
        if parts.next()?.is_empty() {
            return None;
        }
        if matches!(status.first(), Some(b'R' | b'C')) && parts.next()?.is_empty() {
            return None;
        }
        match status.first()? {
            b'D' => result.removed += 1,
            b'R' => result.renamed += 1,
            b'U' => result.conflicted += 1,
            _ => {}
        }
        result.staged += 1;
    }
    Some(result)
}

fn tracked(root: &Path, mut bytes: &[u8], result: &mut Worktree) -> Option<()> {
    while !bytes.is_empty() {
        let path_end = bytes.iter().position(|&byte| byte == 0)?;
        let header = std::str::from_utf8(&bytes[..path_end]).ok()?;
        let (fields, name) = header.split_once('\t')?;
        let mut fields = fields.split_whitespace();
        let tag = fields.next()?;
        let mode = fields.next()?;
        let stage = fields.nth(1)?;
        bytes = &bytes[path_end + 1..];
        let mut lines = Vec::with_capacity(5);
        for _ in 0..5 {
            let end = bytes.iter().position(|&byte| byte == b'\n')?;
            lines.push(std::str::from_utf8(&bytes[..end]).ok()?.trim());
            bytes = &bytes[end + 1..];
        }
        if stage != "0" {
            result.conflicted = result.conflicted.max(1);
            continue;
        }
        if tag.eq_ignore_ascii_case("S") || mode == "160000" {
            continue;
        }
        let (seconds, nanos) = lines[1].strip_prefix("mtime: ")?.split_once(':')?;
        let seconds = seconds.parse::<u64>().ok()?;
        let nanos = nanos.parse::<u32>().ok()?;
        let (size, _) = lines[4].strip_prefix("size: ")?.split_once('\t')?;
        let size = size.parse::<u32>().ok()?;
        // Only stat validated members of this worktree. Never read the blob or the working file.
        match filesystem::inspect(root, Path::new(name)) {
            Ok(Some(meta)) if meta.is_file() => {
                let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
                if meta.len() as u32 != size
                    || modified.as_secs() != seconds
                    || (nanos != 0 && modified.subsec_nanos() != nanos)
                {
                    result.unstaged += 1;
                }
            }
            Ok(None) => {
                result.removed += 1;
                result.unstaged += 1;
            }
            _ => result.incomplete = true,
        }
    }
    Some(())
}

pub(super) fn inspect(git: &Git, branch: bool) -> Option<Worktree> {
    let staged_data = git
        .read(&[
            "diff",
            "--cached",
            "--name-status",
            "-z",
            "--ignore-submodules=dirty",
            "--no-ext-diff",
            "--no-textconv",
            "-M100%",
            "--",
        ])
        .ok()??;
    let mut result = staged(&staged_data)?;
    if let Some(tracked_data) = git
        .read(&["ls-files", "-v", "--stage", "--debug", "-z"])
        .ok()
        .flatten()
    {
        result.incomplete |= tracked(&git.root, &tracked_data, &mut result).is_none();
    } else {
        result.incomplete = true;
    }
    if let Some(untracked) = git
        .read(&["ls-files", "--others", "--exclude-standard", "-z"])
        .ok()
        .flatten()
    {
        result.untracked = untracked.iter().filter(|&&byte| byte == 0).count() as u32;
    } else {
        result.incomplete = true;
    }
    if branch {
        if let Some(data) = git
            .read(&[
                "rev-list",
                "--left-right",
                "--count",
                "HEAD...@{upstream}",
                "--",
            ])
            .ok()
            .flatten()
        {
            if let Ok(text) = std::str::from_utf8(&data) {
                let mut parts = text.split_whitespace();
                result.ahead = parts.next().and_then(|v| v.parse().ok());
                result.behind = parts.next().and_then(|v| v.parse().ok());
            }
        }
    }
    Some(result)
}
