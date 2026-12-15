//! Fixed-width projection for operand products only. Variable ranges,
//! pointers, calls and graph references are resolved by the enclosing writer.
use super::{RtOp, Wire};
use serde::ser::{self, Error as _, Serialize};

use std::collections::HashMap;
use std::sync::LazyLock;

// Products are serialized in declaration order. The sealed table owns
// the numeric tags, including the holes left by erased instructions.
fn index(kind: &str, name: &str) -> Option<u8> {
    type Tags = HashMap<&'static str, HashMap<&'static str, u8>>;
    static TAGS: LazyLock<Tags> = LazyLock::new(|| {
        let mut tags = Tags::new();
        for line in hirsel_data::guest::component_table()
            .lines()
            .skip_while(|line| !line.starts_with("Scalar "))
        {
            let mut fields = line.split_ascii_whitespace();
            let Some(group) = fields.next() else { continue };
            let mut row = HashMap::new();
            for (id, field) in fields.enumerate() {
                let name = field.split(['{', '(']).next().unwrap();
                if name != "-" {
                    assert!(
                        row.insert(name, u8::try_from(id).expect("one byte tag"))
                            .is_none()
                    );
                }
            }
            tags.insert(group, row);
            if group == "primitive" {
                break;
            }
        }
        tags
    });
    TAGS.get(kind)?.get(name).copied()
}

type Error = serde::de::value::Error;
type Result<T = ()> = std::result::Result<T, Error>;

impl Wire {
    pub(super) fn primitive(&mut self, op: RtOp) -> super::Result<()> {
        if let RtOp::Closed(id) = op {
            if hirsel_core_ir::CLOSED.get(id as usize) != Some(&"code.revision") {
                return Err("RtOp.Closed".into());
            }
            self.b(index("primitive", "ClosedRevision").ok_or("RtOp.Closed")?);
            return Ok(());
        }
        self.operand(&op)
    }

    pub(super) fn operand(&mut self, operand: &impl Serialize) -> super::Result<()> {
        operand.serialize(self).map_err(|e| e.to_string())
    }

    pub(super) fn instruction_tag(&mut self, name: &str) -> super::Result<()> {
        self.b(index("instruction", name).ok_or_else(|| format!("Inst.{name}"))?);
        Ok(())
    }

    fn variant(&mut self, kind: &str, ordinal: u32, name: &str) -> Result {
        let tag = match kind {
            "RtOp" => index("primitive", name).filter(|&id| id != 100),
            "Inst" => index("instruction", name),
            _ => index(kind, name).filter(|&id| u32::from(id) == ordinal),
        }
        .ok_or_else(|| Error::custom(format!("{kind}.{name}")))?;
        self.b(tag);
        Ok(())
    }
}

macro_rules! unsupported {
    ($($name:ident($ty:ty)),*) => {$(
        fn $name(self, _: $ty) -> Result { Err(Error::custom("Inst.Operand")) }
    )*};
}

impl<'a> ser::Serializer for &'a mut Wire {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = ser::Impossible<(), Error>;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = ser::Impossible<(), Error>;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;
    unsupported!(
        serialize_i8(i8),
        serialize_i16(i16),
        serialize_i32(i32),
        serialize_i64(i64),
        serialize_f32(f32),
        serialize_f64(f64),
        serialize_char(char),
        serialize_str(&str),
        serialize_bytes(&[u8])
    );
    fn serialize_u8(self, value: u8) -> Result {
        self.b(value);
        Ok(())
    }
    fn serialize_u16(self, value: u16) -> Result {
        self.0.extend_from_slice(&value.to_le_bytes());
        Ok(())
    }
    fn serialize_u32(self, value: u32) -> Result {
        self.u(value);
        Ok(())
    }
    fn serialize_u64(self, value: u64) -> Result {
        self.w(value);
        Ok(())
    }
    fn serialize_bool(self, value: bool) -> Result {
        self.serialize_u8(value.into())
    }
    fn serialize_none(self) -> Result {
        self.serialize_u8(0)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, v: &T) -> Result {
        self.b(1);
        v.serialize(self)
    }
    fn serialize_unit(self) -> Result {
        Ok(())
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result {
        Ok(())
    }
    fn serialize_unit_variant(self, kind: &'static str, id: u32, name: &'static str) -> Result {
        self.variant(kind, id, name)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, v: &T) -> Result {
        v.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        kind: &'static str,
        id: u32,
        name: &'static str,
        v: &T,
    ) -> Result {
        self.variant(kind, id, name)?;
        v.serialize(self)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq> {
        Err(Error::custom("Inst.Sequence"))
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap> {
        Err(Error::custom("Inst.Map"))
    }
    fn serialize_tuple(self, _: usize) -> Result<Self> {
        Ok(self)
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self> {
        Ok(self)
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self> {
        Ok(self)
    }
    fn serialize_tuple_variant(
        self,
        kind: &'static str,
        id: u32,
        name: &'static str,
        _: usize,
    ) -> Result<Self> {
        self.variant(kind, id, name)?;
        Ok(self)
    }
    fn serialize_struct_variant(
        self,
        kind: &'static str,
        id: u32,
        name: &'static str,
        _: usize,
    ) -> Result<Self> {
        self.variant(kind, id, name)?;
        Ok(self)
    }
}

macro_rules! product {
    ($trait:ident, $method:ident $(, $key:ty)?) => {
        impl ser::$trait for &mut Wire {
            type Ok = ();
            type Error = Error;
            fn $method<T: Serialize + ?Sized>(&mut self, $(_: $key,)? value:&T) -> Result {
                value.serialize(&mut **self)
            }
            fn end(self) -> Result { Ok(()) }
        }
    };
}
product!(SerializeTuple, serialize_element);
product!(SerializeTupleStruct, serialize_field);
product!(SerializeTupleVariant, serialize_field);
product!(SerializeStruct, serialize_field, &'static str);
product!(SerializeStructVariant, serialize_field, &'static str);
