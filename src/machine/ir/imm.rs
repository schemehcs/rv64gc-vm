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

    pub fn from_u32(imm: u32, width: u8) -> Self {
        Imm { imm, width }
    }

    pub fn from_u16(imm: u16, width: u8) -> Self {
        Imm {
            imm: imm as u32,
            width,
        }
    }

    pub fn from_u8(imm: u8, width: u8) -> Self {
        Imm {
            imm: imm as u32,
            width,
        }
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

fn sext_u64(val: u64, width: u8) -> i64 {
    let dist = 64 - width;
    ((val << dist) as i64) >> dist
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
        ((val.imm << dist) as i64) >> dist
    }
}
