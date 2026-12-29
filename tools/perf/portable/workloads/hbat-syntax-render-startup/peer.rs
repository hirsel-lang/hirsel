use bat::{Input, PagingMode, PrettyPrinter, WrappingMode};
use std::io::{self, Read, Write};

fn signal(expected: u8) {
    io::stdout().flush().unwrap();
    let mut byte = [0];
    io::stdin().read_exact(&mut byte).unwrap();
    assert_eq!(byte[0], expected);
}

fn main() {
    let stream = std::env::args().nth(1).unwrap() == "print";
    let inputs = ["rs", "c", "json", "toml", "sql", "py", "sh"].map(|ext| {
        let path = format!("inputs/warm.{ext}");
        let bytes = std::fs::read(&path).unwrap();
        (path, bytes)
    });
    let mut bat = PrettyPrinter::new();
    bat.paging_mode(PagingMode::Never)
        .wrapping_mode(WrappingMode::NoWrapping(true))
        .colored_output(true)
        .true_color(false)
        .theme("TwoDark")
        .term_width(120);
    let mut result = String::new();
    println!("ready");
    signal(b'!');
    for (name, bytes) in &inputs {
        bat.input(Input::from_bytes(bytes).name(name));
    }
    if stream {
        assert!(bat.print().unwrap());
    } else {
        assert!(bat.print_with_writer(Some(&mut result)).unwrap());
    }
    print!("\0");
    signal(b'?');
    io::stdout().write_all(result.as_bytes()).unwrap();
}
