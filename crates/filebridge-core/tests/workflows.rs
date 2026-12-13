use filebridge_core::*;
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::tempdir;
use zip::{write::FileOptions, CompressionMethod, ZipWriter};

fn fixture(path: &Path, items: &[(&str, &str)]) {
    let mut z = ZipWriter::new(File::create(path).unwrap());
    for &(name, text) in items {
        z.start_file(
            name,
            FileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap();
}
fn settings(s: &Scan, dest: &Path, zip: bool, title: &str) -> Job {
    Job {
        destination: dest.into(),
        title: title.into(),
        zip,
        deep: true,
        choices: s
            .entries
            .iter()
            .map(|e| Choice {
                name: e.name.clone(),
                keep: e.keep,
            })
            .collect(),
    }
}
fn save(s: &Scan, dest: &Path, zip: bool, title: &str) -> PathBuf {
    let result = prepare(s, &settings(s, dest, zip, title), &|| false, &|_, _| {}).unwrap();
    assert!(result.report.failed.is_empty());
    result.publish().unwrap();
    result.report.path.clone()
}
#[test]
fn all_four_routes_preserve_content() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path();
    let source = dir.join("source");
    fs::create_dir_all(source.join("nested/empty")).unwrap();
    fs::write(source.join("nested/a.txt"), b"unique bytes").unwrap();
    fs::write(source.join(".DS_Store"), b"finder").unwrap();
    let s = scan(source.clone()).unwrap();
    let copy = save(&s, dir, false, "copy");
    let archive = save(&s, dir, true, "archive");
    let zip = scan(archive).unwrap();
    let recovered = save(&zip, dir, false, "recovered");
    let repack = save(&zip, dir, true, "repack");
    let verify = save(&scan(repack).unwrap(), dir, false, "verify");
    for path in [copy, recovered, verify] {
        assert_eq!(
            fs::read(path.join("nested/a.txt")).unwrap(),
            b"unique bytes"
        );
        assert!(!path.join(".DS_Store").exists());
        assert!(path.join("nested/empty").is_dir());
    }
    assert!(source.join(".DS_Store").exists());
}
#[test]
fn duplicates_survive_and_original_names_win() {
    let tmp = tempdir().unwrap();
    let input = tmp.path().join("test.zip");
    fixture(
        &input,
        &[
            ("Draft?.txt", "a"),
            ("Draft*.txt", "b"),
            ("Draft_.txt", "c"),
            ("Draft_.txt", "d"),
            ("CON.txt", "e"),
            ("report", "f"),
            ("Report", "g"),
            ("é", "h"),
            ("e\u{301}", "i"),
        ],
    );
    let s = scan(input).unwrap();
    let out = save(&s, tmp.path(), false, "safe");
    assert_eq!(fs::read_to_string(out.join("Draft_.txt")).unwrap(), "c");
    assert!(out.join("_CON.txt").exists());
    let mut content: Vec<_> = fs::read_dir(out)
        .unwrap()
        .map(|p| fs::read_to_string(p.unwrap().path()).unwrap())
        .collect();
    content.sort();
    assert_eq!(content.join(""), "abcdefghi");
}
#[test]
fn damage_is_isolated_and_requires_review() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("bad.zip");
    fixture(
        &path,
        &[("good", "keep"), ("bad", "damage"), ("../blocked", "skip")],
    );
    let mut data = fs::read(&path).unwrap();
    let i = data.windows(6).position(|x| x == b"damage").unwrap();
    data[i] = 0;
    fs::write(&path, data).unwrap();
    let s = scan(path).unwrap();
    for zip in [true, false] {
        let job = settings(&s, tmp.path(), zip, "partial");
        let stage = prepare(&s, &job, &|| false, &|_, _| {}).unwrap();
        assert_eq!(stage.report.saved, 1);
        assert_eq!(stage.report.failed.len(), 1);
        assert_eq!(stage.report.skipped.len(), 1);
        let dest = stage.report.path.clone();
        assert!(!dest.exists());
        drop(stage);
        assert!(!dest.exists());
        let stage = prepare(&s, &job, &|| false, &|_, _| {}).unwrap();
        stage.publish().unwrap();
        assert_eq!(scan(dest).unwrap().entries.len(), 1);
    }
}
#[test]
fn cancellation_edits_and_existing_names_never_overwrite() {
    let tmp = tempdir().unwrap();
    let input = tmp.path().join("test.zip");
    fixture(&input, &[("hello", "one"), ("world", "two")]);
    let s = scan(input.clone()).unwrap();
    let mut job = settings(&s, tmp.path(), false, "out");
    assert!(prepare(&s, &job, &|| true, &|_, _| {}).is_err());
    assert!(!tmp.path().join("out").exists());
    let stage = prepare(&s, &job, &|| false, &|_, _| {}).unwrap();
    fs::write(&stage.report.path, "untouched").unwrap();
    assert!(stage.publish().is_err());
    assert_eq!(fs::read_to_string(&stage.report.path).unwrap(), "untouched");
    job.title = "new".into();
    for bad in ["WORLD", "../x", "NUL.txt", "a/b"] {
        job.choices[0].name = bad.into();
        assert!(prepare(&s, &job, &|| false, &|_, _| {}).is_err());
    }
    job.choices[0].name = "hello".into();
    fixture(&input, &[("other", "changed")]);
    assert!(prepare(&s, &job, &|| false, &|_, _| {}).is_err());
}
#[cfg(unix)]
#[test]
fn no_follow() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("data");
    fs::create_dir(&dir).unwrap();
    std::os::unix::fs::symlink(tmp.path(), dir.join("link")).unwrap();
    fs::write(dir.join(".env"), "abc").unwrap();
    let s = scan(dir).unwrap();
    assert_eq!(s.entries.len(), 2);
    assert!(s.entries[1].blocked);
    assert!(s.entries[0].notes[0].contains("Sensitive"));
}

#[test]
fn rejects_out_of_bounds_directory_and_deep_paths() {
    let d = tempdir().unwrap();
    let file = d.path().join("limits.zip");
    fixture(&file, &[("file", "good")]);
    let mut data = fs::read(&file).unwrap();
    let n = data.len();
    data[n - 14..n - 12].copy_from_slice(&50001u16.to_le_bytes());
    data[n - 12..n - 10].copy_from_slice(&50001u16.to_le_bytes());
    fs::write(&file, data).unwrap();
    assert!(scan(file.clone()).is_err());
    fixture(&file, &[(&format!("{}ok", "a/".repeat(127)), "ok")]);
    assert!(scan(file.clone()).is_ok());
    fixture(&file, &[(&format!("{}too-deep", "a/".repeat(128)), "bad")]);
    assert!(scan(file).is_err());
}

#[test]
fn refuses_destination_inside_source_and_allows_fresh_retry() {
    let d = tempdir().unwrap();
    let input = d.path().join("files");
    fs::create_dir(&input).unwrap();
    fs::write(input.join("a"), b"content").unwrap();
    let s = scan(input.clone()).unwrap();
    let job = settings(&s, &input, true, "invalid");
    assert!(prepare(&s, &job, &|| false, &|_, _| {}).is_err());
    let job = settings(&s, d.path(), true, "retry");
    let stop = std::cell::Cell::new(false);
    assert!(prepare(&s, &job, &|| stop.get(), &|_, _| stop.set(true)).is_err());
    assert!(!d.path().join("retry.zip").exists());
    save(&s, d.path(), true, "retry");
}

#[cfg(target_os = "macos")]
#[test]
fn mac_native_extract() {
    let d = tempdir().unwrap();
    let input = d.path().join("files");
    fs::create_dir(&input).unwrap();
    fs::write(input.join("Photo?.png"), b"hello").unwrap();
    let output = save(&scan(input).unwrap(), d.path(), true, "ready");
    let extracted = d.path().join("native");
    assert!(std::process::Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(output)
        .arg(&extracted)
        .status()
        .unwrap()
        .success());
    assert_eq!(fs::read(extracted.join("Photo_.png")).unwrap(), b"hello");
}

#[test]
#[ignore = "Creates a temporary 256 MiB file for release measurements"]
fn large_round_trip() {
    let d = tempdir().unwrap();
    let input = d.path().join("files");
    fs::create_dir(&input).unwrap();
    let mut f = File::create(input.join("data.bin")).unwrap();
    let chunk = vec![97; 1024 * 1024];
    for _ in 0..256 {
        f.write_all(&chunk).unwrap()
    }
    drop(f);
    let output = save(&scan(input).unwrap(), d.path(), true, "ready");
    let folder = save(&scan(output).unwrap(), d.path(), false, "extracted");
    assert_eq!(
        fs::metadata(folder.join("data.bin")).unwrap().len(),
        256 * 1024 * 1024
    );
}
