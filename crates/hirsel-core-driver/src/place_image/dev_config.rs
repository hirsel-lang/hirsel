pub use hirsel_core_check::dev_config::*;
#[path = "dev_config/projection.rs"]
mod projection;
pub use projection::Startup;
pub(super) use projection::project;

pub(super) fn bind(
    table: &mut hirsel_native_link::module_link::Binding,
    startup: Option<Startup>,
) -> Result<(), super::NativeStop> {
    use super::NativeStop;
    if let Some(checked) = startup {
        let binding = checked.binding;
        if table.table_type != Some(binding.table)
            || table
                .handoff
                .is_none_or(|(_, input, output)| input != binding.table || output != binding.output)
        {
            return Err(NativeStop::Entry(
                "development constructor differs from emitted table or handoff".into(),
            ));
        }
        table.dev = Some(binding);
    }
    Ok(())
}
