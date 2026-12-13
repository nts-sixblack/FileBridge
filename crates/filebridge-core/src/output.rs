use super::*;
use std::io::{Read, Write};
use tempfile::TempDir;
use zip::{write::FileOptions, ZipWriter};
#[derive(Clone, Serialize, Debug)]
pub struct Report {
    pub failed: Vec<String>,
    pub skipped: Vec<String>,
    pub saved: usize,
    pub incomplete: bool,
    pub path: PathBuf,
}
pub struct Pending {
    _temp: TempDir,
    result: PathBuf,
    pub report: Report,
}
impl Pending {
    pub fn publish(&self) -> Result<()> {
        let to = &self.report.path;
        ensure!(
            !to.try_exists()?,
            "That name is taken. Choose another output name."
        );
        #[cfg(target_os = "macos")]
        {
            use std::{ffi::CString, os::unix::ffi::OsStrExt};
            let a = CString::new(self.result.as_os_str().as_bytes())?;
            let b = CString::new(to.as_os_str().as_bytes())?;
            // Both C strings remain live throughout this exclusive same-volume rename.
            if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_EXCL) } != 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            #[link(name = "kernel32")]
            extern "system" {
                fn MoveFileW(a: *const u16, b: *const u16) -> i32;
            }
            let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
            let a = wide(&self.result);
            let b = wide(to);
            // MoveFileW refuses existing destinations. Both paths are NUL-terminated.
            if unsafe { MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        bail!("Unsupported platform");
        Ok(())
    }
}
fn hash_file(mut r: impl Read, cancel: &dyn Fn() -> bool) -> Result<blake3::Hash> {
    let mut h = blake3::Hasher::new();
    let mut buf = [0; 65536];
    loop {
        ensure!(!cancel(), "Cancelled");
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize())
}
fn transfer(
    mut r: impl Read,
    mut w: impl Write,
    e: &Entry,
    cancel: &dyn Fn() -> bool,
) -> Result<blake3::Hash> {
    let mut h = blake3::Hasher::new();
    let mut crc = crc32fast::Hasher::new();
    let mut count = 0;
    let mut buf = [0; 65536];
    loop {
        ensure!(!cancel(), "Cancelled");
        let n = r.read(&mut buf).context("Source read failed")?;
        if n == 0 {
            break;
        }
        count += n as u64;
        ensure!(count <= e.size, "Unexpected expanded size");
        h.update(&buf[..n]);
        crc.update(&buf[..n]);
        w.write_all(&buf[..n]).context("Destination write failed")?;
    }
    ensure!(
        count == e.size && e.crc.is_none_or(|v| v == crc.finalize()),
        "Source integrity check failed"
    );
    Ok(h.finalize())
}
fn verify_zip(
    path: &Path,
    expected: &[(String, Option<blake3::Hash>)],
    cancel: &dyn Fn() -> bool,
) -> Result<()> {
    let mut z = ZipArchive::new(File::open(path)?)?;
    ensure!(z.len() == expected.len(), "Export count mismatch");
    for (i, (name, hash)) in expected.iter().enumerate() {
        let mut f = z.by_index(i)?;
        ensure!(f.name() == name, "Export name mismatch");
        if let Some(h) = hash {
            ensure!(&hash_file(&mut f, cancel)? == h, "Export content mismatch");
        }
    }
    Ok(())
}
pub fn prepare(
    input: &Scan,
    job: &Job,
    cancel: &dyn Fn() -> bool,
    progress: &dyn Fn(usize, usize),
) -> Result<Pending> {
    names::validate(&input.entries, &job.choices)?;
    ensure!(
        names::valid(&job.title) && !job.title.contains('/'),
        "Choose a valid output name"
    );
    let dest = job.destination.canonicalize()?;
    ensure!(
        dest.is_dir() && (input.archive || !dest.starts_with(&input.source)),
        "Choose a destination outside the source folder"
    );
    let target = dest.join(if job.zip {
        format!("{}.zip", job.title)
    } else {
        job.title.clone()
    });
    ensure!(
        !target.try_exists()?,
        "The output name already exists. Please change it."
    );
    ensure!(
        scan(input.source.clone())? == *input,
        "Input changed. Scan again."
    );
    let temp = tempfile::Builder::new()
        .prefix(".filebridge-")
        .tempdir_in(dest)?;
    let stage_path = temp.path().to_owned();
    build(input, job, cancel, progress, temp, target).with_context(|| {
        if stage_path.try_exists().unwrap_or(true) || !stage_path.parent().is_some_and(Path::is_dir)
        {
            format!(
                "Check for incomplete temporary files at {} when the drive is available",
                stage_path.display()
            )
        } else {
            "Output not saved".into()
        }
    })
}
fn build(
    input: &Scan,
    job: &Job,
    cancel: &dyn Fn() -> bool,
    progress: &dyn Fn(usize, usize),
    temp: TempDir,
    target: PathBuf,
) -> Result<Pending> {
    let root = temp.path().join("files");
    fs::create_dir(&root)?;
    let zip_path = temp.path().join("output.zip");
    let mut writer = if job.zip {
        Some(ZipWriter::new(File::create_new(&zip_path)?))
    } else {
        None
    };
    let mut archive = if input.archive {
        Some(archive::open(&input.source)?)
    } else {
        None
    };
    let mut report = Report {
        failed: vec![],
        skipped: vec![],
        saved: 0,
        incomplete: input.entries.iter().any(|e| e.blocked),
        path: target,
    };
    let mut expected = Vec::new();
    for (id, (e, c)) in input.entries.iter().zip(&job.choices).enumerate() {
        ensure!(!cancel(), "Cancelled");
        progress(id, input.entries.len());
        if !c.keep {
            report.skipped.push(format!(
                "{} — {}",
                e.original,
                if e.blocked {
                    e.notes[0].as_str()
                } else {
                    "Excluded"
                }
            ));
            continue;
        }
        let file = root.join(&c.name);
        if e.dir {
            if let Some(w) = writer.as_mut() {
                w.add_directory(&c.name, FileOptions::default())?;
                expected.push((format!("{}/", c.name), None));
            } else {
                fs::create_dir_all(file)?;
            }
            continue;
        }
        let hash = if let Some(z) = archive.as_mut() {
            // Keep incomplete entries out of the output ZIP until their checksum passes.
            let buffer = temp.path().join("entry");
            let stage_path = if job.zip { &buffer } else { &file };
            let mut stage = File::create_new(stage_path)?;
            let result = transfer(
                z.by_index(e.index.context("Missing entry")?)?,
                &mut stage,
                e,
                cancel,
            );
            let hash = match result {
                Ok(h) => h,
                Err(err)
                    if !cancel()
                        && matches!(
                            err.to_string().as_str(),
                            "Source read failed" | "Source integrity check failed"
                        ) =>
                {
                    drop(stage);
                    fs::remove_file(stage_path)?;
                    report.incomplete = true;
                    report.failed.push(format!("{} — {err}", e.original));
                    continue;
                }
                Err(err) => return Err(err),
            };
            stage.sync_all()?;
            drop(stage);
            if let Some(w) = writer.as_mut() {
                w.start_file(
                    &c.name,
                    FileOptions::default().large_file(e.size >= 4_000_000_000),
                )?;
                ensure!(
                    transfer(File::open(stage_path)?, w, e, cancel)? == hash,
                    "Staging mismatch"
                );
                fs::remove_file(stage_path)?;
            }
            hash
        } else {
            let path = input.source.join(&e.original);
            ensure!(
                path.canonicalize()? == path && !link(&fs::symlink_metadata(&path)?),
                "Source path changed"
            );
            let src = File::open(path)?;
            if let Some(w) = writer.as_mut() {
                w.start_file(
                    &c.name,
                    FileOptions::default().large_file(e.size >= 4_000_000_000),
                )?;
                transfer(src, w, e, cancel)?
            } else {
                let mut dst = File::create_new(&file)?;
                let hash = transfer(src, &mut dst, e, cancel)?;
                dst.sync_all()?;
                hash
            }
        };
        if job.deep && !job.zip {
            ensure!(
                hash_file(File::open(file)?, cancel)? == hash,
                "Deep verification failed"
            );
        }
        expected.push((c.name.clone(), Some(hash)));
        report.saved += 1;
    }
    if !report.failed.is_empty() && report.saved == 0 {
        bail!("No files passed verification: {}", report.failed.join(", "))
    }
    if let Some(mut w) = writer {
        w.finish()?.sync_all()?;
        drop(w);
        verify_zip(&zip_path, &expected, cancel)?;
    }
    ensure!(!cancel(), "Cancelled");
    progress(input.entries.len(), input.entries.len());
    Ok(Pending {
        _temp: temp,
        result: if job.zip { zip_path } else { root },
        report,
    })
}
