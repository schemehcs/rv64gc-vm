pub struct Memory {
    base: usize,
    ram: Vec<u8>,
}

impl Memory {
    #[cfg(test)]
    pub fn new(size: usize) -> Self {
        Self::new_at(0, size)
    }

    pub fn new_at(base: usize, size: usize) -> Self {
        Self {
            base,
            ram: vec![0; size],
        }
    }

    fn range(&self, addr: usize, len: usize) -> anyhow::Result<std::ops::Range<usize>> {
        let start = addr
            .checked_sub(self.base)
            .ok_or_else(|| anyhow::anyhow!("memory addr out of range: {addr:#x}"))?;
        let end = start.checked_add(len).ok_or_else(|| {
            anyhow::anyhow!("memory range out of range: addr={addr:#x}, len={len}")
        })?;
        if end > self.ram.len() {
            anyhow::bail!("memory addr out of range: {addr:#x}");
        }
        Ok(start..end)
    }

    pub fn slice(&self, addr: usize, len: usize) -> anyhow::Result<&[u8]> {
        let range = self.range(addr, len)?;
        Ok(&self.ram[range])
    }

    pub fn store_slice(&mut self, addr: usize, slice: &[u8]) -> anyhow::Result<()> {
        let range = self.range(addr, slice.len())?;
        self.ram[range].copy_from_slice(slice);
        Ok(())
    }

    pub fn load_u8(&self, addr: usize) -> anyhow::Result<u8> {
        Ok(self.slice(addr, 1)?[0])
    }

    pub fn load_u16(&self, addr: usize) -> anyhow::Result<u16> {
        Ok(u16::from_le_bytes(self.slice(addr, 2)?.try_into()?))
    }

    pub fn load_u32(&self, addr: usize) -> anyhow::Result<u32> {
        Ok(u32::from_le_bytes(self.slice(addr, 4)?.try_into()?))
    }

    pub fn load_u64(&self, addr: usize) -> anyhow::Result<u64> {
        Ok(u64::from_le_bytes(self.slice(addr, 8)?.try_into()?))
    }
}
