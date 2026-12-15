use super::*;
use crate::guest::Node;
use crate::image::BlockImage;

fn invalid() -> ReadFault {
    ReadFault::resource(ErrorKind::Invalid("validation report"))
}

#[derive(Clone, Copy)]
struct Place<'a> {
    plan: &'a Plan,
    block: usize,
    offset: usize,
    row: &'a Node,
    bytes: &'a [u8],
}

type Children<'a> = std::iter::Enumerate<std::slice::Iter<'a, BlockImage>>;

pub(super) fn read(plan: &Plan, image: &Image, diagnostics: usize) -> Result<Option<Report>> {
    let mut children = image.blocks.iter().enumerate();
    let (_, root) = children.next().ok_or_else(invalid)?;
    let result = Place {
        plan,
        block: 0,
        offset: 0,
        row: plan.nodes.get(plan.result).ok_or_else(invalid)?,
        bytes: &root.bytes,
    };
    let report = match result.case()? {
        ("Ok", Some(_)) => return Ok(None),
        ("Error", Some(report)) => report,
        _ => return Err(invalid()),
    };
    let outcome = match report.field("outcome")?.case()? {
        ("Invalid", None) => Outcome::Invalid,
        ("ValidatorFault", Some(site)) => Outcome::ValidatorFault(RuleSite {
            source: site.field("source")?.text(&mut children)?,
            span: site.field("span")?.span()?,
        }),
        ("Limit", Some(kind)) => {
            let name = kind.text(&mut children)?;
            let label = [
                "input bytes",
                "depth",
                "nodes",
                "collection length",
                "decoded bytes",
                "key comparisons",
                "diagnostics",
                "validation_steps",
                "validation_bytes",
                "activations",
            ]
            .into_iter()
            .find(|&s| s == name)
            .ok_or_else(invalid)?;
            Outcome::Limit(label)
        }
        _ => return Err(invalid()),
    };
    let issues = report
        .field("issues")?
        .list(&mut children, diagnostics, Place::issue)?;
    let truncated = match report.field("truncated")?.word(0, 1)? {
        0 => false,
        1 => true,
        _ => return Err(invalid()),
    };
    if children.next().is_some() {
        return Err(invalid());
    }
    Ok(Some(Report {
        outcome,
        issues,
        truncated,
    }))
}

impl<'a> Place<'a> {
    fn word(self, offset: u64, width: u64) -> Result<u64> {
        let start = usize::try_from(offset).map_err(|_| invalid())?;
        let n = usize::try_from(width).map_err(|_| invalid())?;
        let src = self
            .bytes
            .get(start..)
            .and_then(|b| b.get(..n))
            .ok_or_else(invalid)?;
        let mut word = [0; 8];
        word.get_mut(..n).ok_or_else(invalid)?.copy_from_slice(src);
        Ok(u64::from_le_bytes(word))
    }

    fn at(self, field: &Field) -> Result<Self> {
        let row = self.plan.nodes.get(field.node).ok_or_else(invalid)?;
        let start = usize::try_from(field.offset).map_err(|_| invalid())?;
        let size = usize::try_from(row.size).map_err(|_| invalid())?;
        Ok(Self {
            row,
            bytes: self
                .bytes
                .get(start..)
                .and_then(|b| b.get(..size))
                .ok_or_else(invalid)?,
            offset: self.offset.checked_add(start).ok_or_else(invalid)?,
            ..self
        })
    }

    fn field(self, name: &str) -> Result<Self> {
        let Construction::Record(fields) = &self.row.body else {
            return Err(invalid());
        };
        self.at(fields.iter().find(|f| f.name == name).ok_or_else(invalid)?)
    }

    fn case(self) -> Result<(&'a str, Option<Self>)> {
        let Construction::Sum { tag, cases } = &self.row.body else {
            return Err(invalid());
        };
        let index = match tag {
            Some(t) => case_of(t, self.word(t.offset, t.width)?) as usize,
            None => 0,
        };
        let (name, args) = cases.get(index).ok_or_else(invalid)?;
        Ok((
            name,
            match args.as_slice() {
                [] => None,
                [arg] => Some(self.at(arg)?),
                _ => return Err(invalid()),
            },
        ))
    }

    // Report blocks are emitted in field order. Consume each once and check
    // its unlinked parent and exact extent before trusting the element count.
    fn contents(self, children: &mut Children<'a>, stride: usize) -> Result<(usize, &'a [u8])> {
        let len = self.word(8, 8)?;
        if len != self.word(16, 8)? || stride == 0 {
            return Err(invalid());
        }
        if len == 0 {
            return Ok((0, &[]));
        }
        let size = usize::try_from(len)
            .ok()
            .and_then(|n| n.checked_mul(stride))
            .ok_or_else(invalid)?;
        let (block, child) = children.next().ok_or_else(invalid)?;
        if child.parent != Some((self.block, self.offset)) || child.bytes.len() != size {
            return Err(invalid());
        }
        Ok((block, &child.bytes))
    }

    fn text(self, children: &mut Children<'a>) -> Result<String> {
        let (_, bytes) = self.contents(children, 1)?;
        let mut out = storage(bytes.len())?;
        out.extend_from_slice(bytes);
        String::from_utf8(out).map_err(|_| invalid())
    }

    fn list<T>(
        self,
        children: &mut Children<'a>,
        cap: usize,
        read: fn(Self, &mut Children<'a>) -> Result<T>,
    ) -> Result<Vec<T>> {
        let Construction::List { item, .. } = self.row.body else {
            return Err(invalid());
        };
        let row = self.plan.nodes.get(item).ok_or_else(invalid)?;
        let stride = usize::try_from(row.size).map_err(|_| invalid())?;
        let (block, bytes) = self.contents(children, stride)?;
        let elements = bytes.chunks_exact(stride);
        if elements.len() > cap {
            return Err(invalid());
        }
        let mut out = storage(elements.len())?;
        for (i, bytes) in elements.enumerate() {
            out.push(read(
                Self {
                    row,
                    block,
                    offset: i * stride,
                    bytes,
                    ..self
                },
                children,
            )?);
        }
        Ok(out)
    }

    fn span(self) -> Result<Span> {
        let position = |name| u32::try_from(self.field(name)?.word(0, 8)?).map_err(|_| invalid());
        let span = Span {
            start: position("start")?,
            end: position("end")?,
        };
        if span.start > span.end {
            return Err(invalid());
        }
        Ok(span)
    }

    fn origin(self) -> Result<Origin> {
        let role = match self.field("role")?.case()? {
            ("Value", None) => Role::Value,
            ("Label", None) => Role::Label,
            ("MapKey", None) => Role::MapKey,
            ("Omitted", None) => Role::Omitted,
            ("DeclaredDefault", None) => Role::DeclaredDefault,
            _ => return Err(invalid()),
        };
        Ok(Origin {
            role,
            span: self.field("span")?.span()?,
        })
    }

    fn issue(self, children: &mut Children<'a>) -> Result<Issue> {
        Ok(Issue {
            code: self.field("code")?.text(children)?,
            message: self.field("message")?.text(children)?,
            path: self
                .field("path")?
                .list(children, usize::MAX, Place::text)?,
            primary: self.field("primary")?.origin()?,
            related: match self.field("related")?.case()? {
                ("Some", Some(place)) => Some(place.origin()?),
                ("None", None) => None,
                _ => return Err(invalid()),
            },
            hint: None,
            fix: None,
        })
    }
}
