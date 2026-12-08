//! Canonical SEM-10 schemas for typed host bindings.
use super::{Error, MAX_SCHEMA_DEPTH, Schema};
use serde_json::Value;

struct SchemaWriter {
    out: Vec<u8>,
    definitions: usize,
    key: bool,
}

impl SchemaWriter {
    fn count(&mut self, n: usize) -> Result<(), Error> {
        self.out.extend_from_slice(&u32::try_from(n)?.to_le_bytes());
        Ok(())
    }

    fn name(&mut self, name: &Value) -> Result<(), Error> {
        let name = name.as_str().ok_or("missing schema name")?;
        self.count(name.len())?;
        self.out.extend_from_slice(name.as_bytes());
        Ok(())
    }

    fn items<'a>(&mut self, v: &'a Value) -> Result<&'a [Value], Error> {
        let items = v.as_array().ok_or("missing schema items")?;
        self.count(items.len())?;
        Ok(items)
    }

    fn ty(&mut self, node: &Value, depth: usize) -> Result<(), Error> {
        if depth > MAX_SCHEMA_DEPTH {
            return Err("schema nesting exceeds limit".into());
        }
        let row = node.as_array().ok_or("invalid schema type")?;
        let (op, args) = row.split_first().ok_or("empty schema type")?;
        let op = u8::try_from(op.as_u64().ok_or("missing schema opcode")?)?;
        self.out.push(op);
        match (op, args) {
            (0..=13 | 20, []) => Ok(()),
            (14 | 16, [one]) => self.ty(one, depth + 1),
            (21, [one]) if self.key => self.ty(one, depth + 1),
            (15 | 17, [left, right]) => {
                self.ty(left, depth + 1)?;
                self.ty(right, depth + 1)
            }
            (18, [fields]) => {
                for field in self.items(fields)? {
                    self.ty(field, depth + 1)?;
                }
                Ok(())
            }
            (19, [index]) => {
                let index = usize::try_from(index.as_u64().ok_or("invalid schema reference")?)?;
                if index >= self.definitions {
                    return Err("schema definition reference out of bounds".into());
                }
                self.count(index)
            }
            _ => Err("invalid schema type operands".into()),
        }
    }

    fn member(&mut self, member: &Value) -> Result<(), Error> {
        let removed = member["removed"]
            .as_bool()
            .ok_or("missing schema tombstone")?;
        self.out.push(u8::from(removed));
        self.name(&member["name"])
    }

    fn definition(&mut self, d: &Value) -> Result<(), Error> {
        self.name(&d["name"])?;
        for arg in self.items(&d["arguments"])? {
            self.ty(arg, 0)?;
        }
        let kind = u8::try_from(d["kind"].as_u64().ok_or("invalid definition kind")?)?;
        self.out.push(kind);
        match kind {
            0 => {
                for f in self.items(&d["body"])? {
                    self.member(f)?;
                    self.ty(&f["type"], 0)?;
                }
            }
            1 => {
                for v in self.items(&d["body"])? {
                    self.member(v)?;
                    for f in self.items(&v["fields"])? {
                        self.ty(f, 0)?;
                    }
                }
            }
            2 => self.ty(&d["body"], 0)?,
            _ => return Err("invalid definition kind".into()),
        }
        Ok(())
    }
}

impl Schema {
    /// Write the canonical value or key schema used by `std.codec.schema`.
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        let mut writer = SchemaWriter {
            out: vec![if self.key { 4 } else { 3 }],
            definitions: self.definitions.len(),
            key: self.key,
        };
        writer.count(self.definitions.len())?;
        for d in &self.definitions {
            writer.definition(d)?;
        }
        writer.ty(&self.root, 0)?;
        Ok(writer.out)
    }
}
