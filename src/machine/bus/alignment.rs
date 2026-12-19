#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Alignment {
    DataWidth,
    Custom(u64),
    None,
}

impl Alignment {
    pub fn check(&self, addr: u64, len: u64) -> bool {
        match self {
            Alignment::DataWidth => {
                if len == 0 {
                    true
                } else {
                    addr.is_multiple_of(len)
                }
            }
            Alignment::Custom(c_len) => addr.is_multiple_of(*c_len),
            Alignment::None => true,
        }
    }
}
