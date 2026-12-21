#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum ShrType {
    Arith,
    Logical,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum Cmp {
    Eq,
    Ne,
    Lt,
    Ge,
}

pub fn div_i64(dividend: i64, divisor: i64) -> i64 {
    if divisor == 0 {
        -1
    } else if dividend == i64::MIN && divisor == -1 {
        i64::MIN
    } else {
        dividend / divisor
    }
}

pub fn div_u64(dividend: u64, divisor: u64) -> u64 {
    dividend.checked_div(divisor).unwrap_or(u64::MAX)
}

pub fn rem_i64(dividend: i64, divisor: i64) -> i64 {
    if divisor == 0 {
        dividend
    } else if dividend == i64::MIN && divisor == -1 {
        0
    } else {
        dividend % divisor
    }
}

pub fn rem_u64(dividend: u64, divisor: u64) -> u64 {
    dividend.checked_rem(divisor).unwrap_or(dividend)
}

pub fn div_i32(dividend: i32, divisor: i32) -> i32 {
    if divisor == 0 {
        -1
    } else if dividend == i32::MIN && divisor == -1 {
        i32::MIN
    } else {
        dividend / divisor
    }
}

pub fn div_u32(dividend: u32, divisor: u32) -> u32 {
    dividend.checked_div(divisor).unwrap_or(u32::MAX)
}

pub fn rem_i32(dividend: i32, divisor: i32) -> i32 {
    if divisor == 0 {
        dividend
    } else if dividend == i32::MIN && divisor == -1 {
        0
    } else {
        dividend % divisor
    }
}

pub fn rem_u32(dividend: u32, divisor: u32) -> u32 {
    dividend.checked_rem(divisor).unwrap_or(dividend)
}

#[cfg(test)]
mod tests {
    use super::rem_u64;

    #[test]
    fn unsigned_remainder_returns_remainder() {
        assert_eq!(rem_u64(0xff60_0000_0000_0000, 0x0001_0000_0000_0000), 0);
        assert_eq!(rem_u64(u64::MAX, 0), u64::MAX);
    }
}
