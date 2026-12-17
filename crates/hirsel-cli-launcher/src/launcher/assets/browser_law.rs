#[test]
fn browser_reads_only_manifest_bytes_from_the_declared_root() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    let mut stager = AssetStager::new(&state);
    let body = b"reviewed";
    let files = manifest_of(&[("site/css/main.css", body)]);
    let id = Attempt { hi: 0, lo: 1 };
    stager.start(id, vec!["site".into()], files, None);
    assert!(stager.data(id, body).is_empty());
    let digest = staged_digest(stager.end(id), id);
    let generation: [u8; 32] = digest.as_slice().try_into().unwrap();
    let read = |root, path| browser_file(&state, &generation, root, path);
    assert_eq!(read("site", "css/main.css").as_deref(), Some(&body[..]));
    assert!(read("site", "../site/css/main.css").is_none());
    assert!(
        read("site/css", "main.css").is_none(),
        "undeclared asset root"
    );
    let dir = generations_dir(&state).join(hex::encode(&digest));
    make_tree_writable(&dir);
    let file = dir.join("tree/site/css/main.css");
    fs::remove_file(&file).unwrap();
    fs::write(&file, b"tampered").unwrap();
    assert!(read("site", "css/main.css").is_none());
    let other = tmp.path().join("other");
    fs::write(&other, body).unwrap();
    fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(other, &file).unwrap();
    assert!(read("site", "css/main.css").is_none());
}
