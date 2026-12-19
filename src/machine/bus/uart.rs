use std::io::Write;

use crate::machine::bus::{Alignment, Device, LoadError, StoreError};

#[derive(Default)]
pub struct Uart {
    lcr: u8,
}

impl Device for Uart {
    fn load_u8(&self, addr: u64, _alignment: Alignment) -> Result<u8, LoadError> {
        let byte = match addr {
            0x0 => 0,
            0x1 => 0,
            0x2 => 1,
            0x3 => self.lcr,
            0x4 => 0,
            0x5 => 0x60,
            0x6 => 0,
            0x7 => 0,
            _ => return Err(LoadError::LoadAccessFault { addr }),
        };
        Ok(byte)
    }

    fn store_u8(&mut self, addr: u64, val: u8, _alignment: Alignment) -> Result<(), StoreError> {
        match addr {
            0x0 => {
                if self.lcr & 0x80 == 0 {
                    print!("{}", char::from(val));
                    std::io::stdout().flush().unwrap();
                }
            }
            0x1 => (),
            0x2 => (),
            0x3 => self.lcr = val,
            0x4 => (),
            0x5 => (),
            0x6 => (),
            0x7 => (),
            _ => return Err(StoreError::StoreAccessFault { addr }),
        }
        Ok(())
    }
}
