//! Minimal 100-column Wadler-Lindig layout engine for generated Hirsel SDK packages.

const WIDTH: usize = 100;
const INDENT: usize = 4;
const OVERFLOW: u8 = WIDTH as u8 + 1;

#[derive(Clone, Copy, Default)]
pub(super) struct LineHead {
    width: u8,
    stops: bool,
}

impl LineHead {
    fn then(self, next: Self) -> Self {
        if self.stops {
            return self;
        }
        Self {
            width: self.width.saturating_add(next.width).min(OVERFLOW),
            stops: next.stops,
        }
    }

    fn text(text: &str) -> Self {
        Self {
            width: text.chars().take(OVERFLOW as usize).count() as u8,
            stops: false,
        }
    }

    fn fits(self, column: usize) -> bool {
        column + self.width as usize <= WIDTH
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Doc(usize);

#[derive(Clone, Copy)]
pub(super) struct Hug {
    pub(super) body: Doc,
    pub(super) opening: Doc,
    pub(super) closing: Doc,
}

enum Layout<'a> {
    Empty,
    Text(&'a str),
    Concat(std::ops::Range<usize>),
    Nest(Doc),
    Line {
        flat: &'static str,
        lines: u8,
        force: bool,
    },
    BreakOnly(Doc),
    Group {
        body: Doc,
        hug: Option<Hug>,
    },
}

struct Entry<'a> {
    layout: Layout<'a>,
    flat: LineHead,
    broken: LineHead,
}

pub(super) struct Arena<'a> {
    entries: Vec<Entry<'a>>,
    children: Vec<Doc>,
}

impl<'a> Arena<'a> {
    pub(super) fn new() -> Self {
        Self {
            entries: vec![Entry {
                layout: Layout::Empty,
                flat: LineHead::default(),
                broken: LineHead::default(),
            }],
            children: Vec::new(),
        }
    }

    fn push(&mut self, layout: Layout<'a>, flat: LineHead, broken: LineHead) -> Doc {
        let id = Doc(self.entries.len());
        self.entries.push(Entry {
            layout,
            flat,
            broken,
        });
        id
    }

    pub(super) fn text(&mut self, text: &'a str) -> Doc {
        if text.is_empty() {
            return Doc::default();
        }
        let head = LineHead::text(text);
        self.push(Layout::Text(text), head, head)
    }

    pub(super) fn concat(&mut self, docs: impl IntoIterator<Item = Doc>) -> Doc {
        let start = self.children.len();
        self.children
            .extend(docs.into_iter().filter(|doc| *doc != Doc::default()));
        match self.children.len() - start {
            0 => return Doc::default(),
            1 => return self.children.pop().unwrap(),
            _ => {}
        }
        let mut flat = LineHead::default();
        let mut broken = LineHead::default();
        for doc in &self.children[start..] {
            let entry = &self.entries[doc.0];
            flat = flat.then(entry.flat);
            broken = broken.then(entry.broken);
        }
        self.push(Layout::Concat(start..self.children.len()), flat, broken)
    }

    pub(super) fn nest(&mut self, doc: Doc) -> Doc {
        let entry = &self.entries[doc.0];
        self.push(Layout::Nest(doc), entry.flat, entry.broken)
    }

    pub(super) fn soft(&mut self, flat: &'static str) -> Doc {
        let line = LineHead {
            width: 0,
            stops: true,
        };
        self.push(
            Layout::Line {
                flat,
                lines: 1,
                force: false,
            },
            LineHead::text(flat),
            line,
        )
    }

    pub(super) fn hard(&mut self, lines: u8) -> Doc {
        let line = LineHead {
            width: 0,
            stops: true,
        };
        self.push(
            Layout::Line {
                flat: "",
                lines,
                force: true,
            },
            line,
            line,
        )
    }

    pub(super) fn break_only(&mut self, doc: Doc) -> Doc {
        self.push(
            Layout::BreakOnly(doc),
            LineHead::default(),
            self.entries[doc.0].broken,
        )
    }

    pub(super) fn group(&mut self, body: Doc, hug: Option<Hug>) -> Doc {
        let flat = self.entries[body.0].flat;
        self.push(Layout::Group { body, hug }, flat, flat)
    }

    pub(super) fn render(&self, root: Doc) -> String {
        #[derive(Clone, Copy)]
        struct Task {
            doc: Doc,
            indent: usize,
            flat: bool,
            head: LineHead,
        }

        let mut stack: Vec<Task> = Vec::new();
        let mut out = String::new();
        let mut column = 0usize;
        let mut lines = 0u8;
        let mut space = false;

        let push_task = |stack: &mut Vec<Task>, doc: Doc, indent: usize, flat: bool| {
            let entry = &self.entries[doc.0];
            let head = if flat { entry.flat } else { entry.broken };
            let suffix = stack.last().map_or_else(LineHead::default, |t| t.head);
            stack.push(Task {
                doc,
                indent,
                flat,
                head: head.then(suffix),
            });
        };

        push_task(&mut stack, root, 0, false);

        while let Some(Task {
            doc, indent, flat, ..
        }) = stack.pop()
        {
            match &self.entries[doc.0].layout {
                Layout::Empty => {}
                Layout::Text(" ") => space = true,
                Layout::Text(text) => {
                    if lines != 0 || out.is_empty() {
                        if !out.is_empty() {
                            out.extend(std::iter::repeat_n('\n', lines as usize));
                        }
                        out.extend(std::iter::repeat_n(' ', indent));
                        column = indent;
                    } else if space {
                        out.push(' ');
                        column += 1;
                    }
                    lines = 0;
                    space = false;
                    out.push_str(text);
                    column += text.chars().count();
                }
                Layout::Concat(range) => {
                    for &child in self.children[range.clone()].iter().rev() {
                        push_task(&mut stack, child, indent, flat);
                    }
                }
                Layout::Nest(body) => push_task(&mut stack, *body, indent + INDENT, flat),
                Layout::Line {
                    flat: text,
                    lines: n,
                    force,
                } => {
                    if flat && !force {
                        space |= !text.is_empty();
                    } else {
                        lines = lines.max(*n);
                        space = false;
                    }
                }
                Layout::BreakOnly(body) => {
                    if !flat {
                        push_task(&mut stack, *body, indent, flat);
                    }
                }
                Layout::Group { body, hug } => {
                    if flat {
                        push_task(&mut stack, *body, indent, true);
                        continue;
                    }
                    let col = if lines != 0 || out.is_empty() {
                        indent
                    } else {
                        column + usize::from(space)
                    };
                    let suffix = stack.last().map_or_else(LineHead::default, |t| t.head);
                    let head = self.entries[body.0].flat;
                    if !head.stops && head.then(suffix).fits(col) {
                        push_task(&mut stack, *body, indent, true);
                    } else if let Some(hug) = hug
                        && !self.entries[hug.opening.0].flat.stops
                        && self.entries[hug.opening.0].flat.fits(col)
                        && self.entries[hug.closing.0].flat.then(suffix).fits(indent)
                    {
                        push_task(&mut stack, hug.body, indent, false);
                    } else {
                        push_task(&mut stack, *body, indent, false);
                    }
                }
            }
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out
    }
}
