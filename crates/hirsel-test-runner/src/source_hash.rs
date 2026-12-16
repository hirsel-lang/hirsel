use hirsel_core_driver::CheckProduct;
use hirsel_core_driver::prelude::*;
use hirsel_core_ids::DefPath;
use hirsel_core_ids::sha256::Sha256Writer;
use hirsel_core_syntax::Item;
use std::io::Write as _;

fn source_item<'a>(
    product: &'a CheckProduct,
    header: &hirsel_core_driver::Header,
) -> Option<Item<'a>> {
    let (_, source, item) = header.anchor;
    let file = product.files.iter().find(|file| file.file == source)?;
    Some(file.syntax.item(item as usize))
}

fn without_docs(item: &Item<'_>) -> String {
    let text = item.source_text();
    let mut from = 0;
    let mut content = String::with_capacity(text.len());
    for token in &item.tree.tokens[item.range.tokens.start as usize..item.range.tokens.end as usize]
    {
        if !token.kind.is_trivia()
            || token.span.start < item.file_offset
            || token.span.end > item.range.end
        {
            continue;
        }
        let start = (token.span.start - item.file_offset) as usize;
        let end = (token.span.end - item.file_offset) as usize;
        if text[start..end].starts_with("///") {
            content.push_str(&text[from..start]);
            from = end;
        }
    }
    content.push_str(&text[from..]);
    content
}

pub(crate) fn function_src(product: &CheckProduct, path: &DefPath) -> Option<String> {
    let header = product.source_header_row(product.source_header_id(path)?)?;
    let mut src = Sha256Writer::default();
    part(
        &mut src,
        without_docs(&source_item(product, header)?).as_bytes(),
    );
    Some(short(src))
}

pub(crate) fn part(hash: &mut Sha256Writer, bytes: &[u8]) {
    hash.write_all(&(bytes.len() as u64).to_le_bytes()).unwrap();
    hash.write_all(bytes).unwrap();
}

pub(crate) fn short(hash: Sha256Writer) -> String {
    hirsel_core_ids::hex::encode(&hash.finish()[..8])
}
