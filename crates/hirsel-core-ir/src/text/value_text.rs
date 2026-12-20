use super::*;

impl ReadMode {
    pub(super) fn keyword(self) -> &'static str {
        match self {
            Self::Bits => "read",
            Self::Take => "take",
            Self::DescriptorCode => "descriptor_code",
            Self::PackEntry => "pack_entry",
            Self::LocatorAt => "locator_at",
            Self::LocatorWidth => "locator_width",
        }
    }

    pub(super) fn parse_keyword(word: &str) -> Option<Self> {
        [
            Self::Bits,
            Self::Take,
            Self::DescriptorCode,
            Self::PackEntry,
            Self::LocatorAt,
            Self::LocatorWidth,
        ]
        .into_iter()
        .find(|mode| mode.keyword() == word)
    }
}

impl Line<'_> {
    pub(super) fn static_value(&mut self) -> R<StaticValue> {
        let case = if self.eat("case") {
            Some(self.num()?)
        } else {
            None
        };
        if case.is_some() || self.peek() == Some("[") {
            let fields = self.seq("[", "]", Self::static_value)?;
            Ok(StaticValue::Fields { case, fields })
        } else {
            Ok(StaticValue::Bits(self.num()?))
        }
    }
}
