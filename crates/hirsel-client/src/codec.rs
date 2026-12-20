//! The std.codec value and key encodings the generated types read and write.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CodecError {
    Truncated,
    TrailingBytes,
    InvalidTag,
    InvalidUtf8,
    InvalidEscape,
    CountOverflow,
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for CodecError {}

pub struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    key: bool,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8], key: bool) -> Self {
        Self { data, at: 0, key }
    }

    pub fn position(&self) -> usize {
        self.at
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], CodecError> {
        if count > self.data.len() - self.at {
            return Err(CodecError::Truncated);
        }
        let bytes = &self.data[self.at..self.at + count];
        self.at += count;
        Ok(bytes)
    }

    fn byte(&mut self) -> Result<u8, CodecError> {
        Ok(self.take(1)?[0])
    }

    /// `N` bytes as a little-endian integer, or big-endian when `ordered`.
    fn word<const N: usize>(&mut self, ordered: bool) -> Result<[u8; N], CodecError> {
        let mut bytes: [u8; N] = self.take(N)?.try_into().unwrap();
        if ordered {
            bytes.reverse();
        }
        Ok(bytes)
    }

    /// A list length or a variant tag.
    pub fn count(&mut self) -> Result<usize, CodecError> {
        Ok(u32::from_le_bytes(self.word(false)?) as usize)
    }
}

pub struct Writer {
    data: Vec<u8>,
    key: bool,
}

impl Writer {
    pub fn new(key: bool) -> Self {
        Self::into(Vec::new(), key)
    }

    /// Appends to `data`, so a caller can reuse one allocation across frames.
    pub fn into(data: Vec<u8>, key: bool) -> Self {
        Self { data, key }
    }

    pub fn finish(self) -> Vec<u8> {
        self.data
    }

    fn byte(&mut self, byte: u8) {
        self.data.push(byte);
    }

    fn word<const N: usize>(&mut self, mut little: [u8; N], ordered: bool) {
        if ordered {
            little.reverse();
        }
        self.data.extend_from_slice(&little);
    }

    pub fn tag(&mut self, tag: u32) {
        self.word(tag.to_le_bytes(), false);
    }

    pub fn count(&mut self, count: usize) -> Result<(), CodecError> {
        self.tag(u32::try_from(count).map_err(|_| CodecError::CountOverflow)?);
        Ok(())
    }
}

pub trait Wire: Sized {
    fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError>;
    fn write(&self, writer: &mut Writer) -> Result<(), CodecError>;

    /// A list of this type. A list of bytes has its own encoding.
    fn read_list(reader: &mut Reader<'_>) -> Result<Vec<Self>, CodecError> {
        let count = reader.count()?;
        // A hostile count cannot reserve more than the bytes that remain.
        let mut values = Vec::with_capacity(count.min(reader.data.len() - reader.at));
        for _ in 0..count {
            values.push(Self::read(reader)?);
        }
        Ok(values)
    }

    fn write_list(values: &[Self], writer: &mut Writer) -> Result<(), CodecError> {
        writer.count(values.len())?;
        values.iter().try_for_each(|value| value.write(writer))
    }
}

pub fn decode<T: Wire>(bytes: &[u8]) -> Result<T, CodecError> {
    let mut reader = Reader::new(bytes, false);
    let value = T::read(&mut reader)?;
    if reader.at != bytes.len() {
        return Err(CodecError::TrailingBytes);
    }
    Ok(value)
}

pub fn decode_key_prefix<T: Wire>(bytes: &[u8]) -> Result<(T, usize), CodecError> {
    let mut reader = Reader::new(bytes, true);
    let value = T::read(&mut reader)?;
    Ok((value, reader.at))
}

pub fn encode<T: Wire>(value: &T) -> Result<Vec<u8>, CodecError> {
    let mut writer = Writer::new(false);
    value.write(&mut writer)?;
    Ok(writer.data)
}

pub fn encode_key<T: Wire>(value: &T) -> Result<Vec<u8>, CodecError> {
    let mut writer = Writer::new(true);
    value.write(&mut writer)?;
    Ok(writer.data)
}

macro_rules! integer {
    ($($ty:ty),*) => {$(
        impl Wire for $ty {
            fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
                Ok(<$ty>::from_le_bytes(reader.word(reader.key)?))
            }

            fn write(&self, writer: &mut Writer) -> Result<(), CodecError> {
                writer.word(self.to_le_bytes(), writer.key);
                Ok(())
            }
        }
    )*};
}

integer!(u16, u32, u64);

impl Wire for u8 {
    fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
        reader.byte()
    }

    fn write(&self, writer: &mut Writer) -> Result<(), CodecError> {
        writer.byte(*self);
        Ok(())
    }

    fn read_list(reader: &mut Reader<'_>) -> Result<Vec<Self>, CodecError> {
        if !reader.key {
            let count = reader.count()?;
            return Ok(reader.take(count)?.to_vec());
        }
        // An ordered byte string ends with 00 00 and escapes each 00 as 00 FF.
        let mut bytes = Vec::new();
        loop {
            let byte = reader.byte()?;
            if byte != 0 {
                bytes.push(byte);
                continue;
            }
            match reader.byte()? {
                0 => return Ok(bytes),
                255 => bytes.push(0),
                _ => return Err(CodecError::InvalidEscape),
            }
        }
    }

    fn write_list(values: &[Self], writer: &mut Writer) -> Result<(), CodecError> {
        if !writer.key {
            writer.count(values.len())?;
            writer.data.extend_from_slice(values);
            return Ok(());
        }
        for &byte in values {
            writer.byte(byte);
            if byte == 0 {
                writer.byte(255);
            }
        }
        writer.byte(0);
        writer.byte(0);
        Ok(())
    }
}

impl Wire for () {
    fn read(_: &mut Reader<'_>) -> Result<Self, CodecError> {
        Ok(())
    }

    fn write(&self, _: &mut Writer) -> Result<(), CodecError> {
        Ok(())
    }
}

impl Wire for bool {
    fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
        match reader.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(CodecError::InvalidTag),
        }
    }

    fn write(&self, writer: &mut Writer) -> Result<(), CodecError> {
        writer.byte(u8::from(*self));
        Ok(())
    }
}

impl Wire for String {
    fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
        Self::from_utf8(u8::read_list(reader)?).map_err(|_| CodecError::InvalidUtf8)
    }

    fn write(&self, writer: &mut Writer) -> Result<(), CodecError> {
        u8::write_list(self.as_bytes(), writer)
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
        T::read_list(reader)
    }

    fn write(&self, writer: &mut Writer) -> Result<(), CodecError> {
        T::write_list(self, writer)
    }
}

impl<T: Wire> Wire for Option<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
        match reader.count()? {
            0 => Ok(None),
            1 => T::read(reader).map(Some),
            _ => Err(CodecError::InvalidTag),
        }
    }

    fn write(&self, writer: &mut Writer) -> Result<(), CodecError> {
        match self {
            None => writer.tag(0),
            Some(value) => {
                writer.tag(1);
                value.write(writer)?;
            }
        }
        Ok(())
    }
}

impl<T: Wire, E: Wire> Wire for Result<T, E> {
    fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
        match reader.count()? {
            0 => T::read(reader).map(Ok),
            1 => E::read(reader).map(Err),
            _ => Err(CodecError::InvalidTag),
        }
    }

    fn write(&self, writer: &mut Writer) -> Result<(), CodecError> {
        match self {
            Ok(value) => {
                writer.tag(0);
                value.write(writer)
            }
            Err(error) => {
                writer.tag(1);
                error.write(writer)
            }
        }
    }
}

macro_rules! tuple {
    ($($name:ident $index:tt),+) => {
        impl<$($name: Wire),+> Wire for ($($name,)+) {
            fn read(reader: &mut Reader<'_>) -> Result<Self, CodecError> {
                Ok(($($name::read(reader)?,)+))
            }

            fn write(&self, writer: &mut Writer) -> Result<(), CodecError> {
                $(self.$index.write(writer)?;)+
                Ok(())
            }
        }
    };
}
tuple!(A 0, B 1);
tuple!(A 0, B 1, C 2);
tuple!(A 0, B 1, C 2, D 3);
tuple!(A 0, B 1, C 2, D 3, E 4);
tuple!(A 0, B 1, C 2, D 3, E 4, F 5);
tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);
/// Declares one nominal type of a reflected schema with its encoding. The generators write its
/// input: a record's fields in wire order, or a sum's variants each with its wire tag.
#[macro_export]
macro_rules! wire {
    (struct $name:ident { $($field:ident: $ty:ty,)* }) => {
        #[allow(non_camel_case_types, non_snake_case)]
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name {
            $(pub $field: $ty,)*
        }

        impl $crate::codec::Wire for $name {
            fn read(
                reader: &mut $crate::codec::Reader<'_>,
            ) -> Result<Self, $crate::codec::CodecError> {
                let _ = &reader;
                Ok(Self {
                    $($field: <$ty as $crate::codec::Wire>::read(reader)?,)*
                })
            }

            fn write(
                &self,
                writer: &mut $crate::codec::Writer,
            ) -> Result<(), $crate::codec::CodecError> {
                let _ = &writer;
                $($crate::codec::Wire::write(&self.$field, writer)?;)*
                Ok(())
            }
        }
    };
    (enum $name:ident {
        $($tag:literal => $variant:ident $(($($bind:ident: $ty:ty),+))?,)+
    }) => {
        #[allow(non_camel_case_types, clippy::large_enum_variant)]
        #[derive(Clone, Debug, PartialEq)]
        pub enum $name {
            $($variant $(($($ty),+))?,)+
        }

        impl $name {
            pub const fn case(&self) -> &'static str {
                match self {
                    $(Self::$variant { .. } => stringify!($variant),)+
                }
            }
        }

        impl $crate::codec::Wire for $name {
            fn read(
                reader: &mut $crate::codec::Reader<'_>,
            ) -> Result<Self, $crate::codec::CodecError> {
                match reader.count()? {
                    $($tag => Ok(Self::$variant $((
                        $(<$ty as $crate::codec::Wire>::read(reader)?),+
                    ))?),)+
                    _ => Err($crate::codec::CodecError::InvalidTag),
                }
            }

            fn write(
                &self,
                writer: &mut $crate::codec::Writer,
            ) -> Result<(), $crate::codec::CodecError> {
                match self {
                    $(Self::$variant $(($($bind),+))? => {
                        writer.tag($tag);
                        $($($crate::codec::Wire::write($bind, writer)?;)+)?
                    })+
                }
                Ok(())
            }
        }
    };
    (type $name:ident = $ty:ty;) => {
        #[allow(non_camel_case_types)]
        pub type $name = $ty;
    };
}
