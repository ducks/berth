//! Compare the exact files fdev packaged, independent of timestamps and tar order.
//! No archive paths are ever extracted to disk.
use super::*;
use std::io::Read;
use std::path::Component;

const LIMIT: u64 = 32 * 1024 * 1024;

#[derive(Default)]
struct Assets {
    files: BTreeMap<String, String>,
    bytes: u64,
}
impl Assets {
    fn add(&mut self, path: &Path, mut reader: impl Read, len: u64) -> Result<()> {
        ensure!(
            path.components().all(|c| matches!(c, Component::Normal(_)))
                && path.components().count() <= 16,
            "unsafe web asset"
        );
        let name = path.to_str().context("expected UTF-8 web asset name")?;
        ensure!(
            len <= LIMIT - self.bytes && self.files.len() < 1024,
            "website too large"
        );
        self.bytes += len;
        let mut data = Vec::new();
        reader.by_ref().take(len + 1).read_to_end(&mut data)?;
        ensure!(data.len() as u64 == len, "web asset length changed");
        if name == "index.html" {
            ensure!(
                !std::str::from_utf8(&data)?.trim().is_empty(),
                "empty website index"
            )
        }
        ensure!(
            self.files.insert(name.into(), build::hash(data)).is_none(),
            "duplicate web asset"
        );
        Ok(())
    }
    fn scan(&mut self, base: &Path, path: &Path) -> Result<()> {
        ensure!(
            path.strip_prefix(base)?.components().count() < 16,
            "website too deep"
        );
        for item in fs::read_dir(path)? {
            let p = item?.path();
            let meta = p.symlink_metadata()?;
            if meta.is_dir() {
                self.scan(base, &p)?
            } else {
                state::regular(&p)?;
                self.add(p.strip_prefix(base)?, File::open(&p)?, meta.len())?;
            }
        }
        Ok(())
    }
    fn digest(self) -> Result<String> {
        ensure!(
            self.files.contains_key("index.html"),
            "missing website/index.html"
        );
        Ok(build::hash(serde_json::to_vec(&self.files)?))
    }
}
pub fn local(path: &Path) -> Result<String> {
    ensure!(
        path.symlink_metadata()?.is_dir(),
        "expected website directory"
    );
    let mut assets = Assets::default();
    assets.scan(path, path)?;
    assets.digest()
}
pub fn remote(mut state: &[u8]) -> Result<String> {
    // freenet-website state has two length-prefixed sections (metadata and tar.xz).
    fn section<'a>(data: &mut &'a [u8]) -> Result<&'a [u8]> {
        let mut size = [0; 8];
        data.read_exact(&mut size)?;
        let (part, rest) = data
            .split_at_checked(usize::try_from(u64::from_be_bytes(size))?)
            .context("invalid website state")?;
        *data = rest;
        Ok(part)
    }
    ensure!(!section(&mut state)?.is_empty(), "missing website metadata");
    let compressed = section(&mut state)?;
    ensure!(state.is_empty(), "trailing website state");
    let decoder = xz2::read::XzDecoder::new_stream(
        compressed,
        xz2::stream::Stream::new_stream_decoder(128 << 20, 0)?,
    );
    let mut archive = tar::Archive::new(decoder.take(LIMIT * 2));
    let mut assets = Assets::default();
    for entry in archive.entries()? {
        let e = entry?;
        if e.header().entry_type().is_dir() {
            continue;
        }
        ensure!(
            e.header().entry_type().is_file(),
            "unexpected web archive entry"
        );
        let name = e.path()?.into_owned();
        let size = e.size();
        assets.add(&name, e, size)?;
    }
    let mut rest = archive.into_inner();
    std::io::copy(&mut rest, &mut std::io::sink())?;
    ensure!(rest.limit() > 0, "oversized archive");
    assets.digest()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries() -> Result<()> {
        let root = tempfile::tempdir()?;
        assert!(local(root.path()).is_err());
        fs::write(root.path().join("index.html"), "OK")?;
        local(root.path())?;
        std::os::unix::fs::symlink("/etc/passwd", root.path().join("link"))?;
        assert!(local(root.path()).is_err());
        for bytes in [vec![], vec![255; 64], vec![0; 16]] {
            assert!(remote(&bytes).is_err())
        }
        Ok(())
    }
}
