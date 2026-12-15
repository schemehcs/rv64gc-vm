use super::ir::IrWidth;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum LoadError {
    #[error("load address misaligned {addr:x}")]
    LoadAddressMisaligned { addr: u64 },
    #[error("load access fault {addr:x}")]
    LoadAccessFault { addr: u64 },
}

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("store address misaligned {addr:x}")]
    StoreAddressMisaligned { addr: u64 },
    #[error("store access fault {addr:x}")]
    StoreAccessFault { addr: u64 },
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum MemWidth {
    Byte,
    Half,
    Word,
    Double,
}

impl MemWidth {
    pub fn len(&self) -> u64 {
        use MemWidth::*;
        match self {
            Byte => 1,
            Half => 2,
            Word => 4,
            Double => 8,
        }
    }
}

impl From<&IrWidth> for MemWidth {
    fn from(val: &IrWidth) -> Self {
        match val {
            IrWidth::Word => MemWidth::Word,
            IrWidth::Double => MemWidth::Double,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Cap {
    Byte(u8),
    Half(u16),
    Word(u32),
    Double(u64),
}

impl Cap {
    pub fn len(&self) -> u64 {
        match self {
            Cap::Byte(_) => 1,
            Cap::Half(_) => 2,
            Cap::Word(_) => 4,
            Cap::Double(_) => 8,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Alignment {
    DataWidth,
    Custom(u64),
    None,
}

impl From<&Cap> for u32 {
    fn from(val: &Cap) -> Self {
        match *val {
            Cap::Byte(byte) => byte as u32,
            Cap::Half(half) => half as u32,
            Cap::Word(word) => word,
            Cap::Double(double) => double as u32,
        }
    }
}

impl From<&Cap> for i64 {
    fn from(val: &Cap) -> Self {
        match *val {
            Cap::Byte(byte) => byte as i8 as i64,
            Cap::Half(half) => half as i16 as i64,
            Cap::Word(word) => word as i32 as i64,
            Cap::Double(double) => double as i64,
        }
    }
}

impl From<&Cap> for u64 {
    fn from(val: &Cap) -> Self {
        match *val {
            Cap::Byte(byte) => byte as u64,
            Cap::Half(half) => half as u64,
            Cap::Word(word) => word as u64,
            Cap::Double(double) => double,
        }
    }
}

pub struct Memory {
    ram: Vec<u8>,
}

impl Memory {
    pub fn check_alignment(addr: u64, len: u64, alignment: Alignment) -> bool {
        match alignment {
            Alignment::DataWidth => {
                if len == 0 {
                    true
                } else {
                    addr.is_multiple_of(len)
                }
            }
            Alignment::Custom(c_len) => addr.is_multiple_of(c_len),
            Alignment::None => true,
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            ram: vec![0; capacity],
        }
    }

    fn len(&self) -> usize {
        self.ram.len()
    }

    pub fn slice(&self, addr: u64, len: u64, alignment: Alignment) -> Result<&[u8], LoadError> {
        if !Self::check_alignment(addr, len, alignment) {
            return Err(LoadError::LoadAddressMisaligned { addr });
        }
        let addr_us = usize::try_from(addr).map_err(|_| LoadError::LoadAccessFault { addr })?;
        if len == 0 {
            if addr_us > self.len() {
                return Err(LoadError::LoadAccessFault { addr });
            }
            return Ok(&self.ram[addr_us..addr_us]);
        }
        let end = addr_us
            .checked_add(usize::try_from(len).unwrap())
            .ok_or(LoadError::LoadAccessFault { addr })?;
        if end > self.ram.len() {
            return Err(LoadError::LoadAccessFault { addr });
        }
        Ok(&self.ram[addr_us..end])
    }

    pub fn store_slice(
        &mut self,
        addr: u64,
        slice: &[u8],
        alignment: Alignment,
    ) -> Result<(), StoreError> {
        let addr_us = usize::try_from(addr).map_err(|_| StoreError::StoreAccessFault { addr })?;
        let len_usize = slice.len();
        let len = u64::try_from(slice.len()).unwrap();
        if len == 0 {
            if addr_us > self.len() {
                return Err(StoreError::StoreAccessFault { addr });
            }
            return Ok(());
        }
        if !Self::check_alignment(addr, len, alignment) {
            return Err(StoreError::StoreAddressMisaligned { addr });
        }
        let end = addr_us
            .checked_add(len_usize)
            .ok_or(StoreError::StoreAccessFault { addr })?;
        if end > self.ram.len() {
            return Err(StoreError::StoreAccessFault { addr });
        }
        self.ram[addr_us..end].copy_from_slice(slice);
        Ok(())
    }

    pub fn load(&self, addr: u64, width: MemWidth, alignment: Alignment) -> Result<Cap, LoadError> {
        let cap = match width {
            MemWidth::Byte => Cap::Byte(self.load_u8(addr, alignment)?),
            MemWidth::Half => Cap::Half(self.load_u16(addr, alignment)?),
            MemWidth::Word => Cap::Word(self.load_u32(addr, alignment)?),
            MemWidth::Double => Cap::Double(self.load_u64(addr, alignment)?),
        };
        Ok(cap)
    }

    pub fn store(&mut self, addr: u64, cap: Cap, alignment: Alignment) -> Result<(), StoreError> {
        match cap {
            Cap::Byte(byte) => self.store_slice(addr, &byte.to_le_bytes(), alignment),
            Cap::Half(half) => self.store_slice(addr, &half.to_le_bytes(), alignment),
            Cap::Word(word) => self.store_slice(addr, &word.to_le_bytes(), alignment),
            Cap::Double(double) => self.store_slice(addr, &double.to_le_bytes(), alignment),
        }
    }

    pub fn load_u8(&self, addr: u64, alignment: Alignment) -> Result<u8, LoadError> {
        let sl = self.slice(addr, 1, alignment)?;
        Ok(u8::from_le_bytes(sl.try_into().unwrap()))
    }

    pub fn load_u16(&self, addr: u64, alignment: Alignment) -> Result<u16, LoadError> {
        Ok(u16::from_le_bytes(
            self.slice(addr, 2, alignment)?.try_into().unwrap(),
        ))
    }

    pub fn load_u32(&self, addr: u64, alignment: Alignment) -> Result<u32, LoadError> {
        Ok(u32::from_le_bytes(
            self.slice(addr, 4, alignment)?.try_into().unwrap(),
        ))
    }

    pub fn load_u64(&self, addr: u64, alignment: Alignment) -> Result<u64, LoadError> {
        Ok(u64::from_le_bytes(
            self.slice(addr, 8, alignment)?.try_into().unwrap(),
        ))
    }
}
