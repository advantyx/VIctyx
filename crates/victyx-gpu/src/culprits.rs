//! VIctyx: replacement shaders whose compile lost the graphics device, left out from the next
//! start on.
//!
//! A driver's compiler that fails inside on a replacement takes the device with it
//! (`DXGI_ERROR_DRIVER_INTERNAL_ERROR`), and the pipelines are made again at every start: the
//! title would never get past its start screen. So each pipeline being made from a replacement
//! is known here ([`making`]) until the driver answers, and a device lost that way writes down
//! the replacements under the compiler ([`lost`]), each with its file's fingerprint. The next
//! start leaves those files out ([`Listed::holds`]) and the translation runs instead.
//!
//! Pipelines are made on many threads, so a replacement that only happened to be under the
//! compiler may be listed with the one at fault: it costs that program its replacement, never
//! the picture. A file of other bytes under the same name is tried again, and so is every one
//! once the list is deleted.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The list, in the cache folder (not in the pipelines' own, which Safe Mode replaces).
const NAME: &str = "replacements-left-out.txt";

/// The most replacements one loss lists: past this they say nothing about the one at fault.
const MOST: usize = 16;

/// A replacement: its program's hash and its stage.
type Program = (String, &'static str);

/// The replacements each thread has under the compiler, by the number of its [`Making`].
static UNDER: Mutex<(u64, BTreeMap<u64, Vec<Program>>)> = Mutex::new((0, BTreeMap::new()));

fn under() -> std::sync::MutexGuard<'static, (u64, BTreeMap<u64, Vec<Program>>)> {
    UNDER.lock().unwrap_or_else(|e| e.into_inner())
}

/// The driver is making a pipeline from replacements; dropped when it has answered.
pub(crate) struct Making(u64);

/// `programs`, the replacements of one pipeline, go to the driver's compiler now.
pub(crate) fn making(programs: Vec<Program>) -> Option<Making> {
    if programs.is_empty() {
        return None;
    }
    let mut under = under();
    under.0 += 1;
    let number = under.0;
    under.1.insert(number, programs);
    Some(Making(number))
}

impl Drop for Making {
    fn drop(&mut self) {
        under().1.remove(&self.0);
    }
}

/// Where the list is kept, if the run has a cache.
fn path() -> Option<PathBuf> {
    Some(crate::pipeline::cache_dir()?.parent()?.join(NAME))
}

/// The device was lost for `reason`. Where the driver failed inside, the replacements under
/// the compiler are written to the list: once a run, by the first thread that finds the loss.
pub(crate) fn lost(reason: windows::core::HRESULT) {
    if reason != windows::Win32::Graphics::Dxgi::DXGI_ERROR_DRIVER_INTERNAL_ERROR {
        return;
    }
    let programs: Vec<Program> = under().1.values().flatten().cloned().collect();
    if programs.is_empty() {
        return;
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Some(path) = path() else { return };
        let mut list = Listed::read(&path);
        for (hash, stage) in programs.into_iter().take(MOST) {
            if let Some(bytes) = crate::shader_replace::bytes(&hash, stage) {
                list.add(&hash, stage, bytes);
            }
        }
        match list.write(&path) {
            Ok(()) => tracing::error!(
                list = %path.display(),
                programs = %list.names(),
                "the graphics driver failed inside while it compiled replacement shaders: from the next start on the \
                 translated ones are used for these (delete the list to try them again)"
            ),
            Err(e) => tracing::error!(list = %path.display(), error = %e, "the list of replacement shaders to leave out was not written"),
        }
    });
}

/// The list: each replacement's `<hash>.<stage>` and its file's fingerprint.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Listed(BTreeMap<String, String>);

impl Listed {
    /// The run's list; empty without a cache or a list in it.
    pub(crate) fn of_the_run() -> Listed {
        path().map(|path| Listed::read(&path)).unwrap_or_default()
    }

    fn read(path: &Path) -> Listed {
        std::fs::read_to_string(path).map(|text| Listed::parse(&text)).unwrap_or_default()
    }

    fn parse(text: &str) -> Listed {
        let pair = |line: &str| {
            let (name, print) = line.trim().split_once(' ')?;
            (print.len() == 64).then(|| (name.to_owned(), print.to_owned()))
        };
        Listed(text.lines().filter_map(pair).collect())
    }

    fn add(&mut self, hash: &str, stage: &str, bytes: &[u8]) {
        self.0.insert(format!("{hash}.{stage}"), print(bytes));
    }

    /// Whether the replacement with these bytes is left out.
    pub(crate) fn holds(&self, hash: &str, stage: &str, bytes: &[u8]) -> bool {
        !self.0.is_empty() && self.0.get(&format!("{hash}.{stage}")).is_some_and(|p| *p == print(bytes))
    }

    fn names(&self) -> String {
        self.0.keys().map(String::as_str).collect::<Vec<_>>().join(", ")
    }

    /// Written beside and renamed, so a process that ends here leaves the old list or the new.
    fn write(&self, path: &Path) -> std::io::Result<()> {
        let text: String = self.0.iter().map(|(name, print)| format!("{name} {print}\n")).collect();
        let beside = path.with_extension("new");
        std::fs::write(&beside, text)?;
        std::fs::rename(&beside, path)
    }
}

fn print(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_replacement_is_left_out_until_its_file_changes() {
        let dir = std::env::temp_dir().join(format!("victyx-culprits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(NAME);
        assert_eq!(Listed::read(&path), Listed::default());
        let mut list = Listed::default();
        list.add("fb515ca95d694c18", "compute", b"one");
        list.write(&path).unwrap();
        list.add("1250dc0656b3c091", "pixel", b"two");
        list.write(&path).unwrap();
        let read = Listed::read(&path);
        assert_eq!(read, list);
        assert!(read.holds("fb515ca95d694c18", "compute", b"one"));
        assert!(!read.holds("fb515ca95d694c18", "compute", b"a later build"));
        assert!(!read.holds("fb515ca95d694c18", "pixel", b"one"));
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn lines_that_are_not_an_entry_are_passed_over() {
        assert_eq!(Listed::parse("\nabc\nabc def\n"), Listed::default());
    }

    #[test]
    fn a_pipeline_is_under_the_compiler_until_its_guard_goes() {
        let program: Program = ("00000000000000aa".to_owned(), "mesh");
        let there = |p: &Program| under().1.values().flatten().any(|q| q == p);
        assert!(making(Vec::new()).is_none());
        let guard = making(vec![program.clone()]);
        assert!(there(&program));
        drop(guard);
        assert!(!there(&program));
    }
}
