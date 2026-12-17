mod clint;
mod uart;
mod memory;

use thiserror::Error;

use crate::machine::{bus::{clint::Clint, memory::Memory, uart::Uart}, ir::IrWidth};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum BusWidth {
    Byte,
    Half,
    Word,
    Double,
}

impl BusWidth {
    pub fn len(&self) -> u64 {
        match self {
            BusWidth::Byte => 1,
            BusWidth::Half => 2,
            BusWidth::Word => 4,
            BusWidth::Double => 8
        }
    }
}

impl From<&IrWidth> for BusWidth {
    fn from(value: &IrWidth) -> Self {
        match value {
            IrWidth::Word => BusWidth::Word,
            IrWidth::Double => BusWidth::Double,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Alignment {
    DataWidth,
    Custom(u64),
    None,
}

#[derive(Debug, Error)]
pub enum LoadError {
    #[error("LoadAddressMisaligned {addr:x}")]
    LoadAddressMisaligned {addr: u64},
    #[error("LoadAccessFault {addr:x}")]
    LoadAccessFault {addr: u64},
}

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("StoreAddressMisaligned {addr:x}")]
    StoreAddressMisaligned {addr: u64},
    #[error("StoreAccessFault {addr:x}")]
    StoreAccessFault {addr: u64},
}

pub trait Device {
    fn load_u8(&self, addr: u64, _alignment: Alignment) -> Result<u8, LoadError> {
        Err(LoadError::LoadAccessFault {addr})
    }

    fn load_u16(&self, addr: u64, _alignment: Alignment) -> Result<u16, LoadError> {
        Err(LoadError::LoadAccessFault {addr })
    }

    fn load_u32(&self, addr: u64, _alignment: Alignment) -> Result<u32, LoadError> {
        Err(LoadError::LoadAccessFault {addr})
    }

    fn load_u64(&self, addr: u64, _alignment: Alignment) -> Result<u64, LoadError> {
        Err(LoadError::LoadAccessFault {addr})
    }

    fn store_u8(&mut self, addr: u64, _val: u8, _alignment: Alignment) -> Result<(), StoreError> {
        Err(StoreError::StoreAccessFault {addr})
    }

    fn store_u16(&mut self, addr: u64, _val: u16, _alignment: Alignment) -> Result<(), StoreError> {
        Err(StoreError::StoreAccessFault {addr})
    }

    fn store_u32(&mut self, addr: u64, _val: u32, _alignment: Alignment) -> Result<(), StoreError> {
        Err(StoreError::StoreAccessFault {addr})
    }

    fn store_u64(&mut self, addr: u64, _val: u64, _alignment: Alignment) -> Result<(), StoreError> {
        Err(StoreError::StoreAccessFault {addr})
    }

    fn store_slice(&mut self, addr: u64, _slice: &[u8], _alignment: Alignment) -> Result<(), StoreError> {
        Err(StoreError::StoreAccessFault { addr })
    }
}

#[derive(Default)]
pub struct Bus {
    pub clint: Clint,
    pub uart: Uart,
    pub memory: Memory,
}

impl Bus {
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

    pub fn route(&self, addr: u64) -> Option<(&dyn Device, u64)> {
        let device = match addr {
            0x0200_0000..0x0201_0000 => (&self.clint as &dyn Device, addr - 0x0200_0000),
            0x1000_0000..0x1000_0100 => (&self.uart as &dyn Device, addr - 0x1000_0000),
            0x80000000.. => (&self.memory as &dyn Device, addr - 0x80000000),
            _ => return None,
        };
        Some(device)
    }

    pub fn route_mut(&mut self, addr: u64) -> Option<(&mut dyn Device, u64)> {
        let device = match addr {
            0x0200_0000..0x0201_0000 => (&mut self.clint as &mut dyn Device, addr - 0x0200_0000),
            0x1000_0000..0x1000_0100 => (&mut self.uart as &mut dyn Device, addr - 0x1000_0000),
            0x80000000.. => (&mut self.memory as &mut dyn Device, addr - 0x80000000),
            _ => return None,
        };
        Some(device)
    }

}

impl Device for Bus {
    fn load_u8(&self, addr: u64, alignment: Alignment) -> Result<u8, LoadError> {
        match self.route(addr) {
            Some((dev, dev_addr)) => dev.load_u8(dev_addr, alignment).map_err(|err| map_load_error(err, addr)),
            None => Err(LoadError::LoadAccessFault {addr}),
        }
    }

    fn load_u16(&self, addr: u64, alignment: Alignment) -> Result<u16, LoadError> {
        match self.route(addr) {
            Some((dev, dev_addr)) => dev.load_u16(dev_addr, alignment).map_err(|err| map_load_error(err, addr)),
            None => Err(LoadError::LoadAccessFault {addr}),
        }
    }

    fn load_u32(&self, addr: u64, alignment: Alignment) -> Result<u32, LoadError> {
        match self.route(addr) {
            Some((dev, dev_addr)) => dev.load_u32(dev_addr, alignment).map_err(|err| map_load_error(err, addr)),
            None => Err(LoadError::LoadAccessFault {addr}),
        }
    }

    fn load_u64(&self, addr: u64, alignment: Alignment) -> Result<u64, LoadError> {
        match self.route(addr) {
            Some((dev, dev_addr)) => dev.load_u64(dev_addr, alignment).map_err(|err| map_load_error(err, addr)),
            None => Err(LoadError::LoadAccessFault {addr}),
        }
    }

    fn store_u8(&mut self, addr: u64, val: u8, alignment: Alignment) -> Result<(), StoreError> {
        match self.route_mut(addr) {
            Some((dev, dev_addr)) => dev.store_u8(dev_addr, val, alignment).map_err(|err| map_store_error(err, addr)),
            None => Err(StoreError::StoreAccessFault {addr}),
        }
    }

    fn store_u16(&mut self, addr: u64, val: u16, alignment: Alignment) -> Result<(), StoreError> {
        match self.route_mut(addr) {
            Some((dev, dev_addr)) => dev.store_u16(dev_addr, val, alignment).map_err(|err| map_store_error(err, addr)),
            None => Err(StoreError::StoreAccessFault {addr}),
        }
    }

    fn store_u32(&mut self, addr: u64, val: u32, alignment: Alignment) -> Result<(), StoreError> {
        match self.route_mut(addr) {
            Some((dev, dev_addr)) => dev.store_u32(dev_addr, val, alignment).map_err(|err| map_store_error(err, addr)),
            None => Err(StoreError::StoreAccessFault {addr}),
        }
    }

    fn store_u64(&mut self, addr: u64, val: u64, alignment: Alignment) -> Result<(), StoreError> {
        match self.route_mut(addr) {
            Some((dev, dev_addr)) => dev.store_u64(dev_addr, val, alignment).map_err(|err| map_store_error(err, addr)),
            None => Err(StoreError::StoreAccessFault {addr}),
        }
    }

    fn store_slice(&mut self, addr: u64, slice: &[u8], alignment: Alignment) -> Result<(), StoreError> {
        match self.route_mut(addr) {
            Some((dev, dev_addr)) => dev.store_slice(dev_addr, slice, alignment).map_err(|err| map_store_error(err, addr)),
            None => Err(StoreError::StoreAccessFault {addr}),
        }

    }

}

fn map_load_error(err: LoadError, addr: u64) -> LoadError {
    match err {
        LoadError::LoadAccessFault {..} => LoadError::LoadAccessFault {addr},
        LoadError::LoadAddressMisaligned {..} => LoadError::LoadAddressMisaligned {addr},
    }
}

fn map_store_error(err: StoreError, addr: u64) -> StoreError {
    match err {
        StoreError::StoreAccessFault {..} => StoreError::StoreAccessFault {addr},
        StoreError::StoreAddressMisaligned {..} => StoreError::StoreAddressMisaligned {addr},
    }
}