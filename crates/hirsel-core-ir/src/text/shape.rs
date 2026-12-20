use super::*;

impl Line<'_> {
    pub(super) fn shape(&mut self) -> R<Shape> {
        use hirsel_core_layout::{Body as B, Case, FuncRef, Repr, Width};
        let repr = match self.next()? {
            "own" => Repr::Own,
            "resource" => Repr::Resource,
            "region" => Repr::Region,
            "scoped" => Repr::Scoped,
            "compact" => Repr::Compact(match self.next()? {
                "u16" => Width::U16,
                "u32" => Width::U32,
                "u64" => Width::U64,
                w => return Err(format!("bad compact width `{w}`")),
            }),
            r => return Err(format!("unknown representation `{r}`")),
        };
        let name = self.string()?;
        let carried = if self.eat("value") {
            Carried::Value(self.ty()?)
        } else if self.eat("nothing") {
            Carried::Nothing
        } else {
            Carried::Address
        };
        let finalizer = if self.eat("drop") {
            Some(FuncRef(self.id('f')?))
        } else {
            None
        };
        let clone = if self.eat("clone") {
            Some(FuncRef(self.id('f')?))
        } else {
            None
        };
        let codec = if self.eat("codec") {
            Some(FuncRef(self.id('f')?))
        } else {
            None
        };
        let key_codec = if self.eat("key_codec") {
            Some(FuncRef(self.id('f')?))
        } else {
            None
        };
        let grant = if self.eat("grant") { self.num()? } else { 0 };
        let send = self.eat("send");
        let held = if self.eat("held") {
            Some(self.field_ty()?)
        } else {
            None
        };
        let presentation = if self.eat("show") {
            hirsel_core_layout::show::Presentation {
                value: self.hint()?,
                fields: self.seq("[", "]", Self::hint)?,
            }
        } else {
            Default::default()
        };
        let body = if self.peek() == Some("|") {
            let mut cases = Vec::new();
            while self.eat("|") {
                let name = self.next()?.to_owned();
                cases.push(Case {
                    name,
                    fields: self.fields()?,
                });
            }
            B::Variant(cases)
        } else {
            B::Record(self.fields()?)
        };
        Ok(Shape {
            name,
            presentation,
            repr,
            carried,
            body,
            finalizer,
            clone,
            codec,
            key_codec,
            grant,
            send,
            held,
        })
    }
    fn hint(&mut self) -> R<hirsel_core_layout::show::Hint> {
        use hirsel_core_layout::show::Hint;
        Ok(match self.next()? {
            "layout" => Hint::Layout,
            "string" => Hint::String,
            "fixed" => Hint::Fixed(self.string()?),
            "element" => Hint::element(self.hint()?),
            other => return Err(format!("unknown presentation `{other}`")),
        })
    }
}
