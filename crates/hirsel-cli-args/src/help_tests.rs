use crate::Action;

/// A stale discovery command on the first help screen sends a newcomer to a refusal, so
/// every example line there must parse as written.
#[test]
fn every_start_here_command_on_the_first_help_screen_parses() {
    let mut commands = 0;
    for line in crate::help_text::START_HERE.lines() {
        let Some(example) = line.trim_start().strip_prefix("hirsel ") else {
            continue;
        };
        let example = example.split("  ").next().unwrap();
        let mut words = Vec::new();
        for (i, part) in example.split('"').enumerate() {
            if i % 2 == 1 {
                words.push(part.to_owned());
            } else {
                words.extend(part.split_ascii_whitespace().map(str::to_owned));
            }
        }
        match crate::parse(words) {
            Ok(Action::Invoke(_) | Action::Help(Some(_))) => commands += 1,
            Ok(_) => panic!("`hirsel {example}` does not select a command"),
            Err(error) => panic!("`hirsel {example}`: {error}"),
        }
    }
    assert!(
        commands > 0,
        "no example commands found on the first help screen"
    );
}
