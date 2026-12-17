use std::ops::Shl;

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub struct Imm {
    imm: u32,
    width: u8,
}

impl Imm {
    pub fn zero() -> Self {
        Imm { imm: 0, width: 32 }
    }

    pub fn resize(&self, width: u8) -> Self {
        Self::from_u32(self.imm, width)
    }

    pub fn from_u32(imm: u32, width: u8) -> Self {
        assert!(
            width <= 32,
            "imm exceeds 32 bits, which must be a coding bug of this emulator"
        );
        let val = if width == 32 {
            imm
        } else {
            imm & ((1 << width) - 1)
        };
        Imm { imm: val, width }
    }

    pub fn from_u16(imm: u16, width: u8) -> Self {
        Self::from_u32(imm as u32, width)
    }

    pub fn from_unsigned_u16(imm: u16) -> Self {
        Self::from_u32(u32::from(imm), 32)
    }

    pub fn from_u8(imm: u8, width: u8) -> Self {
        Self::from_u32(imm as u32, width)
    }
}

impl Shl<u8> for Imm {
    type Output = Imm;
    fn shl(mut self, rhs: u8) -> Self::Output {
        self.imm <<= rhs;
        self.width += rhs;
        self
    }
}

impl From<&Imm> for u32 {
    fn from(val: &Imm) -> Self {
        val.imm
    }
}

impl From<&Imm> for u64 {
    fn from(val: &Imm) -> Self {
        val.imm as u64
    }
}

impl From<&Imm> for i32 {
    fn from(val: &Imm) -> Self {
        let dist = 32 - val.width;
        ((val.imm << dist) as i32) >> dist
    }
}

impl From<&Imm> for i64 {
    fn from(val: &Imm) -> Self {
        let dist = 64 - val.width;
        ((val.imm as i64) << dist) >> dist
    }
}
