//! Internal compiler-to-runtime representation. Counts precede lists so an
//! engine can reserve each allocation fallibly. The carrier is static UTF-8.
use super::{Construction, Field, Node, Plan};
use crate::{
    self as data, Body, Case, Descriptor, Fields, Nominal, Scalar, Shape,
    decoded::{host_memory, storage},
};
use hirsel_core_layout::{Encoding, Tag};
use serde_json::Value;

type Result<T> = std::result::Result<T, data::ReadFault>;

/// A carrier the compiler did not write: the runtime refuses it as its witness.
pub(super) fn malformed() -> data::ReadFault {
    data::ReadFault::resource(data::ErrorKind::Invalid("compiler witness"))
}

struct Reader<'a>(&'a str);
impl<'a> Reader<'a> {
    fn word(&mut self) -> Result<u64> {
        let (digits, rest) = self.0.split_once('\n').ok_or_else(malformed)?;
        self.0 = rest;
        digits.parse().map_err(|_| malformed())
    }
    /// A count or length, never more than the carrier has left.
    fn count(&mut self) -> Result<usize> {
        usize::try_from(self.word()?)
            .ok()
            .filter(|&n| n <= self.0.len())
            .ok_or_else(malformed)
    }
    fn text(&mut self) -> Result<&'a str> {
        let n = self.count()?;
        let (text, rest) = self.0.split_at_checked(n).ok_or_else(malformed)?;
        self.0 = rest;
        Ok(text)
    }
    fn string(&mut self) -> Result<String> {
        let text = self.text()?;
        let mut s = String::new();
        s.try_reserve_exact(text.len()).map_err(|_| host_memory())?;
        s.push_str(text);
        Ok(s)
    }
    fn list<T>(&mut self, read: impl Fn(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let n = self.count()?;
        let mut out = storage(n)?;
        for _ in 0..n {
            out.push(read(self)?);
        }
        Ok(out)
    }
}
trait Wire: Sized {
    fn read(r: &mut Reader<'_>) -> Result<Self>;
}
macro_rules! record {
    ($ty:ty { $($field:ident),* }) => {
        impl Wire for $ty {
            fn read(r:&mut Reader<'_>)->Result<Self> { Ok(Self { $($field: Wire::read(r)?),* }) }
        }
    }
}
macro_rules! variants {
    ($ty:ty { $($i:literal => $case:ident $(($arg:ident))? $({$($field:ident),*})?),* }) => {
        impl Wire for $ty {
            fn read(r:&mut Reader<'_>)->Result<Self> {
                Ok(match r.word()? {
                    $($i => Self::$case $( ({ let $arg = Wire::read(r)?; $arg }) )?
                        $({$($field: Wire::read(r)?),*})? ,)*
                    _=>return Err(malformed()),
                })
            }
        }
    }
}
macro_rules! number {
    ($($t:ty),*) => { $(impl Wire for $t {
        fn read(r:&mut Reader<'_>)->Result<Self> { Self::try_from(r.word()?).map_err(|_| malformed()) }
    })* }
}
number!(u64, u32, usize);
impl Wire for bool {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        match r.word()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(malformed()),
        }
    }
}
impl Wire for String {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        r.string()
    }
}
impl<T: Wire> Wire for Vec<T> {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        r.list(T::read)
    }
}
impl<T: Wire> Wire for Box<T> {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        let mut cell = storage(1)?;
        cell.push(T::read(r)?);
        let cell: Box<[T; 1]> = cell.try_into().ok().unwrap();
        // SAFETY: [T; 1] has the size and alignment of its only element.
        Ok(unsafe { Box::from_raw(Box::into_raw(cell).cast::<T>()) })
    }
}
impl<T: Wire> Wire for Option<T> {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        bool::read(r)?.then(|| T::read(r)).transpose()
    }
}
impl<A: Wire, B: Wire> Wire for (A, B) {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        Ok((A::read(r)?, B::read(r)?))
    }
}
impl Wire for Scalar {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        Self::parse(r.text()?).ok_or_else(malformed)
    }
}
impl Wire for Value {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        Ok(match r.word()? {
            0 => Self::Bool(bool::read(r)?),
            1 => Self::from(r.word()? as i64),
            2 => Self::String(r.string()?),
            3 => Self::Array(r.list(Self::read)?),
            _ => return Err(malformed()),
        })
    }
}
record!(Nominal {
    module,
    name,
    body,
    validate
});
record!(Case { name, fields });
record!(data::Field {
    name,
    shape,
    default
});
variants!(Body {0=>Record(fields),1=>Sum(cases)});
variants!(Fields {0=>Labelled(fields),1=>Positional(shapes)});
variants!(Shape {0=>Scalar(scalar),1=>Unit,2=>List(item),3=>Map(item),4=>Option(item),5=>Tuple(fields),6=>Named(index)});
impl Wire for Node {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        let size = r.word()?;
        let _logical = r.word()?;
        let align = r.word()?;
        // Only report records, cases and lists need traversal on the host.
        let body = match r.word()? {
            0 | 2 => Construction::Leaf,
            1 => {
                Scalar::read(r)?;
                Construction::Leaf
            }
            3 => {
                let item = usize::read(r)?;
                let _graph = bool::read(r)?;
                Construction::List { item }
            }
            4 => {
                let _item = usize::read(r)?;
                let (_stride, _align, _meta, _key, _value) =
                    (r.word()?, r.word()?, r.word()?, r.word()?, r.word()?);
                Construction::Leaf
            }
            5 => Construction::Record(Vec::read(r)?),
            6 => Construction::Sum {
                tag: Option::read(r)?,
                cases: Vec::read(r)?,
            },
            _ => return Err(malformed()),
        };
        Ok(Self { size, align, body })
    }
}
record!(Field { offset, name, node });
record!(Tag {
    offset,
    width,
    encoding
});
variants!(Encoding {0=>Direct,1=>Niche {dataful,first,last,start}});
pub(super) fn open(bytes: &[u8]) -> Result<(Descriptor, Plan)> {
    let mut r = Reader(std::str::from_utf8(bytes).map_err(|_| malformed())?);
    let _canonical = r.text()?;
    let schema = Descriptor {
        digest: r.string()?,
        module: r.string()?,
        types: Vec::read(&mut r)?,
        validation: None,
    };
    let plan = Plan {
        nodes: Vec::read(&mut r)?,
        result: usize::read(&mut r)?,
        hooks: r.list(|r| {
            let nominal = usize::read(r)?;
            let _value = usize::read(r)?;
            let _check = usize::read(r)?;
            Ok(nominal)
        })?,
    };
    if !r.0.is_empty() {
        return Err(malformed());
    }
    Ok((schema, plan))
}
