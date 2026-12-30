//! Reject links and ambiguous names before writing anything. The builder can
//! supply only public assets, the handler, and its log. Manifest and schema
//! always come from the source copy held on control.
use crate::content::{
    bundle::{MAX_BUNDLE_ENTRIES, MAX_BUNDLE_UNPACKED},
    slug::valid_asset_path,
};
use anyhow::{Result, bail, ensure};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use std::{collections::BTreeMap, io::Read};

pub(super) type Files = BTreeMap<String, Vec<u8>>;

pub(super) fn unpack(bytes: &[u8], source: bool) -> Result<Files> {
    // Bound the entire decoded stream, including tar headers and padding.
    let decoder = GzDecoder::new(bytes).take(MAX_BUNDLE_UNPACKED + 8 * 1024 * 1024);
    let mut archive = tar::Archive::new(decoder);
    let mut files = Files::new();
    let mut remaining = MAX_BUNDLE_UNPACKED;
    for (n, entry) in archive.entries()?.enumerate() {
        ensure!(n < MAX_BUNDLE_ENTRIES, "too many archive entries");
        let mut entry = entry?;
        if entry.header().entry_type().is_dir() {
            continue;
        }
        ensure!(
            entry.header().entry_type().is_file(),
            "links and special files are forbidden"
        );
        let name = std::str::from_utf8(&entry.path_bytes())?
            .trim_start_matches("./")
            .to_owned();
        ensure!(
            name.len() <= 1024
                && name.split('/').count() <= 64
                && !name.contains('\\')
                && name
                    .split('/')
                    .all(|s| !matches!(s, "" | ".." | ".") && !s.chars().any(char::is_control)),
            "unsafe archive path"
        );
        if source {
            ensure!(
                !name.split('/').any(|p| matches!(
                    p,
                    ".git" | ".local" | ".env" | ".npmrc" | ".netrc" | "node_modules" | "target"
                ) || (p.starts_with(".env.") && p != ".env.example")),
                "omit dependencies, secrets and generated files from source"
            );
        } else {
            ensure!(
                matches!(name.as_str(), "handler.wasm" | "build.log")
                    || name.strip_prefix("dist/").is_some_and(valid_asset_path),
                "unexpected output file"
            );
        }
        remaining = remaining
            .checked_sub(entry.size())
            .ok_or_else(|| anyhow::anyhow!("archive too large"))?;
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        ensure!(data.len() as u64 == entry.size(), "incomplete file");
        ensure!(files.insert(name, data).is_none(), "duplicate archive path");
    }
    ensure!(
        archive.into_inner().limit() > 0,
        "archive exceeds expanded limit"
    );
    if files.is_empty() {
        bail!("empty archive");
    }
    Ok(files)
}

pub(super) fn pack(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Result<Vec<u8>> {
    let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for (name, data) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        archive.append_data(&mut header, name, &data[..])?;
    }
    Ok(archive.into_inner()?.finish()?)
}
