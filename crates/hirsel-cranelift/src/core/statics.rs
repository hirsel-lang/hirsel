use super::*;
pub(super) fn define(
    object: &mut ObjectModule,
    input: &c::Module,
    layouts: &[hirsel_core_layout::RecipeRow],
    object_key: hirsel_core_ids::ContentHash,
) -> Result<Vec<cranelift_module::DataId>> {
    let mut statics = Vec::new();
    // A static's local name carries its object's key, so the linked image
    // holds each once and the resident link can place an edited static's
    // section by it (incremental_link::locate). A rebuilt object renames
    // them at the same length.
    let unit = object_key.to_string();
    for (i, data) in input.statics.iter().enumerate() {
        let id = object
            .declare_data(
                &format!("hirsel.core.static.{unit}.{i}"),
                Linkage::Local,
                false,
                false,
            )
            .map_err(error)?;
        let mut desc = DataDescription::new();
        let (align, bytes) = data.native(&input.types, layouts);
        desc.define(bytes.into_owned().into_boxed_slice());
        desc.set_align(u64::from(align));
        object.define_data(id, &desc).map_err(error)?;
        statics.push(id);
    }
    Ok(statics)
}
