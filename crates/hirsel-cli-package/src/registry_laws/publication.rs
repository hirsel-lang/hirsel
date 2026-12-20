use super::*;

pub fn publication_dependency(
    cache: &Path,
) -> (
    hirsel_core_resolve::PackageManifest,
    impl FnOnce(&Path) + use<>,
) {
    let (id, root, encoded) = content();
    let server = Server::start();
    let transport = server.transport();
    let routes = routes();
    let path = frame_path(root);
    server.serve(&path, compress(&encoded, 1, false));
    server.serve(
        "/status/checkpoint",
        checkpoint(0, Sha256::digest([]).into()),
    );
    let client = Client::new(&routes, routes.for_name(TARGET).unwrap(), &transport, cache);
    let status = client.status_replay(NOW, None).unwrap();
    let library = client.frame(&status, &id, root, |_| Ok(())).unwrap();
    let archive = hirsel_pkg::package_content::PackageArchive {
        head: root,
        entries: [(root, library)].into(),
        docs: None,
    };
    let dependency = hirsel_pkg::package_dir::PackageDir::from_archive(
        &archive,
        hirsel_core_driver::installation::installed_packages,
    )
    .unwrap()
    .package;
    let deny_fresh = move |fresh_cache: &Path| {
        let (row, intent) = signed_takedown(
            ALPHA,
            "fixture.test/tenant",
            root.0,
            json!(null),
            "removed",
            3,
        );
        let row = serde_json::to_vec(&row).unwrap();
        let hash = Sha256::new()
            .chain_update([0])
            .chain_update(&row)
            .finalize();
        let mut tile = u16::try_from(row.len()).unwrap().to_be_bytes().to_vec();
        tile.extend(row);
        server.serve(&format!("/e/{}", hex(&Sha256::digest(&intent))), intent);
        server.serve("/status/checkpoint", checkpoint(1, hash.into()));
        server.serve("/status/tile/entries/000.p/1", tile);
        assert!(server.take().contains(&path));
        let fresh = Client::new(
            &routes,
            routes.for_name(TARGET).unwrap(),
            &transport,
            fresh_cache,
        );
        let status = fresh.status_replay(NOW, None).unwrap();
        let refusal = fresh
            .frame(&status, &id, root, |_| Ok(()))
            .err()
            .expect("takedown refuses");
        assert!(refusal.to_string().contains("taken down"), "{refusal}");
        assert!(!server.take().contains(&path));
    };
    (dependency, deny_fresh)
}
