const fn ogg_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut r = (i as u32) << 24;
        let mut k = 0;
        while k < 8 {
            r = if r & 0x8000_0000 != 0 {
                (r << 1) ^ 0x04C1_1DB7
            } else {
                r << 1
            };
            k += 1;
        }
        t[i] = r;
        i += 1;
    }
    t
}

const fn ieee_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut r = i as u32;
        let mut k = 0;
        while k < 8 {
            r = if r & 1 != 0 {
                (r >> 1) ^ 0xEDB8_8320
            } else {
                r >> 1
            };
            k += 1;
        }
        t[i] = r;
        i += 1;
    }
    t
}

static OGG: [u32; 256] = ogg_table();
static IEEE: [u32; 256] = ieee_table();

pub fn ogg(data: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &b in data {
        crc = (crc << 8) ^ OGG[(((crc >> 24) as u8) ^ b) as usize];
    }
    crc
}

pub fn ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = (crc >> 8) ^ IEEE[((crc as u8) ^ b) as usize];
    }
    !crc
}

#[cfg(test)]
mod tests {
    #[test]
    fn ieee_matches_known_value() {
        assert_eq!(super::ieee(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn ogg_matches_known_value() {
        assert_eq!(super::ogg(b"123456789"), 0x89A1_897F);
    }
}
