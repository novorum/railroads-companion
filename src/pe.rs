use crate::{Error, Result};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Section {
    pub name: String,
    pub virtual_size: u32,
    pub virtual_address: u32,
    pub raw_size: u32,
    pub raw_offset: u32,
}

#[derive(Clone, Debug)]
pub struct PeImage {
    characteristics_offset: usize,
    checksum_offset: usize,
    image_base: u32,
    sections: Vec<Section>,
}

impl PeImage {
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() < 0x40 || &data[0..2] != b"MZ" {
            return Err(Error::InvalidPe("missing MZ header".into()));
        }
        let pe_offset = read_u32(data, 0x3c)? as usize;
        let coff = pe_offset
            .checked_add(4)
            .ok_or_else(|| Error::InvalidPe("PE offset overflow".into()))?;
        if pe_offset.checked_add(24).is_none_or(|end| end > data.len())
            || data.get(pe_offset..coff) != Some(b"PE\0\0")
        {
            return Err(Error::InvalidPe("missing PE signature".into()));
        }
        let section_count = read_u16(data, coff + 2)? as usize;
        let optional_size = read_u16(data, coff + 16)? as usize;
        let optional = coff + 20;
        if optional_size < 68
            || optional
                .checked_add(optional_size)
                .is_none_or(|end| end > data.len())
        {
            return Err(Error::InvalidPe("truncated optional header".into()));
        }
        if read_u16(data, optional)? != 0x10b {
            return Err(Error::InvalidPe(
                "only PE32 executables are supported".into(),
            ));
        }
        if section_count == 0 {
            return Err(Error::InvalidPe("executable has no sections".into()));
        }
        let section_table = optional
            .checked_add(optional_size)
            .ok_or_else(|| Error::InvalidPe("section table offset overflow".into()))?;
        let section_bytes = section_count
            .checked_mul(40)
            .ok_or_else(|| Error::InvalidPe("section table size overflow".into()))?;
        if section_table
            .checked_add(section_bytes)
            .is_none_or(|end| end > data.len())
        {
            return Err(Error::InvalidPe("truncated section table".into()));
        }
        let mut sections = Vec::with_capacity(section_count);
        for index in 0..section_count {
            let offset = section_table + index * 40;
            let name = String::from_utf8_lossy(&data[offset..offset + 8])
                .trim_end_matches('\0')
                .to_string();
            sections.push(Section {
                name,
                virtual_size: read_u32(data, offset + 8)?,
                virtual_address: read_u32(data, offset + 12)?,
                raw_size: read_u32(data, offset + 16)?,
                raw_offset: read_u32(data, offset + 20)?,
            });
        }
        Ok(Self {
            characteristics_offset: coff + 18,
            checksum_offset: optional + 64,
            image_base: read_u32(data, optional + 28)?,
            sections,
        })
    }

    pub fn characteristics(&self, data: &[u8]) -> Result<u16> {
        read_u16(data, self.characteristics_offset)
    }

    pub fn is_large_address_aware(&self, data: &[u8]) -> Result<bool> {
        Ok(self.characteristics(data)? & 0x20 != 0)
    }

    pub fn checksum_offset(&self) -> usize {
        self.checksum_offset
    }

    pub fn image_base(&self) -> u32 {
        self.image_base
    }

    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    pub fn va_to_offset(&self, data: &[u8], virtual_address: u32, length: usize) -> Result<usize> {
        for section in &self.sections {
            let section_start = self.image_base.saturating_add(section.virtual_address);
            let Some(relative) = virtual_address.checked_sub(section_start) else {
                continue;
            };
            let relative = relative as usize;
            if relative
                .checked_add(length)
                .is_none_or(|end| end > section.raw_size as usize)
            {
                continue;
            }
            let offset = section.raw_offset as usize + relative;
            if offset
                .checked_add(length)
                .is_none_or(|end| end > data.len())
            {
                return Err(Error::InvalidPe(format!(
                    "section {} points outside the file",
                    section.name
                )));
            }
            return Ok(offset);
        }
        Err(Error::InvalidPe(format!(
            "virtual address {virtual_address:#x} is outside all sections"
        )))
    }
}

pub fn read_u16(data: &[u8], offset: usize) -> Result<u16> {
    let bytes = data
        .get(offset..offset + 2)
        .ok_or_else(|| Error::InvalidPe(format!("read past end at {offset:#x}")))?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

pub fn read_u32(data: &[u8], offset: usize) -> Result<u32> {
    let bytes = data
        .get(offset..offset + 4)
        .ok_or_else(|| Error::InvalidPe(format!("read past end at {offset:#x}")))?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub fn checksum(data: &[u8], checksum_offset: usize) -> Result<u32> {
    if !checksum_offset.is_multiple_of(4) || checksum_offset + 4 > data.len() {
        return Err(Error::InvalidPe("invalid checksum field offset".into()));
    }
    let checksum_index = checksum_offset / 4;
    let mut sum = 0u64;
    for (index, chunk) in data.chunks(4).enumerate() {
        if index == checksum_index {
            continue;
        }
        let mut bytes = [0u8; 4];
        bytes[..chunk.len()].copy_from_slice(chunk);
        sum += u32::from_le_bytes(bytes) as u64;
        if sum >= 1u64 << 32 {
            sum = (sum & 0xffff_ffff) + (sum >> 32);
        }
    }
    let mut folded = (sum & 0xffff) + (sum >> 16);
    folded += folded >> 16;
    folded &= 0xffff;
    Ok((folded + data.len() as u64) as u32)
}

pub fn write_checksum(data: &mut [u8], checksum_offset: usize) -> Result<u32> {
    let value = checksum(data, checksum_offset)?;
    data[checksum_offset..checksum_offset + 4].copy_from_slice(&value.to_le_bytes());
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_skips_its_own_field_and_pads_the_final_dword() {
        let mut data = vec![0u8; 67];
        for (index, byte) in data.iter_mut().enumerate() {
            *byte = index as u8;
        }
        let checksum_offset = 8;
        let expected = checksum(&data, checksum_offset).unwrap();
        data[checksum_offset..checksum_offset + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(checksum(&data, checksum_offset).unwrap(), expected);
        assert_eq!(
            write_checksum(&mut data, checksum_offset).unwrap(),
            expected
        );
        assert_eq!(read_u32(&data, checksum_offset).unwrap(), expected);
    }

    #[test]
    fn rejects_non_pe32_data() {
        assert!(PeImage::parse(b"not an executable").is_err());
    }
}
