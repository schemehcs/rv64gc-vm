use crate::machine::bus::{Alignment, Device, LoadError, StoreError};

pub struct Memory {
    ram: Vec<u8>,
}

const DEFAULT_CAPACITY: usize = 1 << 27; // 128MB
impl Default for Memory {
    fn default() -> Self {
        Memory::with_capacity(DEFAULT_CAPACITY)
    }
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

    pub fn len(&self) -> usize {
        self.ram.len()
    }

    pub fn slice(&self, addr: u64, len: u64, alignment: Alignment) -> Result<&[u8], LoadError> {
        if !Self::check_alignment(addr, len, alignment) {
            return Err(LoadError::LoadAddressMisaligned {addr})
        }
        let addr_us = usize::try_from(addr).map_err(|_| LoadError::LoadAccessFault {addr})?;
        if len == 0 {
            if addr_us > self.len() {
                return Err(LoadError::LoadAccessFault {addr});
            }
            return Ok(&self.ram[addr_us..addr_us]);
        }
        let end = addr_us
            .checked_add(usize::try_from(len).unwrap())
            .ok_or(LoadError::LoadAccessFault {addr})?;
        if end > self.ram.len() {
            return Err(LoadError::LoadAccessFault {addr});
        }
        Ok(&self.ram[addr_us..end])
    }

    pub fn store_slice(
        &mut self,
        addr: u64,
        slice: &[u8],
        alignment: Alignment,
    ) -> Result<(), StoreError> {
        let addr_us = usize::try_from(addr).map_err(|_| StoreError::StoreAccessFault {addr})?;
        let len_usize = slice.len();
        let len = u64::try_from(slice.len()).unwrap();
        if len == 0 {
            if addr_us > self.len() {
                return Err(StoreError::StoreAccessFault {addr});
            }
            return Ok(());
        }
        if !Self::check_alignment(addr, len, alignment) {
            return Err(StoreError::StoreAddressMisaligned {addr});
        }
        let end = addr_us
            .checked_add(len_usize)
            .ok_or(StoreError::StoreAccessFault {addr})?;
        if end > self.ram.len() {
            return Err(StoreError::StoreAccessFault {addr});
        }
        self.ram[addr_us..end].copy_from_slice(slice);
        Ok(())
    }

}

impl Device for Memory {
    fn load_u8(&self, offset: u64, alignment: Alignment) -> Result<u8, LoadError> {
        let sl = self.slice(offset, 1, alignment)?;
        Ok(u8::from_le_bytes(sl.try_into().unwrap()))
    }

    fn load_u16(&self, offset: u64, alignment: Alignment) -> Result<u16, LoadError> {
        Ok(u16::from_le_bytes(
            self.slice(offset, 2, alignment)?.try_into().unwrap(),
        ))
    }

    fn load_u32(&self, offset: u64, alignment: Alignment) -> Result<u32, LoadError> {
        Ok(u32::from_le_bytes(
            self.slice(offset, 4, alignment)?.try_into().unwrap(),
        ))
    }

    fn load_u64(&self, offset: u64, alignment: Alignment) -> Result<u64, LoadError> {
        Ok(u64::from_le_bytes(
            self.slice(offset, 8, alignment)?.try_into().unwrap(),
        ))
    }

    fn store_u8(&mut self, offset: u64, val: u8, alignment: Alignment) -> Result<(), StoreError> {
        self.store_slice(offset, &[val], alignment)
    }

    fn store_u16(&mut self, offset: u64, val: u16, alignment: Alignment) -> Result<(), StoreError> {
        self.store_slice(offset, &val.to_le_bytes(), alignment)
    }

    fn store_u32(&mut self, offset: u64, val: u32, alignment: Alignment) -> Result<(), StoreError> {
        self.store_slice(offset, &val.to_le_bytes(), alignment)
    }

    fn store_u64(&mut self, offset: u64, val: u64, alignment: Alignment) -> Result<(), StoreError> {
        self.store_slice(offset, &val.to_le_bytes(), alignment)
    }

    fn store_slice(
        &mut self,
        addr: u64,
        slice: &[u8],
        alignment: Alignment,
    ) -> Result<(), StoreError> {
        let addr_us = usize::try_from(addr).map_err(|_| StoreError::StoreAccessFault {addr})?;
        let len_usize = slice.len();
        let len = u64::try_from(slice.len()).unwrap();
        if len == 0 {
            if addr_us > self.len() {
                return Err(StoreError::StoreAccessFault {addr});
            }
            return Ok(());
        }
        if !Self::check_alignment(addr, len, alignment) {
            return Err(StoreError::StoreAddressMisaligned {addr});
        }
        let end = addr_us
            .checked_add(len_usize)
            .ok_or(StoreError::StoreAccessFault {addr})?;
        if end > self.ram.len() {
            return Err(StoreError::StoreAccessFault {addr});
        }
        self.ram[addr_us..end].copy_from_slice(slice);
        Ok(())
    }


}
