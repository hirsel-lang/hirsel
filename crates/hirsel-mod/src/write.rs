use crate::geometry::{
    Counts, DIGEST, Geometry, SectionId, block_digest, blocks_of, entry_bytes, fixup_bytes,
    partition_ranges,
};
use crate::{FIXUP, Fixup, HEADER, Image, MAGIC, SLOTS, SPAN};

impl Image {
    pub fn encode_ref(&self) -> Vec<u8> {
        self.clone().encode()
    }

    pub fn encode(self) -> Vec<u8> {
        self.try_encode().expect("invalid module image")
    }

    pub(crate) fn try_encode(mut self) -> Result<Vec<u8>, &'static str> {
        if !self.header.backend.admits_density(self.header.density) {
            return Err("module backend and density do not match");
        }
        if self.names.len() != self.spans.len() {
            return Err("a span without a name");
        }
        self.imports.sort_unstable();
        self.entries
            .sort_by_key(|e| (e.role == crate::EntryRole::LocalCallable, e.identity));
        self.text_fixups.sort_by_key(|f| f.site);
        self.data_fixups.sort_by_key(|f| f.site);
        let mut spans: Vec<_> = self.spans.into_iter().zip(self.names).collect();
        spans.sort_by_key(|(span, _)| span.start);

        let text = self.text.len();
        let data = SLOTS + self.data.len();
        let fixup_parts = |rows: &[Fixup], size| {
            partition_ranges(rows.len(), blocks_of(size), |i| rows[i].site as usize)
        };
        let text_parts = fixup_parts(&self.text_fixups, text)?;
        let data_parts = fixup_parts(&self.data_fixups, data)?;
        let span_parts =
            partition_ranges(spans.len(), blocks_of(text), |i| spans[i].0.start as usize)?;
        let counts = Counts {
            imports: self.imports.len(),
            entries: self.entries.len(),
            cfi: self.cfi.len(),
            sites: self.sites.len(),
            text_fixups: text_parts.iter().map(|r| r.len()).collect(),
            data_fixups: data_parts.iter().map(|r| r.len()).collect(),
            spans: span_parts.iter().map(|r| r.len()).collect(),
            names: span_parts
                .iter()
                .map(|r| spans[r.clone()].iter().map(|(_, name)| name.len()).sum())
                .collect(),
        };
        let header = self.header;
        let geometry = Geometry::new(header.density, text, data, counts)?;
        let file = geometry.file();
        let mut out = Vec::with_capacity(file.len);
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&(header.target.index() as u32).to_le_bytes());
        out.extend_from_slice(&[header.backend as u8, header.density as u8, 0, 0]);
        out.extend_from_slice(&header.policy.to_le_bytes());
        out.extend_from_slice(&header.abi.0);
        out.extend_from_slice(&header.compiler.0);
        out.extend_from_slice(&header.coreir.0);
        out.extend_from_slice(&header.text_align.to_le_bytes());
        out.extend_from_slice(&header.data_align.to_le_bytes());
        let encoded = geometry.encode();
        out.extend_from_slice(&(encoded.len() as u32).to_le_bytes());
        out.extend_from_slice(&(file.blocks as u32).to_le_bytes());
        debug_assert_eq!(out.len(), HEADER);
        out.extend_from_slice(&encoded);
        out.resize(file.len, 0);

        let start = |id: SectionId| file.sections[id as usize].0;
        for (id, skip, bytes) in [
            (SectionId::Text, 0, self.text),
            (SectionId::Data, SLOTS, self.data),
            (SectionId::Cfi, 0, self.cfi),
            (SectionId::Sites, 0, self.sites),
        ] {
            let at = start(id) + skip;
            out[at..at + bytes.len()].copy_from_slice(&bytes);
        }
        for (i, row) in self.imports.iter().enumerate() {
            let at = start(SectionId::Imports) + i * crate::IMPORT;
            out[at..at + crate::IMPORT].copy_from_slice(&row.to_le_bytes());
        }
        for (i, entry) in self.entries.iter().enumerate() {
            let at = start(SectionId::Entries) + i * crate::ENTRY;
            out[at..at + crate::ENTRY].copy_from_slice(&entry_bytes(entry));
        }
        for (id, parts, rows) in [
            (SectionId::TextFixups, text_parts, self.text_fixups),
            (SectionId::DataFixups, data_parts, self.data_fixups),
        ] {
            for ((offset, _), range) in geometry.part_layout(id).parts.into_iter().zip(parts) {
                let mut at = start(id) + offset;
                for row in &rows[range] {
                    out[at..at + FIXUP].copy_from_slice(&fixup_bytes(row));
                    at += FIXUP;
                }
            }
        }
        let records = geometry.part_layout(SectionId::Spans);
        let names = geometry.part_layout(SectionId::Names);
        for (p, range) in span_parts.into_iter().enumerate() {
            let mut at = start(SectionId::Spans) + records.parts[p].0;
            let base = start(SectionId::Names) + names.parts[p].0;
            let mut end = 0;
            for (span, name) in &spans[range] {
                out[base + end..base + end + name.len()].copy_from_slice(name.as_bytes());
                end += name.len();
                out[at..at + 4].copy_from_slice(&span.start.to_le_bytes());
                out[at + 4..at + 8].copy_from_slice(&span.length.to_le_bytes());
                out[at + 8..at + SPAN].copy_from_slice(&(end as u32).to_le_bytes());
                at += SPAN;
            }
        }
        for (i, (id, index, offset, len)) in file.blocks().enumerate() {
            let at = offset as usize;
            let digest = block_digest(id, index, offset, &out[at..at + len as usize]);
            let slot = file.front + i * DIGEST;
            out[slot..slot + DIGEST].copy_from_slice(&digest.0);
        }
        Ok(out)
    }
}

pub(crate) fn fixups(list: &[Fixup]) -> Vec<u8> {
    list.iter().flat_map(fixup_bytes).collect()
}
