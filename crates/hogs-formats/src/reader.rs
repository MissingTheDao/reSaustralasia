use crate::Result;

/// What is wrong with a file, and at which byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub at: usize,
    pub what: String,
}

impl Error {
    pub fn new(at: usize, what: impl Into<String>) -> Self {
        Error { at, what: what.into() }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} (at byte {})", self.what, self.at)
    }
}

impl std::error::Error for Error {}

/// Reads little-endian values one after the other and knows where it is.
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes, at: 0 }
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn left(&self) -> usize {
        self.bytes.len() - self.at
    }

    pub fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        if count > self.left() {
            return Err(self.error(format!("ends too early: {count} bytes wanted, {} left", self.left())));
        }
        let taken = &self.bytes[self.at..self.at + count];
        self.at += count;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into().expect("take returns the length asked for"))
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_le_bytes(self.array()?))
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_le_bytes(self.array()?))
    }

    /// A length or a position, for indexing.
    pub fn size(&mut self) -> Result<usize> {
        Ok(self.u32()? as usize)
    }

    /// A name in a field of fixed length, filled up with zeros.
    pub fn name(&mut self, length: usize) -> Result<String> {
        let start = self.at;
        let field = self.take(length)?;
        let end = field.iter().position(|&b| b == 0).unwrap_or(length);
        let (name, rest) = field.split_at(end);
        if rest.iter().any(|&b| b != 0) || !name.iter().all(|b| b.is_ascii_graphic() || *b == b' ') {
            return Err(Error::new(start, format!("not a name: {field:?}")));
        }
        Ok(String::from_utf8(name.to_vec()).expect("only ASCII"))
    }

    /// Bytes that are zero in every file of the game.
    pub fn zeros(&mut self, count: usize) -> Result<()> {
        let start = self.at;
        match self.take(count)?.iter().position(|&b| b != 0) {
            None => Ok(()),
            Some(i) => Err(Error::new(start + i, format!("{} where all known files have zero", self.bytes[start + i]))),
        }
    }

    pub fn end(&self) -> Result<()> {
        match self.left() {
            0 => Ok(()),
            n => Err(self.error(format!("{n} bytes left over"))),
        }
    }

    pub fn error(&self, what: impl Into<String>) -> Error {
        Error::new(self.at, what)
    }
}
