use super::{COMMANDS, CommandSpec, HELP};
use std::fmt::Write;

pub(super) fn find(name: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|command| command.name == name)
}

pub fn default_contract(command: &str) -> hirsel_host_tools::envelope::ContractMode {
    find(command).map_or(hirsel_host_tools::envelope::ContractMode::Read, |spec| {
        spec.contract
    })
}

pub(super) fn children(
    command: &CommandSpec,
) -> impl Iterator<Item = (&'static str, &'static CommandSpec)> {
    COMMANDS.iter().filter_map(move |child| {
        let suffix = child.name.strip_prefix(command.name)?.strip_prefix(' ')?;
        (!suffix.contains(' ')).then_some((suffix, child))
    })
}

pub(super) fn is_help(name: &str) -> bool {
    HELP.names.contains(&name)
}

/// The first screen of `hirsel help`: one runnable discovery command per line.
pub(super) const START_HERE: &str = "
Start here:
  hirsel explain index                 Task map: the guide, library and command for each job.

Find what you need:
  hirsel explain primer                Learn the language.
  hirsel docs search \"hot reload\"      Search installed guides, rules and symbols.
  hirsel docs show spec/cli#dev-loop   Read one result by ID or ID#anchor.
  hirsel help run --json               A command's flags and schema.
  hirsel inspect --std --filter json   Exact library signatures (--core for core).
  hirsel explain OWN-7                 The rule behind an error (all rules: --list).
  hirsel search decimal --registry     Packages to add from the registry.
  hirsel info hirsel.ai/decimal@1      A registry package's card, before hirsel add.
  Without the installed docs bundle, explain and inspect still work offline.
";

pub fn help(command: Option<&CommandSpec>) -> String {
    if let Some(command) = command {
        let mut result = format!(
            "Usage: hirsel {}\n\n{}\n\nOptions:\n",
            command.usage, command.description
        );
        command.schema.write_help(&mut result);
        if command.name == "add" {
            result.push('\n');
            result.push_str(super::ADD_SOURCES);
        }
        if children(command).next().is_some() {
            result.push_str("\nSubcommands:\n");
            for (_, child) in children(command) {
                result.push_str(&format!("  {}\n    {}\n", child.usage, child.description));
            }
        }
        result
    } else {
        let mut result = "Usage: hirsel <command> [options]\n       hirsel --version\n".to_owned();
        result.push_str(START_HERE);
        let top_level = COMMANDS
            .iter()
            .filter(|command| !command.name.contains(' '));
        for (heading, first_day) in [("First day", true), ("Other commands", false)] {
            writeln!(result, "\n{heading}:").unwrap();
            for command in top_level
                .clone()
                .filter(|command| command.first_day == first_day)
            {
                writeln!(result, "  {:<16} {}", command.name, command.description).unwrap();
            }
        }
        result.push_str("\nUse help <command>, <command> --help, or <command> -h for options.\n");
        result
    }
}
