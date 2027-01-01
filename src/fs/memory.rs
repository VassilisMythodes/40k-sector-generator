//! A file tree in memory with the calls of `std::fs`, for the web page.
//!
//! Every file is held compressed. The maps of one default export are 2 GB of nearly
//! empty pixels, which would not fit in a page, and the same compressed bytes go
//! unchanged into a `.zip` download.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::{self, Error, ErrorKind, Read as _, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression, Crc};

/// The content of one file, compressed the way a `.zip` stores it.
#[derive(Clone)]
struct Packed {
    len: u64,
    crc: u32,
    data: Arc<[u8]>,
}

#[derive(Clone)]
struct Entry {
    /// Time of the last change, in milliseconds since 1970.
    time: u64,
    /// `None` for a folder.
    file: Option<Packed>,
}

/// Paths look like `/Projects/alpha/sectorforge.toml`. The root is the empty string and
/// has no entry of its own. Relative paths start at the root.
struct Disk {
    entries: BTreeMap<String, Entry>,
    changed: BTreeSet<String>,
}

static DISK: Mutex<Disk> = Mutex::new(Disk {
    entries: BTreeMap::new(),
    changed: BTreeSet::new(),
});

fn disk() -> MutexGuard<'static, Disk> {
    DISK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Every start of the page walks through all folders above every file, so a tiny `.zip` with
/// thousands of nested folders would delay each of them by half a minute.
const DEEPEST: usize = 32;

fn key(path: &Path) -> io::Result<String> {
    let text = path.to_str().ok_or(ErrorKind::InvalidInput)?;
    let mut parts = Vec::new();
    // Projects and commands from Windows also use `\`.
    for part in text.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            _ => parts.push(part),
        }
    }
    if parts.len() > DEEPEST {
        let why = "there are too many folders inside each other";
        return Err(Error::new(ErrorKind::InvalidInput, why));
    }
    Ok(parts.iter().map(|p| format!("/{p}")).collect())
}

fn now() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl Disk {
    /// Adds or replaces one entry, and adds the folders above it that are missing.
    fn insert(&mut self, key: &str, file: Option<Packed>) -> io::Result<()> {
        if key.is_empty() {
            return file.map_or(Ok(()), |_| Err(ErrorKind::IsADirectory.into()));
        }
        let folders = key.match_indices('/').skip(1).map(|(end, _)| &key[..end]);
        for folder in folders.chain(file.is_none().then_some(key)) {
            match self.entries.get(folder) {
                None => self.set(folder, None),
                Some(Entry { file: None, .. }) => {}
                Some(_) => return Err(ErrorKind::NotADirectory.into()),
            }
        }
        if file.is_some() {
            if matches!(self.entries.get(key), Some(Entry { file: None, .. })) {
                return Err(ErrorKind::IsADirectory.into());
            }
            self.set(key, file);
        }
        Ok(())
    }

    fn set(&mut self, key: &str, file: Option<Packed>) {
        let entry = Entry { time: now(), file };
        self.entries.insert(key.to_string(), entry);
        self.changed.insert(key.to_string());
    }

    fn get(&self, key: &str) -> io::Result<Entry> {
        if key.is_empty() {
            return Ok(Entry {
                time: 0,
                file: None,
            });
        }
        let entry = self.entries.get(key).cloned();
        entry.ok_or_else(|| Error::new(ErrorKind::NotFound, "no such file or folder"))
    }

    /// `key` itself and everything inside it.
    fn tree(&self, key: &str) -> Vec<(String, Entry)> {
        let inside = format!("{key}/");
        let own = self.entries.get_key_value(key);
        let children = self
            .entries
            .range(inside.clone()..)
            .take_while(|(k, _)| k.starts_with(&inside));
        own.into_iter()
            .chain(children)
            .map(|(k, e)| (k.clone(), e.clone()))
            .collect()
    }

    fn remove(&mut self, key: &str) {
        for (k, _) in self.tree(key) {
            self.entries.remove(&k);
            self.changed.insert(k);
        }
    }
}

// ── The calls of `std::fs` ──────────────────────────────────────────────────

/// A file being written. It appears on the disk, complete, when it is dropped.
pub struct File {
    key: String,
    crc: Crc,
    out: DeflateEncoder<Vec<u8>>,
}

impl File {
    pub fn create(path: impl AsRef<Path>) -> io::Result<Self> {
        let key = key(path.as_ref())?;
        // Reports a bad path here, as `std::fs` does, and not silently in `drop`.
        disk().insert(&key, Some(pack(b"")?))?;
        Ok(Self {
            key,
            crc: Crc::new(),
            out: DeflateEncoder::new(Vec::new(), Compression::fast()),
        })
    }
}

impl Write for File {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = self.out.write(bytes)?;
        self.crc.update(&bytes[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for File {
    fn drop(&mut self) {
        if self.out.try_finish().is_ok() {
            let packed = Packed {
                len: self.out.total_in(),
                crc: self.crc.sum(),
                data: self.out.get_ref()[..].into(),
            };
            let _ = disk().insert(&self.key, Some(packed));
        }
    }
}

pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    disk().insert(&key(path.as_ref())?, Some(pack(bytes.as_ref())?))
}

pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let entry = disk().get(&key(path.as_ref())?)?;
    let packed = entry.file.ok_or(ErrorKind::IsADirectory)?;
    let mut bytes = Vec::new();
    let too_large = |_| Error::new(ErrorKind::OutOfMemory, "the file is too large to be read");
    let len = packed.len.try_into().unwrap_or(usize::MAX);
    bytes.try_reserve_exact(len).map_err(too_large)?;
    DeflateDecoder::new(&packed.data[..]).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    let path = path.as_ref();
    // Settings can take 50 times their size in memory, and an error in them shows a whole line.
    const MOST: u64 = 8 << 20;
    let len = metadata(path)?.len();
    if len > MOST && path.extension().is_some_and(|e| e == "toml") {
        let [len, most] = [len, MOST].map(crate::human_bytes);
        let message = format!("the file has {len}; at most {most} are possible");
        return Err(Error::new(ErrorKind::OutOfMemory, message));
    }
    String::from_utf8(read(path)?).map_err(|e| Error::new(ErrorKind::InvalidData, e))
}

pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    disk().insert(&key(path.as_ref())?, None)
}

pub fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<u64> {
    let mut disk = disk();
    let entry = disk.get(&key(from.as_ref())?)?;
    let packed = entry.file.ok_or(ErrorKind::InvalidInput)?;
    let len = packed.len;
    disk.insert(&key(to.as_ref())?, Some(packed))?;
    Ok(len)
}

pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    let (from, to) = (key(from.as_ref())?, key(to.as_ref())?);
    let mut disk = disk();
    disk.get(&from)?;
    let tree = disk.tree(&from);
    disk.remove(&from);
    for (k, entry) in &tree {
        let moved = disk.insert(&format!("{to}{}", &k[from.len()..]), entry.file.clone());
        if moved.is_err() {
            disk.entries.extend(tree);
            return moved;
        }
    }
    Ok(())
}

pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
    let key = key(path.as_ref())?;
    let mut disk = disk();
    disk.get(&key)?.file.ok_or(ErrorKind::IsADirectory)?;
    disk.remove(&key);
    Ok(())
}

pub fn remove_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    let key = key(path.as_ref())?;
    let mut disk = disk();
    disk.get(&key)?;
    disk.remove(&key);
    Ok(())
}

pub struct Metadata {
    len: u64,
    dir: bool,
    time: u64,
}

impl Metadata {
    fn of(entry: &Entry) -> Self {
        Self {
            len: entry.file.as_ref().map_or(0, |f| f.len),
            dir: entry.file.is_none(),
            time: entry.time,
        }
    }

    #[allow(clippy::len_without_is_empty)] // `std::fs::Metadata` has none either
    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_dir(&self) -> bool {
        self.dir
    }

    pub fn is_file(&self) -> bool {
        !self.dir
    }

    pub fn modified(&self) -> io::Result<SystemTime> {
        Ok(SystemTime::UNIX_EPOCH + Duration::from_millis(self.time))
    }

    /// Time of the last change, in milliseconds since 1970.
    pub fn millis(&self) -> u64 {
        self.time
    }
}

pub fn metadata(path: impl AsRef<Path>) -> io::Result<Metadata> {
    Ok(Metadata::of(&disk().get(&key(path.as_ref())?)?))
}

pub struct DirEntry {
    path: PathBuf,
    entry: Entry,
}

impl DirEntry {
    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }

    pub fn file_name(&self) -> OsString {
        self.path.file_name().unwrap_or_default().to_os_string()
    }

    pub fn file_type(&self) -> io::Result<Metadata> {
        Ok(Metadata::of(&self.entry))
    }
}

pub fn read_dir(path: impl AsRef<Path>) -> io::Result<impl Iterator<Item = io::Result<DirEntry>>> {
    let path = path.as_ref();
    let folder = key(path)?;
    let disk = disk();
    if disk.get(&folder)?.file.is_some() {
        return Err(ErrorKind::NotADirectory.into());
    }
    let mut out = Vec::new();
    for (k, entry) in disk.tree(&folder) {
        let name = k[folder.len()..].trim_start_matches('/');
        if !name.is_empty() && !name.contains('/') {
            let path = path.join(name);
            out.push(Ok(DirEntry { path, entry }));
        }
    }
    Ok(out.into_iter())
}

// ── Moving files in and out of the page ─────────────────────────────────────

/// One entry as the page stores it: its time, then for a file its length, checksum and
/// compressed content.
fn to_record(entry: &Entry) -> Vec<u8> {
    let mut out = entry.time.to_le_bytes().to_vec();
    if let Some(file) = &entry.file {
        out.extend_from_slice(&file.len.to_le_bytes());
        out.extend_from_slice(&file.crc.to_le_bytes());
        out.extend_from_slice(&file.data);
    }
    out
}

fn from_record(record: &[u8]) -> Option<Entry> {
    let (time, rest) = record.split_first_chunk()?;
    let file = match rest.split_first_chunk() {
        None => None,
        Some((len, rest)) => {
            let (crc, data) = rest.split_first_chunk()?;
            Some(Packed {
                len: u64::from_le_bytes(*len),
                crc: u32::from_le_bytes(*crc),
                data: data.into(),
            })
        }
    };
    Some(Entry {
        time: u64::from_le_bytes(*time),
        file,
    })
}

pub fn list() -> Vec<(String, Metadata)> {
    let disk = disk();
    let all = disk.entries.iter();
    all.map(|(k, e)| (k.clone(), Metadata::of(e))).collect()
}

// Both make one record at a time, because the memory of a page never shrinks again.

/// Everything on the disk.
pub fn records() -> impl Iterator<Item = (String, Option<Vec<u8>>)> {
    let all = disk().entries.clone();
    all.into_iter().map(|(k, e)| (k, Some(to_record(&e))))
}

/// What changed since the last call. `None` marks an entry that is gone.
pub fn take_changes() -> impl Iterator<Item = (String, Option<Vec<u8>>)> {
    let mut disk = disk();
    let changed = std::mem::take(&mut disk.changed).into_iter();
    let entries = changed.map(|k| (disk.entries.get(&k).cloned(), k));
    let entries: Vec<_> = entries.collect();
    entries
        .into_iter()
        .map(|(e, k)| (k, e.as_ref().map(to_record)))
}

/// Puts back what [`records`] or [`take_changes`] returned. The change is reported by
/// [`take_changes`] only if `report` is set.
pub fn put_record(path: &str, record: Option<&[u8]>, report: bool) {
    let mut disk = disk();
    match record.and_then(from_record) {
        Some(entry) => {
            // Its folder may have been removed here while the sender was still writing into it.
            let _ = disk.insert(path.rsplit_once('/').map_or("", |(folder, _)| folder), None);
            disk.entries.insert(path.to_string(), entry);
        }
        None => drop(disk.entries.remove(path)),
    }
    if report {
        disk.changed.insert(path.to_string());
    }
}

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
const LOCAL_HEAD: usize = 30;
const CENTRAL_HEAD: usize = 46;

/// What the bytes from 128 up mean in names that are not UTF-8 (code page 437).
const OLD_LETTERS: &str = "\
    ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐\
    └┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";

fn bad_zip(why: &str) -> Error {
    Error::new(ErrorKind::InvalidData, why)
}

/// The folder at `path` as a `.zip`. The names in it start with the folder's own name.
pub fn zip(path: &str) -> io::Result<Vec<u8>> {
    let folder = key(Path::new(path))?;
    let above = folder.rfind('/').map_or(0, |at| at + 1);
    let tree = disk().tree(&folder);
    // Growing step by step would take three times the memory.
    let size = |(k, e): &(String, Entry)| {
        let data = e.file.as_ref().map_or(2, |f| f.data.len());
        LOCAL_HEAD + CENTRAL_HEAD + 2 * k.len() + data
    };
    let mut out = Vec::with_capacity(tree.iter().map(size).sum());
    let (mut central, mut count) = (Vec::new(), 0u16);
    for (k, entry) in tree {
        let name = &k[above..];
        let (name, file) = match entry.file {
            Some(file) => (name.to_string(), file),
            None => (format!("{name}/"), pack(b"")?),
        };
        let too_big = |_| bad_zip("too large for a .zip file");
        let mut head = Vec::new();
        for n in [20u16, 0x0800, 8, 0, 0x21] {
            head.extend_from_slice(&n.to_le_bytes()); // version, UTF-8 names, deflate, 1980-01-01
        }
        head.extend_from_slice(&file.crc.to_le_bytes());
        for n in [file.data.len() as u64, file.len, name.len() as u64] {
            head.extend_from_slice(&u32::try_from(n).map_err(too_big)?.to_le_bytes());
        }
        let offset = u32::try_from(out.len()).map_err(too_big)?;
        count = count
            .checked_add(1)
            .ok_or_else(|| bad_zip("too many files for a .zip file"))?;
        out.extend_from_slice(&LOCAL.to_le_bytes());
        out.extend_from_slice(&head);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&file.data);
        central.extend_from_slice(&CENTRAL.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&head);
        central.extend_from_slice(&[0; 10]); // no comment, disk 0, no attributes
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let offset = u32::try_from(out.len()).map_err(|_| bad_zip("too large for a .zip file"))?;
    out.extend_from_slice(&central);
    out.extend_from_slice(&END.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&[0; 2]);
    Ok(out)
}

fn pack(bytes: &[u8]) -> io::Result<Packed> {
    let mut out = DeflateEncoder::new(Vec::new(), Compression::fast());
    out.write_all(bytes)?;
    let mut crc = Crc::new();
    crc.update(bytes);
    Ok(Packed {
        len: bytes.len() as u64,
        crc: crc.sum(),
        data: out.finish()?.into(),
    })
}

/// Unpacks a `.zip` into the folder `into`, which takes the place of the only folder in the `.zip`
/// if there is just one. Nothing is written if any part of it is bad.
pub fn unzip(bytes: &[u8], into: &str) -> io::Result<()> {
    let broken = || bad_zip("this is not a complete .zip file");
    let part = |at: usize, len: usize| {
        let end = at.checked_add(len).ok_or_else(broken)?;
        bytes.get(at..end).ok_or_else(broken)
    };
    let u16_at = |at: usize| {
        Ok::<_, Error>(usize::from(u16::from_le_bytes([
            part(at, 2)?[0],
            part(at, 2)?[1],
        ])))
    };
    let u32_at = |at: usize| Ok::<_, Error>(u16_at(at)? | (u16_at(at + 2)? << 16));

    let end = (0..=bytes.len().saturating_sub(22))
        .rev()
        .take(1 << 16)
        .find(|at| bytes[*at..].starts_with(&END.to_le_bytes()))
        .ok_or_else(broken)?;
    let into = key(Path::new(into))?;
    let (count, mut at) = (u16_at(end + 10)?, u32_at(end + 16)?);
    let letters: Vec<char> = (0..128)
        .map(char::from)
        .chain(OLD_LETTERS.chars())
        .collect();
    let (mut files, mut total) = (Vec::new(), 0usize);
    for _ in 0..count {
        if u32_at(at)? != CENTRAL as usize {
            return Err(broken()); // also a .zip above 4 GB, which has a different layout
        }
        if u16_at(at + 8)? & 1 != 0 {
            return Err(bad_zip("this .zip file has a password"));
        }
        let (method, crc) = (u16_at(at + 10)?, u32_at(at + 16)? as u32);
        let (packed_len, len) = (u32_at(at + 20)?, u32_at(at + 24)?);
        let (name_len, start) = (u16_at(at + 28)?, u32_at(at + 42)?);
        // Without this, a small file that names the same data many times takes hours.
        total = total.saturating_add(packed_len);
        if total > bytes.len() {
            return Err(broken());
        }
        let name = part(at + CENTRAL_HEAD, name_len)?;
        let name = match std::str::from_utf8(name) {
            Ok(name) => name.to_string(),
            Err(_) => name.iter().map(|b| letters[usize::from(*b)]).collect(),
        };
        // Some Windows programs write the wrong kind of slash.
        let name = name.replace('\\', "/");
        at += CENTRAL_HEAD + name_len + u16_at(at + 30)? + u16_at(at + 32)?;
        if name.starts_with("__MACOSX/") {
            continue;
        }
        if name.split('/').any(|p| p == "..") {
            return Err(bad_zip("this .zip file points outside its own folder"));
        }
        if name.ends_with('/') {
            files.push((name, None));
            continue;
        }
        let start = start + LOCAL_HEAD + u16_at(start + 26)? + u16_at(start + 28)?;
        let data = part(start, packed_len)?;
        let packed = match method {
            0 => pack(data)?,
            8 => Packed {
                len: len as u64,
                crc,
                data: data.into(),
            },
            _ => {
                return Err(bad_zip(
                    "this .zip file uses an unknown kind of compression",
                ))
            }
        };
        let mut check = flate2::CrcReader::new(DeflateDecoder::new(&packed.data[..]));
        let read = io::copy(&mut check, &mut io::sink())?;
        if read != len as u64 || check.crc().sum() != crc {
            return Err(bad_zip("this .zip file is damaged"));
        }
        files.push((name, Some(packed)));
    }
    let top = files.first().and_then(|(name, _)| name.find('/'));
    let top = top.map_or("", |end| &files[0].0[..=end]);
    let top = if files.iter().all(|(name, _)| name.starts_with(top)) {
        top.len()
    } else {
        0
    };
    let place = |(name, file): (String, _)| {
        let path = format!("{into}/{}", &name[top..]);
        Ok((key(Path::new(&path))?, file))
    };
    let files: Vec<_> = files.into_iter().map(place).collect::<io::Result<_>>()?;
    let mut disk = disk();
    for (key, file) in files {
        disk.insert(&key, file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The disk is shared by all tests, so each one stays in its own folder.

    #[test]
    fn behaves_like_std_fs() {
        assert_eq!(read("/std/none").unwrap_err().kind(), ErrorKind::NotFound);
        write("/std/a/./b/../one.txt", "one").unwrap();
        assert_eq!(read_to_string("std/a/one.txt").unwrap(), "one");
        assert_eq!(read_to_string("std\\a\\one.txt").unwrap(), "one");
        assert!(metadata("/std/a").unwrap().is_dir());
        assert_eq!(metadata("/std/a/one.txt").unwrap().len(), 3);
        create_dir_all("/std/a/empty").unwrap();

        let mut names: Vec<_> = read_dir("/std/a")
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["empty", "one.txt"]);
        let not_a_folder = read_dir("/std/a/one.txt").err().unwrap();
        assert_eq!(not_a_folder.kind(), ErrorKind::NotADirectory);
        let under_a_file = write("/std/a/one.txt/two", "").unwrap_err();
        assert_eq!(under_a_file.kind(), ErrorKind::NotADirectory);
        assert_eq!(
            write("/std/a", "").unwrap_err().kind(),
            ErrorKind::IsADirectory
        );

        copy("/std/a/one.txt", "/std/a/two.txt").unwrap();
        rename("/std/a", "/std/b").unwrap();
        assert!(metadata("/std/a").is_err());
        assert_eq!(read_to_string("/std/b/two.txt").unwrap(), "one");
        remove_file("/std/b/two.txt").unwrap();
        assert!(metadata("/std/b/two.txt").is_err());
        remove_dir_all("/std/b").unwrap();
        assert!(metadata("/std/b/one.txt").is_err());
    }

    #[test]
    fn a_file_too_large_to_be_read_is_an_error() {
        for (file, len) in [("/huge.txt", u64::MAX), ("/huge.toml", 9 << 20)] {
            let mut packed = pack(b"x").unwrap();
            packed.len = len;
            disk().insert(file, Some(packed)).unwrap();
            let error = read_to_string(file).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::OutOfMemory);
            remove_file(file).unwrap();
        }
    }

    #[test]
    fn a_rename_that_fails_loses_nothing() {
        write("/keep/x.tmp", "new").unwrap();
        write("/keep/file", "").unwrap();
        create_dir_all("/keep/folder").unwrap();
        for to in ["/keep/folder", "/keep/file/x"] {
            assert!(rename("/keep/x.tmp", to).is_err());
            assert_eq!(read_to_string("/keep/x.tmp").unwrap(), "new");
        }
    }

    #[test]
    fn a_file_with_a_similar_name_is_not_inside_a_folder() {
        write("/near/map/a", "").unwrap();
        write("/near/map-2/b", "").unwrap();
        remove_dir_all("/near/map").unwrap();
        assert!(metadata("/near/map-2/b").is_ok());
    }

    #[test]
    fn records_carry_files_folders_and_removals() {
        write("/rec/one.txt", "one").unwrap();
        write("/rec/gone.txt", "").unwrap();
        remove_file("/rec/gone.txt").unwrap();
        let changes = take_changes().filter(|(path, _)| path.starts_with("/rec"));
        let changes: Vec<_> = changes.collect();
        let paths: Vec<_> = changes
            .iter()
            .map(|(p, r)| (p.as_str(), r.is_some()))
            .collect();
        assert_eq!(
            paths,
            [
                ("/rec", true),
                ("/rec/gone.txt", false),
                ("/rec/one.txt", true)
            ]
        );

        remove_dir_all("/rec").unwrap();
        for (path, record) in &changes {
            put_record(path, record.as_deref(), false);
        }
        assert!(metadata("/rec").unwrap().is_dir());
        assert_eq!(read_to_string("/rec/one.txt").unwrap(), "one");

        // A file can arrive after its folder was removed.
        let (path, record) = &changes[2];
        remove_dir_all("/rec").unwrap();
        put_record(path, record.as_deref(), false);
        assert_eq!(read_dir("/rec").unwrap().count(), 1);
    }

    #[test]
    fn a_zip_comes_back_unchanged() {
        write("/zip/alpha/data/ü.toml", "x = 1\n".repeat(1000)).unwrap();
        create_dir_all("/zip/alpha/empty").unwrap();
        let bytes = zip("/zip/alpha").unwrap();
        assert!(bytes.len() < 1000);
        unzip(&bytes, "/zip/copy").unwrap();
        let whole = read("/zip/alpha/data/ü.toml").unwrap();
        assert_eq!(read("/zip/copy/data/ü.toml").unwrap(), whole);
        assert!(metadata("/zip/copy/empty").unwrap().is_dir());

        // Cut short or damaged at any byte, it must report an error or still be right.
        for at in 0..bytes.len() {
            assert!(unzip(&bytes[..at], "/zip/cut").is_err());
            let mut bad = bytes.clone();
            bad[at] ^= 0x55;
            if unzip(&bad, "/zip/bad").is_ok() {
                for (path, meta) in list() {
                    if path.starts_with("/zip/bad/") && meta.len() > 0 {
                        assert_eq!(read(path).unwrap(), whole, "byte {at}");
                    }
                }
            }
        }
        assert!(metadata("/zip/cut").is_err());
    }

    #[test]
    fn a_zip_cannot_write_outside_its_folder() {
        write("/escape/aa/evil.txt", "x").unwrap();
        let mut bytes = zip("/escape/aa").unwrap();
        while let Some(at) = bytes.windows(3).position(|w| w == b"aa/") {
            bytes[at..at + 2].copy_from_slice(b"..");
        }
        assert!(unzip(&bytes, "/escape/in").is_err());
        assert!(metadata("/escape/evil.txt").is_err());
    }

    #[test]
    fn a_zip_with_too_many_nested_folders_is_refused() {
        write("/deep/a/first.txt", "x").unwrap();
        write(format!("/deep/a/{}", "zz".repeat(DEEPEST)), "x").unwrap();
        let mut bytes = zip("/deep/a").unwrap();
        while let Some(at) = bytes.windows(2).position(|w| w == b"zz") {
            bytes[at + 1] = b'/';
        }
        assert!(unzip(&bytes, "/deep/b").is_err());
        assert!(metadata("/deep/b").is_err());
    }

    #[test]
    fn old_names_in_a_zip_stay_different() {
        write("/old/a/1.txt", "one").unwrap();
        write("/old/a/2.txt", "two").unwrap();
        let mut bytes = zip("/old/a").unwrap();
        for (digit, letter) in [(b"/1", 0x8e), (b"/2", 0x99)] {
            while let Some(at) = bytes.windows(2).position(|w| w == digit) {
                bytes[at + 1] = letter;
            }
        }
        unzip(&bytes, "/old/b").unwrap();
        assert_eq!(read_to_string("/old/b/Ä.txt").unwrap(), "one");
        assert_eq!(read_to_string("/old/b/Ö.txt").unwrap(), "two");
        assert_eq!(OLD_LETTERS.chars().count(), 128);
    }

    #[test]
    fn a_zip_cannot_name_the_same_data_many_times() {
        let text: String = (0..2000).map(|n| n.to_string()).collect();
        write("/many/a.txt", text).unwrap();
        let bytes = zip("/many").unwrap();
        let at = bytes
            .windows(4)
            .position(|w| w == CENTRAL.to_le_bytes())
            .unwrap();
        let (data, rest) = bytes.split_at(at);
        let (names, end) = rest.split_at(rest.len() - 22);
        let mut end = end.to_vec();
        end[10] *= 3;
        let bad = [data, names, names, names, &end].concat();
        assert!(unzip(&bad, "/many2").is_err());
    }
}
