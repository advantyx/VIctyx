//! VIctyx's shipped pipeline list: the title's pipelines as our own runs saw
//! them, so a fresh install makes every one before the title runs (the
//! preload while its menu shows) instead of while it loads its world.
//!
//! The list is a `created-pipelines.bin` (`victyx_gpu`'s `pipeline::created`):
//! per record, its shaders by stage and the first 8 bytes of their
//! containers' BLAKE3, and the pipeline states the title passed. It holds no
//! shader bytes ([`make`] refuses a file that does). On a player's PC the
//! containers it names are found by hash in the player's own copy of the
//! title ([`fill`]): the pipelines are made from the player's files.
//!
//! After Mandy (leonida/mandy, "Shipped pipeline list: a fresh install knows
//! the title's pipelines before it runs"), written anew for this tree: here
//! only a pipelines folder with no list of its own is filled, so a player's
//! own lists are never merged into or changed.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anyhow::{Context, Result, bail, ensure};

use crate::shader::{MAX_FILE, sources};

/// The name of the shipped list, beside `victyx-engine.exe`.
pub(crate) const SHIPPED: &str = "shipped-pipelines.bin";
const LIST: &str = "created-pipelines.bin";
const SHADERS: &str = "created-shaders.bin";
const LIST_TAG: &[u8; 8] = b"VICPSOS1";
const SHADERS_TAG: &[u8; 8] = b"VICPSHD1";

/// The container hashes a list's records name, and how many records it has;
/// an error for a list that does not read or holds shader bytes.
fn named(list: &[u8]) -> Result<(HashSet<u64>, usize)> {
    ensure!(list.starts_with(LIST_TAG), "not a pipeline list (its first bytes are not {LIST_TAG:?})");
    for magic in [&b"DXBC"[..], b"DXIL", b"SGD5"] {
        ensure!(memchr::memmem::find(list, magic).is_none(), "the list holds shader bytes ({magic:?}); it is not shipped");
    }
    let mut hashes = HashSet::new();
    let mut at = LIST_TAG.len();
    let mut records = 0;
    while at + 4 <= list.len() {
        let len = u32::from_le_bytes(list[at..at + 4].try_into().expect("4 bytes")) as usize;
        let Some(body) = list.get(at + 4..at + 4 + len) else { break };
        let count = *body.first().context("an empty record")? as usize;
        ensure!(body.len() >= 1 + count * 9, "record {records} is shorter than its shaders");
        for i in 0..count {
            let entry = &body[1 + i * 9..1 + (i + 1) * 9];
            hashes.insert(u64::from_le_bytes(entry[1..9].try_into().expect("8 bytes")));
        }
        records += 1;
        at += 4 + len;
    }
    Ok((hashes, records))
}

/// The files the containers are looked for in, in the order they are read
/// (the search stops once every container is found): the title's shader
/// archive, then its executables and libraries, then its other archives,
/// smallest first. Files over [`MAX_FILE`] are passed over (each is read whole).
fn game_files(game: &Path) -> Vec<PathBuf> {
    let rank = |path: &Path| {
        let name = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let ext = path.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        match (name.as_str(), ext.as_str()) {
            ("shaders.rpf", _) => Some(0),
            (_, "exe" | "dll") => Some(1),
            (_, "rpf") => Some(2),
            _ => None,
        }
    };
    let mut files: Vec<(u8, u64, PathBuf)> = walkdir::WalkDir::new(game)
        .max_depth(2)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| Some((rank(e.path())?, e.metadata().ok()?.len(), e.into_path())))
        .filter(|(_, len, _)| *len <= MAX_FILE)
        .collect();
    files.sort();
    files.into_iter().map(|f| f.2).collect()
}

/// The first 8 bytes of a container's BLAKE3, as a record names it.
fn short(container: &[u8]) -> u64 {
    let full = blake3::hash(container);
    u64::from_be_bytes(full.as_bytes()[..8].try_into().expect("8 bytes"))
}

/// Of the containers in `files`, those `wanted` names (each once), on every core.
fn find(files: &[PathBuf], wanted: &HashSet<u64>) -> Vec<Vec<u8>> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let found: Mutex<(HashSet<u64>, Vec<Vec<u8>>)> = Mutex::new((HashSet::new(), Vec::new()));
    let done = AtomicBool::new(false);
    for path in files {
        if done.load(Ordering::Relaxed) {
            break;
        }
        let Ok(data) = std::fs::read(path) else { continue };
        let jobs = sources(&data);
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..threads.min(jobs.len()) {
                s.spawn(|| {
                    while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if done.load(Ordering::Relaxed) {
                            return;
                        }
                        let Some(bytes) = job.bytes() else { continue };
                        let hash = short(&bytes);
                        if !wanted.contains(&hash) {
                            continue;
                        }
                        let mut found = found.lock().unwrap_or_else(|e| e.into_inner());
                        if found.0.insert(hash) {
                            found.1.push(bytes.into_owned());
                            if found.0.len() == wanted.len() {
                                done.store(true, Ordering::Relaxed);
                            }
                        }
                    }
                });
            }
        });
    }
    found.into_inner().unwrap_or_else(|e| e.into_inner()).1
}

/// Where the shipped list is: `VICTYX_SHIPPED_LIST=<file>`, else beside the
/// executable. (Not the source tree: its path would be the build machine's.)
pub(crate) fn locate() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("VICTYX_SHIPPED_LIST").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(path)).filter(|p| p.is_file());
    }
    let beside = std::env::current_exe().ok()?.parent()?.join(SHIPPED);
    beside.is_file().then_some(beside)
}

/// At a start: fills `pipelines` from the shipped list when it has no list of
/// its own (a fresh install, or a cleared cache), the containers taken from
/// the title's folder `game`. Only with `VICTYX_SHIPPED_PIPELINES=1`, and
/// nothing when the folder has a list or there is no shipped list.
///
/// Off unless asked: on a PC whose driver cache already holds the game's
/// shaders a fresh pipelines folder reached the world in 43 s with the list and
/// without it, and the lap with it was not faster. Its use is a PC whose driver cache
/// is empty too, not measured yet.
pub(crate) fn fill(pipelines: &Path, game: &Path) {
    if !std::env::var("VICTYX_SHIPPED_PIPELINES").is_ok_and(|v| v.trim() == "1") {
        return;
    }
    if pipelines.join(LIST).metadata().is_ok_and(|m| m.len() > LIST_TAG.len() as u64) {
        return;
    }
    let Some(list) = locate() else { return };
    let began = std::time::Instant::now();
    match fill_from(&list, pipelines, game) {
        Ok((records, found, wanted)) => {
            println!(
                "pipelines      a fresh install: the shipped list's {records} pipelines put in, {found} of their {wanted} \
                 shaders found in the game's files ({:.1} s); they are made while the menu shows",
                began.elapsed().as_secs_f64()
            );
            tracing::info!(records, found, wanted, "pipelines: the shipped list put into a fresh install");
        }
        Err(e) => tracing::warn!("pipelines: the shipped list could not be put in ({e:#}); they are made as the title asks"),
    }
}

/// [`fill`] from `list`: (records, containers found, containers named).
fn fill_from(list: &Path, pipelines: &Path, game: &Path) -> Result<(usize, usize, usize)> {
    let bytes = std::fs::read(list).with_context(|| format!("reading {}", list.display()))?;
    let (wanted, records) = named(&bytes)?;
    let files = game_files(game);
    ensure!(!files.is_empty(), "no archives or executables in {}", game.display());
    let found = find(&files, &wanted);
    if found.is_empty() {
        bail!("none of the list's shaders are in {} (another game build?)", game.display());
    }
    std::fs::create_dir_all(pipelines)?;
    // The containers first: a list without them reads as records whose
    // shaders are missing, which are passed over.
    let shaders = pipelines.join(SHADERS);
    let mut out = std::io::BufWriter::new(std::fs::File::create(&shaders)?);
    out.write_all(SHADERS_TAG)?;
    for c in &found {
        out.write_all(&(c.len() as u32).to_le_bytes())?;
        out.write_all(c)?;
    }
    out.flush()?;
    std::fs::write(pipelines.join(LIST), &bytes)?;
    Ok((records, found.len(), wanted.len()))
}

/// `victyx-engine shipped-pipelines make <pipelines folder> <out>`: the list of a
/// pipelines folder, checked to hold no shader bytes, written to `out`.
pub(crate) fn make(from: &Path, to: &Path) -> Result<()> {
    let bytes = std::fs::read(from.join(LIST)).with_context(|| format!("reading {}", from.join(LIST).display()))?;
    let (hashes, records) = named(&bytes)?;
    std::fs::write(to, &bytes).with_context(|| format!("writing {}", to.display()))?;
    println!("{records} pipelines naming {} shaders written to {} ({} bytes)", hashes.len(), to.display(), bytes.len());
    Ok(())
}

/// `victyx-engine shipped-pipelines check <game>`: how many of the shipped list's shaders the game's files hold.
pub(crate) fn check(game: &Path) -> Result<()> {
    let list = locate().context("no shipped list beside victyx-engine.exe (or VICTYX_SHIPPED_LIST)")?;
    let (wanted, records) = named(&std::fs::read(&list)?)?;
    let found = find(&game_files(game), &wanted);
    println!("{records} pipelines in {}: {} of their {} shaders found in {}", list.display(), found.len(), wanted.len(), game.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(shaders: &[(u8, u64)]) -> Vec<u8> {
        let mut body = vec![shaders.len() as u8];
        for (stage, hash) in shaders {
            body.push(*stage);
            body.extend_from_slice(&hash.to_le_bytes());
        }
        body.push(0);
        let mut r = (body.len() as u32).to_le_bytes().to_vec();
        r.extend_from_slice(&body);
        r
    }

    #[test]
    fn a_list_names_its_records_shaders() {
        let mut list = LIST_TAG.to_vec();
        list.extend(record(&[(0, 1), (1, 2)]));
        list.extend(record(&[(5, 2)]));
        let (hashes, records) = named(&list).unwrap();
        assert_eq!(records, 2);
        assert_eq!(hashes, HashSet::from([1, 2]));
    }

    #[test]
    fn a_list_with_shader_bytes_is_refused() {
        let mut list = LIST_TAG.to_vec();
        list.extend(record(&[(0, 1)]));
        list.extend_from_slice(b"..DXBC..");
        assert!(named(&list).is_err());
        assert!(named(b"NOTALIST").is_err());
    }

    #[test]
    fn a_short_hash_is_the_digests_first_eight_bytes() {
        let full = blake3::hash(b"abc");
        assert_eq!(short(b"abc").to_be_bytes(), full.as_bytes()[..8]);
    }
}
