//! Node.js, the companion and the extension travel inside the app, so that a
//! single file is all there is to download. scripts/make-windows-app.js packs
//! them; this unpacks them into a folder of their own for as long as the app
//! runs.
//!
//! The format is gzip around a list of files, each one
//!   u32 length of its path, the path (UTF-8, folders separated by "/"),
//!   u64 length of its contents, the contents,
//! all numbers little-endian, after the five bytes "OTPB" 1, and ending with a
//! path of length 0.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;

pub const MAGIC: &[u8; 5] = b"OTPB\x01";

/// What scripts/make-windows-app.js packed (empty in a build made without it, like `cargo test`'s).
static PAYLOAD: &[u8] = include_bytes!(env!("OTP_BRIDGE_PAYLOAD"));

/// Unpacks what this app carries into a new folder in the temporary folder,
/// and returns the folder. `remove` deletes it again.
pub fn unpack() -> Result<PathBuf, String> {
    if PAYLOAD.is_empty() {
        return Err("This copy of the app was built without OTP Bridge inside it. Build it with: npm run windows-app".into());
    }
    let dir = std::env::temp_dir().join(format!(
        "OTP Bridge {} {}",
        env!("CARGO_PKG_VERSION"),
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    if let Err(err) = unpack_into(PAYLOAD, &dir) {
        remove(&dir);
        return Err(format!(
            "OTP Bridge could not be unpacked into {}: {err}",
            dir.display()
        ));
    }
    Ok(dir)
}

pub fn remove(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

pub fn unpack_into(packed: &[u8], dir: &Path) -> io::Result<()> {
    let mut reader = GzDecoder::new(packed);
    let mut magic = [0u8; 5];
    reader.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(invalid("it is not in the expected format"));
    }
    loop {
        let name_length = read_u32(&mut reader)? as usize;
        if name_length == 0 {
            return Ok(());
        }
        if name_length > 4096 {
            return Err(invalid("a path is too long"));
        }
        let mut name = vec![0u8; name_length];
        reader.read_exact(&mut name)?;
        let name = String::from_utf8(name).map_err(|_| invalid("a path is not UTF-8"))?;
        let path = safe_path(dir, &name)
            .ok_or_else(|| invalid(&format!("the path {name:?} is not allowed")))?;
        let size = read_u64(&mut reader)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = fs::File::create(&path)?;
        let copied = io::copy(&mut (&mut reader).take(size), &mut file)?;
        if copied != size {
            return Err(invalid("it ends too early"));
        }
    }
}

/// `name` inside `dir`, or None if it would land anywhere else.
fn safe_path(dir: &Path, name: &str) -> Option<PathBuf> {
    let mut path = dir.to_path_buf();
    for part in name.split('/') {
        let plain =
            !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':', '\0']);
        if !plain {
            return None;
        }
        path.push(part);
    }
    Some(path)
}

fn read_u32(reader: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0u8; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_u64(reader: &mut impl Read) -> io::Result<u64> {
    let mut bytes = [0u8; 8];
    reader.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("the packed files are damaged: {why}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;

    fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
        gz.write_all(MAGIC).unwrap();
        for (name, contents) in files {
            gz.write_all(&(name.len() as u32).to_le_bytes()).unwrap();
            gz.write_all(name.as_bytes()).unwrap();
            gz.write_all(&(contents.len() as u64).to_le_bytes())
                .unwrap();
            gz.write_all(contents).unwrap();
        }
        gz.write_all(&0u32.to_le_bytes()).unwrap();
        gz.finish().unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "otp-bridge-payload-test-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn unpacks_files_into_their_folders() {
        let dir = scratch("ok");
        unpack_into(
            &pack(&[
                ("node.exe", b"MZ"),
                ("otp-bridge/companion/cli.js", b"'use strict';"),
            ]),
            &dir,
        )
        .unwrap();
        assert_eq!(fs::read(dir.join("node.exe")).unwrap(), b"MZ");
        assert_eq!(
            fs::read_to_string(dir.join("otp-bridge").join("companion").join("cli.js")).unwrap(),
            "'use strict';"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn refuses_paths_that_leave_the_folder() {
        for name in [
            "../evil.exe",
            "a/../../evil.exe",
            "/evil.exe",
            "C:/evil.exe",
            "a\\..\\evil.exe",
            "a//b",
        ] {
            let dir = scratch("bad");
            let err = unpack_into(&pack(&[(name, b"x")]), &dir).unwrap_err();
            assert!(err.to_string().contains("not allowed"), "{name}: {err}");
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn refuses_a_damaged_payload() {
        let dir = scratch("damaged");
        let mut packed = pack(&[("node.exe", &[7u8; 1000])]);
        packed.truncate(packed.len() / 2);
        assert!(unpack_into(&packed, &dir).is_err());
        assert!(unpack_into(b"not gzip at all", &dir).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
