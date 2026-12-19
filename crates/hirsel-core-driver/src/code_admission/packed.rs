//! Zstd-framed pooled closure packing and bounded streaming unpacking.
//! Packed chunks are stored under `ObjectKind::Body` in `CodeStore` and transferred
//! over the existing control socket protocol with zero wire-tag changes.
use super::{BodySource, ObjectKey, ObjectKind};
use crate::instances::BodyCode;
use hirsel_code_admission::code_store::CodeStore;
pub(crate) use hirsel_code_admission::packed::decode_pack;
#[cfg(test)]
pub(crate) use hirsel_code_admission::packed::decompress_pack;
use hirsel_core_ids::ContentHash;
use hirsel_core_ir::normal::PackedClosureBuilder;
use hirsel_core_ir::release_recipe::{BodyRef, ObjectRef};
use rustc_hash::FxHashSet;
use std::{collections::BTreeMap, io, io::Read, sync::Arc};

/// Zstd compression level for release closure pack chunks: fast to publish
/// (~15-30x reduction on pooled HIR closures) and fast to decompress on admission.
const PACK_ZSTD_LEVEL: i32 = 3;

/// Bound on raw uncompressed input bytes per pack chunk. Keeps peak
/// decompression working set bounded per chunk during streaming admission
/// and cold Place assembly.
pub(crate) use hirsel_code_admission::packed::PACK_CHUNK_RAW_CAP;

/// Mean raw input bytes per pack chunk. A chunk ends after a member whose own
/// body identity selects it, with probability proportional to the member's
/// raw size, so each boundary depends on that member alone: an edit changes
/// only the chunks that hold a changed member, and every other chunk keeps
/// its exact bytes and object.
const PACK_CHUNK_MEAN: u128 = 256 << 10;

/// Whether the chunk ends after the member with `body` and `raw` input bytes.
/// Members are ordered by body hash; its last word is independent of that order.
fn ends_chunk(body: ContentHash, raw: usize) -> bool {
    let word = u32::from_le_bytes(body.0[28..].try_into().expect("32-byte hash"));
    u128::from(word) * PACK_CHUNK_MEAN < (raw as u128) << 32
}

pub(crate) fn compress_pack(raw: &[u8]) -> io::Result<Vec<u8>> {
    hirsel_zstd::encode(raw, PACK_ZSTD_LEVEL)
}

pub(crate) type Payload = (BodyCode, Arc<[u8]>);

pub(crate) fn read(store: &CodeStore, kind: ObjectKind, object: ObjectRef) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    store.open(kind, object.hash)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
pub(crate) type PackItem = (ObjectRef, ObjectRef, Arc<[u8]>, Arc<[u8]>);

#[cfg(test)]
pub(crate) fn pack_body_bytes(
    store: &CodeStore,
    items: Vec<PackItem>,
) -> io::Result<(Vec<ObjectRef>, Vec<BodyRef>)> {
    let (mut pairs, payloads): (Vec<_>, BTreeMap<_, _>) = items
        .into_iter()
        .map(|(body, annex, code, sites)| {
            (
                BodyRef::loose(body, annex),
                (body.hash, (code.into(), sites)),
            )
        })
        .unzip();
    pairs.sort_unstable_by_key(|pair| pair.body.hash);
    let packs = pack_bodies_with(store, &mut pairs, payloads, None, |_, _| unreachable!())?;
    Ok((packs, pairs))
}

/// Chunks are contiguous in body-hash order. When one member changes,
/// recover its unchanged neighbours from the old chunk instead of repeating
/// specialization. Durable publications can reopen the old chunks. Cache
/// publications keep up to one chunk's raw budget in compressed frames so a
/// leaf edit needs no extra object reads. Missing frames fall back to the walk.
#[derive(Default)]
pub(crate) struct ChunkRanges {
    ends: Vec<ContentHash>,
    packs: Vec<ObjectRef>,
    frames: BTreeMap<ObjectKey, Arc<[u8]>>,
}

impl ChunkRanges {
    fn payload(&self, source: &BodySource, body: ObjectRef, annex: ObjectRef) -> Option<Payload> {
        let index = self.ends.partition_point(|end| *end < body.hash);
        self.packs.get(index)?;
        let pair = hirsel_core_ir::release_recipe::BodyRef {
            body,
            annex,
            pack: Some(index.try_into().ok()?),
        };
        // This is a hint, potentially from another store or an evicted
        // generation. Only the current publication decides both references.
        let sites = source.read_annex(&pair).ok()?;
        if ObjectKind::Annex.hash(&sites) != annex.hash {
            return None;
        }
        let bytes = source.read_body(&pair).ok()?;
        if ObjectKind::Body.hash(&bytes) != body.hash {
            return None;
        }
        crate::meter::trace::count("recipe neighbours unpacked", 1);
        Some((Arc::<[u8]>::from(bytes).into(), sites.into()))
    }
}

pub(crate) fn pack_bodies_with(
    store: &CodeStore,
    items: &mut [BodyRef],
    mut payloads: BTreeMap<ContentHash, Payload>,
    prepared: Option<(&BodySource, &FxHashSet<ContentHash>)>,
    mut load_missing: impl FnMut(ObjectRef, ObjectRef) -> io::Result<Payload>,
) -> io::Result<Vec<ObjectRef>> {
    let _phase = crate::meter::trace::span("recipe pack encode and store");
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let ranges = crate::working_sets::retaining().then(|| CHUNK_RANGES.previous_or_default());
    let keep_frames = ranges.is_some() && store.is_cache();
    let previous = ranges.as_ref().map(|slot| {
        let prior = std::mem::take(&mut *slot.lock().unwrap());
        let source = if keep_frames {
            BodySource::bundle(prior.frames.clone(), &prior.packs)
        } else {
            BodySource::store(store.clone(), None, &prior.packs)
        };
        (prior, source)
    });
    let mut load_missing = |body: ObjectRef, annex: ObjectRef| {
        #[cfg(test)]
        crate::meter::trace::count("recipe pack payload probes", 1);
        if let Some(payload) = payloads.remove(&body.hash) {
            return Ok(payload);
        }
        // Only a changed chunk reaches here. For an exact supplier-covered
        // pair the installation already holds the canonical wire bytes.
        if let Some((source, covered)) = prepared
            && covered.contains(&body.hash)
        {
            let code = source
                .read_verified(ObjectKind::Body, &body)
                .map_err(io::Error::other)?;
            let sites = source
                .read_verified(ObjectKind::Annex, &annex)
                .map_err(io::Error::other)?;
            crate::meter::trace::count("recipe neighbours prepared", 1);
            return Ok((Arc::<[u8]>::from(code).into(), sites.into()));
        }
        if let Some((prior, source)) = &previous
            && let Some(payload) = prior.payload(source, body, annex)
        {
            return Ok(payload);
        }
        load_missing(body, annex)
    };
    debug_assert!(
        items
            .windows(2)
            .all(|pair| pair[0].body.hash < pair[1].body.hash)
    );
    // Build the chunk boundaries before taking the store lock. The key
    // names the ordered body and annex references, never just the endpoints.
    let mut pending = Vec::new();
    let mut candidates = Vec::new();
    let mut refs = Vec::new();
    let mut finish = |range: std::ops::Range<usize>| {
        refs.clear();
        for BodyRef { body, annex, .. } in &items[range.clone()] {
            for object in [body, annex] {
                refs.extend_from_slice(&object.hash.0);
                refs.extend_from_slice(&object.len.to_le_bytes());
            }
        }
        let key = ContentHash::of_parts("hirsel.recipe-pack-members.v1", [refs.as_slice()]);
        let prior = crate::working_sets::PUBLISHED_PACKS
            .get(&key)
            .map(|object| {
                candidates.push(object);
                candidates.len() - 1
            });
        pending.push((range, key, prior));
    };
    let mut start = 0;
    let mut chunk_raw = 0usize;
    for (idx, BodyRef { body, annex, .. }) in items.iter().enumerate() {
        let raw = (body.len as usize).saturating_add(annex.len as usize);
        if start < idx && chunk_raw.saturating_add(raw) > PACK_CHUNK_RAW_CAP {
            finish(start..idx);
            start = idx;
            chunk_raw = 0;
        }
        chunk_raw = chunk_raw.saturating_add(raw);
        if ends_chunk(body.hash, raw) {
            finish(start..idx + 1);
            start = idx + 1;
            chunk_raw = 0;
        }
    }
    if start < items.len() {
        finish(start..items.len());
    }

    let present = store.republish_packs(&candidates)?;
    let mut chunks = Vec::with_capacity(pending.len());
    let mut frames = BTreeMap::new();
    let mut remaining = PACK_CHUNK_RAW_CAP;
    let mut reused = 0;
    for (range, key, prior) in pending {
        let (object, encoded) = if let Some(idx) = prior.filter(|&idx| present[idx]) {
            reused += 1;
            (candidates[idx], None)
        } else {
            let (object, encoded) = pack_chunk(store, &items[range.clone()], &mut load_missing)?;
            crate::working_sets::PUBLISHED_PACKS.insert(key, object);
            (object, Some(encoded))
        };
        if keep_frames && object.len <= remaining as u64 {
            let key = ObjectKey {
                kind: ObjectKind::Body,
                hash: object.hash,
            };
            let frame = encoded
                .map(Arc::<[u8]>::from)
                .or_else(|| previous.as_ref()?.0.frames.get(&key).cloned());
            if let Some(frame) = frame {
                remaining -= frame.len();
                frames.insert(key, frame);
            }
        }
        chunks.push((object, range));
    }
    crate::meter::trace::count("recipe packs republished", reused);
    if let Some(slot) = ranges {
        let (ends, packs) = chunks
            .iter()
            .map(|(pack, range)| (items[range.end - 1].body.hash, *pack))
            .unzip();
        *slot.lock().unwrap() = ChunkRanges {
            ends,
            packs,
            frames,
        };
    }
    chunks.sort_unstable_by_key(|(object, _)| object.hash);
    let mut packs = Vec::with_capacity(chunks.len());
    for (pack_idx, (object, range)) in chunks.into_iter().enumerate() {
        let pack_idx = u32::try_from(pack_idx).map_err(|_| io::Error::other("too many packs"))?;
        packs.push(object);
        for pair in &mut items[range] {
            pair.pack = Some(pack_idx);
        }
    }
    Ok(packs)
}

fn pack_chunk(
    store: &CodeStore,
    items: &[BodyRef],
    load_missing: &mut impl FnMut(ObjectRef, ObjectRef) -> io::Result<Payload>,
) -> io::Result<(ObjectRef, Vec<u8>)> {
    let mut builder = PackedClosureBuilder::default();
    let mut raw = 0u64;
    for &BodyRef { body, annex, .. } in items {
        let (code, sites) = load_missing(body, annex)?;
        builder
            .add_body(body.hash, &code.bytes(), &sites)
            .map_err(|e| io::Error::other(format!("pack body {}: {e}", body.hash)))?;
        raw += body.len + annex.len;
    }
    let encoded = compress_pack(&builder.encode())?;
    let object = store.put(ObjectKind::Body, &encoded)?;
    crate::meter::trace::count("recipe packs encoded", 1);
    crate::meter::trace::count("recipe pack raw bytes encoded", raw);
    Ok((object, encoded))
}

pub(crate) static CHUNK_RANGES: crate::working_sets::WorkingMemo<
    (),
    Arc<std::sync::Mutex<crate::code_admission::packed::ChunkRanges>>,
> = crate::working_sets::WorkingMemo::for_dev()
    .shed(crate::working_sets::Shed::FRONTEND_AND_RECIPES);

#[cfg(test)]
#[test]
fn prepared_neighbour_matches_cold_pack_and_refuses_stale_or_invalid_bytes() {
    use crate::code_admission::AdmissionError;
    use crate::test_fixtures::admission::Fixture;

    let fixture = Fixture::leaf();
    let pair = fixture.recipe.bodies[0];
    let key = |kind, hash| ObjectKey { kind, hash };
    let body = key(ObjectKind::Body, pair.body.hash);
    let annex = key(ObjectKind::Annex, pair.annex.hash);
    let code = Arc::<[u8]>::from(fixture.objects[&body].as_slice());
    let sites = Arc::<[u8]>::from(fixture.objects[&annex].as_slice());
    let cold = tempfile::tempdir().unwrap();
    let cold_store = CodeStore::new(cold.path());
    let (packs, _) = pack_body_bytes(
        &cold_store,
        vec![(pair.body, pair.annex, code.clone(), sites.clone())],
    )
    .unwrap();
    let publish = |bytes, positions| {
        let warm = tempfile::tempdir().unwrap();
        let store = CodeStore::new(warm.path());
        let source = BodySource::bundle([(body, bytes), (annex, positions)].into(), &[]);
        let covered = [pair.body.hash].into_iter().collect();
        let actual = pack_bodies_with(
            &store,
            &mut [pair],
            BTreeMap::new(),
            Some((&source, &covered)),
            |_, _| panic!("must not rematerialize a covered pair"),
        )?;
        assert_eq!(actual, packs);
        assert_eq!(
            read(&store, ObjectKind::Body, actual[0])?,
            read(&cold_store, ObjectKind::Body, packs[0])?,
        );
        Ok::<_, io::Error>(())
    };
    let mut stale = sites.to_vec();
    stale[0] ^= 1;
    let mut invalid = code.to_vec();
    invalid[0] ^= 1;
    for (error, expected) in [
        (
            publish(code.clone(), stale.into()).unwrap_err(),
            pair.annex.hash,
        ),
        (
            publish(invalid.into(), sites.clone()).unwrap_err(),
            pair.body.hash,
        ),
    ] {
        assert!(
            matches!(error.get_ref().and_then(|e| e.downcast_ref::<AdmissionError>()),
            Some(AdmissionError::Hash(hash)) if *hash == expected)
        );
    }
    publish(code, sites).unwrap();
}

#[cfg(test)]
#[test]
fn batch_reuse_refreshes_only_present_packs_and_rebuilds_an_eviction() {
    use crate::meter::trace;
    use crate::test_fixtures::admission::Fixture;
    // DevRequest changes process-wide compiler mode and working-set ownership.
    const CHILD: &str = "HIRSEL_TEST_PACK_EVICTION_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let case = std::thread::current();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", case.name().unwrap(), "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout);
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            result.status.success() && stdout.contains("1 passed"),
            "{stdout}{stderr}"
        );
        return;
    }
    let fixture = Fixture::leaf();
    let pair = fixture.recipe.bodies[0];
    let bytes =
        |kind, hash| Arc::<[u8]>::from(fixture.objects[&ObjectKey { kind, hash }].as_slice());
    let code = bytes(ObjectKind::Body, pair.body.hash);
    let sites = bytes(ObjectKind::Annex, pair.annex.hash);
    let dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(dir.path());
    let publish = |sites: Arc<[u8]>| {
        let _request = crate::working_sets::DevRequest::begin();
        trace::begin();
        let annex = ObjectRef {
            hash: ObjectKind::Annex.hash(&sites),
            len: sites.len() as u64,
        };
        let (packs, _) =
            pack_body_bytes(&store, vec![(pair.body, annex, code.clone(), sites)]).unwrap();
        assert_eq!(packs.len(), 1);
        (
            packs[0],
            trace::work("recipe packs encoded"),
            trace::work("recipe packs republished"),
        )
    };
    let (a, _, _) = publish(sites.clone());
    let path = store.path(ObjectKind::Body, a.hash);
    let original = std::fs::read(&path).unwrap();
    assert_eq!(publish(sites.clone()), (a, 0, 1));
    let mut changed = sites.to_vec();
    changed[0] ^= 1;
    let (b, encoded, reused) = publish(changed.into());
    assert_ne!(a, b);
    assert_eq!((encoded, reused), (1, 0));
    assert_eq!(publish(sites.clone()).0, a);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(publish(sites), (a, 1, 0));
    assert_eq!(std::fs::read(path).unwrap(), original);
}

#[cfg(test)]
pub(crate) fn edit_items(edited: usize) -> Vec<PackItem> {
    (0..64)
        .map(|i| {
            let src = format!(
                "core v1\nsig g0 = () -> ()\ninst n0 = app@1/main/f{i} [] []\nfn f0 = n0 g0 {{\nb0:\n  return\n}}\n"
            );
            let module = hirsel_core_ir::text::parse(&src).unwrap();
            let sources = hirsel_core_ir::source::SourceMap::default();
            let (encoded, _) = hirsel_core_ir::normal::encode_with_annex(
                &module,
                hirsel_core_ir::FuncId(0),
                &sources.positions(),
            );
            // Equal lengths keep the edited member's own cut decision.
            let annex = vec![u8::from(i == edited); 48 << 10];
            let body = ObjectRef {
                hash: ObjectKind::Body.hash(&encoded.bytes),
                len: encoded.bytes.len() as u64,
            };
            let annex_ref = ObjectRef {
                hash: ObjectKind::Annex.hash(&annex),
                len: annex.len() as u64,
            };
            (body, annex_ref, Arc::from(encoded.bytes), annex.into())
        })
        .collect()
}
