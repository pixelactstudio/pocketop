//! Reads where the running kernel keeps its fields, from the description of its data types.
//! <https://docs.kernel.org/bpf/btf.html>

/// `struct btf_type` and the parts of a struct are made of these.
const WORD: usize = 4;
const TYPE: usize = 3 * WORD;
const MEMBER: usize = 3 * WORD;
const PARAMETER: usize = 2 * WORD;

const STRUCT: u32 = 4;
const UNION: u32 = 5;
const FUNCTION: u32 = 12;

pub struct Btf<'a> {
    types: &'a [u8],
    strings: &'a [u8],
    /// Where each type starts. The first type has the number 1.
    starts: Vec<u32>,
}

pub struct Function<'a> {
    /// By which the kernel knows it.
    pub number: u32,
    pub parameters: Vec<&'a [u8]>,
}

impl<'a> Btf<'a> {
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        if data.get(..2)? != 0xeb9f_u16.to_ne_bytes() {
            return None;
        }
        let body = data.get(word(data, 4)? as usize..)?;
        let section = |at: usize| {
            let start = word(data, at)? as usize;
            body.get(start..start.checked_add(word(data, at + 4)? as usize)?)
        };
        let (types, strings) = (section(8)?, section(16)?);
        let mut starts = Vec::new();
        let mut at = 0;
        while at < types.len() {
            starts.push(at as u32);
            let info = word(types, at + 4)?;
            let count = (info & 0xff_ffff) as usize;
            at += TYPE
                + match (info >> 24) & 0x7f {
                    // Integer, variable, declaration tag.
                    1 | 14 | 17 => WORD,
                    // Array.
                    3 => 3 * WORD,
                    // Data section, 64-bit enumeration.
                    STRUCT | UNION | 15 | 19 => count * MEMBER,
                    // Enumeration, function prototype.
                    6 | 13 => count * PARAMETER,
                    2 | 7..=12 | 16 | 18 => 0,
                    _ => return None,
                };
        }
        Some(Self {
            types,
            strings,
            starts,
        })
    }

    /// Bytes from the start of a struct to one of its fields, also when it is in a nameless part.
    pub fn field(&self, structure: &str, name: &str) -> Option<i32> {
        let start = self.find(STRUCT, structure)?;
        i32::try_from(self.member(start, name)? / 8).ok()
    }

    /// Bytes of a struct. Nothing when the kernel does not have it.
    pub fn size(&self, structure: &str) -> Option<i32> {
        let start = self.find(STRUCT, structure)?;
        i32::try_from(word(self.types, start + 8)?).ok()
    }

    pub fn function(&self, name: &str) -> Option<Function<'a>> {
        let start = self.find(FUNCTION, name)?;
        let index = self.starts.binary_search(&(start as u32)).ok()?;
        let prototype = self.start(word(self.types, start + 8)?)?;
        let parameters = (0..self.count(prototype)?)
            .map(|index| self.name(prototype + TYPE + index * PARAMETER))
            .collect::<Option<_>>()?;
        Some(Function {
            number: index as u32 + 1,
            parameters,
        })
    }

    fn find(&self, kind: u32, name: &str) -> Option<usize> {
        self.starts
            .iter()
            .map(|&start| start as usize)
            .find(|&at| self.kind(at) == Some(kind) && self.name(at) == Some(name.as_bytes()))
    }

    /// In bits.
    fn member(&self, start: usize, name: &str) -> Option<u32> {
        let has_bitfields = word(self.types, start + 4)? >> 31 == 1;
        (0..self.count(start)?).find_map(|index| {
            let at = start + TYPE + index * MEMBER;
            let mut offset = word(self.types, at + 8)?;
            if has_bitfields {
                offset &= 0xff_ffff;
            }
            let found = self.name(at)?;
            if found == name.as_bytes() {
                return Some(offset);
            }
            let inner = self.start(word(self.types, at + 4)?)?;
            let nameless = found.is_empty() && matches!(self.kind(inner)?, STRUCT | UNION);
            nameless
                .then(|| self.member(inner, name))?
                .map(|bits| offset + bits)
        })
    }

    fn start(&self, number: u32) -> Option<usize> {
        let index = (number as usize).checked_sub(1)?;
        self.starts.get(index).map(|&start| start as usize)
    }

    fn kind(&self, start: usize) -> Option<u32> {
        Some((word(self.types, start + 4)? >> 24) & 0x7f)
    }

    fn count(&self, start: usize) -> Option<usize> {
        Some((word(self.types, start + 4)? & 0xff_ffff) as usize)
    }

    fn name(&self, at: usize) -> Option<&'a [u8]> {
        let text = self.strings.get(word(self.types, at)? as usize..)?;
        text.split(|&byte| byte == 0).next()
    }
}

fn word(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// struct s { int a; union { struct { int b:4; int c; }; int d; }; } and int f(int c, int d)
    #[test]
    fn finds_fields_and_functions() {
        let strings = b"\0int\0s\0a\0b\0c\0d\0f\0";
        let (int, s, a, b, c, d, f) = (1, 5, 7, 9, 11, 13, 15);
        let bitfields = 1 << 31;
        let types = [
            [int, 1 << 24, 4].as_slice(), // 1
            &[32],
            &[0, STRUCT << 24 | 2 | bitfields, 8], // 2
            &[b, 1, 4 << 24, c, 1, 32],
            &[0, UNION << 24 | 2, 8], // 3
            &[0, 2, 0, d, 1, 0],
            &[s, STRUCT << 24 | 2, 16], // 4
            &[a, 1, 0, 0, 3, 64],
            &[0, 13 << 24 | 2, 1], // 5
            &[c, 1, d, 1],
            &[f, FUNCTION << 24, 5], // 6
        ]
        .concat();
        let mut data = Vec::new();
        data.extend(0xeb9f_u16.to_ne_bytes());
        data.extend([1, 0]);
        let types_len = types.len() as u32 * 4;
        for value in [24, 0, types_len, types_len, strings.len() as u32] {
            data.extend(u32::to_ne_bytes(value));
        }
        data.extend(types.iter().flat_map(|value| value.to_ne_bytes()));
        data.extend(strings);

        let btf = Btf::parse(&data).unwrap();
        assert_eq!(btf.field("s", "a"), Some(0));
        assert_eq!(btf.field("s", "c"), Some(12));
        assert_eq!(btf.field("s", "d"), Some(8));
        assert_eq!(btf.field("s", "f"), None);
        assert_eq!(btf.field("t", "a"), None);
        assert_eq!((btf.size("s"), btf.size("f")), (Some(16), None));
        let function = btf.function("f").unwrap();
        assert_eq!(function.number, 6);
        assert_eq!(function.parameters, [b"c", b"d"]);
        assert!(btf.function("s").is_none());

        for end in 0..data.len() {
            // Must not panic.
            let _ = Btf::parse(&data[..end]);
        }
        data[0] = 0;
        assert!(Btf::parse(&data).is_none());
    }
}
